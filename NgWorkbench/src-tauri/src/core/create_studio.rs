//! Create studio service (Stage B): file-backed containers — document, slides,
//! spreadsheet, and canvas. Each container is one database row plus one plain
//! text file in the project folder. The built-in editors read and write that
//! file as text (Markdown, CSV, JSON canvas); the OS default application can
//! still open it. No format conversion or fidelity claims beyond the
//! documented text formats.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::Serialize;

use crate::core::containers::{self, ContainerKind};
use crate::core::domain::{now_ms, Container, ContainerActivity, Project};
use crate::core::{editor_plan, editor_store, files, repositories};
use crate::error::{AppError, AppResult, ErrorKind};

pub use crate::core::containers::{ContainerTemplate, TemplateItem};

/// Activity kinds logged by the E7 container actions (C16).
pub const ACTIVITY_DUPLICATED: &str = "duplicated";
pub const ACTIVITY_RENAMED: &str = "renamed";
pub const ACTIVITY_MOVED: &str = "moved";
pub const ACTIVITY_TRASHED: &str = "trashed";
pub const ACTIVITY_RESTORED: &str = "restored";
/// Largest regular file that may be duplicated (32 MiB, §5.1 C12).
pub const MAX_DUPLICATE_BYTES: u64 = 32 * 1024 * 1024;

/// A container row plus what the file system currently reports for its path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerInfo {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub title: String,
    pub relative_path: String,
    pub exists: bool,
    pub size_bytes: Option<i64>,
    pub mtime: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
}

/// Container row plus what the file system currently reports for its path.
pub(crate) fn info(root: &Path, container: &Container) -> AppResult<ContainerInfo> {
    let stat = files::stat_under_root(root, &container.relative_path)?;
    Ok(ContainerInfo {
        id: container.id.clone(),
        project_id: container.project_id.clone(),
        kind: container.kind.clone(),
        title: container.title.clone(),
        relative_path: container.relative_path.clone(),
        exists: stat.is_some(),
        size_bytes: stat.map(|s| s.size_bytes),
        mtime: stat.map(|s| s.mtime),
        created_at: container.created_at,
        updated_at: container.updated_at,
        revision: container.revision,
    })
}

/// Load a live container and its live project.
pub(crate) fn load_live(conn: &Connection, id: &str) -> AppResult<(Container, Project)> {
    let container = repositories::get_container(conn, id)?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let project = repositories::get_project(conn, &container.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    Ok((container, project))
}

/// Create a container: validate the kind, title, and project root; pick a free
/// relative path (against live rows and files on disk); write the starter file
/// without overwriting anything; then insert the row. If the row insert fails,
/// the new starter file is removed again.
pub fn create_container(
    conn: &Connection,
    project: &Project,
    kind: &str,
    title: &str,
) -> AppResult<ContainerInfo> {
    let kind_value = ContainerKind::parse(kind)?;
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "container title is required",
        ));
    }
    if trimmed.chars().count() > containers::MAX_TITLE_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "container title is too long (max {} characters)",
                containers::MAX_TITLE_CHARS
            ),
        ));
    }
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;

    let base = containers::default_relative_path(kind_value, trimmed);
    let taken: HashSet<String> = repositories::list_containers(conn, &project.id)?
        .into_iter()
        .map(|c| c.relative_path)
        .collect();
    let relative_path = containers::collision_free_relative_path(&base, |candidate| {
        taken.contains(candidate) || root.join(candidate).exists()
    });
    let container = Container::new(&project.id, kind_value.as_str(), trimmed, &relative_path)?;
    let starter = kind_value.starter_content(&container.title);
    files::create_file_new(root, &container.relative_path, &starter)?;
    if let Err(err) = repositories::create_container(conn, &container) {
        let _ = files::remove_file_under_root(root, &container.relative_path);
        return Err(err);
    }
    info(root, &container)
}

/// Every live container of a project, oldest first, with file facts from disk.
pub fn list_containers(conn: &Connection, project: &Project) -> AppResult<Vec<ContainerInfo>> {
    let root = Path::new(&project.root_path);
    let rows = repositories::list_containers(conn, &project.id)?;
    rows.iter().map(|c| info(root, c)).collect()
}

/// One live container with file facts from disk. NotFound when unknown,
/// soft-deleted, or when its project is gone.
pub fn get_container(conn: &Connection, id: &str) -> AppResult<ContainerInfo> {
    let (container, project) = load_live(conn, id)?;
    info(Path::new(&project.root_path), &container)
}

fn validate_title(title: &str) -> AppResult<String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "container title is required",
        ));
    }
    if trimmed.chars().count() > containers::MAX_TITLE_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "container title is too long (max {} characters)",
                containers::MAX_TITLE_CHARS
            ),
        ));
    }
    Ok(trimmed.to_string())
}

fn live_paths(conn: &Connection, project_id: &str) -> AppResult<HashSet<String>> {
    Ok(repositories::list_containers(conn, project_id)?
        .into_iter()
        .map(|c| c.relative_path)
        .collect())
}

/// Commit a transaction closure's result: a failed closure drops the
/// transaction (rollback) and returns the error unchanged.
fn finish_tx(tx: rusqlite::Transaction<'_>, result: AppResult<()>) -> AppResult<()> {
    match result {
        Ok(()) => tx.commit().map_err(AppError::from),
        Err(err) => Err(err),
    }
}

fn activity_in(
    tx: &Connection,
    container: &Container,
    project_id: &str,
    kind: &str,
    detail: &str,
) -> AppResult<()> {
    let activity = ContainerActivity::new(
        &container.id,
        project_id,
        kind,
        "app",
        detail,
        None,
        None,
    )?;
    repositories::insert_container_activity_in(tx, &activity)
}

/// Result of moving a container to the app Trash.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashOutcome {
    pub container_id: String,
    pub trash_path: Option<String>,
    pub leftover_source_path: Option<String>,
    pub notice: Option<String>,
}

/// Result of restoring a container from the app Trash.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreOutcome {
    pub container: ContainerInfo,
    pub file_missing: bool,
    pub notice: Option<String>,
}

/// Result of moving a container to another project.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveOutcome {
    pub container: ContainerInfo,
    pub leftover_source_path: Option<String>,
    pub notice: Option<String>,
}

/// One trashed container as listed in the Create Trash view.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashedContainerInfo {
    pub id: String,
    pub project_id: String,
    pub project_name: String,
    pub kind: String,
    pub title: String,
    pub original_relative_path: Option<String>,
    pub file_name: Option<String>,
    pub trashed_at: Option<i64>,
    pub deleted_at: i64,
    pub legacy: bool,
    pub bytes_available: bool,
    pub can_restore: bool,
    pub reason: Option<String>,
}

/// Move a live container to the app Trash (C13): copy the exact bytes into
/// `editor/trash/<container-id>/` and write `.trash.json`; then soft-delete
/// the row and log `trashed` in one transaction; then remove the source file.
/// A missing source file is an error and leaves the row live. If the copy or
/// the record fails, nothing in the database changes; if the DB commit fails,
/// the staged Trash entry is removed again; if only the final source removal
/// fails, the row is trashed, the Trash copy is safe, and the outcome reports
/// the leftover source path and a notice.
pub fn trash_container(conn: &Connection, app_data: &Path, id: &str) -> AppResult<TrashOutcome> {
    let (container, project) = load_live(conn, id)?;
    let root = Path::new(&project.root_path);
    let missing = || {
        AppError::new(
            ErrorKind::NotFound,
            format!(
                "container file is missing on disk: {}",
                container.relative_path
            ),
        )
    };
    files::validate_project_root(root).map_err(|_| missing())?;
    let source = files::resolve_under_root(root, &container.relative_path)?;
    if !source.is_file() {
        return Err(missing());
    }
    let meta = editor_store::write_trash_entry(app_data, &container, &source)?;
    let trash_path = editor_store::trash_file_path(app_data, &container.id, &meta.file_name)?;
    let tx = conn.unchecked_transaction()?;
    let db_result = (|| -> AppResult<()> {
        repositories::soft_delete_container(&tx, &container.id)?;
        activity_in(
            &tx,
            &container,
            &container.project_id,
            ACTIVITY_TRASHED,
            &format!("Moved {} to Trash", container.relative_path),
        )?;
        Ok(())
    })();
    let commit_result = finish_tx(tx, db_result);
    if let Err(err) = commit_result {
        let _ = editor_store::remove_trash_entry(app_data, &container.id);
        return Err(err);
    }
    let _ = crate::core::container_search::invalidate(conn, &container.id);
    let trash_path = trash_path.to_string_lossy().to_string();
    match std::fs::remove_file(&source) {
        Ok(()) => Ok(TrashOutcome {
            container_id: container.id.clone(),
            trash_path: Some(trash_path),
            leftover_source_path: None,
            notice: None,
        }),
        Err(e) => {
            let source_path = source.to_string_lossy().to_string();
            Ok(TrashOutcome {
                container_id: container.id.clone(),
                trash_path: Some(trash_path),
                notice: Some(format!(
                    "“{}” is in the Trash, but the original file could not be removed: {source_path} ({e})",
                    container.title
                )),
                leftover_source_path: Some(source_path),
            })
        }
    }
}

/// Restore a trashed container from the app Trash (C13). The project root and
/// a Trash record are required; legacy deletions and missing roots refuse and
/// keep the trashed entry. The original path is used when free (live rows and
/// disk), otherwise a collision-free suffix. Trash bytes are copied to the
/// destination (verified, no overwrite), then the row is cleared and
/// `restored` is logged in one transaction, then the Trash entry is removed.
/// Missing Trash bytes restore the record only and report a missing file. A
/// failed DB commit removes the newly restored file again and keeps the Trash
/// copy; a failed cleanup reports a notice.
pub fn restore_container(conn: &Connection, app_data: &Path, id: &str) -> AppResult<RestoreOutcome> {
    let container = repositories::get_container(conn, id)?
        .filter(|c| c.deleted_at.is_some())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "trashed container not found"))?;
    let project = repositories::get_project(conn, &container.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let meta = editor_store::read_trash_metadata(app_data, &container.id)?.ok_or_else(|| {
        AppError::new(
            ErrorKind::Validation,
            "this deleted container has no Trash record and cannot be restored",
        )
    })?;
    crate::core::domain::validate_relative_path(&meta.original_relative_path)?;
    let taken = live_paths(conn, &project.id)?;
    let target_relative = containers::collision_free_relative_path(
        &meta.original_relative_path,
        |candidate| taken.contains(candidate) || root.join(candidate).exists(),
    );
    let trash_file = editor_store::trash_file_path(app_data, &container.id, &meta.file_name)?;
    let bytes_available = trash_file.is_file();
    if bytes_available {
        let dest = files::resolve_under_root(root, &target_relative)?;
        files::copy_file_new_verified(&trash_file, &dest, false)?;
    }
    let tx = conn.unchecked_transaction()?;
    let db_result = (|| -> AppResult<()> {
        repositories::restore_container_row_in(&tx, &container.id, &target_relative)?;
        let detail = if bytes_available {
            format!("Restored from Trash to {target_relative}")
        } else {
            format!("Restored from Trash without file bytes (missing file): {target_relative}")
        };
        activity_in(&tx, &container, &container.project_id, ACTIVITY_RESTORED, &detail)?;
        Ok(())
    })();
    let commit_result = finish_tx(tx, db_result);
    if let Err(err) = commit_result {
        let mut message = format!("restore commit failed: {err}");
        if bytes_available {
            if let Err(remove_err) = files::remove_file_under_root(root, &target_relative) {
                message.push_str(&format!(
                    "; the restored file at {target_relative} could not be removed: {remove_err}"
                ));
            }
        }
        return Err(AppError::new(ErrorKind::Db, message));
    }
    let _ = crate::core::container_search::invalidate(conn, &container.id);
    let restored = repositories::get_container(conn, &container.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    // Read the restored file facts before the Trash cleanup, so a later cleanup
    // problem cannot turn a completed restore into an error.
    let container_info = info(root, &restored)?;
    let notice = match editor_store::remove_trash_entry(app_data, &container.id) {
        Ok(()) => None,
        Err(e) => Some(format!(
            "Restored “{}”, but the Trash copy could not be removed: {e}",
            restored.title
        )),
    };
    Ok(RestoreOutcome {
        container: container_info,
        file_missing: !bytes_available,
        notice,
    })
}

/// Every trashed container (newest deletion first), optionally limited to one
/// project, with its Trash facts. Legacy deletions (no `.trash.json`), invalid
/// records, and missing project folders are listed but cannot be restored;
/// a record whose Trash bytes are missing can still be restored as metadata
/// only.
pub fn list_trashed_containers(
    conn: &Connection,
    app_data: &Path,
    project_id: Option<&str>,
) -> AppResult<Vec<TrashedContainerInfo>> {
    let rows = repositories::list_trashed_containers(conn, project_id)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let project = repositories::get_project(conn, &row.project_id)?
            .filter(|p| p.deleted_at.is_none());
        let project_name = project
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "Unknown project".to_string());
        let root_ok = project
            .as_ref()
            .map(|p| Path::new(&p.root_path).is_dir())
            .unwrap_or(false);
        let project_gone = project.is_none();
        let fallback_name = containers::file_name_of(&row.relative_path);
        let (legacy, original, file_name, trashed_at, bytes_available, record_invalid) =
            match editor_store::read_trash_metadata(app_data, &row.id) {
                Ok(Some(meta)) => {
                    let available = editor_store::trash_bytes_available(app_data, &row.id, &meta);
                    (
                        false,
                        Some(meta.original_relative_path),
                        Some(meta.file_name),
                        Some(meta.trashed_at),
                        available,
                        false,
                    )
                }
                Ok(None) => (
                    true,
                    Some(row.relative_path.clone()),
                    fallback_name,
                    None,
                    false,
                    false,
                ),
                Err(_) => (
                    false,
                    Some(row.relative_path.clone()),
                    fallback_name,
                    None,
                    false,
                    true,
                ),
            };
        let reason = if legacy {
            Some("Deleted before Trash records were kept; it cannot be restored.".to_string())
        } else if record_invalid {
            Some("The Trash record is not valid; it cannot be restored.".to_string())
        } else if project_gone {
            Some("The project no longer exists; restore is not available.".to_string())
        } else if !root_ok {
            Some("The project folder is missing; restore is not available.".to_string())
        } else {
            None
        };
        out.push(TrashedContainerInfo {
            id: row.id.clone(),
            project_id: row.project_id.clone(),
            project_name,
            kind: row.kind.clone(),
            title: row.title.clone(),
            original_relative_path: original,
            file_name,
            trashed_at,
            deleted_at: row.deleted_at.unwrap_or(0),
            legacy,
            bytes_available,
            can_restore: reason.is_none(),
            reason,
        });
    }
    Ok(out)
}

/// Duplicate a live container (C12): copy the exact bytes (regular file, limit
/// 32 MiB) to a new container `<title> copy` at a collision-free sibling path,
/// write an initial r0 `duplicate` snapshot when the bytes are UTF-8 text
/// within the editor limit, insert the row, and log `duplicated` on both the
/// new container and the source. Links and drafts are not copied. On any
/// failure everything written so far is removed.
pub fn duplicate_container(conn: &Connection, app_data: &Path, id: &str) -> AppResult<ContainerInfo> {
    let (container, project) = load_live(conn, id)?;
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let source = files::resolve_under_root(root, &container.relative_path)?;
    let stat = files::stat_under_root(root, &container.relative_path)?.ok_or_else(|| {
        AppError::new(
            ErrorKind::NotFound,
            format!(
                "container file is missing on disk: {}",
                container.relative_path
            ),
        )
    })?;
    if stat.size_bytes as u64 > MAX_DUPLICATE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the file is too large to duplicate (limit {MAX_DUPLICATE_BYTES} bytes)"
            ),
        ));
    }
    let kind = ContainerKind::parse(&container.kind)?;
    let title = containers::copy_title(&container.title);
    let base = containers::sibling_relative_path(&container.relative_path, kind, &title);
    let taken = live_paths(conn, &project.id)?;
    let relative_path = containers::collision_free_relative_path(&base, |candidate| {
        taken.contains(candidate) || root.join(candidate).exists()
    });
    let copy = Container::new(&container.project_id, &container.kind, &title, &relative_path)?;
    let dest = files::resolve_under_root(root, &relative_path)?;
    let bytes = files::copy_file_new_verified(&source, &dest, false)?;
    let mut snapshot_path: Option<PathBuf> = None;
    if bytes <= files::MAX_TEXT_FILE_BYTES as u64 {
        if let Ok(raw) = std::fs::read(&source) {
            if let Ok(text) = String::from_utf8(raw) {
                let prepared = match editor_store::prepare_snapshot(
                    app_data,
                    &copy.id,
                    now_ms(),
                    0,
                    editor_plan::SOURCE_DUPLICATE,
                    &text,
                ) {
                    Ok(prepared) => prepared,
                    Err(err) => {
                        let _ = files::remove_file_under_root(root, &relative_path);
                        return Err(err);
                    }
                };
                match editor_store::finalize_snapshot(prepared) {
                    Ok(path) => snapshot_path = Some(path),
                    Err(err) => {
                        let _ = files::remove_file_under_root(root, &relative_path);
                        return Err(err);
                    }
                }
            }
        }
    }
    let tx = conn.unchecked_transaction()?;
    let db_result = (|| -> AppResult<()> {
        repositories::create_container(&tx, &copy)?;
        activity_in(
            &tx,
            &copy,
            &copy.project_id,
            ACTIVITY_DUPLICATED,
            &format!(
                "Duplicated {} as {} ({} bytes)",
                container.relative_path, copy.relative_path, bytes
            ),
        )?;
        activity_in(
            &tx,
            &container,
            &container.project_id,
            ACTIVITY_DUPLICATED,
            &format!("Duplicated as {} (\"{}\")", copy.relative_path, copy.title),
        )?;
        Ok(())
    })();
    let commit_result = finish_tx(tx, db_result);
    if let Err(err) = commit_result {
        let _ = files::remove_file_under_root(root, &relative_path);
        if let Some(path) = snapshot_path {
            editor_store::remove_stored_file(&path);
        }
        return Err(err);
    }
    info(root, &copy)
}

/// Rename a live container (C12). The title is always updated. When
/// `rename_file` is true the file is renamed in the same folder to the new
/// title slug with the same extension, using a suffix on collision; this needs
/// the source file on disk (a missing file blocks the file rename but not a
/// title-only rename). A DB failure renames the file back.
pub fn rename_container(
    conn: &Connection,
    id: &str,
    title: &str,
    rename_file: bool,
) -> AppResult<ContainerInfo> {
    let (container, project) = load_live(conn, id)?;
    let title = validate_title(title)?;
    let root = Path::new(&project.root_path);
    let mut new_relative = container.relative_path.clone();
    let mut renamed_file = false;
    if rename_file {
        files::validate_project_root(root)?;
        let source = files::resolve_under_root(root, &container.relative_path)?;
        if !source.is_file() {
            return Err(AppError::new(
                ErrorKind::NotFound,
                format!(
                    "container file is missing on disk: {}",
                    container.relative_path
                ),
            ));
        }
        let kind = ContainerKind::parse(&container.kind)?;
        let base = containers::sibling_relative_path(&container.relative_path, kind, &title);
        let taken = live_paths(conn, &project.id)?;
        let candidate = containers::collision_free_relative_path(&base, |c| {
            c != container.relative_path
                && (taken.contains(c) || root.join(c).exists())
        });
        if candidate != container.relative_path {
            files::rename_file_under_root(root, &container.relative_path, &candidate)?;
            new_relative = candidate;
            renamed_file = true;
        }
    }
    let tx = conn.unchecked_transaction()?;
    let db_result = (|| -> AppResult<()> {
        repositories::update_container_rename_in(&tx, &container.id, &title, &new_relative)?;
        let detail = if renamed_file {
            format!(
                "Renamed to \"{title}\" and moved {} to {new_relative}",
                container.relative_path
            )
        } else {
            format!("Renamed to \"{title}\"")
        };
        activity_in(&tx, &container, &container.project_id, ACTIVITY_RENAMED, &detail)?;
        Ok(())
    })();
    let commit_result = finish_tx(tx, db_result);
    if let Err(err) = commit_result {
        if renamed_file {
            let _ = files::rename_file_under_root(root, &new_relative, &container.relative_path);
        }
        return Err(err);
    }
    let _ = crate::core::container_search::invalidate(conn, &container.id);
    let updated = repositories::get_container(conn, &container.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    info(root, &updated)
}

/// Move a live container to another live project (C12): copy the bytes
/// (verified, preserving mtime where the OS permits) to a collision-free kind
/// path under the target project, then update the row and log `moved` in one
/// transaction, then remove the source file. Ids, history, and drafts stay
/// with the container. A failed copy or DB commit changes nothing; when only
/// the source removal fails, both copies stay and the outcome reports the
/// leftover source path.
pub fn move_container(
    conn: &Connection,
    id: &str,
    target_project_id: &str,
) -> AppResult<MoveOutcome> {
    let (container, source_project) = load_live(conn, id)?;
    let target_project = repositories::get_project(conn, target_project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "target project not found"))?;
    if target_project.id == container.project_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "the container is already in this project",
        ));
    }
    let source_root = Path::new(&source_project.root_path);
    files::validate_project_root(source_root)?;
    let source = files::resolve_under_root(source_root, &container.relative_path)?;
    if !source.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!(
                "container file is missing on disk: {}",
                container.relative_path
            ),
        ));
    }
    let target_root = Path::new(&target_project.root_path);
    files::validate_project_root(target_root)?;
    let kind = ContainerKind::parse(&container.kind)?;
    let base = containers::default_relative_path(kind, &container.title);
    let taken = live_paths(conn, &target_project.id)?;
    let target_relative = containers::collision_free_relative_path(&base, |candidate| {
        taken.contains(candidate) || target_root.join(candidate).exists()
    });
    let dest = files::resolve_under_root(target_root, &target_relative)?;
    let bytes = files::copy_file_new_verified(&source, &dest, true)?;
    let tx = conn.unchecked_transaction()?;
    let db_result = (|| -> AppResult<()> {
        repositories::move_container_row_in(
            &tx,
            &container.id,
            &target_project.id,
            &target_relative,
        )?;
        let detail = format!(
            "Moved from {} ({}) to {} ({target_relative}), {bytes} bytes",
            source_project.name, container.relative_path, target_project.name
        );
        activity_in(
            &tx,
            &container,
            &target_project.id,
            ACTIVITY_MOVED,
            &detail,
        )?;
        Ok(())
    })();
    let commit_result = finish_tx(tx, db_result);
    if let Err(err) = commit_result {
        let _ = files::remove_file_under_root(target_root, &target_relative);
        return Err(err);
    }
    let _ = crate::core::container_search::invalidate(conn, &container.id);
    let updated = repositories::get_container(conn, &container.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "container not found"))?;
    let mut leftover_source_path = None;
    let mut notice = None;
    if let Err(e) = std::fs::remove_file(&source) {
        let path = source.to_string_lossy().to_string();
        notice = Some(format!(
            "Moved “{}” to {}, but the original file could not be removed: {path} ({e})",
            container.title, target_project.name
        ));
        leftover_source_path = Some(path);
    }
    Ok(MoveOutcome {
        container: info(target_root, &updated)?,
        leftover_source_path,
        notice,
    })
}

/// Open a container's file with the OS default application. Fails with
/// NotFound when the file is missing. The command comes from the pure builder
/// in `containers`; this function starts the process and does not wait for it.
pub fn open_container_external(conn: &Connection, id: &str) -> AppResult<()> {
    let (container, project) = load_live(conn, id)?;
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let path = files::resolve_under_root(root, &container.relative_path)?;
    if !path.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!(
                "container file is missing on disk: {}",
                container.relative_path
            ),
        ));
    }
    let target = path.to_string_lossy().to_string();
    let (program, args) = containers::open_command(containers::current_os(), &target);
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not start {program}: {e}")))?;
    Ok(())
}

/// Copy a container's file into `dest_dir` (a user-chosen folder) under a
/// collision-free name; never overwrites. Returns the final destination path.
/// Fails when the folder argument is empty, the project root is missing, or
/// the file is missing on disk.
pub fn export_container(conn: &Connection, id: &str, dest_dir: &str) -> AppResult<String> {
    let (container, project) = load_live(conn, id)?;
    let dest_trimmed = dest_dir.trim();
    if dest_trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "export folder is required",
        ));
    }
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let source = files::resolve_under_root(root, &container.relative_path)?;
    let file_name = Path::new(&container.relative_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| {
            AppError::new(ErrorKind::Validation, "container path has no file name")
        })?;
    let copied = files::export_copy(&source, Path::new(dest_trimmed), &file_name)?;
    Ok(copied.to_string_lossy().to_string())
}

/// The built-in templates.
pub fn list_templates() -> &'static [ContainerTemplate] {
    containers::TEMPLATES
}

/// Apply a built-in template: create every item as a container, in order.
/// Later items are not attempted after a failure; containers already created
/// stay (nothing is rolled back or overwritten).
pub fn apply_template(
    conn: &Connection,
    project: &Project,
    template_id: &str,
) -> AppResult<Vec<ContainerInfo>> {
    let template = containers::template_by_id(template_id).ok_or_else(|| {
        AppError::new(
            ErrorKind::NotFound,
            format!("unknown container template: {template_id}"),
        )
    })?;
    let mut created = Vec::with_capacity(template.items.len());
    for item in template.items {
        created.push(create_container(
            conn,
            project,
            item.kind.as_str(),
            item.title,
        )?);
    }
    Ok(created)
}

/// A container's file text plus the file facts the editor needs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ContainerContent {
    pub id: String,
    pub project_id: String,
    pub kind: String,
    pub title: String,
    pub relative_path: String,
    pub content: String,
    pub size_bytes: i64,
    pub mtime: i64,
    pub revision: i64,
}

/// Read a container's text file for editing. NotFound when the container or
/// its file is missing; Validation when the file is larger than the editor
/// limit or is not valid UTF-8 (nothing is changed or guessed). Also detects
/// and logs an external change or missing file once per distinct disk state
/// (E4, C16).
pub fn read_container_content(conn: &Connection, id: &str) -> AppResult<ContainerContent> {
    let (container, project) = load_live(conn, id)?;
    let root = Path::new(&project.root_path);
    let _ = crate::core::editor_workspace::detect_disk_activity(conn, &container, &project);
    let (content, stat) = files::read_text_file(root, &container.relative_path)?;
    Ok(ContainerContent {
        id: container.id,
        project_id: container.project_id,
        kind: container.kind,
        title: container.title,
        relative_path: container.relative_path,
        content,
        size_bytes: stat.size_bytes,
        mtime: stat.mtime,
        revision: container.revision,
    })
}

