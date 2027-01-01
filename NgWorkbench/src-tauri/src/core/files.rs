//! Filesystem service (Phase 5, D-034): the only OS-file access point for
//! app-managed project files. Roots are user-chosen folders; all refs are
//! relative POSIX paths under one root. Change detection is on-demand
//! rescan/reconcile (no background watcher this phase): added files become
//! refs, changed size/mtime touch refs, missing paths are REPORTED and
//! KEPT (a rename surfaces as missing+new; nothing is auto-relinked or
//! silently dropped). Physical deletion moves files to the Trash only.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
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

/// Size and modification time of a project file on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStat {
    pub size_bytes: i64,
    pub mtime: i64,
}

fn mtime_ms(metadata: &std::fs::Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Stat a file under a project root. Returns Ok(None) when the root folder is
/// missing, the path does not exist, or it is not a regular file.
pub fn stat_under_root(root: &Path, relative: &str) -> AppResult<Option<FileStat>> {
    validate_relative_path(relative)?;
    if !root.is_dir() {
        return Ok(None);
    }
    let path = resolve_under_root(root, relative)?;
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(Some(FileStat {
            size_bytes: meta.len() as i64,
            mtime: mtime_ms(&meta),
        })),
        Ok(_) => Ok(None),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(io_err("stat project file", e)),
    }
}

/// Create a new file with `content` under the project root and refuse to
/// overwrite an existing file (create_new → Conflict). Missing parent folders
/// are created; the resolved parent must stay inside the canonical root.
pub fn create_file_new(root: &Path, relative: &str, content: &str) -> AppResult<()> {
    validate_project_root(root)?;
    let path = resolve_under_root(root, relative)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no file name"))?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no parent folder"))?;
    std::fs::create_dir_all(parent).map_err(|e| io_err("create folder for file", e))?;
    let canon_root = root.canonicalize().map_err(|e| io_err("canonicalise root", e))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| io_err("canonicalise folder", e))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path escapes the project root",
        ));
    }
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(canon_parent.join(file_name))
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AlreadyExists => AppError::new(
                ErrorKind::Conflict,
                format!("file already exists: {relative}"),
            ),
            _ => io_err("create file", e),
        })?;
    file.write_all(content.as_bytes())
        .map_err(|e| io_err("write starter content", e))?;
    Ok(())
}

/// Remove a file under the project root (used to clean up a starter file
/// when the database insert fails). Missing files are ignored.
pub fn remove_file_under_root(root: &Path, relative: &str) -> AppResult<()> {
    validate_project_root(root)?;
    let path = resolve_under_root(root, relative)?;
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err("remove file", e)),
    }
}

/// Copy `source` into `dest_dir` under a collision-free name; never
/// overwrites an existing file. Creates `dest_dir` when missing and returns
/// the final destination path. `file_name` must be a single plain name.
pub fn export_copy(source: &Path, dest_dir: &Path, file_name: &str) -> AppResult<PathBuf> {
    if !source.is_file() {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("export source is not a file: {}", source.display()),
        ));
    }
    if file_name.is_empty() || file_name.contains('/') || file_name.contains('\\') {
        return Err(AppError::new(
            ErrorKind::Validation,
            "export needs a plain file name",
        ));
    }
    std::fs::create_dir_all(dest_dir).map_err(|e| io_err("create export folder", e))?;
    if !dest_dir.is_dir() {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("export destination is not a folder: {}", dest_dir.display()),
        ));
    }
    let final_name = collision_free_name(file_name, |n| dest_dir.join(n).exists());
    let dest = dest_dir.join(&final_name);
    std::fs::copy(source, &dest).map_err(|e| io_err("copy export file", e))?;
    Ok(dest)
}

/// Rename a file under the project root inside the same root. Refuses to
/// overwrite an existing destination (Conflict) and fails with NotFound when
/// the source is missing. Missing destination folders are created.
pub fn rename_file_under_root(root: &Path, from_relative: &str, to_relative: &str) -> AppResult<()> {
    validate_project_root(root)?;
    let from = resolve_under_root(root, from_relative)?;
    let to = resolve_under_root(root, to_relative)?;
    if !from.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("file not found: {from_relative}"),
        ));
    }
    if to.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("file already exists: {to_relative}"),
        ));
    }
    let file_name = to
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no file name"))?;
    let parent = to
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no parent folder"))?;
    std::fs::create_dir_all(parent).map_err(|e| io_err("create folder for file", e))?;
    let canon_root = root.canonicalize().map_err(|e| io_err("canonicalise root", e))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| io_err("canonicalise folder", e))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path escapes the project root",
        ));
    }
    let target = canon_parent.join(file_name);
    if target.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("file already exists: {to_relative}"),
        ));
    }
    let from_parent = from.parent().map(|p| p.to_path_buf());
    std::fs::rename(&from, &target).map_err(|e| io_err("rename file", e))?;
    sync_parent_dir(&canon_parent);
    if let Some(parent) = from_parent {
        sync_parent_dir(&parent);
    }
    Ok(())
}

/// Copy a regular file to a new destination without overwriting: the bytes go
/// to a hidden sibling temp file, sync, optional mtime restore, byte-count
/// verify, then a no-overwrite finalize (hard link, or a checked rename where
/// links are not supported) and a folder sync. Returns the number of bytes
/// copied. NotFound when the source is missing; Conflict when `dest` exists.
pub fn copy_file_new_verified(src: &Path, dest: &Path, preserve_mtime: bool) -> AppResult<u64> {
    let meta = match std::fs::metadata(src) {
        Ok(meta) if meta.is_file() => meta,
        Ok(_) => {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("copy source is not a regular file: {}", src.display()),
            ))
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::new(
                ErrorKind::NotFound,
                format!("copy source not found: {}", src.display()),
            ))
        }
        Err(e) => return Err(io_err("stat copy source", e)),
    };
    let file_name = dest
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "copy path has no file name"))?;
    let parent = dest
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "copy path has no parent folder"))?;
    std::fs::create_dir_all(parent).map_err(|e| io_err("create folder for file", e))?;
    if dest.exists() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("file already exists: {}", dest.display()),
        ));
    }
    let expected = meta.len();
    let tmp_path = parent.join(format!(
        ".{}.ngw-tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        write_stamp()
    ));
    let copied = (|| -> std::io::Result<()> {
        let mut source = std::fs::File::open(src)?;
        let mut temp = std::fs::File::create(&tmp_path)?;
        let written = std::io::copy(&mut source, &mut temp)?;
        if written != expected {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("copied {written} of {expected} bytes"),
            ));
        }
        temp.sync_all()?;
        if preserve_mtime {
            if let Ok(modified) = meta.modified() {
                let _ = temp.set_modified(modified);
            }
        }
        Ok(())
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("copy file", e));
    }
    match std::fs::hard_link(&tmp_path, dest) {
        Ok(()) => {
            let _ = std::fs::remove_file(&tmp_path);
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(AppError::new(
                ErrorKind::Conflict,
                format!("file already exists: {}", dest.display()),
            ));
        }
        Err(_) => {
            if dest.exists() {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(AppError::new(
                    ErrorKind::Conflict,
                    format!("file already exists: {}", dest.display()),
                ));
            }
            if let Err(e) = std::fs::rename(&tmp_path, dest) {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(io_err("finalise copy", e));
            }
        }
    }
    sync_parent_dir(parent);
    let final_meta = std::fs::metadata(dest).map_err(|e| io_err("stat copied file", e))?;
    if final_meta.len() != expected {
        let _ = std::fs::remove_file(dest);
        return Err(AppError::new(
            ErrorKind::Io,
            format!(
                "copied file size mismatch: expected {expected} bytes, found {} bytes",
                final_meta.len()
            ),
        ));
    }
    Ok(expected)
}

/// Move the file at `relative_path` under the project root into `trash_dir`
/// (collision-free name). Returns the destination path, or Ok(None) when the
/// file is already missing (the caller may still remove its metadata row).
pub fn move_to_trash(
    root: &Path,
    relative_path: &str,
    trash_dir: &Path,
) -> AppResult<Option<PathBuf>> {
    validate_project_root(root)?;
    let src = resolve_under_root(root, relative_path)?;
    if !src.is_file() {
        return Ok(None);
    }
    std::fs::create_dir_all(trash_dir).map_err(|e| io_err("open Trash folder", e))?;
    let name = Path::new(relative_path)
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let final_name = collision_free_name(&name, |n| trash_dir.join(n).exists());
    let dest = trash_dir.join(&final_name);
    if std::fs::rename(&src, &dest).is_err() {
        std::fs::copy(&src, &dest).map_err(|e| io_err("move file to Trash", e))?;
        std::fs::remove_file(&src).map_err(|e| io_err("move file to Trash", e))?;
    }
    Ok(Some(dest))
}

/// Largest text file the built-in editors read or write (2 MiB).
pub const MAX_TEXT_FILE_BYTES: usize = 2 * 1024 * 1024;

/// Read a UTF-8 text file under the project root, with its size and mtime.
/// NotFound when the root or file is missing; Validation when the file is
/// larger than `MAX_TEXT_FILE_BYTES` or is not valid UTF-8.
pub fn read_text_file(root: &Path, relative: &str) -> AppResult<(String, FileStat)> {
    validate_project_root(root)?;
    let path = resolve_under_root(root, relative)?;
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(AppError::new(
                ErrorKind::NotFound,
                format!("file not found: {relative}"),
            ));
        }
        Err(e) => return Err(io_err("stat file", e)),
    };
    if !meta.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("file not found: {relative}"),
        ));
    }
    if meta.len() > MAX_TEXT_FILE_BYTES as u64 {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the file is too large for the editor (limit {MAX_TEXT_FILE_BYTES} bytes)"
            ),
        ));
    }
    let bytes = std::fs::read(&path).map_err(|e| io_err("read file", e))?;
    let content = String::from_utf8(bytes).map_err(|_| {
        AppError::new(
            ErrorKind::Validation,
            "the file is not valid UTF-8 text and cannot be opened in the editor",
        )
    })?;
    Ok((
        content,
        FileStat {
            size_bytes: meta.len() as i64,
            mtime: mtime_ms(&meta),
        },
    ))
}

fn write_stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Write UTF-8 text to a file under the project root. The text goes to a
/// hidden sibling temp file first and is then renamed over the target, so a
/// failed write never leaves half the file behind. When `expected_mtime` is
/// `Some` and the target exists with a different mtime, nothing is written
/// and a Conflict is returned (the file changed on disk since it was read).
/// A missing target is created. Refuses content larger than
/// `MAX_TEXT_FILE_BYTES`.
pub fn write_text_file(
    root: &Path,
    relative: &str,
    content: &str,
    expected_mtime: Option<i64>,
) -> AppResult<FileStat> {
    validate_project_root(root)?;
    if content.len() > MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the content is too large for the editor (limit {MAX_TEXT_FILE_BYTES} bytes)"
            ),
        ));
    }
    let path = resolve_under_root(root, relative)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no file name"))?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no parent folder"))?;
    std::fs::create_dir_all(parent).map_err(|e| io_err("create folder for file", e))?;
    let canon_root = root.canonicalize().map_err(|e| io_err("canonicalise root", e))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| io_err("canonicalise folder", e))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path escapes the project root",
        ));
    }
    let target = canon_parent.join(file_name);
    if let Some(expected) = expected_mtime {
        match std::fs::metadata(&target) {
            Ok(meta) if meta.is_file() => {
                if mtime_ms(&meta) != expected {
                    return Err(AppError::new(
                        ErrorKind::Conflict,
                        "the file changed on disk since it was opened; reload it before saving",
                    ));
                }
            }
            Ok(_) => {
                return Err(AppError::new(
                    ErrorKind::Conflict,
                    "the file path no longer points to a regular file",
                ));
            }
            // A missing target is recreated (nothing exists to overwrite).
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err("stat file", e)),
        }
    }
    let tmp_path = canon_parent.join(format!(
        ".{}.ngw-tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        write_stamp()
    ));
    if let Err(e) = std::fs::write(&tmp_path, content.as_bytes()) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("write file", e));
    }
    if let Err(e) = std::fs::rename(&tmp_path, &target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("replace file", e));
    }
    let meta = std::fs::metadata(&target).map_err(|e| io_err("stat file", e))?;
    Ok(FileStat {
        size_bytes: meta.len() as i64,
        mtime: mtime_ms(&meta),
    })
}

/// What the target must look like right before a checked replace renames the
/// temp file over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetExpectation {
    /// The target must be a regular file with this mtime and size.
    Match { mtime: i64, size_bytes: i64 },
    /// The target must not exist (explicit recreate).
    Absent,
}

/// Result of a checked replace.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplaceOutcome {
    Written(FileStat),
    /// The target no longer matched the expectation; nothing was replaced.
    Conflict,
}

fn sync_parent_dir(dir: &Path) {
    if let Ok(handle) = std::fs::File::open(dir) {
        let _ = handle.sync_all();
    }
}

/// Checked atomic replace (E4): write `content` to a hidden sibling temp file,
/// sync it, re-stat the target against `expectation`, then rename over the
/// target and sync the folder. `before_rename` runs after the pre-rename check
/// and before the rename (tests use it to simulate a rename failure). On any
/// failure the temp file is removed and the target is unchanged. Refuses
/// content larger than `MAX_TEXT_FILE_BYTES`.
pub fn replace_text_file_checked_with<F: FnMut() -> AppResult<()>>(
    root: &Path,
    relative: &str,
    content: &str,
    expectation: TargetExpectation,
    mut before_rename: F,
) -> AppResult<ReplaceOutcome> {
    validate_project_root(root)?;
    if content.len() > MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the content is too large for the editor (limit {MAX_TEXT_FILE_BYTES} bytes)"
            ),
        ));
    }
    let path = resolve_under_root(root, relative)?;
    let file_name = path
        .file_name()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no file name"))?;
    let parent = path
        .parent()
        .ok_or_else(|| AppError::new(ErrorKind::Validation, "file path has no parent folder"))?;
    std::fs::create_dir_all(parent).map_err(|e| io_err("create folder for file", e))?;
    let canon_root = root.canonicalize().map_err(|e| io_err("canonicalise root", e))?;
    let canon_parent = parent
        .canonicalize()
        .map_err(|e| io_err("canonicalise folder", e))?;
    if !canon_parent.starts_with(&canon_root) {
        return Err(AppError::new(
            ErrorKind::Validation,
            "path escapes the project root",
        ));
    }
    let target = canon_parent.join(file_name);
    let tmp_path = canon_parent.join(format!(
        ".{}.ngw-tmp-{}-{}",
        file_name.to_string_lossy(),
        std::process::id(),
        write_stamp()
    ));
    {
        use std::io::Write;
        let write_result = (|| -> std::io::Result<()> {
            let mut file = std::fs::File::create(&tmp_path)?;
            file.write_all(content.as_bytes())?;
            file.sync_all()?;
            Ok(())
        })();
        if let Err(e) = write_result {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(io_err("write file", e));
        }
    }
    // Test/fault hook runs before the re-stat so a simulated race can change
    // the target between the caller's inspect and the rename.
    if let Err(err) = before_rename() {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    let target_ok = match std::fs::metadata(&target) {
        Ok(meta) if meta.is_file() => match expectation {
            TargetExpectation::Match { mtime, size_bytes } => {
                meta.len() as i64 == size_bytes && mtime_ms(&meta) == mtime
            }
            TargetExpectation::Absent => false,
        },
        Ok(_) => false,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            matches!(expectation, TargetExpectation::Absent)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(io_err("stat file", e));
        }
    };
    if !target_ok {
        let _ = std::fs::remove_file(&tmp_path);
        return Ok(ReplaceOutcome::Conflict);
    }
    if let Err(e) = std::fs::rename(&tmp_path, &target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("replace file", e));
    }
    sync_parent_dir(&canon_parent);
    let meta = std::fs::metadata(&target).map_err(|e| io_err("stat file", e))?;
    Ok(ReplaceOutcome::Written(FileStat {
        size_bytes: meta.len() as i64,
        mtime: mtime_ms(&meta),
    }))
}

