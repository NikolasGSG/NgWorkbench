//! Filesystem service (Phase 5, D-034): the only OS-file access point for
//! app-managed project files. Roots are user-chosen folders; all refs are
//! relative POSIX paths under one root. Change detection is on-demand
//! rescan/reconcile (no background watcher this phase): added files become
//! refs, changed size/mtime touch refs, missing paths are REPORTED and
//! KEPT (a rename surfaces as missing+new; nothing is auto-relinked or
//! silently dropped). Physical deletion moves files to the Trash only.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::core::domain::{validate_relative_path, FileRef, Project};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileScanEntry {
    pub relative_path: String,
    pub name: String,
    pub size_bytes: i64,
    pub mtime: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RescanReport {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub missing: Vec<String>,
    pub unchanged: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileBackupQueueItem {
    pub id: String,
    pub project_id: String,
    pub relative_path: String,
    pub size_bytes: i64,
    pub mtime: i64,
    pub state: String,
    pub queued_at: i64,
}

fn io_err(context: &str, e: std::io::Error) -> AppError {
    AppError::new(ErrorKind::Io, format!("{context}: {e}"))
}

pub fn validate_project_root(root: &Path) -> AppResult<()> {
    if !root.is_dir() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("project root is not an existing folder: {}", root.display()),
        ));
    }
    Ok(())
}

/// Resolve a relative path under a project root, rejecting traversal and
/// (for existing paths) symlink escapes outside the canonical root.
pub fn resolve_under_root(root: &Path, relative: &str) -> AppResult<PathBuf> {
    validate_relative_path(relative)?;
    let joined = root.join(relative);
    if joined.exists() {
        let canon_root = root.canonicalize().map_err(|e| io_err("canonicalise root", e))?;
        let canon = joined
            .canonicalize()
            .map_err(|e| io_err("canonicalise path", e))?;
        if !canon.starts_with(&canon_root) {
            return Err(AppError::new(
                ErrorKind::Validation,
                "path escapes the project root",
            ));
        }
        Ok(canon)
    } else {
        Ok(joined)
    }
}

/// First collision-free variant of `name`: `name`, then `stem 2.ext`, …
fn collision_free_name(name: &str, mut exists: impl FnMut(&str) -> bool) -> String {
    if !exists(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    };
    let mut n = 2u32;
    loop {
        let candidate = format!("{stem} {n}{ext}");
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// Deterministic recursive scan: sorted relative POSIX paths, hidden
/// entries (dotfiles/.git) and symlinks skipped.
pub fn scan_project(root: &Path) -> AppResult<Vec<FileScanEntry>> {
    validate_project_root(root)?;
    let mut out = Vec::new();
    scan_dir(root, root, &mut out)?;
    out.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));
    Ok(out)
}

fn scan_dir(root: &Path, dir: &Path, out: &mut Vec<FileScanEntry>) -> AppResult<()> {
    let mut entries: Vec<std::fs::DirEntry> = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| io_err("read project folder", e))? {
        entries.push(entry.map_err(|e| io_err("read project folder", e))?);
    }
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|e| io_err("stat project entry", e))?;
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            scan_dir(root, &path, out)?;
        } else if file_type.is_file() {
            let metadata = entry.metadata().map_err(|e| io_err("stat project file", e))?;
            let rel = path
                .strip_prefix(root)
                .map_err(|_| AppError::new(ErrorKind::Io, "scanned path outside project root"))?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");
            let mtime = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as i64)
                .unwrap_or(0);
            out.push(FileScanEntry {
                relative_path: rel,
                name,
                size_bytes: metadata.len() as i64,
                mtime,
            });
        }
    }
    Ok(())
}

/// Reconcile the folder against registered refs (D-034 rules above).
pub fn rescan_project(conn: &Connection, project: &Project) -> AppResult<RescanReport> {
    let root = Path::new(&project.root_path);
    let scanned = scan_project(root)?;
    let existing = repositories::list_file_refs(conn, &project.id)?;
    let by_rel: HashMap<&str, &FileRef> = existing
        .iter()
        .map(|f| (f.relative_path.as_str(), f))
        .collect();

    let mut added = Vec::new();
    let mut changed = Vec::new();
    let mut unchanged = 0usize;
    let mut scanned_rels = HashSet::new();
    for entry in &scanned {
        scanned_rels.insert(entry.relative_path.as_str());
        match by_rel.get(entry.relative_path.as_str()) {
            None => {
                let fr = FileRef::new(
                    &project.id,
                    &entry.relative_path,
                    &entry.name,
                    Some(entry.size_bytes),
                    Some(entry.mtime),
                )?;
                repositories::create_file_ref(conn, &fr)?;
                added.push(entry.relative_path.clone());
            }
            Some(fr) => {
                if fr.size_bytes != Some(entry.size_bytes) || fr.mtime != Some(entry.mtime) {
                    repositories::touch_file_ref(conn, &fr.id, entry.size_bytes, entry.mtime)?;
                    changed.push(entry.relative_path.clone());
                } else {
                    unchanged += 1;
                }
            }
        }
    }
    let missing: Vec<String> = existing
        .iter()
        .filter(|f| !scanned_rels.contains(f.relative_path.as_str()))
        .map(|f| f.relative_path.clone())
        .collect();
    Ok(RescanReport {
        added,
        changed,
        missing,
        unchanged,
    })
}

/// Relocation (D-011): update the one root path, rescan; relative refs are
/// unchanged by construction.
pub fn relocate_project(
    conn: &Connection,
    project: &Project,
    new_root: &str,
) -> AppResult<RescanReport> {
    validate_project_root(Path::new(new_root))?;
    let updated = repositories::update_project_root(conn, &project.id, new_root)?;
    rescan_project(conn, &updated)
}

/// Import a file into `dest_dir` under the project root (D-034: never
/// overwrite; collision suffixes deterministic, final path reported).
pub fn import_file(
    conn: &Connection,
    project: &Project,
    source: &Path,
    dest_dir: &str,
) -> AppResult<FileRef> {
    let root = Path::new(&project.root_path);
    validate_project_root(root)?;
    if !source.is_file() {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("import source is not a file: {}", source.display()),
        ));
    }
    let source_name = source
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "import source has no file name"))?;
    let dest_trimmed = dest_dir.trim().trim_matches('/');
    let dest_root = if dest_trimmed.is_empty() || dest_trimmed == "." {
        root.to_path_buf()
    } else {
        resolve_under_root(root, dest_trimmed)?
    };
    std::fs::create_dir_all(&dest_root).map_err(|e| io_err("create import folder", e))?;
    let final_name = collision_free_name(&source_name, |n| dest_root.join(n).exists());
    let dest_path = dest_root.join(&final_name);
    std::fs::copy(source, &dest_path).map_err(|e| io_err("copy import file", e))?;
    let metadata = std::fs::metadata(&dest_path).map_err(|e| io_err("stat imported file", e))?;
    let mtime = metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let relative_path = if dest_trimmed.is_empty() || dest_trimmed == "." {
        final_name.clone()
    } else {
        format!("{dest_trimmed}/{final_name}")
    };
    let file_ref = FileRef::new(
        &project.id,
        &relative_path,
        &final_name,
        Some(metadata.len() as i64),
        Some(mtime),
    )?;
    repositories::create_file_ref(conn, &file_ref)?;
    Ok(file_ref)
}

/// Move a registered file to the Trash (dir given for testability) and
/// soft-delete its ref. The app never permanently erases files (D-011).
pub fn trash_file_to(
    conn: &Connection,
    project: &Project,
    file_ref: &FileRef,
    trash_dir: &Path,
) -> AppResult<String> {
    let root = Path::new(&project.root_path);
    validate_project_root(root)?;
    let src = resolve_under_root(root, &file_ref.relative_path)?;
    if !src.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            "file no longer exists under the project root",
        ));
    }
    std::fs::create_dir_all(trash_dir).map_err(|e| io_err("open Trash folder", e))?;
    let final_name = collision_free_name(&file_ref.name, |n| trash_dir.join(n).exists());
    let dest = trash_dir.join(&final_name);
    if std::fs::rename(&src, &dest).is_err() {
        std::fs::copy(&src, &dest).map_err(|e| io_err("move file to Trash", e))?;
        std::fs::remove_file(&src).map_err(|e| io_err("move file to Trash", e))?;
    }
    repositories::soft_delete_file_ref(conn, &file_ref.id)?;
    Ok(dest.to_string_lossy().to_string())
}

/// Trash a registered file into the user's ~/.Trash (D-034: no new crates;
/// Finder-visible, Put Back not guaranteed).
pub fn trash_file(conn: &Connection, project: &Project, file_ref: &FileRef) -> AppResult<String> {
    let home = std::env::var("HOME")
        .map_err(|_| AppError::new(ErrorKind::Io, "HOME environment not set"))?;
    trash_file_to(conn, project, file_ref, &Path::new(&home).join(".Trash"))
}

/// Enqueue changed/new files for later host backup push (S3/S4). Returns
/// how many queue rows were newly queued or refreshed.
pub fn queue_changed_files(conn: &Connection, project: &Project) -> AppResult<usize> {
    let root = Path::new(&project.root_path);
    let scanned = scan_project(root)?;
    let now = crate::core::domain::now_ms();
    let mut queued = 0usize;
    for entry in &scanned {
        let existing: Option<(i64, i64, String)> = conn
            .query_row(
                "SELECT size_bytes,mtime,state FROM file_backup_queue
                 WHERE project_id=?1 AND relative_path=?2",
                params![project.id, entry.relative_path],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .ok();
        if let Some((size, mtime, _state)) = existing {
            if size == entry.size_bytes && mtime == entry.mtime {
                continue;
            }
        }
        conn.execute(
            "INSERT INTO file_backup_queue(id,project_id,relative_path,size_bytes,mtime,state,queued_at,updated_at)
             VALUES(?1,?2,?3,?4,?5,'pending',?6,?6)
             ON CONFLICT(project_id,relative_path) DO UPDATE SET
               size_bytes=excluded.size_bytes, mtime=excluded.mtime,
               state='pending', updated_at=excluded.updated_at",
            params![
                crate::core::domain::new_id(),
                project.id,
                entry.relative_path,
                entry.size_bytes,
                entry.mtime,
                now
            ],
        )?;
        queued += 1;
    }
    Ok(queued)
}

pub fn list_file_backup_queue(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<FileBackupQueueItem>> {
    let mut stmt = conn.prepare(
        "SELECT id,project_id,relative_path,size_bytes,mtime,state,queued_at
         FROM file_backup_queue WHERE project_id=?1 ORDER BY relative_path",
    )?;
    let rows = stmt.query_map([project_id], |r| {
        Ok(FileBackupQueueItem {
            id: r.get(0)?,
            project_id: r.get(1)?,
            relative_path: r.get(2)?,
            size_bytes: r.get(3)?,
            mtime: r.get(4)?,
            state: r.get(5)?,
            queued_at: r.get(6)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
