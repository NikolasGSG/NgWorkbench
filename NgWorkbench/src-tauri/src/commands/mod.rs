//! Thin IPC adapters (P-02): validation + DTO mapping only. Domain rules
//! live in `core`; every mutation goes through a repository transaction
//! (cache write + outbox enqueue together, D-018) and broadcasts
//! `workspace-changed` so all windows refresh.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::domain::{ArtifactLink, FileRef, Note, Project, Task};
use crate::core::workspace::{self, TabRef, WindowState};
use crate::core::{backup, files, graph, integrations, keys, persistence, repositories, search, sync};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::window;

#[derive(Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub protocol_version: u32,
    pub schema_version: u32,
}

#[derive(Serialize)]
pub struct SyncStatus {
    pub pending: i64,
    pub conflicts: i64,
    /// No authoritative host exists until S3; the client reports honestly.
    pub reachable: bool,
}

/// Lazily opened client cache (Phase 4 runtime init): the first DB command
/// loads the D-030 Keychain key and opens/migrates the cache, so launching
/// the shell never prompts for Keychain access on its own. The key is
/// retained alongside the connection for backup validate/restore (Phase 5).
#[derive(Default)]
struct DbInner {
    conn: Option<Connection>,
    key: Option<[u8; 32]>,
}

#[derive(Default)]
pub struct DbState {
    inner: Mutex<DbInner>,
}

impl DbState {
    pub fn cache_path(app: &AppHandle) -> AppResult<PathBuf> {
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| AppError::new(ErrorKind::Io, format!("app data dir: {e}")))?;
        Ok(dir.join("ngworkbench-cache.db"))
    }

    fn ensure_open(&self, inner: &mut DbInner, app: &AppHandle) -> AppResult<()> {
        if inner.conn.is_some() {
            return Ok(());
        }
        let path = Self::cache_path(app)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::new(ErrorKind::Io, format!("app data dir: {e}")))?;
        }
        let key = keys::load_or_create_key(&keys::KeychainStore, "NgWorkbench", "cache-db-key")?;
        inner.key = Some(key);
        inner.conn = Some(persistence::open_cache(&path, &key)?);
        Ok(())
    }

    fn lock(&self) -> AppResult<std::sync::MutexGuard<'_, DbInner>> {
        self.inner
            .lock()
            .map_err(|_| AppError::new(ErrorKind::Db, "database lock poisoned"))
    }

    pub fn with_conn<R>(
        &self,
        app: &AppHandle,
        f: impl FnOnce(&Connection) -> AppResult<R>,
    ) -> AppResult<R> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        f(inner.conn.as_ref().expect("cache connection initialised above"))
    }

    pub fn encryption_key(&self, app: &AppHandle) -> AppResult<[u8; 32]> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        Ok(inner.key.expect("key initialised above"))
    }

    /// Guarded restore (Phase 5): refuses while outbox ops are pending
    /// (D-018 would lose them), then swaps the cache file under the live
    /// connection and reopens it with the retained key.
    pub fn restore_from_backup(&self, app: &AppHandle, source: &Path) -> AppResult<()> {
        let mut inner = self.lock()?;
        self.ensure_open(&mut inner, app)?;
        let path = Self::cache_path(app)?;
        let key = inner.key.expect("key initialised above");
        {
            let conn = inner.conn.as_ref().expect("connection initialised above");
            backup::ensure_restore_allowed(conn)?;
        }
        let old = inner.conn.take();
        drop(old);
        for suffix in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(path.with_extension(suffix));
        }
        std::fs::copy(source, &path).map_err(|e| {
            AppError::new(ErrorKind::Io, format!("restore cache backup: {e}"))
        })?;
        inner.conn = Some(persistence::open_cache(&path, &key)?);
        Ok(())
    }
}

fn emit_changed(app: &AppHandle) {
    let _ = app.emit("workspace-changed", ());
}

fn require_project(conn: &Connection, id: &str) -> AppResult<Project> {
    repositories::get_project(conn, id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))
}

#[tauri::command]
pub fn app_info() -> AppResult<AppInfo> {
    Ok(AppInfo {
        name: "NgWorkbench".into(),
        version: env!("CARGO_PKG_VERSION").into(),
        protocol_version: sync::PROTOCOL_VERSION,
        schema_version: persistence::LATEST_SCHEMA_VERSION,
    })
}

#[tauri::command]
pub fn open_workspace_window(app: AppHandle, label: String) -> AppResult<String> {
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

#[tauri::command]
pub fn new_workspace_window(app: AppHandle) -> AppResult<String> {
    let existing: Vec<String> = app.webview_windows().keys().cloned().collect();
    let label = window::next_window_label(&existing);
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

#[tauri::command]
pub fn list_windows(app: AppHandle) -> AppResult<Vec<String>> {
    Ok(app.webview_windows().keys().cloned().collect())
}

// ---------- Projects ----------

#[tauri::command]
pub fn create_project(
    state: State<'_, DbState>,
    app: AppHandle,
    name: String,
    root_path: String,
    description: Option<String>,
) -> AppResult<Project> {
    let project = state.with_conn(&app, |conn| {
        let mut p = Project::new(&name, &root_path)?;
        p.description = description.unwrap_or_default();
        p.position = repositories::next_position(conn, "project")?;
        repositories::create_project(conn, &p)?;
        Ok(p)
    })?;
    emit_changed(&app);
    Ok(project)
}

#[tauri::command]
pub fn list_projects(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<Project>> {
    state.with_conn(&app, |conn| repositories::list_projects(conn))
}

#[tauri::command]
pub fn get_project(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Project>> {
    state.with_conn(&app, |conn| repositories::get_project(conn, &id))
}

#[tauri::command]
pub fn delete_project(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_project(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Tasks ----------

#[tauri::command]
pub fn create_task(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    parent_task_id: Option<String>,
    estimate_minutes: Option<i64>,
) -> AppResult<Task> {
    let task = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        if let Some(parent) = &parent_task_id {
            repositories::get_task(conn, parent)?
                .filter(|t| t.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "parent task not found"))?;
        }
        let mut t = Task::new(&project_id, &title)?;
        t.parent_task_id = parent_task_id;
        t.estimate_minutes = estimate_minutes;
        t.position = repositories::next_position(conn, "task")?;
        repositories::create_task(conn, &t)?;
        Ok(t)
    })?;
    emit_changed(&app);
    Ok(task)
}

#[tauri::command]
pub fn list_tasks(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Task>> {
    state.with_conn(&app, |conn| repositories::list_tasks(conn, &project_id))
}

#[tauri::command]
pub fn get_task(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Task>> {
    state.with_conn(&app, |conn| repositories::get_task(conn, &id))
}

// ---------- Notes (metadata only; file content is Phase 5, D-015) ----------

#[tauri::command]
pub fn create_note(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    relative_path: String,
) -> AppResult<Note> {
    let note = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let n = Note::new(&project_id, &title, &relative_path)?;
        repositories::create_note(conn, &n)?;
        Ok(n)
    })?;
    emit_changed(&app);
    Ok(note)
}

#[tauri::command]
pub fn list_notes(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Note>> {
    state.with_conn(&app, |conn| repositories::list_notes(conn, &project_id))
}

#[tauri::command]
pub fn get_note(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Note>> {
    state.with_conn(&app, |conn| repositories::get_note(conn, &id))
}

// ---------- Artifact graph (D-016) ----------

#[tauri::command]
pub fn create_link(
    state: State<'_, DbState>,
    app: AppHandle,
    source_id: String,
    source_type: String,
    target_id: String,
    target_type: String,
    relation: String,
) -> AppResult<ArtifactLink> {
    let link = state.with_conn(&app, |conn| {
        let l = ArtifactLink::new(
            &source_id,
            &source_type,
            &target_id,
            &target_type,
            &relation,
        )?;
        graph::create_link(conn, &l)?;
        Ok(l)
    })?;
    emit_changed(&app);
    Ok(link)
}

#[tauri::command]
pub fn list_outgoing(
    state: State<'_, DbState>,
    app: AppHandle,
    source_id: String,
    source_type: String,
) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::outgoing(conn, &source_id, &source_type))
}

#[tauri::command]
pub fn list_backlinks(
    state: State<'_, DbState>,
    app: AppHandle,
    target_id: String,
    target_type: String,
) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::backlinks(conn, &target_id, &target_type))
}

#[tauri::command]
pub fn list_broken_links(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<ArtifactLink>> {
    state.with_conn(&app, |conn| graph::broken_links(conn))
}

// ---------- Sync state (D-018; host arrives at S3) ----------

#[tauri::command]
pub fn sync_status(state: State<'_, DbState>, app: AppHandle) -> AppResult<SyncStatus> {
    state.with_conn(&app, |conn| {
        Ok(SyncStatus {
            pending: sync::pending_count(conn)?,
            conflicts: sync::conflict_count(conn)?,
            reachable: false,
        })
    })
}

#[tauri::command]
pub fn list_conflicts(
    state: State<'_, DbState>,
    app: AppHandle,
) -> AppResult<Vec<sync::ConflictRecord>> {
    state.with_conn(&app, |conn| sync::list_conflicts(conn))
}

// ---------- Window sessions + cross-window open (D-014 / D-032) ----------

#[tauri::command]
pub fn save_window_session(
    state: State<'_, DbState>,
    app: AppHandle,
    label: String,
    window_state: WindowState,
) -> AppResult<()> {
    state.with_conn(&app, |conn| {
        workspace::save_window_session(conn, &label, &window_state)
    })
}

#[tauri::command]
pub fn load_window_session(
    state: State<'_, DbState>,
    app: AppHandle,
    label: String,
) -> AppResult<WindowState> {
    state.with_conn(&app, |conn| match workspace::load_window_session(conn, &label)? {
        Some(stored) => workspace::sanitize_window_state(conn, &stored),
        None => Ok(WindowState::default()),
    })
}

/// Clarified D-014 default open: if another window has this artifact open,
/// focus that window and tell it to activate the tab. Returns its label.
#[tauri::command]
pub fn focus_artifact(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
    exclude_label: String,
) -> AppResult<Option<String>> {
    let found = state.with_conn(&app, |conn| {
        workspace::find_artifact_window(conn, &entity_type, &entity_id, &exclude_label)
    })?;
    if let Some(label) = &found {
        let _ = window::focus_window(&app, label);
        let _ = app.emit_to(
            label.as_str(),
            "activate-artifact",
            TabRef {
                entity_type: entity_type.clone(),
                entity_id: entity_id.clone(),
            },
        );
    }
    Ok(found)
}

/// Explicit "Open in New Window": seed the new window's session in the DB
/// before creating the window, so its first render restores the artifact
/// tab race-free (D-032). The only duplicate-open path.
#[tauri::command]
pub fn open_artifact_in_new_window(
    state: State<'_, DbState>,
    app: AppHandle,
    entity_type: String,
    entity_id: String,
) -> AppResult<String> {
    let existing: Vec<String> = app.webview_windows().keys().cloned().collect();
    let label = window::next_window_label(&existing);
    let tab = TabRef {
        entity_type: entity_type.clone(),
        entity_id: entity_id.clone(),
    };
    state.with_conn(&app, |conn| {
        let active_project_id = match entity_type.as_str() {
            "project" => require_project(conn, &entity_id)?.id,
            "task" => repositories::get_task(conn, &entity_id)?
                .filter(|t| t.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?
                .project_id,
            "note" => repositories::get_note(conn, &entity_id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?
                .project_id,
            _ => {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    format!("unknown artifact type: {entity_type}"),
                ))
            }
        };
        workspace::save_window_session(
            conn,
            &label,
            &WindowState {
                active_project_id: Some(active_project_id),
                active_studio: "plan".to_string(),
                tabs: vec![tab.clone()],
                active_tab: Some(tab),
                inspector_open: true,
            },
        )
    })?;
    window::create_workspace_window(&app, &label)?;
    Ok(label)
}

// ---------- Filesystem service (Phase 5, D-034) ----------

#[tauri::command]
pub fn rescan_project(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<files::RescanReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::rescan_project(conn, &project)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn relocate_project(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    new_root_path: String,
) -> AppResult<files::RescanReport> {
    let report = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::relocate_project(conn, &project, &new_root_path)
    })?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn import_file(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    source_path: String,
    dest_dir: String,
) -> AppResult<FileRef> {
    let file_ref = state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::import_file(conn, &project, Path::new(&source_path), &dest_dir)
    })?;
    emit_changed(&app);
    Ok(file_ref)
}

#[tauri::command]
pub fn list_files(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<FileRef>> {
    state.with_conn(&app, |conn| repositories::list_file_refs(conn, &project_id))
}

#[tauri::command]
pub fn trash_file(
    state: State<'_, DbState>,
    app: AppHandle,
    file_ref_id: String,
) -> AppResult<String> {
    let dest = state.with_conn(&app, |conn| {
        let file_ref = repositories::get_file_ref(conn, &file_ref_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "file_ref not found"))?;
        let project = require_project(conn, &file_ref.project_id)?;
        files::trash_file(conn, &project, &file_ref)
    })?;
    emit_changed(&app);
    Ok(dest)
}

#[tauri::command]
pub fn queue_file_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<usize> {
    state.with_conn(&app, |conn| {
        let project = require_project(conn, &project_id)?;
        files::queue_changed_files(conn, &project)
    })
}

#[tauri::command]
pub fn list_file_backup_queue(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<files::FileBackupQueueItem>> {
    state.with_conn(&app, |conn| files::list_file_backup_queue(conn, &project_id))
}

// ---------- Search (Phase 5, D-034/O-08) ----------

#[tauri::command]
pub fn rebuild_search_index(state: State<'_, DbState>, app: AppHandle) -> AppResult<usize> {
    state.with_conn(&app, |conn| search::rebuild_index(conn))
}

#[tauri::command]
pub fn search_queries(
    state: State<'_, DbState>,
    app: AppHandle,
    query: String,
) -> AppResult<Vec<search::SearchHit>> {
    state.with_conn(&app, |conn| {
        search::rebuild_index(conn)?;
        search::search(conn, &query)
    })
}

// ---------- Backup boundary (Phase 5; server backups at S4) ----------

#[tauri::command]
pub fn export_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    destination: String,
) -> AppResult<String> {
    let dest = PathBuf::from(&destination);
    let source = DbState::cache_path(&app)?;
    state.with_conn(&app, |conn| backup::export_cache(conn, &source, &dest))?;
    Ok(destination)
}

#[tauri::command]
pub fn validate_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    path: String,
) -> AppResult<backup::BackupInfo> {
    let key = state.encryption_key(&app)?;
    backup::validate_backup(Path::new(&path), &key)
}

#[tauri::command]
pub fn restore_cache_backup(
    state: State<'_, DbState>,
    app: AppHandle,
    path: String,
) -> AppResult<()> {
    state.restore_from_backup(&app, Path::new(&path))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Deleted-project recovery (Phase 5, D-034/O-04) ----------

#[tauri::command]
pub fn list_deleted_projects(
    state: State<'_, DbState>,
    app: AppHandle,
) -> AppResult<Vec<Project>> {
    state.with_conn(&app, |conn| repositories::list_deleted_projects(conn))
}

#[tauri::command]
pub fn restore_project(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::restore_project(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Integration ports (Phase 5: registry + status only) ----------

#[tauri::command]
pub fn list_integration_ports() -> AppResult<Vec<integrations::PortInfo>> {
    Ok(integrations::list_ports())
}
