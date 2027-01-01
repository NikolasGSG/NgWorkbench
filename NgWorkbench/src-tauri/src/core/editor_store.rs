//! App-data editor storage (E3): per-container, per-window drafts under
//! `editor/drafts/<container-id>/<window-label>.json`. This is the only
//! module that touches app-data editor folders and it never accepts raw
//! frontend paths. Drafts never touch project files.
//!
//! Every write goes to a hidden sibling temp file, syncs, and renames over
//! the target. One draft exists per container + window, capped at 2 MiB.
//! A draft whose base mtime/size no longer matches the file on disk is
//! reported as stale; it is kept, never auto-applied or auto-discarded.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::core::domain::{now_ms, Container, ContainerActivity, Project};
use crate::core::editor_plan::{self, PruneReport, StorageEntry};
use crate::core::files::{self, FileStat, MAX_TEXT_FILE_BYTES};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

/// Draft JSON format version written into every draft file.
pub const DRAFT_VERSION: u32 = 1;
/// Activity kinds logged by the draft lifecycle (E3).
pub const ACTIVITY_DRAFT_RECOVERED: &str = "draft_recovered";
pub const ACTIVITY_DRAFT_DISCARDED: &str = "draft_discarded";

/// One self-describing draft file. `stale` is computed against the file on
/// disk when reading or listing; it is never stored in the JSON.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerDraft {
    pub version: u32,
    pub container_id: String,
    pub project_id: String,
    pub kind: String,
    pub relative_path: String,
    pub window_label: String,
    pub base_mtime: Option<i64>,
    pub base_size: Option<i64>,
    pub saved_at: i64,
    pub content: String,
    /// Computed against the file on disk at read/list time. Always false in
    /// the stored file (the writer removes the key); always present on the
    /// wire so the frontend sees the same flag.
    #[serde(default)]
    pub stale: bool,
}

fn io_err(context: &str, e: std::io::Error) -> AppError {
    AppError::new(ErrorKind::Io, format!("{context}: {e}"))
}

fn stamp_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// A path segment under the draft root: 1-128 ASCII letters, digits, `-`, or
/// `_`. Rejects separators, dots, whitespace-only, and traversal.
fn segment(value: &str, field: &str) -> AppResult<String> {
    let trimmed = value.trim();
    let ok = !trimmed.is_empty()
        && trimmed.len() <= 128
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(trimmed.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            format!("{field} is not a valid name: {value}"),
        ))
    }
}

/// Load a live container and its live project.
fn load_live(conn: &Connection, id: &str) -> AppResult<(Container, Project)> {
    let container = repositories::get_container(conn, id)?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let project = repositories::get_project(conn, &container.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    Ok((container, project))
}

fn draft_dir(app_data: &Path, container_id: &str) -> AppResult<PathBuf> {
    let id = segment(container_id, "container id")?;
    Ok(app_data.join("editor").join("drafts").join(id))
}

/// True when the file on disk no longer matches the draft's base state.
/// A draft taken while the file was missing (no base) is stale once a file
/// appears; a draft with a base is stale when the file is missing or differs.
fn draft_is_stale(base_mtime: Option<i64>, base_size: Option<i64>, disk: Option<FileStat>) -> bool {
    match (base_mtime, base_size) {
        // Base was taken while the file was missing: stale once a file exists.
        (None, None) => disk.is_some(),
        (Some(mtime), Some(size)) => match disk {
            Some(stat) => stat.mtime != mtime || stat.size_bytes != size,
            None => true,
        },
        // A partial base cannot match any disk state.
        _ => true,
    }
}

fn disk_stat(project: &Project, container: &Container) -> AppResult<Option<FileStat>> {
    files::stat_under_root(Path::new(&project.root_path), &container.relative_path)
}

fn parse_draft(raw: &str, container: &Container) -> Option<ContainerDraft> {
    let draft: ContainerDraft = serde_json::from_str(raw).ok()?;
    if draft.version != DRAFT_VERSION || draft.container_id != container.id {
        return None;
    }
    if segment(&draft.window_label, "window label").is_err() {
        return None;
    }
    Some(draft)
}

fn sync_dir(dir: &Path) {
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

fn log_activity(
    conn: &Connection,
    container: &Container,
    kind: &str,
    detail: &str,
    window_label: Option<&str>,
) -> AppResult<()> {
    let activity = ContainerActivity::new(
        &container.id,
        &container.project_id,
        kind,
        "app",
        detail,
        None,
        window_label,
    )?;
    repositories::insert_container_activity(conn, &activity)
}

/// Save one window's draft for a container. Drafts never touch project files.
/// The write is atomic: hidden sibling temp file, sync, rename, sync folder.
pub fn save_container_draft(
    app_data: &Path,
    conn: &Connection,
    container_id: &str,
    window_label: &str,
    content: &str,
    base_mtime: Option<i64>,
    base_size: Option<i64>,
) -> AppResult<ContainerDraft> {
    let (container, project) = load_live(conn, container_id)?;
    let window = segment(window_label, "window label")?;
    if content.len() > MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the draft is too large for the editor ({} bytes, limit {} bytes)",
                content.len(),
                MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let dir = draft_dir(app_data, &container.id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create draft folder", e))?;
    let mut draft = ContainerDraft {
        version: DRAFT_VERSION,
        container_id: container.id.clone(),
        project_id: container.project_id.clone(),
        kind: container.kind.clone(),
        relative_path: container.relative_path.clone(),
        window_label: window.clone(),
        base_mtime,
        base_size,
        saved_at: now_ms(),
        content: content.to_string(),
        stale: false,
    };
    let mut value = serde_json::to_value(&draft)?;
    if let Some(object) = value.as_object_mut() {
        object.remove("stale");
    }
    let body = serde_json::to_vec_pretty(&value)?;
    let tmp_path = dir.join(format!(
        ".{window}.json.ngw-tmp-{}-{}",
        std::process::id(),
        stamp_nanos()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(&body)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("write draft", e));
    }
    if let Err(e) = std::fs::rename(&tmp_path, dir.join(format!("{window}.json"))) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("finalise draft", e));
    }
    sync_dir(&dir);
    draft.stale = draft_is_stale(
        draft.base_mtime,
        draft.base_size,
        disk_stat(&project, &container)?,
    );
    Ok(draft)
}

/// Read one window's draft. NotFound when the file is missing; Validation
/// when the file exists but is not a valid draft for this container/window.
pub fn read_container_draft(
    app_data: &Path,
    conn: &Connection,
    container_id: &str,
    window_label: &str,
) -> AppResult<ContainerDraft> {
    let (container, project) = load_live(conn, container_id)?;
    let window = segment(window_label, "window label")?;
    let dir = draft_dir(app_data, &container.id)?;
    let path = dir.join(format!("{window}.json"));
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::new(ErrorKind::NotFound, "draft not found"));
        }
        Err(e) => return Err(io_err("read draft", e)),
    };
    let mut draft = serde_json::from_str::<ContainerDraft>(&raw)
        .map_err(|_| AppError::new(ErrorKind::Validation, "draft file is not valid"))?;
    if draft.version != DRAFT_VERSION
        || draft.container_id != container.id
        || draft.window_label != window
    {
        return Err(AppError::new(
            ErrorKind::Validation,
            "draft file is not valid",
        ));
    }
    draft.stale = draft_is_stale(
        draft.base_mtime,
        draft.base_size,
        disk_stat(&project, &container)?,
    );
    Ok(draft)
}

/// All drafts for a container (newest first). Hidden temp files, non-JSON
/// files, and corrupt or foreign draft files are skipped.
pub fn list_container_drafts(
    app_data: &Path,
    conn: &Connection,
    container_id: &str,
) -> AppResult<Vec<ContainerDraft>> {
    let (container, project) = load_live(conn, container_id)?;
    let dir = draft_dir(app_data, &container.id)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let disk = disk_stat(&project, &container)?;
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| io_err("read draft folder", e))? {
        let entry = entry.map_err(|e| io_err("read draft folder", e))?;
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let Some(stem) = name.strip_suffix(".json") else {
            continue;
        };
        let Ok(window) = segment(stem, "window label") else {
            continue;
        };
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Some(mut draft) = parse_draft(&raw, &container) else {
            continue;
        };
        if draft.window_label != window {
            continue;
        }
        draft.stale = draft_is_stale(draft.base_mtime, draft.base_size, disk);
        out.push(draft);
    }
    out.sort_by(|a, b| {
        b.saved_at
            .cmp(&a.saved_at)
            .then_with(|| a.window_label.cmp(&b.window_label))
    });
    Ok(out)
}

/// Discard one window's draft. A missing draft is not an error. When a draft
/// was removed, a `draft_discarded` activity row is logged (best effort).
pub fn discard_container_draft(
    app_data: &Path,
    conn: &Connection,
    container_id: &str,
    window_label: &str,
) -> AppResult<()> {
    let (container, _project) = load_live(conn, container_id)?;
    let window = segment(window_label, "window label")?;
    let dir = draft_dir(app_data, &container.id)?;
    let path = dir.join(format!("{window}.json"));
    match std::fs::remove_file(&path) {
        Ok(()) => {
            let _ = log_activity(
                conn,
                &container,
                ACTIVITY_DRAFT_DISCARDED,
                &format!("Discarded draft from window {window}"),
                Some(&window),
            );
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err("discard draft", e)),
    }
}

/// Log that the user recovered a draft (C16 `draft_recovered`). Recovering
/// itself loads the draft text in the frontend; this records the activity.
pub fn record_draft_recovered(
    conn: &Connection,
    container_id: &str,
    window_label: &str,
) -> AppResult<()> {
    let (container, _project) = load_live(conn, container_id)?;
    let window = segment(window_label, "window label")?;
    log_activity(
        conn,
        &container,
        ACTIVITY_DRAFT_RECOVERED,
        &format!("Recovered draft from window {window}"),
        Some(&window),
    )
}

// ---------- Backups, snapshots, and pruning (E4) ----------

fn backups_dir(app_data: &Path, container_id: &str) -> AppResult<PathBuf> {
    let id = segment(container_id, "container id")?;
    Ok(app_data.join("editor").join("backups").join(id))
}

fn history_dir(app_data: &Path, container_id: &str) -> AppResult<PathBuf> {
    let id = segment(container_id, "container id")?;
    Ok(app_data.join("editor").join("history").join(id))
}

/// Copy exact bytes to `editor/backups/<container-id>/<timeMs>-r<rev>.bak`
/// (temp + sync + rename + folder sync). Returns the final path; any failure
/// aborts the caller's save before the project file is touched.
pub fn write_backup(
    app_data: &Path,
    container_id: &str,
    revision: i64,
    bytes: &[u8],
) -> AppResult<PathBuf> {
    let dir = backups_dir(app_data, container_id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create backup folder", e))?;
    let mut time = now_ms();
    let name = loop {
        let name = editor_plan::backup_file_name(time, revision)
            .ok_or_else(|| AppError::new(ErrorKind::Validation, "backup name is not valid"))?;
        if !dir.join(&name).exists() {
            break name;
        }
        time += 1;
    };
    let final_path = dir.join(&name);
    let tmp_path = dir.join(format!(
        ".{name}.ngw-tmp-{}-{}",
        std::process::id(),
        stamp_nanos()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("write backup", e));
    }
    if let Err(e) = std::fs::rename(&tmp_path, &final_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("finalise backup", e));
    }
    sync_dir(&dir);
    Ok(final_path)
}

/// A snapshot file written and synced to a temp name, waiting for the DB
/// commit path to finalize it (rename to its `r<revision>` name).
pub struct PreparedSnapshot {
    temp_path: PathBuf,
    final_path: PathBuf,
    dir: PathBuf,
}

/// Write the new version to `editor/history/<container-id>/` under a temp
/// name for `revision` (temp + sync). The final snapshot name is
/// `<savedAtMs>-r<revision>-<source>.snapshot`. Failure aborts before the
/// project file changes.
pub fn prepare_snapshot(
    app_data: &Path,
    container_id: &str,
    saved_at_ms: i64,
    revision: i64,
    source: &str,
    content: &str,
) -> AppResult<PreparedSnapshot> {
    let dir = history_dir(app_data, container_id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create history folder", e))?;
    let mut time = saved_at_ms;
    let name = loop {
        let name = editor_plan::snapshot_file_name(time, revision, source).ok_or_else(|| {
            AppError::new(
                ErrorKind::Validation,
                format!("snapshot name is not valid (source {source})"),
            )
        })?;
        if !dir.join(&name).exists() {
            break name;
        }
        time += 1;
    };
    let final_path = dir.join(&name);
    let tmp_path = dir.join(format!(
        ".{name}.ngw-tmp-{}-{}",
        std::process::id(),
        stamp_nanos()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("write snapshot", e));
    }
    Ok(PreparedSnapshot {
        temp_path: tmp_path,
        final_path,
        dir,
    })
}

/// Rename a prepared snapshot temp to its final name and sync the folder.
pub fn finalize_snapshot(prepared: PreparedSnapshot) -> AppResult<PathBuf> {
    let PreparedSnapshot {
        temp_path,
        final_path,
        dir,
    } = prepared;
    if let Err(e) = std::fs::rename(&temp_path, &final_path) {
        let _ = std::fs::remove_file(&temp_path);
        return Err(io_err("finalise snapshot", e));
    }
    sync_dir(&dir);
    Ok(final_path)
}

/// Remove a prepared snapshot temp that will not be finalized.
pub fn discard_snapshot(prepared: PreparedSnapshot) {
    let _ = std::fs::remove_file(&prepared.temp_path);
}

/// Remove a stored backup or snapshot file (best effort) and sync its folder.
/// Used when a save stops before it can commit (for example a pre-rename
/// conflict), so no unbacked-up artifact stays behind.
pub fn remove_stored_file(path: &Path) -> bool {
    let removed = std::fs::remove_file(path).is_ok();
    if removed {
        if let Some(parent) = path.parent() {
            sync_dir(parent);
        }
    }
    removed
}

/// Remove hidden temps and snapshot files whose revision is above the
/// container's committed DB revision (leftovers of a failed save, never
/// listed). Returns how many files were removed. Best effort.
pub fn cleanup_uncommitted_snapshots(
    app_data: &Path,
    container_id: &str,
    committed_revision: i64,
) -> usize {
    let Ok(dir) = history_dir(app_data, container_id) else {
        return 0;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let remove = if name.starts_with('.') {
            name.contains(".ngw-tmp-")
        } else {
            editor_plan::parse_snapshot_name(&name)
                .map(|meta| meta.revision > committed_revision)
                .unwrap_or(false)
        };
        if remove && std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    if removed > 0 {
        sync_dir(&dir);
    }
    removed
}

/// One committed snapshot file as listed for History.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredVersion {
    pub id: String,
    pub saved_at_ms: i64,
    pub revision: i64,
    pub source: String,
    pub size_bytes: i64,
    /// Present when the file cannot be restored (unreadable, not UTF-8, or
    /// larger than the editor limit).
    pub error: Option<String>,
}

/// List a container's committed snapshots (revision ≤ `committed_revision`),
/// newest first. Hidden temp files and uncommitted higher-revision files are
/// skipped. Unreadable, non-UTF-8, or oversized snapshot files are returned as
/// error entries so History can show them without offering Restore.
pub fn list_committed_versions(
    app_data: &Path,
    container_id: &str,
    committed_revision: i64,
) -> AppResult<Vec<StoredVersion>> {
    let dir = history_dir(app_data, container_id)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let entries = std::fs::read_dir(&dir).map_err(|e| io_err("read history folder", e))?;
    let mut out = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| io_err("read history folder", e))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let Some(meta) = editor_plan::parse_snapshot_name(&name) else {
            continue;
        };
        if meta.revision > committed_revision {
            continue;
        }
        let (size_bytes, error) = match std::fs::metadata(&path) {
            Ok(meta) => {
                let size = meta.len() as i64;
                if meta.len() > MAX_TEXT_FILE_BYTES as u64 {
                    (
                        size,
                        Some(format!(
                            "This version is larger than the 2 MiB editor limit ({} bytes).",
                            size
                        )),
                    )
                } else {
                    match std::fs::read(&path) {
                        Ok(bytes) => {
                            if std::str::from_utf8(&bytes).is_ok() {
                                (size, None)
                            } else {
                                (
                                    size,
                                    Some("This version is not valid UTF-8 text.".to_string()),
                                )
                            }
                        }
                        Err(e) => (
                            size,
                            Some(format!("This version could not be read: {e}")),
                        ),
                    }
                }
            }
            Err(e) => (
                0,
                Some(format!("This version could not be inspected: {e}")),
            ),
        };
        out.push(StoredVersion {
            id: name,
            saved_at_ms: meta.saved_at_ms,
            revision: meta.revision,
            source: meta.source,
            size_bytes,
            error,
        });
    }
    out.sort_by(|a, b| {
        (b.saved_at_ms, b.revision, &b.id).cmp(&(a.saved_at_ms, a.revision, &a.id))
    });
    Ok(out)
}

/// Read one committed snapshot by its file name (version id). The id must be
/// a strict, canonical snapshot name; uncommitted higher-revision files are
/// never readable. Nothing is joined to the path except a validated name.
pub fn read_committed_snapshot(
    app_data: &Path,
    container_id: &str,
    version_id: &str,
    committed_revision: i64,
) -> AppResult<String> {
    let meta = editor_plan::parse_snapshot_name(version_id)
        .filter(|m| {
            editor_plan::snapshot_file_name(m.saved_at_ms, m.revision, &m.source).as_deref()
                == Some(version_id)
        })
        .ok_or_else(|| {
            AppError::new(
                ErrorKind::Validation,
                format!("version id is not valid: {version_id}"),
            )
        })?;
    if meta.revision > committed_revision {
        return Err(AppError::new(ErrorKind::NotFound, "version not found"));
    }
    let dir = history_dir(app_data, container_id)?;
    let path = dir.join(version_id);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::new(ErrorKind::NotFound, "version not found"));
        }
        Err(e) => return Err(io_err("read version", e)),
    };
    if bytes.len() > MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            "the saved version is too large for the editor",
        ));
    }
    String::from_utf8(bytes)
        .map_err(|_| AppError::new(ErrorKind::Validation, "the saved version is not valid UTF-8 text"))
}

/// Snapshot files for a container whose revision is committed (≤ the
/// container's DB revision), oldest first. Uncommitted higher-revision files
/// are never listed.
pub fn committed_snapshot_files(
    app_data: &Path,
    container_id: &str,
    max_revision: i64,
) -> Vec<(String, PathBuf)> {
    let Ok(dir) = history_dir(app_data, container_id) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<(editor_plan::SnapshotName, String, PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let Some(meta) = editor_plan::parse_snapshot_name(&name) else {
            continue;
        };
        if meta.revision <= max_revision {
            out.push((meta, name, path));
        }
    }
    out.sort_by(|a, b| {
        (a.0.saved_at_ms, a.0.revision, &a.1).cmp(&(b.0.saved_at_ms, b.0.revision, &b.1))
    });
    out.into_iter().map(|(_, name, path)| (name, path)).collect()
}

fn prune_dir(
    dir: &Path,
    keep: usize,
    max_bytes: u64,
    parse: fn(&str) -> Option<(i64, i64)>,
    max_committed_revision: Option<i64>,
) -> PruneReport {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return PruneReport::default();
    };
    let mut files: Vec<(i64, i64, String, PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let Some((time, revision)) = parse(&name) else {
            continue;
        };
        // Uncommitted snapshots (above the DB revision) are never counted or
        // protected as the newest version; cleanup removes them separately.
        if let Some(max_rev) = max_committed_revision {
            if revision > max_rev {
                continue;
            }
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        files.push((time, revision, name, path, meta.len()));
    }
    files.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let plan_entries: Vec<StorageEntry> = files
        .iter()
        .map(|(_, _, name, _, bytes)| StorageEntry {
            name: name.clone(),
            bytes: *bytes,
            protected: false,
        })
        .collect();
    let (remove, _) = editor_plan::plan_prune(&plan_entries, keep, max_bytes);
    let mut removed_names = HashSet::new();
    for name in &remove {
        if let Some((_, _, _, path, _)) = files.iter().find(|(_, _, n, _, _)| n == name) {
            if std::fs::remove_file(path).is_ok() {
                removed_names.insert(name.clone());
            }
        }
    }
    let remaining: Vec<&(i64, i64, String, PathBuf, u64)> = files
        .iter()
        .filter(|(_, _, name, _, _)| !removed_names.contains(name))
        .collect();
    let total: u64 = remaining.iter().map(|(_, _, _, _, bytes)| *bytes).sum();
    if !removed_names.is_empty() {
        sync_dir(dir);
    }
    PruneReport {
        over_bytes: total.saturating_sub(max_bytes),
        over_count: remaining.len().saturating_sub(keep),
    }
}

fn backup_key(name: &str) -> Option<(i64, i64)> {
    editor_plan::parse_backup_name(name)
}

fn snapshot_key(name: &str) -> Option<(i64, i64)> {
    editor_plan::parse_snapshot_name(name).map(|meta| (meta.saved_at_ms, meta.revision))
}

/// Prune one container's snapshots with explicit caps (oldest first, newest
/// kept). Returns the overage that remains when pruning could not meet a cap.
pub fn prune_versions_with(
    app_data: &Path,
    container_id: &str,
    keep: usize,
    max_bytes: u64,
) -> PruneReport {
    history_dir(app_data, container_id)
        .map(|dir| prune_dir(&dir, keep, max_bytes, snapshot_key, None))
        .unwrap_or_default()
}

/// Prune one container's snapshots while ignoring snapshots above
/// `committed_revision` (failed-save leftovers). Older committed versions go
/// first; the newest committed version is kept.
pub fn prune_versions_at_revision_with(
    app_data: &Path,
    container_id: &str,
    committed_revision: i64,
    keep: usize,
    max_bytes: u64,
) -> PruneReport {
    history_dir(app_data, container_id)
        .map(|dir| prune_dir(&dir, keep, max_bytes, snapshot_key, Some(committed_revision)))
        .unwrap_or_default()
}

/// Prune one container's snapshots to the §6.4 caps, ignoring uncommitted
/// snapshots above `committed_revision`.
pub fn prune_versions_at_revision(
    app_data: &Path,
    container_id: &str,
    committed_revision: i64,
) -> PruneReport {
    prune_versions_at_revision_with(
        app_data,
        container_id,
        committed_revision,
        editor_plan::VERSION_KEEP,
        editor_plan::VERSION_MAX_BYTES,
    )
}

/// Prune one container's backups with explicit caps (oldest first, newest
/// kept).
pub fn prune_backups_with(
    app_data: &Path,
    container_id: &str,
    keep: usize,
    max_bytes: u64,
) -> PruneReport {
    backups_dir(app_data, container_id)
        .map(|dir| prune_dir(&dir, keep, max_bytes, backup_key, None))
        .unwrap_or_default()
}

/// Prune one container's snapshots to the §6.4 caps (50 versions / 32 MiB).
pub fn prune_versions(app_data: &Path, container_id: &str) -> PruneReport {
    prune_versions_with(
        app_data,
        container_id,
        editor_plan::VERSION_KEEP,
        editor_plan::VERSION_MAX_BYTES,
    )
}

/// Prune one container's backups to the §6.4 caps (10 backups / 20 MiB).
pub fn prune_backups(app_data: &Path, container_id: &str) -> PruneReport {
    prune_backups_with(
        app_data,
        container_id,
        editor_plan::BACKUP_KEEP,
        editor_plan::BACKUP_MAX_BYTES,
    )
}

fn collect_storage(
    dir: &Path,
    container_key: &str,
    is_history: bool,
    committed_revision: Option<i64>,
) -> Vec<(i64, i64, String, PathBuf, u64, bool)> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<(i64, i64, String, PathBuf, u64)> = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()).map(str::to_string) else {
            continue;
        };
        let key = if is_history {
            snapshot_key(&name)
        } else {
            backup_key(&name)
        };
        let Some((time, revision)) = key else {
            continue;
        };
        if is_history {
            if let Some(max_rev) = committed_revision {
                if revision > max_rev {
                    continue;
                }
            }
        }
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        files.push((time, revision, name, path, meta.len()));
    }
    let newest = files
        .iter()
        .enumerate()
        .max_by_key(|(_, (time, rev, name, _, _))| (*time, *rev, name.clone()))
        .map(|(idx, _)| idx);
    files
        .into_iter()
        .enumerate()
        .map(|(idx, (time, rev, name, path, bytes))| {
            // The newest version of each container is never removed.
            let protected = is_history && Some(idx) == newest;
            (time, rev, format!("{container_key}/{name}"), path, bytes, protected)
        })
        .collect()
}

/// Prune all containers' snapshots and backups to a global byte quota
/// (oldest first). Drafts are never touched and the newest version of each
/// container is kept. Returns the remaining overage. Without revision
/// knowledge every snapshot counts as committed.
pub fn prune_global_quota_with(app_data: &Path, quota_bytes: u64) -> PruneReport {
    prune_global_quota_committed_with(app_data, &HashMap::new(), quota_bytes)
}

/// Like `prune_global_quota_with`, but snapshots above each container's
/// committed DB revision (failed-save leftovers) are excluded from the quota
/// and never protected as the newest version.
pub fn prune_global_quota_committed_with(
    app_data: &Path,
    committed_revisions: &HashMap<String, i64>,
    quota_bytes: u64,
) -> PruneReport {
    let mut all: Vec<(i64, i64, String, PathBuf, u64, bool)> = Vec::new();
    for (sub, is_history) in [("history", true), ("backups", false)] {
        let root = app_data.join("editor").join(sub);
        let Ok(dirs) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in dirs.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(container_key) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            let committed = if is_history {
                committed_revisions.get(container_key).copied()
            } else {
                None
            };
            all.extend(collect_storage(&path, container_key, is_history, committed));
        }
    }
    all.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let plan_entries: Vec<StorageEntry> = all
        .iter()
        .map(|(_, _, name, _, bytes, protected)| StorageEntry {
            name: name.clone(),
            bytes: *bytes,
            protected: *protected,
        })
        .collect();
    let (remove, _) = editor_plan::plan_prune(&plan_entries, usize::MAX, quota_bytes);
    let mut remove_set: HashSet<String> = remove.into_iter().collect();
    let mut total: u64 = 0;
    let mut touched_dirs: HashSet<PathBuf> = HashSet::new();
    for (_, _, name, path, bytes, _) in &all {
        if remove_set.remove(name) {
            if std::fs::remove_file(path).is_ok() {
                if let Some(parent) = path.parent() {
                    touched_dirs.insert(parent.to_path_buf());
                }
                continue;
            }
        }
        total += *bytes;
    }
    for dir in touched_dirs {
        sync_dir(&dir);
    }
    PruneReport {
        over_bytes: total.saturating_sub(quota_bytes),
        over_count: 0,
    }
}

/// Prune all containers' snapshots and backups to the §6.4 512 MiB quota.
pub fn prune_global_quota(app_data: &Path) -> PruneReport {
    prune_global_quota_with(app_data, editor_plan::GLOBAL_MAX_BYTES)
}

/// Prune all containers' storage to the §6.4 512 MiB quota while ignoring
/// each container's uncommitted snapshots.
pub fn prune_global_quota_committed(
    app_data: &Path,
    committed_revisions: &HashMap<String, i64>,
) -> PruneReport {
    prune_global_quota_committed_with(app_data, committed_revisions, editor_plan::GLOBAL_MAX_BYTES)
}

// ---------- App Trash (E7) ----------

/// Version written into every `.trash.json` record.
pub const TRASH_METADATA_VERSION: u32 = 1;
/// File name of the Trash metadata record inside a container's Trash folder.
pub const TRASH_METADATA_FILE: &str = ".trash.json";

/// Self-describing Trash record stored next to the trashed bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashMetadata {
    pub version: u32,
    pub container_id: String,
    pub project_id: String,
    pub kind: String,
    pub title: String,
    pub original_relative_path: String,
    pub trashed_at: i64,
    pub file_name: String,
}

fn trash_dir(app_data: &Path, container_id: &str) -> AppResult<PathBuf> {
    let id = segment(container_id, "container id")?;
    Ok(app_data.join("editor").join("trash").join(id))
}

fn plain_file_name(name: &str) -> AppResult<String> {
    let ok = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains('\0');
    if ok {
        Ok(name.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            "Trash file name is not a plain file name",
        ))
    }
}

/// Absolute path of a trashed bytes file for a container.
pub fn trash_file_path(app_data: &Path, container_id: &str, file_name: &str) -> AppResult<PathBuf> {
    let name = plain_file_name(file_name)?;
    Ok(trash_dir(app_data, container_id)?.join(name))
}

/// Stage one container's bytes into `editor/trash/<container-id>/<file-name>`
/// (collision-free, verified copy, never overwrites) and write the
/// `.trash.json` record atomically (temp + sync + rename). On any failure
/// everything written so far is removed again, so the source stays the only
/// copy. Returns the record.
pub fn write_trash_entry(
    app_data: &Path,
    container: &Container,
    source: &Path,
) -> AppResult<TrashMetadata> {
    write_trash_entry_inner(app_data, container, source, false)
}

/// Inner writer with a test-only fault flag that fails right after the byte
/// copy and before the record is written, to prove the staged copy is removed.
fn write_trash_entry_inner(
    app_data: &Path,
    container: &Container,
    source: &Path,
    fail_metadata: bool,
) -> AppResult<TrashMetadata> {
    // Clear any stale Trash entry first (for example after a restore whose
    // cleanup failed), so one container's Trash folder never holds orphaned
    // bytes that no record points to. The live source is still the only copy
    // at this point.
    let _ = remove_trash_entry(app_data, &container.id);
    let dir = trash_dir(app_data, &container.id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create Trash folder", e))?;
    let base_name = crate::core::containers::file_name_of(&container.relative_path)
        .unwrap_or_else(|| "file".to_string());
    let file_name = crate::core::containers::collision_free_relative_path(&base_name, |candidate| {
        candidate == TRASH_METADATA_FILE || dir.join(candidate).exists()
    });
    let file_name = plain_file_name(&file_name)?;
    let dest = dir.join(&file_name);
    files::copy_file_new_verified(source, &dest, false)?;
    if fail_metadata {
        let _ = std::fs::remove_file(&dest);
        return Err(AppError::new(
            ErrorKind::Io,
            "Trash record write failed (injected)",
        ));
    }
    let meta = TrashMetadata {
        version: TRASH_METADATA_VERSION,
        container_id: container.id.clone(),
        project_id: container.project_id.clone(),
        kind: container.kind.clone(),
        title: container.title.clone(),
        original_relative_path: container.relative_path.clone(),
        trashed_at: now_ms(),
        file_name: file_name.clone(),
    };
    let body = serde_json::to_vec_pretty(&meta)?;
    let tmp_path = dir.join(format!(
        "{}.ngw-tmp-{}-{}",
        TRASH_METADATA_FILE,
        std::process::id(),
        stamp_nanos()
    ));
    let write_result = (|| -> std::io::Result<()> {
        let mut file = std::fs::File::create(&tmp_path)?;
        file.write_all(&body)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_result {
        let _ = std::fs::remove_file(&tmp_path);
        let _ = std::fs::remove_file(&dest);
        return Err(io_err("write Trash record", e));
    }
    if let Err(e) = std::fs::rename(&tmp_path, dir.join(TRASH_METADATA_FILE)) {
        let _ = std::fs::remove_file(&tmp_path);
        let _ = std::fs::remove_file(&dest);
        return Err(io_err("finalise Trash record", e));
    }
    sync_dir(&dir);
    Ok(meta)
}

/// Read a container's Trash record. Ok(None) when no record exists (a legacy
/// deletion made before Trash records); Validation when the record exists but
/// is not valid for this container.
pub fn read_trash_metadata(app_data: &Path, container_id: &str) -> AppResult<Option<TrashMetadata>> {
    let dir = trash_dir(app_data, container_id)?;
    let raw = match std::fs::read_to_string(dir.join(TRASH_METADATA_FILE)) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(io_err("read Trash record", e)),
    };
    let meta = serde_json::from_str::<TrashMetadata>(&raw)
        .map_err(|_| AppError::new(ErrorKind::Validation, "Trash record is not valid"))?;
    if meta.version != TRASH_METADATA_VERSION
        || meta.container_id != container_id
        || plain_file_name(&meta.file_name).is_err()
        || crate::core::domain::validate_relative_path(&meta.original_relative_path).is_err()
    {
        return Err(AppError::new(
            ErrorKind::Validation,
            "Trash record is not valid",
        ));
    }
    Ok(Some(meta))
}

/// True when the trashed bytes for a record are still on disk.
pub fn trash_bytes_available(app_data: &Path, container_id: &str, meta: &TrashMetadata) -> bool {
    trash_file_path(app_data, container_id, &meta.file_name)
        .map(|path| path.is_file())
        .unwrap_or(false)
}

/// Remove a container's Trash folder (bytes and record). Missing folder is
/// not an error.
pub fn remove_trash_entry(app_data: &Path, container_id: &str) -> AppResult<()> {
    let dir = trash_dir(app_data, container_id)?;
    match std::fs::remove_dir_all(&dir) {
        Ok(()) => {
            if let Some(parent) = dir.parent() {
                sync_dir(parent);
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err("remove Trash entry", e)),
    }
}

#[cfg(test)]
mod trash_tests {
    use super::*;

    #[test]
    fn metadata_failure_removes_staged_copy_and_writes_no_record() {
        let base = std::env::temp_dir().join(format!(
            "ngw-trash-unit-{}-{}",
            std::process::id(),
            stamp_nanos()
        ));
        let app_data = base.join("appdata");
        let source_dir = base.join("project");
        std::fs::create_dir_all(&source_dir).unwrap();
        let source = source_dir.join("note.md");
        std::fs::write(&source, b"# Note\n\n").unwrap();
        let container = Container::new("project-1", "document", "Note", "documents/note.md").unwrap();
        let err = write_trash_entry_inner(&app_data, &container, &source, true).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Io);
        let dir = app_data.join("editor").join("trash").join(&container.id);
        assert!(!dir.join("note.md").exists());
        assert!(!dir.join(TRASH_METADATA_FILE).exists());
        assert!(source.is_file());
        assert_eq!(std::fs::read(&source).unwrap(), b"# Note\n\n");
        let _ = std::fs::remove_dir_all(&base);
    }
}
