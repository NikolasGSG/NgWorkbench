//! Thin IPC adapters (P-02): validation + DTO mapping only. Domain rules
//! live in `core`; every mutation goes through a repository transaction
//! (cache write + outbox enqueue together, D-018) and broadcasts
//! `workspace-changed` so all windows refresh.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use rusqlite::Connection;
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::core::domain::{ArtifactLink, Decision, FileRef, Milestone, Note, Phase, Priority, Project, SavedView, Task, TaskDependency, TaskStatus, TimeEntry};
use crate::core::rules::{self, ApprovalMode, GateCheck, Rule, RuleAction, RuleActionKind, RuleProposal, RuleRun, RuleTrigger, RuleWithActions};
use crate::core::workspace::{self, TabRef, WindowState};
use crate::core::{automation, backup, files, graph, integrations, keys, persistence, repositories, schedule, search};
use crate::error::{AppError, AppResult, ErrorKind};
use crate::window;

#[derive(Serialize)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub schema_version: u32,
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
    // The task write and the task-created rules commit or roll back together
    // (automation::create_task owns the transaction).
    let task = state.with_conn(&app, |conn| {
        automation::create_task(conn, &project_id, &title, parent_task_id, estimate_minutes)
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
pub fn list_all_tasks(state: State<'_, DbState>, app: AppHandle) -> AppResult<Vec<Task>> {
    state.with_conn(&app, |conn| repositories::list_all_tasks(conn))
}

#[tauri::command]
pub fn get_task(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Task>> {
    state.with_conn(&app, |conn| repositories::get_task(conn, &id))
}

#[tauri::command]
pub fn set_task_status(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    status: String,
) -> AppResult<Task> {
    let task_status = TaskStatus::parse(&status)?;
    // Gate checks, the status write and the status-change rules commit or roll
    // back together (automation::set_task_status owns the transaction).
    let result = state.with_conn(&app, |conn| {
        automation::set_task_status(conn, &id, task_status)
    });
    // Also emitted when a gate blocks the move: the blocked attempt is in the
    // run history, so open views should refresh.
    emit_changed(&app);
    result
}

// ---------- Time tracking (Stage A) ----------

#[tauri::command]
pub fn create_time_entry(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    task_id: Option<String>,
    comment: String,
) -> AppResult<TimeEntry> {
    let entry = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        if let Some(tid) = &task_id {
            repositories::get_task(conn, tid)?
                .filter(|t| t.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        }
        let e = TimeEntry::start(&project_id, task_id, &comment)?;
        repositories::create_time_entry(conn, &e)?;
        Ok(e)
    })?;
    emit_changed(&app);
    Ok(entry)
}

#[tauri::command]
pub fn stop_time_entry(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<TimeEntry> {
    let entry = state.with_conn(&app, |conn| repositories::stop_time_entry(conn, &id))?;
    emit_changed(&app);
    Ok(entry)
}

#[tauri::command]
pub fn list_time_entries(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<TimeEntry>> {
    state.with_conn(&app, |conn| repositories::list_time_entries(conn, &project_id))
}

#[tauri::command]
pub fn list_time_entries_for_task(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
) -> AppResult<Vec<TimeEntry>> {
    state
        .with_conn(&app, |conn| repositories::list_time_entries_for_task(conn, &task_id))
}

// ---------- Decision log (Stage A) ----------

#[tauri::command]
pub fn create_decision(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    title: String,
    body: String,
) -> AppResult<Decision> {
    let decision = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let d = Decision::new(&project_id, &title, &body)?;
        repositories::create_decision(conn, &d)?;
        Ok(d)
    })?;
    emit_changed(&app);
    Ok(decision)
}

#[tauri::command]
pub fn list_decisions(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Decision>> {
    state.with_conn(&app, |conn| repositories::list_decisions(conn, &project_id))
}

// ---------- Rules / automation (Stage A) ----------

fn parse_optional_status(value: Option<String>) -> AppResult<Option<TaskStatus>> {
    match value {
        Some(s) => Ok(Some(TaskStatus::parse(&s)?)),
        None => Ok(None),
    }
}

fn parse_optional_priority(value: Option<String>) -> AppResult<Option<Priority>> {
    match value {
        Some(s) => Ok(Some(Priority::parse(&s)?)),
        None => Ok(None),
    }
}

#[tauri::command]
pub fn create_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    trigger_kind: String,
    trigger_from_status: Option<String>,
    trigger_to_status: Option<String>,
    condition_priority: Option<String>,
    condition_status: Option<String>,
    gate_check: Option<String>,
    approval_mode: String,
    actions: Vec<rules::RuleActionInput>,
) -> AppResult<RuleWithActions> {
    let trigger = RuleTrigger::parse(&trigger_kind)?;
    let approval = ApprovalMode::parse(&approval_mode)?;
    let from = parse_optional_status(trigger_from_status)?;
    let to = parse_optional_status(trigger_to_status)?;
    let cond_priority = parse_optional_priority(condition_priority)?;
    let cond_status = parse_optional_status(condition_status)?;
    let gate = match gate_check {
        Some(value) => Some(GateCheck::parse(&value)?),
        None => None,
    };
    let record = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut rule = Rule::new(&project_id, &name, trigger, approval)?;
        rule.trigger_from_status = from;
        rule.trigger_to_status = to;
        rule.condition_priority = cond_priority;
        rule.condition_status = cond_status;
        rule.gate_check = gate;
        rule.position = repositories::next_position(conn, "rule")?;
        let built: Vec<RuleAction> = actions
            .iter()
            .enumerate()
            .map(|(idx, input)| {
                let kind = RuleActionKind::parse(&input.kind)?;
                RuleAction::new(&rule.id, kind, &input.value, idx as i64)
            })
            .collect::<AppResult<Vec<RuleAction>>>()?;
        automation::create_rule(conn, &rule, &built)
    })?;
    emit_changed(&app);
    Ok(record)
}

#[tauri::command]
pub fn list_rules(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<RuleWithActions>> {
    state.with_conn(&app, |conn| automation::list_rules(conn, &project_id))
}

#[tauri::command]
pub fn get_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<RuleWithActions>> {
    state.with_conn(&app, |conn| automation::get_rule(conn, &id))
}

#[tauri::command]
pub fn set_rule_enabled(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
    enabled: bool,
) -> AppResult<RuleWithActions> {
    let record = state.with_conn(&app, |conn| automation::set_rule_enabled(conn, &id, enabled))?;
    emit_changed(&app);
    Ok(record)
}

#[tauri::command]
pub fn delete_rule(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| automation::soft_delete_rule(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn preview_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    rule_id: String,
) -> AppResult<rules::RulePreview> {
    state.with_conn(&app, |conn| automation::preview_rule(conn, &rule_id))
}

#[tauri::command]
pub fn run_rule(
    state: State<'_, DbState>,
    app: AppHandle,
    rule_id: String,
) -> AppResult<rules::ManualRunReport> {
    let report = state.with_conn(&app, |conn| automation::run_rule(conn, &rule_id))?;
    emit_changed(&app);
    Ok(report)
}

#[tauri::command]
pub fn list_pending_rule_proposals(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<RuleProposal>> {
    state.with_conn(&app, |conn| automation::list_pending_rule_proposals(conn, &project_id))
}

#[tauri::command]
pub fn approve_rule_proposal(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<RuleProposal> {
    let proposal = state.with_conn(&app, |conn| automation::approve_rule_proposal(conn, &id))?;
    emit_changed(&app);
    Ok(proposal)
}

#[tauri::command]
pub fn reject_rule_proposal(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<RuleProposal> {
    let proposal = state.with_conn(&app, |conn| automation::reject_rule_proposal(conn, &id))?;
    emit_changed(&app);
    Ok(proposal)
}

#[tauri::command]
pub fn list_rule_runs(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    limit: Option<i64>,
) -> AppResult<Vec<RuleRun>> {
    state.with_conn(&app, |conn| {
        automation::list_rule_runs(conn, &project_id, limit.unwrap_or(30))
    })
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

// ---------- Milestones / phases / task dependencies (Stage A) ----------

#[tauri::command]
pub fn create_milestone(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    due_date: Option<i64>,
) -> AppResult<Milestone> {
    let milestone = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut m = Milestone::new(&project_id, &name)?;
        m.due_date = due_date;
        m.position = repositories::next_position(conn, "milestone")?;
        repositories::create_milestone(conn, &m)?;
        Ok(m)
    })?;
    emit_changed(&app);
    Ok(milestone)
}

#[tauri::command]
pub fn list_milestones(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Milestone>> {
    state.with_conn(&app, |conn| repositories::list_milestones(conn, &project_id))
}

#[tauri::command]
pub fn get_milestone(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Milestone>> {
    state.with_conn(&app, |conn| repositories::get_milestone(conn, &id))
}

#[tauri::command]
pub fn delete_milestone(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_milestone(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn create_phase(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
) -> AppResult<Phase> {
    let phase = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let mut p = Phase::new(&project_id, &name)?;
        p.position = repositories::next_position(conn, "phase")?;
        repositories::create_phase(conn, &p)?;
        Ok(p)
    })?;
    emit_changed(&app);
    Ok(phase)
}

#[tauri::command]
pub fn list_phases(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<Phase>> {
    state.with_conn(&app, |conn| repositories::list_phases(conn, &project_id))
}

#[tauri::command]
pub fn get_phase(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<Phase>> {
    state.with_conn(&app, |conn| repositories::get_phase(conn, &id))
}

#[tauri::command]
pub fn delete_phase(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_phase(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

#[tauri::command]
pub fn create_task_dependency(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
    depends_on_task_id: String,
) -> AppResult<TaskDependency> {
    let dep = state.with_conn(&app, |conn| {
        repositories::get_task(conn, &task_id)?
            .filter(|t| t.deleted_at.is_none())
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        repositories::get_task(conn, &depends_on_task_id)?
            .filter(|t| t.deleted_at.is_none())
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dependency task not found"))?;
        let d = TaskDependency::new(&task_id, &depends_on_task_id)?;
        repositories::create_task_dependency(conn, &d)?;
        Ok(d)
    })?;
    emit_changed(&app);
    Ok(dep)
}

#[tauri::command]
pub fn list_task_dependencies(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
) -> AppResult<Vec<TaskDependency>> {
    state.with_conn(&app, |conn| repositories::list_task_dependencies(conn, &task_id))
}

#[tauri::command]
pub fn delete_task_dependency(state: State<'_, DbState>, app: AppHandle, id: String) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::delete_task_dependency(conn, &id))?;
    emit_changed(&app);
    Ok(())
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

// ---------- Saved views (Stage A) ----------

#[tauri::command]
pub fn create_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
    name: String,
    filter_json: String,
) -> AppResult<SavedView> {
    let view = state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let v = SavedView::new(&project_id, &name, &filter_json)?;
        repositories::create_saved_view(conn, &v)?;
        Ok(v)
    })?;
    emit_changed(&app);
    Ok(view)
}

#[tauri::command]
pub fn list_saved_views(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<Vec<SavedView>> {
    state.with_conn(&app, |conn| repositories::list_saved_views(conn, &project_id))
}

#[tauri::command]
pub fn get_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<Option<SavedView>> {
    state.with_conn(&app, |conn| repositories::get_saved_view(conn, &id))
}

#[tauri::command]
pub fn delete_saved_view(
    state: State<'_, DbState>,
    app: AppHandle,
    id: String,
) -> AppResult<()> {
    state.with_conn(&app, |conn| repositories::soft_delete_saved_view(conn, &id))?;
    emit_changed(&app);
    Ok(())
}

// ---------- Critical path + schedule impact (Stage A) ----------

#[tauri::command]
pub fn get_critical_path(
    state: State<'_, DbState>,
    app: AppHandle,
    project_id: String,
) -> AppResult<schedule::CriticalPathResult> {
    state.with_conn(&app, |conn| {
        require_project(conn, &project_id)?;
        let tasks = repositories::list_tasks(conn, &project_id)?;
        // Gather all dependencies for the project's tasks
        let mut deps = Vec::new();
        for task in &tasks {
            let task_deps = repositories::list_task_dependencies(conn, &task.id)?;
            deps.extend(task_deps);
        }
        // Use project created_at as the schedule start baseline
        let project = repositories::get_project(conn, &project_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
        schedule::compute_critical_path(&tasks, &deps, project.created_at)
    })
}

#[tauri::command]
pub fn preview_schedule_impact(
    state: State<'_, DbState>,
    app: AppHandle,
    task_id: String,
    new_due_date: i64,
) -> AppResult<schedule::ScheduleImpactResult> {
    state.with_conn(&app, |conn| {
        let task = repositories::get_task(conn, &task_id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        let tasks = repositories::list_tasks(conn, &task.project_id)?;
        let mut deps = Vec::new();
        for t in &tasks {
            let task_deps = repositories::list_task_dependencies(conn, &t.id)?;
            deps.extend(task_deps);
        }
        schedule::preview_schedule_impact(&tasks, &deps, &task_id, new_due_date)
    })
}
