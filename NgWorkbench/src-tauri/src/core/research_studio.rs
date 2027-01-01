//! Research studio service (Stage C): file-backed Markdown notes, source
//! library, tags, reference checks, literal search, and note drafts/backups.
//! Each note is one DB row plus one plain Markdown file in the project
//! folder (D-011/D-015). Disk access goes through `files` only; app-data
//! drafts/backups go through `editor/drafts|backups/<note-id>/…` under the
//! app-data dir supplied by the command layer (never a frontend path).

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::core::domain::{new_id, now_ms, Decision, Note, Project, ResearchSource, Tag};
use crate::core::{files, graph, repositories, research};
use crate::error::{AppError, AppResult, ErrorKind};

pub use crate::core::research::NoteTemplate;

/// A note row plus what the file system currently reports for its path.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteInfo {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub relative_path: String,
    pub exists: bool,
    pub size_bytes: Option<i64>,
    pub mtime: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    pub revision: i64,
    pub tags: Vec<Tag>,
}

fn info(conn: &Connection, root: &Path, note: &Note) -> AppResult<NoteInfo> {
    let stat = files::stat_under_root(root, &note.relative_path)?;
    let tags = repositories::list_tags_for_entity(conn, "note", &note.id)?;
    Ok(NoteInfo {
        id: note.id.clone(),
        project_id: note.project_id.clone(),
        title: note.title.clone(),
        relative_path: note.relative_path.clone(),
        exists: stat.is_some(),
        size_bytes: stat.map(|s| s.size_bytes),
        mtime: stat.map(|s| s.mtime),
        created_at: note.created_at,
        updated_at: note.updated_at,
        revision: note.revision,
        tags,
    })
}

fn info_with_tags(root: &Path, note: &Note, tags: Vec<Tag>) -> AppResult<NoteInfo> {
    let stat = files::stat_under_root(root, &note.relative_path)?;
    Ok(NoteInfo {
        id: note.id.clone(),
        project_id: note.project_id.clone(),
        title: note.title.clone(),
        relative_path: note.relative_path.clone(),
        exists: stat.is_some(),
        size_bytes: stat.map(|s| s.size_bytes),
        mtime: stat.map(|s| s.mtime),
        created_at: note.created_at,
        updated_at: note.updated_at,
        revision: note.revision,
        tags,
    })
}

/// Load a live note and its live project.
fn load_live_note(conn: &Connection, id: &str) -> AppResult<(Note, Project)> {
    let note = repositories::get_note(conn, id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?;
    let project = repositories::get_project(conn, &note.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    Ok((note, project))
}

/// Load a live source.
fn load_live_source(conn: &Connection, id: &str) -> AppResult<ResearchSource> {
    repositories::get_research_source(conn, id)?
        .filter(|s| s.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "research source not found"))
}

/// Every live note of a project, oldest first, with file facts from disk.
pub fn list_note_infos(conn: &Connection, project: &Project) -> AppResult<Vec<NoteInfo>> {
    let root = Path::new(&project.root_path);
    let rows = repositories::list_notes(conn, &project.id)?;
    rows.iter().map(|n| info(conn, root, n)).collect()
}

/// Create the starter file (never overwriting) then the note row; on row
/// failure the just-created file is removed again.
fn create_note_with_starter(
    conn: &Connection,
    project: &Project,
    title: &str,
    relative_path: &str,
    starter: &str,
) -> AppResult<Note> {
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let note = Note::new(&project.id, title, relative_path)?;
    files::create_file_new(root, &note.relative_path, starter)?;
    if let Err(err) = repositories::create_note(conn, &note) {
        let _ = files::remove_file_under_root(root, &note.relative_path);
        return Err(err);
    }
    Ok(note)
}

/// Collision-free note path against live rows and files on disk.
fn free_note_path(conn: &Connection, project: &Project, base: &str) -> AppResult<String> {
    let root = Path::new(&project.root_path);
    let taken: HashSet<String> = repositories::list_notes(conn, &project.id)?
        .into_iter()
        .map(|n| n.relative_path)
        .collect();
    Ok(research::collision_free_path(base, |candidate| {
        taken.contains(candidate) || root.join(candidate).exists()
    }))
}

/// Create a research note: validate title/template, pick a free path under
/// `notes/`, write the starter file, then insert the row.
pub fn create_research_note(
    conn: &Connection,
    project: &Project,
    title: &str,
    template_id: Option<&str>,
) -> AppResult<NoteInfo> {
    let title = research::validate_title(title)?;
    let starter = research::template_starter(template_id, &title)?;
    let base = research::default_note_path(&title);
    let relative_path = free_note_path(conn, project, &base)?;
    let note = create_note_with_starter(conn, project, &title, &relative_path, &starter)?;
    info_with_tags(Path::new(&project.root_path), &note, Vec::new())
}

/// The built-in note templates.
pub fn list_note_templates() -> &'static [NoteTemplate] {
    research::NOTE_TEMPLATES
}

/// A note's file text plus the facts the editor needs for conflict checks.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteContent {
    pub id: String,
    pub project_id: String,
    pub title: String,
    pub relative_path: String,
    pub content: String,
    pub size_bytes: i64,
    pub mtime: i64,
    pub revision: i64,
}

/// Read a note's Markdown file for editing. NotFound when the note or its
/// file is missing; Validation when oversize or not valid UTF-8.
pub fn read_note_content(conn: &Connection, id: &str) -> AppResult<NoteContent> {
    let (note, project) = load_live_note(conn, id)?;
    let root = Path::new(&project.root_path);
    let (content, stat) = files::read_text_file(root, &note.relative_path)?;
    Ok(NoteContent {
        id: note.id,
        project_id: note.project_id,
        title: note.title,
        relative_path: note.relative_path,
        content,
        size_bytes: stat.size_bytes,
        mtime: stat.mtime,
        revision: note.revision,
    })
}

fn io_err(context: &str, e: std::io::Error) -> AppError {
    AppError::new(ErrorKind::Io, format!("{context}: {e}"))
}

/// Copy the note file's current bytes to `editor/backups/<note-id>/` under
/// app data (temp + rename), then prune to the newest 10 backups. A backup
/// failure aborts the save before anything is written.
fn backup_current_bytes(
    app_data: &Path,
    note_id: &str,
    revision: i64,
    root: &Path,
    relative_path: &str,
) -> AppResult<PathBuf> {
    let note_id = research::validate_path_segment(note_id, "note id")?;
    let source = files::resolve_under_root(root, relative_path)?;
    let bytes = std::fs::read(&source).map_err(|e| io_err("read file for backup", e))?;
    let dir = app_data.join("editor").join("backups").join(&note_id);
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create backup folder", e))?;
    let stamp = now_ms();
    let final_path = dir.join(format!("{stamp}-r{revision}.bak"));
    let tmp_path = dir.join(format!(".{stamp}-r{revision}.bak.ngw-tmp-{}", std::process::id()));
    std::fs::write(&tmp_path, &bytes).map_err(|e| io_err("write backup", e))?;
    if let Err(e) = std::fs::rename(&tmp_path, &final_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("finalise backup", e));
    }
    prune_backups(&dir, 10);
    Ok(final_path)
}

fn prune_backups(dir: &Path, keep: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut names: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.extension().map(|x| x == "bak").unwrap_or(false)
                && p.file_name()
                    .map(|n| !n.to_string_lossy().starts_with('.'))
                    .unwrap_or(false)
        })
        .collect();
    names.sort();
    if names.len() > keep {
        for stale in &names[..names.len() - keep] {
            let _ = std::fs::remove_file(stale);
        }
    }
}

/// Save editor text back to a note's file with mtime+size conflict checks.
/// A missing file is a Conflict (never a silent recreate — create it with
/// `create_note_file`); `app_data`, when given, backs up the current disk
/// bytes before overwriting and aborts the save if that copy fails.
pub fn save_note_content(
    conn: &Connection,
    id: &str,
    content: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
    app_data: Option<&Path>,
) -> AppResult<NoteContent> {
    let (note, project) = load_live_note(conn, id)?;
    if content.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the note content is too large for the editor ({} bytes, limit {} bytes)",
                content.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let root = Path::new(&project.root_path);
    if expected_mtime.is_some() || expected_size.is_some() {
        match files::stat_under_root(root, &note.relative_path)? {
            None => {
                return Err(AppError::new(
                    ErrorKind::Conflict,
                    format!(
                        "the note file is missing on disk: {}; create the file before saving",
                        note.relative_path
                    ),
                ))
            }
            Some(stat) => {
                let mtime_changed = expected_mtime.map(|m| m != stat.mtime).unwrap_or(false);
                let size_changed = expected_size.map(|s| s != stat.size_bytes).unwrap_or(false);
                if mtime_changed || size_changed {
                    return Err(AppError::new(
                        ErrorKind::Conflict,
                        format!(
                            "the note file changed on disk since it was opened (expected mtime {}, size {}; on disk mtime {}, size {}); reload it before saving",
                            expected_mtime.map(|m| m.to_string()).unwrap_or_else(|| "?".into()),
                            expected_size.map(|s| s.to_string()).unwrap_or_else(|| "?".into()),
                            stat.mtime,
                            stat.size_bytes
                        ),
                    ));
                }
            }
        }
    }
    if let Some(app_data) = app_data {
        if files::stat_under_root(root, &note.relative_path)?.is_some() {
            backup_current_bytes(app_data, &note.id, note.revision, root, &note.relative_path)?;
        }
    }
    // Prepare the version snapshot (temp) before replacing the file; it is
    // finalised after the write succeeds. A prepare failure aborts the save.
    let snapshot_tmp = match app_data {
        Some(app_data) => Some(prepare_snapshot(app_data, &note.id, note.revision + 1, content)?),
        None => None,
    };
    // One transaction: the revision bump commits only if the write succeeds.
    let tx = conn.unchecked_transaction()?;
    repositories::touch_note(&tx, &note.id)?;
    let stat = match files::write_text_file(root, &note.relative_path, content, expected_mtime) {
        Ok(stat) => stat,
        Err(err) => {
            if let Some(tmp) = &snapshot_tmp {
                let _ = std::fs::remove_file(tmp);
            }
            return Err(err);
        }
    };
    if let Some(tmp) = &snapshot_tmp {
        if let Err(err) = finalise_snapshot(tmp, &note.id) {
            // The file has the new text and a backup exists; the editor keeps
            // its draft because this save reports an error.
            return Err(err);
        }
    }
    let updated = repositories::get_note(&tx, &note.id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?;
    tx.commit()?;
    if let Some(app_data) = app_data {
        prune_snapshots(app_data, &note.id, 50);
    }
    Ok(NoteContent {
        id: updated.id,
        project_id: updated.project_id,
        title: updated.title,
        relative_path: updated.relative_path,
        content: content.to_string(),
        size_bytes: stat.size_bytes,
        mtime: stat.mtime,
        revision: updated.revision,
    })
}

/// One saved version of a note (file under app data).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct NoteVersionInfo {
    pub id: String,
    pub created_at: i64,
    pub revision: i64,
    pub size_bytes: i64,
}

fn snapshot_dir(app_data: &Path, note_id: &str) -> AppResult<PathBuf> {
    let note_id = research::validate_path_segment(note_id, "note id")?;
    Ok(app_data.join("editor").join("history").join(note_id))
}

fn parse_snapshot_name(name: &str) -> Option<(i64, i64)> {
    let stem = name.strip_suffix(".snapshot")?;
    let (ts, rev) = stem.split_once("-r")?;
    Some((ts.parse().ok()?, rev.parse().ok()?))
}

fn prepare_snapshot(app_data: &Path, note_id: &str, revision: i64, content: &str) -> AppResult<PathBuf> {
    let dir = snapshot_dir(app_data, note_id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create history folder", e))?;
    let stamp = now_ms();
    let tmp_path = dir.join(format!(".{stamp}-r{revision}.snapshot.ngw-tmp-{}", std::process::id()));
    std::fs::write(&tmp_path, content).map_err(|e| io_err("write snapshot", e))?;
    Ok(tmp_path)
}

fn finalise_snapshot(tmp_path: &Path, note_id: &str) -> AppResult<PathBuf> {
    let dir = tmp_path.parent().unwrap_or(Path::new(""));
    let file_name = tmp_path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let final_name = file_name.strip_prefix('.').unwrap_or(&file_name);
    let final_name = final_name
        .split(".ngw-tmp-")
        .next()
        .unwrap_or(final_name)
        .to_string();
    let _ = note_id;
    let final_path = dir.join(final_name);
    std::fs::rename(tmp_path, &final_path).map_err(|e| io_err("finalise snapshot", e))?;
    Ok(final_path)
}

fn prune_snapshots(app_data: &Path, note_id: &str, keep: usize) {
    let Ok(dir) = snapshot_dir(app_data, note_id) else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return;
    };
    let mut names: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            !name.starts_with('.') && parse_snapshot_name(&name).is_some()
        })
        .collect();
    names.sort();
    if names.len() > keep {
        for stale in &names[..names.len() - keep] {
            let _ = std::fs::remove_file(stale);
        }
    }
}

/// List a note's saved versions, newest first.
pub fn list_note_versions(app_data: &Path, conn: &Connection, note_id: &str) -> AppResult<Vec<NoteVersionInfo>> {
    load_live_note(conn, note_id)?;
    let dir = snapshot_dir(app_data, note_id)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| io_err("read history folder", e))? {
        let path = entry.map_err(|e| io_err("read history folder", e))?.path();
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        if let Some((created_at, revision)) = parse_snapshot_name(&name) {
            let size_bytes = std::fs::metadata(&path).map(|m| m.len() as i64).unwrap_or(0);
            out.push(NoteVersionInfo { id: name, created_at, revision, size_bytes });
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.revision.cmp(&a.revision)));
    Ok(out)
}

fn snapshot_path(app_data: &Path, note_id: &str, version_id: &str) -> AppResult<PathBuf> {
    if version_id.contains('/')
        || version_id.contains('\\')
        || version_id.contains("..")
        || parse_snapshot_name(version_id).is_none()
    {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("unknown note version: {version_id}"),
        ));
    }
    Ok(snapshot_dir(app_data, note_id)?.join(version_id))
}

/// Read one saved version's text (UTF-8, editor size cap).
pub fn read_note_version(app_data: &Path, conn: &Connection, note_id: &str, version_id: &str) -> AppResult<String> {
    load_live_note(conn, note_id)?;
    let path = snapshot_path(app_data, note_id, version_id)?;
    let bytes = std::fs::read(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            AppError::new(ErrorKind::NotFound, format!("note version not found: {version_id}"))
        } else {
            io_err("read note version", e)
        }
    })?;
    if bytes.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            "the saved version is too large for the editor",
        ));
    }
    String::from_utf8(bytes).map_err(|_| {
        AppError::new(ErrorKind::Validation, "the saved version is not valid UTF-8 text")
    })
}

/// Restore a saved version through the conflict-safe save path (becomes a
/// new version; history is never rewritten).
pub fn restore_note_version(
    app_data: &Path,
    conn: &Connection,
    note_id: &str,
    version_id: &str,
    expected_mtime: Option<i64>,
    expected_size: Option<i64>,
) -> AppResult<NoteContent> {
    let content = read_note_version(app_data, conn, note_id, version_id)?;
    save_note_content(conn, note_id, &content, expected_mtime, expected_size, Some(app_data))
}

// ---------- Pins, recents, saved views, restore ----------

/// One pinned/recent research item with its resolved title.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResearchRef {
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub at: i64,
    pub open_count: i64,
}

fn ref_title(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<String> {
    let title = match entity_type {
        "note" => repositories::get_note(conn, entity_id)?.map(|n| n.title),
        "research_source" => {
            repositories::get_research_source(conn, entity_id)?.map(|s| s.title)
        }
        _ => None,
    };
    Ok(title.unwrap_or_else(|| format!("{entity_type} {}", &entity_id[..entity_id.len().min(8)])))
}

fn require_research_entity(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<()> {
    match entity_type {
        "note" => {
            repositories::get_note(conn, entity_id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?;
        }
        "research_source" => {
            load_live_source(conn, entity_id)?;
        }
        other => {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown research entity type: {other}"),
            ))
        }
    }
    Ok(())
}

pub fn set_research_pinned(conn: &Connection, entity_type: &str, entity_id: &str, pinned: bool) -> AppResult<()> {
    require_research_entity(conn, entity_type, entity_id)?;
    repositories::set_research_pin(conn, entity_type, entity_id, pinned)
}

pub fn list_research_pins(conn: &Connection, project: &Project) -> AppResult<Vec<ResearchRef>> {
    let mut out = Vec::new();
    for (entity_type, entity_id, pinned_at) in repositories::list_research_pins(conn, &project.id)? {
        out.push(ResearchRef {
            title: ref_title(conn, &entity_type, &entity_id)?,
            entity_type,
            entity_id,
            at: pinned_at,
            open_count: 0,
        });
    }
    Ok(out)
}

pub fn record_research_opened(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<()> {
    require_research_entity(conn, entity_type, entity_id)?;
    repositories::record_research_opened(conn, entity_type, entity_id)
}

pub fn list_research_recent(conn: &Connection, project: &Project, limit: usize) -> AppResult<Vec<ResearchRef>> {
    let mut out = Vec::new();
    for (entity_type, entity_id, at, open_count) in
        repositories::list_research_recent(conn, &project.id, limit)?
    {
        out.push(ResearchRef {
            title: ref_title(conn, &entity_type, &entity_id)?,
            entity_type,
            entity_id,
            at,
            open_count,
        });
    }
    Ok(out)
}

pub fn create_research_saved_view(
    conn: &Connection,
    project: &Project,
    kind: &str,
    name: &str,
    filter_json: &str,
) -> AppResult<crate::core::domain::ResearchSavedView> {
    let name = research::validate_title(name).map_err(|_| {
        AppError::new(ErrorKind::Validation, "saved view name is invalid")
    })?;
    // validate_title's messages are field-oriented; keep its kind/name checks
    // but surface a stable message for the saved-view context.
    let now = now_ms();
    let view = crate::core::domain::ResearchSavedView {
        id: new_id(),
        project_id: project.id.clone(),
        kind: kind.to_string(),
        name,
        filter_json: filter_json.to_string(),
        position: 0,
        created_at: now,
        updated_at: now,
        deleted_at: None,
        revision: 0,
    };
    repositories::create_research_saved_view(conn, &view)?;
    Ok(view)
}

pub fn list_research_saved_views_svc(
    conn: &Connection,
    project: &Project,
    kind: &str,
) -> AppResult<Vec<crate::core::domain::ResearchSavedView>> {
    repositories::list_research_saved_views(conn, &project.id, kind)
}

pub fn delete_research_saved_view(conn: &Connection, id: &str) -> AppResult<()> {
    repositories::soft_delete_research_saved_view(conn, id)
}

/// Restore a soft-deleted note row (file may need explicit recreation).
pub fn restore_note_svc(conn: &Connection, id: &str) -> AppResult<NoteInfo> {
    let note = repositories::restore_note(conn, id)?;
    let project = repositories::get_project(conn, &note.project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    info(conn, Path::new(&project.root_path), &note)
}

/// Restore a soft-deleted source row.
pub fn restore_research_source_svc(conn: &Connection, id: &str) -> AppResult<ResearchSource> {
    repositories::restore_research_source(conn, id)
}

/// Set only a source's reading status (pipeline advance/retreat).
pub fn set_research_source_status(conn: &Connection, id: &str, status: &str) -> AppResult<ResearchSource> {
    let status = research::validate_source_status(status)?;
    let mut source = load_live_source(conn, id)?;
    source.status = status;
    repositories::update_research_source(conn, &source)
}

/// Explicitly create a missing note file (the editor's Create-file action).
/// Refuses when the file already exists.
pub fn create_note_file(conn: &Connection, id: &str, content: Option<&str>) -> AppResult<NoteContent> {
    let (note, project) = load_live_note(conn, id)?;
    let root = Path::new(&project.root_path);
    if files::stat_under_root(root, &note.relative_path)?.is_some() {
        return Err(AppError::new(
            ErrorKind::Conflict,
            format!("the note file already exists: {}", note.relative_path),
        ));
    }
    let body = content.unwrap_or("");
    let body = if body.is_empty() {
        format!("# {}\n\n", note.title)
    } else {
        body.to_string()
    };
    if body.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the note content is too large for the editor ({} bytes, limit {} bytes)",
                body.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    files::validate_project_root(root)?;
    files::create_file_new(root, &note.relative_path, &body)?;
    let tx = conn.unchecked_transaction()?;
    repositories::touch_note(&tx, &note.id)?;
    tx.commit()?;
    read_note_content(conn, &note.id)
}

/// Rename a note's title (row only).
pub fn update_note_title(conn: &Connection, id: &str, title: &str) -> AppResult<NoteInfo> {
    let (note, project) = load_live_note(conn, id)?;
    let updated = repositories::update_note_title(conn, &note.id, title)?;
    info(conn, Path::new(&project.root_path), &updated)
}

/// Rename the note file to match its current title, in the same folder,
/// collision-free. NotFound when the file is missing on disk.
pub fn rename_note_file(conn: &Connection, id: &str) -> AppResult<NoteInfo> {
    let (note, project) = load_live_note(conn, id)?;
    let root = Path::new(&project.root_path);
    let folder = Path::new(&note.relative_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    let file_name = format!("{}.md", research::slugify(&note.title));
    let base = if folder.is_empty() || folder == "." {
        file_name.clone()
    } else {
        format!("{folder}/{file_name}")
    };
    let taken: HashSet<String> = repositories::list_notes(conn, &project.id)?
        .into_iter()
        .map(|n| n.relative_path)
        .collect();
    let candidate = research::collision_free_path(&base, |c| {
        (taken.contains(c) && c != &note.relative_path) || root.join(c).exists()
    });
    if candidate == note.relative_path {
        return info(conn, root, &note);
    }
    let source = files::resolve_under_root(root, &note.relative_path)?;
    if !source.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("note file is missing on disk: {}", note.relative_path),
        ));
    }
    let dest = files::resolve_under_root(root, &candidate)?;
    std::fs::rename(&source, &dest).map_err(|e| io_err("rename note file", e))?;
    match repositories::update_note_path(conn, &note.id, &candidate) {
        Ok(updated) => info(conn, root, &updated),
        Err(err) => {
            let _ = std::fs::rename(&dest, &source);
            Err(err)
        }
    }
}

/// Soft-delete a note and move its file into `trash_dir` when present.
pub fn delete_note_to(conn: &Connection, id: &str, trash_dir: &Path) -> AppResult<Option<String>> {
    let (note, project) = load_live_note(conn, id)?;
    let root = Path::new(&project.root_path);
    let moved = if root.is_dir() {
        files::move_to_trash(root, &note.relative_path, trash_dir)?
    } else {
        None
    };
    repositories::soft_delete_note(conn, &note.id)?;
    Ok(moved.map(|p| p.to_string_lossy().to_string()))
}

fn default_trash_dir() -> AppResult<PathBuf> {
    let home = std::env::var("HOME")
        .map_err(|_| AppError::new(ErrorKind::Io, "HOME environment not set"))?;
    Ok(Path::new(&home).join(".Trash"))
}

/// Delete a note into the user's `~/.Trash` (D-034 pattern).
pub fn delete_note(conn: &Connection, id: &str) -> AppResult<Option<String>> {
    let trash_dir = default_trash_dir()?;
    delete_note_to(conn, id, &trash_dir)
}

/// Open a note's file with the OS default application. NotFound when missing.
pub fn open_note_external(conn: &Connection, id: &str) -> AppResult<()> {
    let (note, project) = load_live_note(conn, id)?;
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let path = files::resolve_under_root(root, &note.relative_path)?;
    if !path.is_file() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("note file is missing on disk: {}", note.relative_path),
        ));
    }
    let target = path.to_string_lossy().to_string();
    let (program, args) = research::open_command(research::current_os(), &target);
    std::process::Command::new(&program)
        .args(&args)
        .spawn()
        .map_err(|e| AppError::new(ErrorKind::Io, format!("could not start {program}: {e}")))?;
    Ok(())
}

// ---------- Tags ----------

fn require_live_entity(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<()> {
    match entity_type {
        "note" => {
            repositories::get_note(conn, entity_id)?
                .filter(|n| n.deleted_at.is_none())
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))?;
        }
        "research_source" => {
            load_live_source(conn, entity_id)?;
        }
        other => {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("unknown tag entity type: {other}"),
            ))
        }
    }
    Ok(())
}

/// Replace an entity's tags. Names are validated, trimmed, and deduplicated
/// case-insensitively (first-seen casing is kept on the shared tag row).
pub fn set_entity_tags(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    names: &[String],
) -> AppResult<Vec<Tag>> {
    require_live_entity(conn, entity_type, entity_id)?;
    let mut tag_ids: Vec<String> = Vec::new();
    let mut seen_lower: HashSet<String> = HashSet::new();
    for raw in names {
        let name = research::validate_tag_name(raw)?;
        let lower = name.to_lowercase();
        if !seen_lower.insert(lower) {
            continue;
        }
        let tag = match repositories::get_tag_by_name_ci(conn, &name)? {
            Some(existing) => existing,
            None => {
                let created = Tag::new(&name)?;
                repositories::create_tag(conn, &created)?;
                created
            }
        };
        tag_ids.push(tag.id);
    }
    repositories::replace_entity_tags(conn, entity_type, entity_id, &tag_ids)?;
    repositories::list_tags_for_entity(conn, entity_type, entity_id)
}

pub fn list_entity_tags(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<Vec<Tag>> {
    require_live_entity(conn, entity_type, entity_id)?;
    repositories::list_tags_for_entity(conn, entity_type, entity_id)
}

pub fn list_project_tags(conn: &Connection, project: &Project) -> AppResult<Vec<Tag>> {
    repositories::list_project_tags(conn, &project.id)
}

// ---------- Sources ----------

fn plain_citation(
    title: &str,
    authors: &str,
    year: Option<i64>,
    publisher: &str,
    url: &str,
) -> String {
    let mut parts: Vec<String> = Vec::new();
    let head = match (authors.trim().is_empty(), year) {
        (false, Some(y)) => format!("{} ({y})", authors.trim()),
        (false, None) => authors.trim().to_string(),
        (true, Some(y)) => format!("({y})"),
        (true, None) => String::new(),
    };
    let strip_dot = |s: &str| s.trim_end_matches('.').to_string();
    if !head.is_empty() {
        parts.push(strip_dot(&head));
    }
    parts.push(strip_dot(title.trim()));
    if !publisher.trim().is_empty() {
        parts.push(strip_dot(publisher.trim()));
    }
    if !url.trim().is_empty() {
        parts.push(url.trim().to_string());
    }
    parts.join(". ")
}

/// Create a source row plus its auto-created reading-note file/row, linked
/// via `reading_note_id`. On failure nothing is left behind.
#[allow(clippy::too_many_arguments)]
pub fn create_research_source(
    conn: &Connection,
    project: &Project,
    title: &str,
    authors: &str,
    year: Option<i64>,
    source_type: &str,
    url: &str,
    doi: &str,
    publisher: &str,
    status: &str,
) -> AppResult<ResearchSource> {
    let title = research::validate_title(title)?;
    let source_type = research::validate_source_type(source_type)?;
    let status = research::validate_source_status(status)?;
    let year = research::validate_year(year)?;
    let authors = authors.trim().to_string();
    let url = url.trim().to_string();
    let doi = doi.trim().to_string();
    let publisher = publisher.trim().to_string();

    let citation = plain_citation(&title, &authors, year, &publisher, &url);
    let starter = research::reading_note_starter(&title, &citation);
    let base = research::default_reading_note_path(&title);
    let relative_path = free_note_path(conn, project, &base)?;
    let note_title = format!("{title} (reading notes)");
    let note = create_note_with_starter(conn, project, &note_title, &relative_path, &starter)?;

    let now = now_ms();
    let source = ResearchSource {
        id: new_id(),
        project_id: project.id.clone(),
        title,
        authors,
        year,
        source_type,
        url,
        doi,
        publisher,
        status,
        reading_note_id: Some(note.id.clone()),
        created_at: now,
        updated_at: now,
        deleted_at: None,
        revision: 0,
    };
    if let Err(err) = repositories::create_research_source(conn, &source) {
        let _ = repositories::soft_delete_note(conn, &note.id);
        let _ = files::remove_file_under_root(
            Path::new(&project.root_path),
            &note.relative_path,
        );
        return Err(err);
    }
    Ok(source)
}

pub fn list_research_sources(conn: &Connection, project: &Project) -> AppResult<Vec<ResearchSource>> {
    repositories::list_research_sources(conn, &project.id)
}

/// Update a source's editable fields (the reading note link never changes).
#[allow(clippy::too_many_arguments)]
pub fn update_research_source(
    conn: &Connection,
    id: &str,
    title: &str,
    authors: &str,
    year: Option<i64>,
    source_type: &str,
    url: &str,
    doi: &str,
    publisher: &str,
    status: &str,
) -> AppResult<ResearchSource> {
    let mut source = load_live_source(conn, id)?;
    source.title = research::validate_title(title)?;
    source.authors = authors.trim().to_string();
    source.year = research::validate_year(year)?;
    source.source_type = research::validate_source_type(source_type)?;
    source.url = url.trim().to_string();
    source.doi = doi.trim().to_string();
    source.publisher = publisher.trim().to_string();
    source.status = research::validate_source_status(status)?;
    repositories::update_research_source(conn, &source)
}

/// Soft-delete a source row only; its reading note file/row stay untouched.
pub fn delete_research_source(conn: &Connection, id: &str) -> AppResult<()> {
    load_live_source(conn, id)?;
    repositories::soft_delete_research_source(conn, id)
}

// ---------- BibTeX import/export + merge (U4) ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BibImportReport {
    pub created: usize,
    pub skipped_duplicates: usize,
    pub errors: Vec<String>,
}

fn bib_source_type(entry_type: &str, url: &str) -> String {
    match entry_type {
        "article" => "article".to_string(),
        "book" | "incollection" | "phdthesis" | "mastersthesis" => "book".to_string(),
        "inproceedings" | "conference" | "techreport" => "paper".to_string(),
        "misc" | "electronic" | "online" | "www" => {
            if url.trim().is_empty() {
                "other".to_string()
            } else {
                "web".to_string()
            }
        }
        _ => "other".to_string(),
    }
}

/// Import BibTeX entries as sources (each with its reading note). Entries
/// without a title are reported and skipped; duplicates by normalized DOI
/// or title+year are skipped and counted. Parse errors abort with a
/// line-numbered Validation error and import nothing.
pub fn import_bibtex_content(
    conn: &Connection,
    project: &Project,
    content: &str,
) -> AppResult<BibImportReport> {
    if content.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the BibTeX content is too large ({} bytes, limit {} bytes)",
                content.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let entries = research::parse_bibtex(content)?;
    let mut report = BibImportReport {
        created: 0,
        skipped_duplicates: 0,
        errors: Vec::new(),
    };
    let mut seen_doi: HashSet<String> = HashSet::new();
    let mut seen_title: HashSet<String> = HashSet::new();
    for existing in list_research_sources(conn, project)? {
        let doi = research::normalize_doi(&existing.doi);
        if !doi.is_empty() {
            seen_doi.insert(doi);
        }
        if let Some(y) = existing.year {
            seen_title.insert(format!("{}|{y}", research::normalize_title_key(&existing.title)));
        }
    }
    for entry in &entries {
        let title = entry.field("title").unwrap_or("").trim().to_string();
        if title.is_empty() {
            report.errors.push(format!(
                "line {}: entry '{}' has no title and was skipped",
                entry.line, entry.key
            ));
            continue;
        }
        let raw_doi = entry.field("doi").unwrap_or("").to_string();
        let doi_norm = research::normalize_doi(&raw_doi);
        let year = entry
            .field("year")
            .and_then(|y| y.trim().parse::<i64>().ok())
            .filter(|y| (0..=9999).contains(y));
        let title_key = year.map(|y| format!("{}|{y}", research::normalize_title_key(&title)));
        let is_dup = (!doi_norm.is_empty() && seen_doi.contains(&doi_norm))
            || title_key.as_ref().map(|k| seen_title.contains(k)).unwrap_or(false);
        if is_dup {
            report.skipped_duplicates += 1;
            continue;
        }
        let authors = entry
            .field("author")
            .unwrap_or("")
            .replace(" and ", "; ");
        let publisher = entry
            .field("publisher")
            .or_else(|| entry.field("journal"))
            .or_else(|| entry.field("booktitle"))
            .unwrap_or("")
            .to_string();
        let url = entry.field("url").unwrap_or("").to_string();
        let source_type = bib_source_type(&entry.entry_type, &url);
        match create_research_source(
            conn,
            project,
            &title,
            &authors,
            year,
            &source_type,
            &url,
            &raw_doi,
            &publisher,
            "to_read",
        ) {
            Ok(_) => {
                report.created += 1;
                if !doi_norm.is_empty() {
                    seen_doi.insert(doi_norm);
                }
                if let Some(key) = title_key {
                    seen_title.insert(key);
                }
            }
            Err(err) => report.errors.push(format!(
                "line {}: entry '{}' failed: {}",
                entry.line, entry.key, err.message
            )),
        }
    }
    Ok(report)
}

/// Import BibTeX from a user-chosen file path (≤2 MiB UTF-8), like the
/// existing file import precedent. The file is only read.
pub fn import_bibtex_file(conn: &Connection, project: &Project, source_path: &str) -> AppResult<BibImportReport> {
    let path = Path::new(source_path);
    let meta = std::fs::metadata(path).map_err(|e| io_err("read BibTeX file", e))?;
    if !meta.is_file() {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("BibTeX source is not a file: {source_path}"),
        ));
    }
    if meta.len() > files::MAX_TEXT_FILE_BYTES as u64 {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the BibTeX file is too large ({} bytes, limit {} bytes)",
                meta.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let bytes = std::fs::read(path).map_err(|e| io_err("read BibTeX file", e))?;
    let content = String::from_utf8(bytes).map_err(|_| {
        AppError::new(ErrorKind::Validation, "the BibTeX file is not valid UTF-8 text")
    })?;
    import_bibtex_content(conn, project, &content)
}

/// Export all project sources as `research.bib` into a user-chosen folder
/// (collision-free name, never overwrites). Returns the final path.
pub fn export_bibtex(conn: &Connection, project: &Project, dest_dir: &str) -> AppResult<String> {
    let dest_trimmed = dest_dir.trim();
    if dest_trimmed.is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "export folder is required",
        ));
    }
    let sources = list_research_sources(conn, project)?;
    let bib_sources: Vec<research::BibSource> = sources
        .iter()
        .map(|s| research::BibSource {
            title: s.title.clone(),
            authors: s.authors.clone(),
            year: s.year,
            source_type: s.source_type.clone(),
            url: s.url.clone(),
            doi: s.doi.clone(),
            publisher: s.publisher.clone(),
        })
        .collect();
    let content = research::format_bibtex(&bib_sources);
    let dest = Path::new(dest_trimmed);
    std::fs::create_dir_all(dest).map_err(|e| io_err("create export folder", e))?;
    let mut candidate = dest.join("research.bib");
    let mut n = 2u32;
    while candidate.exists() {
        candidate = dest.join(format!("research {n}.bib"));
        n += 1;
    }
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&candidate)
        .map_err(|e| io_err("write BibTeX export", e))?;
    use std::io::Write;
    file.write_all(content.as_bytes())
        .map_err(|e| io_err("write BibTeX export", e))?;
    Ok(candidate.to_string_lossy().to_string())
}

/// Merge `drop_id` into `keep_id` (same project): tags union onto keep,
/// links re-point (duplicates soft-deleted), drop source soft-deleted.
/// The drop source's reading note survives as a standalone note.
pub fn merge_research_sources(conn: &Connection, keep_id: &str, drop_id: &str) -> AppResult<ResearchSource> {
    if keep_id == drop_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "cannot merge a source into itself",
        ));
    }
    let keep = load_live_source(conn, keep_id)?;
    let drop = load_live_source(conn, drop_id)?;
    if keep.project_id != drop.project_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "cannot merge sources from different projects",
        ));
    }
    // Tags: union onto keep.
    let keep_tags = repositories::list_tags_for_entity(conn, "research_source", keep_id)?;
    let drop_tags = repositories::list_tags_for_entity(conn, "research_source", drop_id)?;
    let union: Vec<String> = keep_tags
        .iter()
        .chain(drop_tags.iter())
        .map(|t| t.name.clone())
        .collect();
    set_entity_tags(conn, "research_source", keep_id, &union)?;

    // Outgoing links of drop: re-point or drop as duplicates.
    let keep_out: HashSet<(String, String, String)> = graph::outgoing(conn, keep_id, "research_source")?
        .into_iter()
        .map(|l| (l.target_type, l.target_id, l.relation))
        .collect();
    for link in graph::outgoing(conn, drop_id, "research_source")? {
        let key = (link.target_type.clone(), link.target_id.clone(), link.relation.clone());
        if keep_out.contains(&key) {
            graph::delete_link(conn, &link.id)?;
        } else {
            repositories::repoint_link_source(conn, &link.id, keep_id)?;
        }
    }
    // Backlinks to drop: re-point or drop as duplicates.
    let keep_back: HashSet<(String, String, String)> = graph::backlinks(conn, keep_id, "research_source")?
        .into_iter()
        .map(|l| (l.source_type, l.source_id, l.relation))
        .collect();
    for link in graph::backlinks(conn, drop_id, "research_source")? {
        let key = (link.source_type.clone(), link.source_id.clone(), link.relation.clone());
        if keep_back.contains(&key) {
            graph::delete_link(conn, &link.id)?;
        } else {
            repositories::repoint_link_target(conn, &link.id, keep_id)?;
        }
    }
    repositories::soft_delete_research_source(conn, drop_id)?;
    load_live_source(conn, keep_id)
}

/// Create a note from caller-assembled Markdown content (synthesis export).
/// The content is validated for size and written as a new note file; an
/// existing file is never overwritten (collision-free path).
pub fn create_note_from_content(
    conn: &Connection,
    project: &Project,
    title: &str,
    content: &str,
) -> AppResult<NoteInfo> {
    let title = research::validate_title(title)?;
    if content.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the note content is too large for the editor ({} bytes, limit {} bytes)",
                content.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let base = research::default_note_path(&title);
    let relative_path = free_note_path(conn, project, &base)?;
    let note = create_note_with_starter(conn, project, &title, &relative_path, content)?;
    info(conn, Path::new(&project.root_path), &note)
}

/// Every live link touching this project's entities (either endpoint),
/// for the knowledge-graph view.
pub fn list_project_links(
    conn: &Connection,
    project: &Project,
) -> AppResult<Vec<crate::core::domain::ArtifactLink>> {
    let mut out = Vec::new();
    for link in graph::list_all_links(conn)? {
        let source_project = entity_project_id(conn, &link.source_type, &link.source_id)?;
        let target_project = entity_project_id(conn, &link.target_type, &link.target_id)?;
        if source_project.as_deref() == Some(&project.id)
            || target_project.as_deref() == Some(&project.id)
        {
            out.push(link);
        }
    }
    Ok(out)
}

// ---------- Reference checks ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DuplicatePathGroup {
    pub relative_path: String,
    pub notes: Vec<NoteInfo>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResearchChecks {
    pub broken_links: Vec<crate::core::domain::ArtifactLink>,
    pub missing_files: Vec<NoteInfo>,
    pub duplicate_paths: Vec<DuplicatePathGroup>,
    pub sources_missing_details: Vec<ResearchSource>,
    pub unlinked_decisions: Vec<Decision>,
    pub orphan_notes: Vec<NoteInfo>,
}

fn entity_project_id(conn: &Connection, entity_type: &str, entity_id: &str) -> AppResult<Option<String>> {
    let found = match entity_type {
        "project" => Some(entity_id.to_string()),
        "note" => repositories::get_note(conn, entity_id)?.map(|n| n.project_id),
        "research_source" => repositories::get_research_source(conn, entity_id)?
            .map(|s| s.project_id),
        "task" => repositories::get_task(conn, entity_id)?.map(|t| t.project_id),
        "milestone" => repositories::get_milestone(conn, entity_id)?.map(|m| m.project_id),
        "decision_log" => repositories::get_decision(conn, entity_id)?.map(|d| d.project_id),
        "container" => repositories::get_container(conn, entity_id)?.map(|c| c.project_id),
        _ => None,
    };
    Ok(found)
}

/// Compute every reference-check group for one project (read-only).
pub fn get_research_checks(conn: &Connection, project: &Project) -> AppResult<ResearchChecks> {
    let root = Path::new(&project.root_path);
    let notes = list_note_infos(conn, project)?;
    let missing_files: Vec<NoteInfo> = notes.iter().filter(|n| !n.exists).cloned().collect();

    let mut by_path: BTreeMap<String, Vec<NoteInfo>> = BTreeMap::new();
    for note in &notes {
        by_path.entry(note.relative_path.clone()).or_default().push(note.clone());
    }
    let duplicate_paths: Vec<DuplicatePathGroup> = by_path
        .into_iter()
        .filter(|(_, group)| group.len() > 1)
        .map(|(relative_path, notes)| DuplicatePathGroup { relative_path, notes })
        .collect();

    let sources = list_research_sources(conn, project)?;
    let sources_missing_details: Vec<ResearchSource> = sources
        .into_iter()
        .filter(|s| {
            s.authors.trim().is_empty()
                || s.year.is_none()
                || (s.url.trim().is_empty() && s.doi.trim().is_empty())
        })
        .collect();

    let mut unlinked_decisions: Vec<Decision> = Vec::new();
    for decision in repositories::list_decisions(conn, &project.id)? {
        let out = graph::outgoing(conn, &decision.id, "decision_log")?;
        let back = graph::backlinks(conn, &decision.id, "decision_log")?;
        if out.is_empty() && back.is_empty() {
            unlinked_decisions.push(decision);
        }
    }

    let mut orphan_notes: Vec<NoteInfo> = Vec::new();
    for note in &notes {
        let out = graph::outgoing(conn, &note.id, "note")?;
        let back = graph::backlinks(conn, &note.id, "note")?;
        let tags = repositories::list_tags_for_entity(conn, "note", &note.id)?;
        if out.is_empty() && back.is_empty() && tags.is_empty() {
            orphan_notes.push(note.clone());
        }
    }

    let mut broken_links = Vec::new();
    for link in graph::broken_links(conn)? {
        let source_project = entity_project_id(conn, &link.source_type, &link.source_id)?;
        let target_project = entity_project_id(conn, &link.target_type, &link.target_id)?;
        if source_project.as_deref() == Some(&project.id)
            || target_project.as_deref() == Some(&project.id)
        {
            broken_links.push(link);
        }
    }
    let _ = root;
    Ok(ResearchChecks {
        broken_links,
        missing_files,
        duplicate_paths,
        sources_missing_details,
        unlinked_decisions,
        orphan_notes,
    })
}

// ---------- Search ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResearchSearchHit {
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub snippet: String,
    pub line: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResearchSearchResult {
    pub hits: Vec<ResearchSearchHit>,
    pub skipped_files: usize,
}

/// Refresh the FTS body index for one project's notes (mtime/size meta
/// check; changed files re-read, missing/unreadable files de-indexed).
/// Returns the number of files skipped during this refresh.
fn refresh_note_index(conn: &Connection, project: &Project) -> AppResult<usize> {
    let root = Path::new(&project.root_path);
    let notes = repositories::list_notes(conn, &project.id)?;
    let mut skipped = 0usize;
    let tx = conn.unchecked_transaction()?;
    for note in &notes {
        let stat = files::stat_under_root(root, &note.relative_path)?;
        let Some(stat) = stat else {
            tx.execute(
                "DELETE FROM research_search_fts WHERE note_id=?1",
                [&note.id],
            )?;
            tx.execute(
                "DELETE FROM research_search_meta WHERE note_id=?1",
                [&note.id],
            )?;
            skipped += 1;
            continue;
        };
        let meta: Option<(i64, i64)> = tx
            .query_row(
                "SELECT mtime,size_bytes FROM research_search_meta WHERE note_id=?1",
                [&note.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if let Some((mtime, size)) = meta {
            if mtime == stat.mtime && size == stat.size_bytes {
                // Unchanged body; keep the indexed title current.
                let current_title: Option<String> = tx
                    .query_row(
                        "SELECT title FROM research_search_fts WHERE note_id=?1 LIMIT 1",
                        [&note.id],
                        |r| r.get(0),
                    )
                    .ok();
                if current_title.as_deref() != Some(note.title.as_str()) {
                    tx.execute(
                        "UPDATE research_search_fts SET title=?1 WHERE note_id=?2",
                        rusqlite::params![note.title, note.id],
                    )?;
                }
                continue;
            }
        }
        match files::read_text_file(root, &note.relative_path) {
            Ok((content, read_stat)) => {
                tx.execute(
                    "DELETE FROM research_search_fts WHERE note_id=?1",
                    [&note.id],
                )?;
                tx.execute(
                    "INSERT INTO research_search_fts(note_id,title,body) VALUES(?1,?2,?3)",
                    rusqlite::params![note.id, note.title, content],
                )?;
                tx.execute(
                    "INSERT INTO research_search_meta(note_id,mtime,size_bytes,indexed_at) VALUES(?1,?2,?3,?4) \
                     ON CONFLICT(note_id) DO UPDATE SET mtime=excluded.mtime, size_bytes=excluded.size_bytes, indexed_at=excluded.indexed_at",
                    rusqlite::params![note.id, read_stat.mtime, read_stat.size_bytes, now_ms()],
                )?;
            }
            Err(_) => {
                tx.execute(
                    "DELETE FROM research_search_fts WHERE note_id=?1",
                    [&note.id],
                )?;
                tx.execute(
                    "DELETE FROM research_search_meta WHERE note_id=?1",
                    [&note.id],
                )?;
                skipped += 1;
            }
        }
    }
    tx.commit()?;
    Ok(skipped)
}

/// Search over this project's note bodies (FTS5 index refreshed by
/// mtime/size on every query) plus source metadata (literal tokens).
/// Files that cannot be read as editor text are skipped and counted.
pub fn search_research(
    conn: &Connection,
    project: &Project,
    query: &str,
) -> AppResult<ResearchSearchResult> {
    let tokens = research::search_tokens(query);
    if tokens.is_empty() {
        return Ok(ResearchSearchResult { hits: Vec::new(), skipped_files: 0 });
    }
    let root = Path::new(&project.root_path);
    let skipped_files = refresh_note_index(conn, project)?;
    let mut hits: Vec<ResearchSearchHit> = Vec::new();
    let match_expr = tokens
        .iter()
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let mut stmt = conn.prepare(
        "SELECT note_id FROM research_search_fts \
         WHERE research_search_fts MATCH ?1 \
         ORDER BY bm25(research_search_fts) ASC, note_id LIMIT 100",
    )?;
    let note_ids: Vec<String> = stmt
        .query_map([&match_expr], |r| r.get::<_, String>(0))?
        .filter_map(|row| row.ok())
        .collect();
    drop(stmt);
    for note_id in note_ids {
        let Some(note) = repositories::get_note(conn, &note_id)?
            .filter(|n| n.deleted_at.is_none() && n.project_id == project.id)
        else {
            continue;
        };
        let (snippet, line) = match files::read_text_file(root, &note.relative_path) {
            Ok((content, _)) => match research::find_matches(&content, query, 1).into_iter().next() {
                Some(m) => (m.snippet, Some(m.line)),
                // Title-only hit: no body line to point at.
                None => (note.title.clone(), None),
            },
            Err(_) => (note.title.clone(), None),
        };
        hits.push(ResearchSearchHit {
            entity_type: "note".to_string(),
            entity_id: note.id.clone(),
            title: note.title.clone(),
            snippet,
            line,
        });
    }
    for source in list_research_sources(conn, project)? {
        let haystack = format!(
            "{} {} {} {} {} {}",
            source.title, source.authors, source.source_type, source.url, source.doi,
            source.publisher
        );
        if research::contains_all_tokens(&haystack, &tokens) {
            hits.push(ResearchSearchHit {
                entity_type: "research_source".to_string(),
                entity_id: source.id.clone(),
                title: source.title.clone(),
                snippet: source.title.clone(),
                line: None,
            });
        }
    }
    hits.truncate(100);
    Ok(ResearchSearchResult { hits, skipped_files })
}

// ---------- Folder import (U6) ----------

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FolderImportReport {
    pub imported: usize,
    pub skipped_existing: usize,
    pub skipped_invalid: usize,
    pub paths: Vec<String>,
}

fn collect_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) -> AppResult<()> {
    let mut entries: Vec<std::fs::DirEntry> = std::fs::read_dir(dir)
        .map_err(|e| io_err("read import folder", e))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| io_err("read import folder", e))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let file_type = entry
            .file_type()
            .map_err(|e| io_err("stat import entry", e))?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_markdown_files(&entry.path(), out)?;
        } else if file_type.is_file()
            && entry
                .path()
                .extension()
                .map(|x| x.to_string_lossy().to_lowercase() == "md")
                .unwrap_or(false)
        {
            out.push(entry.path());
        }
        if out.len() > 1000 {
            return Err(AppError::new(
                ErrorKind::Validation,
                "the folder contains more than 1000 Markdown files; import a smaller folder",
            ));
        }
    }
    Ok(())
}

/// Adopt `.md` files from a user-chosen folder as notes under `notes/`
/// (or `dest_folder`). Existing destination paths are never overwritten;
/// oversize/non-UTF-8 files are skipped and counted. Titles come from the
/// first `# Heading`, falling back to the file name.
pub fn import_notes_from_folder(
    conn: &Connection,
    project: &Project,
    source_dir: &str,
    dest_folder: &str,
) -> AppResult<FolderImportReport> {
    let root = Path::new(&project.root_path);
    files::validate_project_root(root)?;
    let source = Path::new(source_dir.trim());
    if !source.is_dir() {
        return Err(AppError::new(
            ErrorKind::NotFound,
            format!("import folder is not an existing folder: {source_dir}"),
        ));
    }
    let dest_base = dest_folder.trim().trim_matches('/');
    let dest_base = if dest_base.is_empty() {
        research::NOTES_FOLDER.to_string()
    } else {
        crate::core::domain::validate_relative_path(dest_base)?;
        dest_base.to_string()
    };
    let mut collected = Vec::new();
    collect_markdown_files(source, &mut collected)?;
    let existing: HashSet<String> = repositories::list_notes(conn, &project.id)?
        .into_iter()
        .map(|n| n.relative_path)
        .collect();
    let mut report = FolderImportReport {
        imported: 0,
        skipped_existing: 0,
        skipped_invalid: 0,
        paths: Vec::new(),
    };
    for path in collected {
        let Ok(rel) = path.strip_prefix(source) else {
            report.skipped_invalid += 1;
            continue;
        };
        let rel_posix = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/");
        let dest_rel = format!("{dest_base}/{rel_posix}");
        if existing.contains(&dest_rel) || root.join(&dest_rel).exists() {
            report.skipped_existing += 1;
            continue;
        }
        let meta = std::fs::metadata(&path).map_err(|e| io_err("stat import file", e))?;
        if meta.len() > files::MAX_TEXT_FILE_BYTES as u64 {
            report.skipped_invalid += 1;
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            report.skipped_invalid += 1;
            continue;
        };
        let Ok(content) = String::from_utf8(bytes) else {
            report.skipped_invalid += 1;
            continue;
        };
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled".to_string());
        let heading_title = content
            .lines()
            .find_map(|line| {
                let trimmed = line.trim();
                trimmed
                    .strip_prefix("# ")
                    .map(|t| t.trim().trim_end_matches('#').trim().to_string())
                    .filter(|t| !t.is_empty())
            })
            .unwrap_or_else(|| stem.clone());
        let title = research::validate_title(&heading_title)
            .or_else(|_| research::validate_title(&stem))
            .unwrap_or_else(|_| "untitled".to_string());
        match create_note_with_starter(conn, project, &title, &dest_rel, &content) {
            Ok(_) => {
                report.imported += 1;
                report.paths.push(dest_rel);
            }
            Err(err) if err.kind == ErrorKind::Conflict => report.skipped_existing += 1,
            Err(_) => report.skipped_invalid += 1,
        }
    }
    Ok(report)
}

// ---------- Drafts (per note + window, under app data) ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NoteDraft {
    pub note_id: String,
    pub window_label: String,
    pub content: String,
    pub base_mtime: Option<i64>,
    pub base_size: Option<i64>,
    pub saved_at: i64,
}

fn draft_dir(app_data: &Path, note_id: &str) -> AppResult<PathBuf> {
    let note_id = research::validate_path_segment(note_id, "note id")?;
    Ok(app_data.join("editor").join("drafts").join(note_id))
}

fn stamp_nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// Save one window's draft for a note. Drafts never touch project files.
pub fn save_note_draft(
    app_data: &Path,
    conn: &Connection,
    note_id: &str,
    window_label: &str,
    content: &str,
    base_mtime: Option<i64>,
    base_size: Option<i64>,
) -> AppResult<NoteDraft> {
    load_live_note(conn, note_id)?;
    if content.len() > files::MAX_TEXT_FILE_BYTES {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "the draft is too large for the editor ({} bytes, limit {} bytes)",
                content.len(),
                files::MAX_TEXT_FILE_BYTES
            ),
        ));
    }
    let window = research::validate_path_segment(window_label, "window label")?;
    let dir = draft_dir(app_data, note_id)?;
    std::fs::create_dir_all(&dir).map_err(|e| io_err("create draft folder", e))?;
    let draft = NoteDraft {
        note_id: note_id.to_string(),
        window_label: window.clone(),
        content: content.to_string(),
        base_mtime,
        base_size,
        saved_at: now_ms(),
    };
    let body = serde_json::to_string_pretty(&draft)?;
    let tmp_path = dir.join(format!(".{window}.json.ngw-tmp-{}-{}", std::process::id(), stamp_nanos()));
    std::fs::write(&tmp_path, body).map_err(|e| io_err("write draft", e))?;
    if let Err(e) = std::fs::rename(&tmp_path, dir.join(format!("{window}.json"))) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(io_err("finalise draft", e));
    }
    Ok(draft)
}

/// All drafts for a note (newest first). Corrupt draft files are skipped.
pub fn list_note_drafts(app_data: &Path, conn: &Connection, note_id: &str) -> AppResult<Vec<NoteDraft>> {
    load_live_note(conn, note_id)?;
    let dir = draft_dir(app_data, note_id)?;
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    for entry in std::fs::read_dir(&dir).map_err(|e| io_err("read draft folder", e))? {
        let path = entry.map_err(|e| io_err("read draft folder", e))?.path();
        let plain = path
            .file_name()
            .map(|n| !n.to_string_lossy().starts_with('.'))
            .unwrap_or(false);
        if !plain || path.extension().map(|x| x != "json").unwrap_or(true) {
            continue;
        }
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(draft) = serde_json::from_str::<NoteDraft>(&raw) {
                out.push(draft);
            }
        }
    }
    out.sort_by(|a, b| b.saved_at.cmp(&a.saved_at).then_with(|| a.window_label.cmp(&b.window_label)));
    Ok(out)
}

/// Discard one window's draft. A missing draft is not an error.
pub fn discard_note_draft(app_data: &Path, note_id: &str, window_label: &str) -> AppResult<()> {
    let window = research::validate_path_segment(window_label, "window label")?;
    let dir = draft_dir(app_data, note_id)?;
    let path = dir.join(format!("{window}.json"));
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(io_err("discard draft", e)),
    }
}
