//! Editor save workspace (E4): the sole owner of every path that writes editor
//! content into a container file (safe save, overwrite, recreate,
//! save-as-copy, and later restore). Follows docs/editors-upgrade-plan.md
//! §6.5: conflicts before any write, exact-bytes backup, snapshot temp,
//! checked target replace, snapshot finalize, DB commit, draft clear, prune.
//!
//! Project file access goes through `files.rs`; app-data backups and
//! snapshots go through `editor_store.rs`; SQL goes through repositories.

use std::collections::HashSet;
use std::path::Path;

use rusqlite::Connection;
use serde::Serialize;

use crate::core::containers::{self, ContainerKind};
use crate::core::create_studio::ContainerContent;
use crate::core::domain::{now_ms, Container, ContainerActivity, Project};
use crate::core::editor_plan;
use crate::core::editor_store;
use crate::core::files::{self, TargetExpectation, MAX_TEXT_FILE_BYTES};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

/// Activity kinds logged by the E4 save paths (C16).
pub const ACTIVITY_SAVED: &str = "saved";
pub const ACTIVITY_BACKUP_CREATED: &str = "backup_created";
pub const ACTIVITY_EXTERNAL_CHANGE: &str = "external_change";
pub const ACTIVITY_FILE_MISSING: &str = "file_missing";
pub const ACTIVITY_FILE_REAPPEARED: &str = "file_reappeared";
pub const ACTIVITY_RESTORED_VERSION: &str = "restored_version";

/// Conflict reason wire values (§6.2).
pub const REASON_CHANGED: &str = "changed";
pub const REASON_MISSING: &str = "missing";
pub const REASON_UNREADABLE: &str = "unreadable";
pub const REASON_TOO_LARGE: &str = "too_large";

/// What the container's file looks like on disk right now (§6.2).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerDiskState {
    pub exists: bool,
    pub mtime: Option<i64>,
    pub size_bytes: Option<i64>,
    pub content: Option<String>,
    pub read_error: Option<String>,
}

/// Why a save could not proceed, with the expected base and the disk state.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerConflict {
    pub reason: String,
    pub expected_mtime: Option<i64>,
    pub expected_size: Option<i64>,
    pub disk: ContainerDiskState,
}

/// Result of every save/resolution command (§6.2). A second external change
/// during resolution returns another `Conflict`.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum SaveOutcome {
    Saved {
        content: ContainerContent,
        #[serde(skip_serializing_if = "Option::is_none")]
        notice: Option<String>,
    },
    Conflict {
        conflict: ContainerConflict,
    },
}

/// One saved version of a container (snapshot file under app data). `id` is
/// the snapshot file name and is the version id used by read and restore.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerVersionInfo {
    pub id: String,
    pub saved_at: i64,
    pub revision: i64,
    pub source: String,
    pub size_bytes: i64,
    /// Present when the snapshot cannot be restored (unreadable, corrupt, or
    /// larger than the 2 MiB editor limit).
    pub error: Option<String>,
}

/// History panel payload: versions newest first plus the active caps.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerVersionList {
    pub versions: Vec<ContainerVersionInfo>,
    pub limit: usize,
    pub max_bytes: u64,
}

/// Test-only fault injection points for the safe-save sequence. Production
/// callers use `SaveFaults::default()` (no faults).
#[doc(hidden)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SaveFaults {
    pub backup: bool,
    pub snapshot: bool,
    pub replace: bool,
    /// Simulates a race: the target changes right before the pre-rename
    /// re-stat, so the replace returns `ReplaceOutcome::Conflict`.
    pub conflict_before_replace: bool,
    pub finalize_snapshot: bool,
    pub commit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiskKind {
    Missing,
    TooLarge,
    Unreadable,
    Readable,
}

fn classify(state: &ContainerDiskState) -> DiskKind {
    if !state.exists {
        return DiskKind::Missing;
    }
    if state.content.is_some() {
        return DiskKind::Readable;
    }
    if state
        .size_bytes
        .map_or(false, |size| size > MAX_TEXT_FILE_BYTES as i64)
    {
        return DiskKind::TooLarge;
    }
    DiskKind::Unreadable
}

fn mtime_ms(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Inspect one container path on disk without changing anything. Reads the
/// text only when the file is a regular UTF-8 file of at most 2 MiB.
pub fn inspect_disk(root: &Path, relative: &str) -> AppResult<ContainerDiskState> {
    crate::core::domain::validate_relative_path(relative)?;
    let missing = || ContainerDiskState {
        exists: false,
        mtime: None,
        size_bytes: None,
        content: None,
        read_error: None,
    };
    if !root.is_dir() {
        return Ok(missing());
    }
    let path = files::resolve_under_root(root, relative)?;
    let meta = match std::fs::metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(missing()),
        Err(e) => {
            return Ok(ContainerDiskState {
                exists: true,
                mtime: None,
                size_bytes: None,
                content: None,
                read_error: Some(format!("The file could not be inspected: {e}")),
            })
        }
    };
    let mtime = mtime_ms(&meta);
    let size = meta.len() as i64;
    if !meta.is_file() {
        return Ok(ContainerDiskState {
            exists: true,
            mtime: Some(mtime),
            size_bytes: Some(size),
            content: None,
            read_error: Some("The path on disk is not a regular file.".to_string()),
        });
    }
    if meta.len() > MAX_TEXT_FILE_BYTES as u64 {
        return Ok(ContainerDiskState {
            exists: true,
            mtime: Some(mtime),
            size_bytes: Some(size),
            content: None,
            read_error: Some(format!(
                "The file is too large for the editor ({} bytes, limit {} bytes).",
                size, MAX_TEXT_FILE_BYTES
            )),
        });
    }
    match std::fs::read(&path) {
        Ok(bytes) => match String::from_utf8(bytes) {
            Ok(text) => Ok(ContainerDiskState {
                exists: true,
                mtime: Some(mtime),
                size_bytes: Some(size),
                content: Some(text),
                read_error: None,
            }),
            Err(_) => Ok(ContainerDiskState {
                exists: true,
                mtime: Some(mtime),
                size_bytes: Some(size),
                content: None,
                read_error: Some(
                    "The file is not valid UTF-8 text and cannot be opened in the editor."
                        .to_string(),
                ),
            }),
        },
        Err(e) => Ok(ContainerDiskState {
            exists: true,
            mtime: Some(mtime),
            size_bytes: Some(size),
            content: None,
            read_error: Some(format!("The file could not be read: {e}")),
        }),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DiskSnapshot {
    Present { mtime: i64, size: i64 },
    Missing,
}

fn disk_snapshot(state: &ContainerDiskState) -> DiskSnapshot {
    if state.exists {
        DiskSnapshot::Present {
            mtime: state.mtime.unwrap_or(0),
            size: state.size_bytes.unwrap_or(0),
        }
    } else {
        DiskSnapshot::Missing
    }
}

fn disk_marker(snapshot: DiskSnapshot) -> String {
    match snapshot {
        DiskSnapshot::Present { mtime, size } => format!("[disk:mtime={mtime},size={size}]"),
        DiskSnapshot::Missing => "[disk:missing]".to_string(),
    }
}

fn parse_disk_marker(detail: &str) -> Option<DiskSnapshot> {
    let start = detail.rfind("[disk:")?;
    let rest = detail[start + "[disk:".len()..].strip_suffix(']')?;
    if rest == "missing" {
        return Some(DiskSnapshot::Missing);
    }
    let (mtime_part, size_part) = rest.split_once(",size=")?;
    let mtime = mtime_part.strip_prefix("mtime=")?.parse().ok()?;
    let size = size_part.parse().ok()?;
    Some(DiskSnapshot::Present { mtime, size })
}

fn with_marker(human: String, snapshot: DiskSnapshot) -> String {
    format!("{human} {}", disk_marker(snapshot))
}

fn log_activity(
    conn: &Connection,
    container: &Container,
    kind: &str,
    actor: &str,
    detail: String,
    window_label: Option<&str>,
) -> AppResult<()> {
    let activity = ContainerActivity::new(
        &container.id,
        &container.project_id,
        kind,
        actor,
        &detail,
        None,
        window_label,
    )?;
    repositories::insert_container_activity(conn, &activity)
}

fn detect_with_state(
    conn: &Connection,
    container: &Container,
    state: &ContainerDiskState,
) -> AppResult<()> {
    let current = disk_snapshot(state);
    let Some(latest) = repositories::latest_container_disk_activity(conn, &container.id)? else {
        // No saved baseline yet: a missing file is still worth one row.
        if matches!(current, DiskSnapshot::Missing) {
            let detail = with_marker(
                format!("File missing on disk: {}", container.relative_path),
                current,
            );
            log_activity(conn, container, ACTIVITY_FILE_MISSING, "external", detail, None)?;
        }
        return Ok(());
    };
    let Some(previous) = parse_disk_marker(&latest.detail) else {
        return Ok(());
    };
    if previous == current {
        return Ok(());
    }
    let (kind, detail) = match (previous, current) {
        (_, DiskSnapshot::Missing) => (
            ACTIVITY_FILE_MISSING,
            with_marker(
                format!("File missing on disk: {}", container.relative_path),
                current,
            ),
        ),
        (DiskSnapshot::Missing, DiskSnapshot::Present { .. }) => (
            ACTIVITY_FILE_REAPPEARED,
            with_marker(
                format!(
                    "File appeared on disk: {} ({} bytes)",
                    container.relative_path,
                    state.size_bytes.unwrap_or(0)
                ),
                current,
            ),
        ),
        (DiskSnapshot::Present { mtime: was_mtime, size: was_size }, DiskSnapshot::Present { size, .. }) => (
            ACTIVITY_EXTERNAL_CHANGE,
            with_marker(
                format!(
                    "Outside change detected: {} bytes, mtime {} (was {} bytes, mtime {})",
                    size,
                    state.mtime.unwrap_or(0),
                    was_size,
                    was_mtime
                ),
                current,
            ),
        ),
    };
    log_activity(conn, container, kind, "external", detail, None)
}

/// Log an `external_change`, `file_missing`, or `file_reappeared` row when the
/// disk state differs from the last recorded disk state (once per distinct
/// state). No row is logged before the first saved baseline.
pub fn detect_disk_activity(
    conn: &Connection,
    container: &Container,
    project: &Project,
) -> AppResult<()> {
    let state = inspect_disk(Path::new(&project.root_path), &container.relative_path)?;
    detect_with_state(conn, container, &state)
}

fn load_live(conn: &Connection, id: &str) -> AppResult<(Container, Project)> {
    let container = repositories::get_container(conn, id)?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let project = repositories::get_project(conn, &container.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    Ok((container, project))
}

fn validate_content(content: &str) -> AppResult<()> {
    if content.len() > MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the content is too large for the editor ({} bytes, limit {} bytes)",
                content.len(),
                MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    Ok(())
}

fn conflict_for_disk(
    state: ContainerDiskState,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> SaveOutcome {
    let reason = match classify(&state) {
        DiskKind::Missing => REASON_MISSING,
        DiskKind::TooLarge => REASON_TOO_LARGE,
        DiskKind::Unreadable => REASON_UNREADABLE,
        DiskKind::Readable => REASON_CHANGED,
    };
    SaveOutcome::Conflict {
        conflict: ContainerConflict {
            reason: reason.to_string(),
            expected_mtime,
            expected_size,
            disk: state,
        },
    }
}

/// Disk state command: fresh snapshot of the container file for the conflict
/// view, also detecting an external change once per distinct state.
pub fn get_container_disk_state(conn: &Connection, id: &str) -> AppResult<ContainerDiskState> {
    let (container, project) = load_live(conn, id)?;
    let state = inspect_disk(Path::new(&project.root_path), &container.relative_path)?;
    let _ = detect_with_state(conn, &container, &state);
    Ok(state)
}

/// Safe save (§6.5): normal save of editor text back to the container file.
/// `expected_mtime` and `expected_size` are the base returned by the last read
/// or save. A missing file, an mtime/size mismatch, or an unreadable/oversized
/// disk file returns a `Conflict` and writes nothing (no backup, no snapshot).
/// On success: exact-bytes backup, snapshot, checked replace, snapshot
/// finalize, DB commit (revision bump + saved/backup activity), draft clear,
/// prune. A failure after the target rename keeps the draft and the DB
/// revision unchanged.
#[allow(clippy::too_many_arguments)]
pub fn save_container_content(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    content: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<&str>,
) -> AppResult<SaveOutcome> {
    save_container_content_with_faults(
        app_data,
        conn,
        id,
        content,
        expected_mtime,
        expected_size,
        window_label,
        SaveFaults::default(),
    )
}

#[doc(hidden)]
#[allow(clippy::too_many_arguments)]
pub fn save_container_content_with_faults(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    content: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<&str>,
    faults: SaveFaults,
) -> AppResult<SaveOutcome> {
    validate_content(content)?;
    let (container, project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let root = Path::new(&project.root_path);
    let state = inspect_disk(root, &container.relative_path)?;
    if classify(&state) != DiskKind::Readable {
        let _ = detect_with_state(conn, &container, &state);
        return Ok(conflict_for_disk(state, expected_mtime, expected_size));
    }
    // A draft saved without a base (the file was missing) must never
    // overwrite a file that is on disk now; Recreate is the explicit path.
    let missing_base = expected_mtime.is_none() || expected_size.is_none();
    let mtime_mismatch = expected_mtime.map_or(false, |m| state.mtime != Some(m));
    let size_mismatch = expected_size.map_or(false, |s| state.size_bytes != Some(s));
    if missing_base || mtime_mismatch || size_mismatch {
        let _ = detect_with_state(conn, &container, &state);
        return Ok(conflict_for_disk(state, expected_mtime, expected_size));
    }
    let disk_bytes = state.content.as_deref().unwrap_or("").as_bytes();
    let target_mtime = expected_mtime.or(state.mtime).ok_or_else(|| {
        AppError::new(ErrorKind::Io, "could not read the file state on disk")
    })?;
    let target_size = expected_size.or(state.size_bytes).ok_or_else(|| {
        AppError::new(ErrorKind::Io, "could not read the file state on disk")
    })?;
    commit_saved_content(
        app_data,
        conn,
        &container,
        &project,
        content,
        TargetExpectation::Match {
            mtime: target_mtime,
            size_bytes: target_size,
        },
        Some(disk_bytes),
        editor_plan::SOURCE_SAVE,
        None,
        expected_mtime,
        expected_size,
        window_label,
        faults,
    )
}

/// Overwrite resolution: re-checks the disk against `seen_mtime`/`seen_size`
/// from the loaded conflict view, backs up the current readable bytes, then
/// runs the safe save. Any change since the conflict view returns a fresh
/// conflict; unreadable/oversized disk is refused.
#[allow(clippy::too_many_arguments)]
pub fn overwrite_container_content(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    content: &str,
    seen_mtime: i64,
    seen_size: i64,
    window_label: Option<&str>,
) -> AppResult<SaveOutcome> {
    validate_content(content)?;
    let (container, project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let root = Path::new(&project.root_path);
    let state = inspect_disk(root, &container.relative_path)?;
    if classify(&state) != DiskKind::Readable
        || state.mtime != Some(seen_mtime)
        || state.size_bytes != Some(seen_size)
    {
        let _ = detect_with_state(conn, &container, &state);
        return Ok(conflict_for_disk(
            state,
            Some(seen_mtime),
            Some(seen_size),
        ));
    }
    let disk_bytes = state.content.as_deref().unwrap_or("").as_bytes();
    commit_saved_content(
        app_data,
        conn,
        &container,
        &project,
        content,
        TargetExpectation::Match {
            mtime: seen_mtime,
            size_bytes: seen_size,
        },
        Some(disk_bytes),
        editor_plan::SOURCE_SAVE,
        None,
        Some(seen_mtime),
        Some(seen_size),
        window_label,
        SaveFaults::default(),
    )
}

/// Recreate resolution: writes only when the file is missing on disk
/// (expected absence), after the user confirms. No backup; new snapshot,
/// activity, draft clear. If the file exists, returns a fresh conflict.
pub fn recreate_container_content(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    content: &str,
    window_label: Option<&str>,
) -> AppResult<SaveOutcome> {
    validate_content(content)?;
    let (container, project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let root = Path::new(&project.root_path);
    let state = inspect_disk(root, &container.relative_path)?;
    if state.exists {
        let _ = detect_with_state(conn, &container, &state);
        return Ok(conflict_for_disk(state, None, None));
    }
    commit_saved_content(
        app_data,
        conn,
        &container,
        &project,
        content,
        TargetExpectation::Absent,
        None,
        editor_plan::SOURCE_SAVE,
        None,
        None,
        None,
        window_label,
        SaveFaults::default(),
    )
}

/// List saved versions of a live container, newest first (§6.4, C7). Only
/// committed snapshots (revision ≤ the container's DB revision) are listed;
/// unreadable/corrupt files appear with `error` and cannot be restored.
pub fn list_container_versions(
    app_data: &Path,
    conn: &Connection,
    id: &str,
) -> AppResult<ContainerVersionList> {
    let (container, _project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let stored = editor_store::list_committed_versions(
        app_data,
        &container.id,
        container.revision,
    )?;
    Ok(ContainerVersionList {
        versions: stored
            .into_iter()
            .map(|version| ContainerVersionInfo {
                id: version.id,
                saved_at: version.saved_at_ms,
                revision: version.revision,
                source: version.source,
                size_bytes: version.size_bytes,
                error: version.error,
            })
            .collect(),
        limit: editor_plan::VERSION_KEEP,
        max_bytes: editor_plan::VERSION_MAX_BYTES,
    })
}

/// Read one committed saved version's text (≤2 MiB UTF-8).
pub fn read_container_version(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    version_id: &str,
) -> AppResult<String> {
    let (container, _project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    editor_store::read_committed_snapshot(
        app_data,
        &container.id,
        version_id,
        container.revision,
    )
}

/// Newest-first activity rows for a container (cap 500 rows per container).
/// Trashed containers keep their rows visible. A missing/zero/oversized limit
/// is clamped to 1..=500; None returns up to 500.
pub fn list_container_activity(
    conn: &Connection,
    id: &str,
    limit: Option<i64>,
) -> AppResult<Vec<ContainerActivity>> {
    repositories::get_container(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let limit = limit.unwrap_or(500).clamp(1, 500) as usize;
    repositories::list_container_activity(conn, id, limit)
}

/// Restore a committed version through the safe-save path (§6.5, C7). History
/// is never rewritten: the restored text becomes a new snapshot with source
/// `restore` and a `restored_version` activity row (version id recorded).
/// With an expected mtime+size the disk must be readable and match (like Save);
/// with no expected base the file must be missing (explicit recreate). Any
/// other disk state returns a `Conflict` and writes nothing (no backup, no
/// snapshot, no activity).
#[allow(clippy::too_many_arguments)]
pub fn restore_container_version(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    version_id: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<&str>,
) -> AppResult<SaveOutcome> {
    let (container, project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let content = editor_store::read_committed_snapshot(
        app_data,
        &container.id,
        version_id,
        container.revision,
    )?;
    validate_content(&content)?;
    let root = Path::new(&project.root_path);
    let state = inspect_disk(root, &container.relative_path)?;
    match (expected_mtime, expected_size) {
        (Some(mtime), Some(size)) => {
            let readable = classify(&state) == DiskKind::Readable;
            if !readable || state.mtime != Some(mtime) || state.size_bytes != Some(size) {
                let _ = detect_with_state(conn, &container, &state);
                return Ok(conflict_for_disk(state, Some(mtime), Some(size)));
            }
            let disk_bytes = state.content.as_deref().unwrap_or("").as_bytes();
            commit_saved_content(
                app_data,
                conn,
                &container,
                &project,
                &content,
                TargetExpectation::Match {
                    mtime,
                    size_bytes: size,
                },
                Some(disk_bytes),
                editor_plan::SOURCE_RESTORE,
                Some(version_id),
                Some(mtime),
                Some(size),
                window_label,
                SaveFaults::default(),
            )
        }
        (None, None) => {
            if state.exists {
                let _ = detect_with_state(conn, &container, &state);
                return Ok(conflict_for_disk(state, None, None));
            }
            commit_saved_content(
                app_data,
                conn,
                &container,
                &project,
                &content,
                TargetExpectation::Absent,
                None,
                editor_plan::SOURCE_RESTORE,
                Some(version_id),
                None,
                None,
                window_label,
                SaveFaults::default(),
            )
        }
        _ => {
            // A partial base can never match: report the disk state.
            let _ = detect_with_state(conn, &container, &state);
            Ok(conflict_for_disk(state, expected_mtime, expected_size))
        }
    }
}

/// Save mine as copy: creates a new container (`<title> copy`, collision-free
/// in the same folder, create_new), writes the local text there, inserts the
/// row with a first snapshot (r0, source `duplicate`) and saved activity, and
/// clears the original window's draft. The original disk file is untouched.
pub fn save_container_content_as_copy(
    app_data: &Path,
    conn: &Connection,
    id: &str,
    content: &str,
    window_label: Option<&str>,
) -> AppResult<SaveOutcome> {
    validate_content(content)?;
    let (container, project) = load_live(conn, id)?;
    let _ = editor_store::cleanup_uncommitted_snapshots(
        app_data,
        &container.id,
        container.revision,
    );
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let title = containers::copy_title(&container.title);
    let relative_path = copy_relative_path(&container, &title, root, conn)?;
    let copy = Container::new(&container.project_id, &container.kind, &title, &relative_path)?;
    files::create_file_new(root, &copy.relative_path, content)?;
    let prepared = match editor_store::prepare_snapshot(
        app_data,
        &copy.id,
        now_ms(),
        0,
        editor_plan::SOURCE_DUPLICATE,
        content,
    ) {
        Ok(prepared) => prepared,
        Err(err) => {
            let _ = files::remove_file_under_root(root, &copy.relative_path);
            return Err(err);
        }
    };
    let snapshot_path = match editor_store::finalize_snapshot(prepared) {
        Ok(path) => path,
        Err(err) => {
            let _ = files::remove_file_under_root(root, &copy.relative_path);
            return Err(err);
        }
    };
    if let Err(err) = repositories::create_container(conn, &copy) {
        let _ = files::remove_file_under_root(root, &copy.relative_path);
        editor_store::remove_stored_file(&snapshot_path);
        return Err(err);
    }
    let stat = files::stat_under_root(root, &copy.relative_path)?.unwrap_or(files::FileStat {
        size_bytes: content.len() as i64,
        mtime: now_ms(),
    });
    let snapshot = DiskSnapshot::Present {
        mtime: stat.mtime,
        size: stat.size_bytes,
    };
    let detail = with_marker(
        format!(
            "Saved {} as a copy of {} ({} bytes)",
            copy.relative_path, container.relative_path, stat.size_bytes
        ),
        snapshot,
    );
    let _ = log_activity(conn, &copy, ACTIVITY_SAVED, "app", detail, window_label);
    if let Some(window) = window_label {
        let _ = editor_store::discard_container_draft(app_data, conn, &container.id, window);
    }
    let notice = prune_after_save(app_data, conn, &copy.id, copy.revision);
    Ok(SaveOutcome::Saved {
        content: ContainerContent {
            id: copy.id,
            project_id: copy.project_id,
            kind: copy.kind,
            title: copy.title,
            relative_path: copy.relative_path,
            content: content.to_string(),
            size_bytes: stat.size_bytes,
            mtime: stat.mtime,
            revision: copy.revision,
        },
        notice,
    })
}

fn copy_relative_path(
    container: &Container,
    title: &str,
    root: &Path,
    conn: &Connection,
) -> AppResult<String> {
    let kind = ContainerKind::parse(&container.kind)?;
    let base = containers::sibling_relative_path(&container.relative_path, kind, title);
    let taken: HashSet<String> = repositories::list_containers(conn, &container.project_id)?
        .into_iter()
        .map(|c| c.relative_path)
        .collect();
    Ok(containers::collision_free_relative_path(&base, |candidate| {
        taken.contains(candidate) || root.join(candidate).exists()
    }))
}

#[allow(clippy::too_many_arguments)]
fn commit_saved_content(
    app_data: &Path,
    conn: &Connection,
    container: &Container,
    project: &Project,
    content: &str,
    expectation: TargetExpectation,
    backup_bytes: Option<&[u8]>,
    source: &str,
    version_id: Option<&str>,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    window_label: Option<&str>,
    faults: SaveFaults,
) -> AppResult<SaveOutcome> {
    let root = Path::new(&project.root_path);

    // 3. Backup: exact bytes of the existing readable file.
    let mut backup_len: Option<usize> = None;
    let mut backup_path = None;
    if let Some(bytes) = backup_bytes {
        if faults.backup {
            return Err(AppError::new(ErrorKind::Io, "backup failed (injected)"));
        }
        backup_path = Some(editor_store::write_backup(
            app_data,
            &container.id,
            container.revision,
            bytes,
        )?);
        backup_len = Some(bytes.len());
    }

    // 4. Prepare the snapshot temp for the next revision.
    if faults.snapshot {
        return Err(AppError::new(ErrorKind::Io, "snapshot write failed (injected)"));
    }
    let prepared = editor_store::prepare_snapshot(
        app_data,
        &container.id,
        now_ms(),
        container.revision + 1,
        source,
        content,
    )?;

    // 5. Replace the target: temp + sync + pre-rename re-stat + rename.
    let replace_fault = faults.replace;
    let race_fault = faults.conflict_before_replace;
    let race_path = root.join(&container.relative_path);
    let written = match files::replace_text_file_checked_with(
        root,
        &container.relative_path,
        content,
        expectation,
        || {
            if replace_fault {
                Err(AppError::new(ErrorKind::Io, "replace file failed (injected)"))
            } else {
                if race_fault {
                    let _ = std::fs::write(
                        &race_path,
                        "outside race write with a different length\n",
                    );
                }
                Ok(())
            }
        },
    ) {
        Ok(files::ReplaceOutcome::Written(stat)) => stat,
        Ok(files::ReplaceOutcome::Conflict) => {
            editor_store::discard_snapshot(prepared);
            // A save that ends in conflict must not leave a backup behind.
            if let Some(path) = backup_path.as_ref() {
                editor_store::remove_stored_file(path);
            }
            let state = inspect_disk(root, &container.relative_path)?;
            let _ = detect_with_state(conn, container, &state);
            return Ok(conflict_for_disk(state, expected_mtime, expected_size));
        }
        Err(err) => {
            editor_store::discard_snapshot(prepared);
            return Err(err);
        }
    };

    // 6a. Finalize the snapshot (rename temp to its r<revision> name).
    if faults.finalize_snapshot {
        editor_store::discard_snapshot(prepared);
        return Err(AppError::new(
            ErrorKind::Io,
            "snapshot finalize failed (injected)",
        ));
    }
    editor_store::finalize_snapshot(prepared)?;

    // 6b. DB transaction: revision bump, saved activity, backup activity.
    let new_snapshot = DiskSnapshot::Present {
        mtime: written.mtime,
        size: written.size_bytes,
    };
    let tx = conn.unchecked_transaction()?;
    repositories::touch_container(&tx, &container.id)?;
    let updated = repositories::get_container(&tx, &container.id)?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let (activity_kind, detail) = match version_id {
        Some(version) => (
            ACTIVITY_RESTORED_VERSION,
            format!(
                "Restored version {version} (revision {}, {} bytes)",
                updated.revision, written.size_bytes
            ),
        ),
        None => (
            ACTIVITY_SAVED,
            format!(
                "Saved {} (revision {}, {} bytes)",
                container.relative_path, updated.revision, written.size_bytes
            ),
        ),
    };
    let saved = ContainerActivity::new(
        &container.id,
        &container.project_id,
        activity_kind,
        "app",
        &with_marker(detail, new_snapshot),
        version_id,
        window_label,
    )?;
    repositories::insert_container_activity_in(&tx, &saved)?;
    if let Some(len) = backup_len {
        let backed_up = ContainerActivity::new(
            &container.id,
            &container.project_id,
            ACTIVITY_BACKUP_CREATED,
            "app",
            &format!(
                "Backed up {len} bytes from revision {} before save",
                container.revision
            ),
            None,
            window_label,
        )?;
        repositories::insert_container_activity_in(&tx, &backed_up)?;
    }
    if faults.commit {
        // Dropping `tx` rolls back the revision bump and both activity rows.
        return Err(AppError::new(ErrorKind::Db, "save commit failed (injected)"));
    }
    tx.commit()?;
    // The file changed: drop the cached search index entry so the next search
    // re-reads it (E9).
    let _ = crate::core::container_search::invalidate(conn, &container.id);

    // 7. Clear the caller's draft (best effort) and prune old history/backups.
    if let Some(window) = window_label {
        let _ = editor_store::discard_container_draft(app_data, conn, &container.id, window);
    }
    let notice = prune_after_save(app_data, conn, &container.id, updated.revision);

    Ok(SaveOutcome::Saved {
        content: ContainerContent {
            id: updated.id,
            project_id: updated.project_id,
            kind: updated.kind,
            title: updated.title,
            relative_path: updated.relative_path,
            content: content.to_string(),
            size_bytes: written.size_bytes,
            mtime: written.mtime,
            revision: updated.revision,
        },
        notice,
    })
}

/// Remove leftovers of a failed save for one container (hidden temps and
/// snapshots above its committed DB revision). Best effort; called on open and
/// before the conflict checks of the next save.
pub fn cleanup_uncommitted_for_container(app_data: &Path, conn: &Connection, id: &str) {
    if let Ok(Some(container)) = repositories::get_container(conn, id) {
        let _ = editor_store::cleanup_uncommitted_snapshots(
            app_data,
            &container.id,
            container.revision,
        );
    }
}

fn overage_notice(over: bool) -> Option<String> {
    if over {
        Some(
            "Some old editor history or backups could not be pruned; storage is over the configured cap."
                .to_string(),
        )
    } else {
        None
    }
}

/// Prune this container's snapshots/backups and the global quota, ignoring
/// uncommitted snapshots anywhere (they do not count and are never protected).
fn prune_after_save(
    app_data: &Path,
    conn: &Connection,
    container_id: &str,
    revision: i64,
) -> Option<String> {
    let versions = editor_store::prune_versions_at_revision(app_data, container_id, revision);
    let backups = editor_store::prune_backups(app_data, container_id);
    let revisions = repositories::container_revisions(conn).unwrap_or_default();
    let global = editor_store::prune_global_quota_committed(app_data, &revisions);
    overage_notice(versions.over() || backups.over() || global.over())
}
