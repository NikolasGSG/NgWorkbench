//! Repositories (P-02): SQL access for domain entities in the local
//! authoritative cache (relocalized by D-038; formerly cache writes that
//! enqueued sync ops for a remote host — that machinery is removed).

use std::collections::HashMap;

use rusqlite::{params, Connection, Row};

use crate::core::domain::{
    new_id, now_ms, Container, ContainerActivity, Decision, FileRef, Milestone, Note, Phase, Project,
    RecurrenceFreq, ResearchSavedView, ResearchSource, SavedView, Tag, Task, TaskDependency,
    TaskStatus, TimeEntry,
};
use crate::error::{AppError, AppResult, ErrorKind};

// ---------- Project ----------

fn map_project(row: &Row<'_>) -> rusqlite::Result<Project> {
    Ok(Project {
        id: row.get("id")?,
        name: row.get("name")?,
        root_path: row.get("root_path")?,
        description: row.get("description")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const PROJECT_COLS: &str =
    "id,name,root_path,description,position,created_at,updated_at,deleted_at,revision";

fn insert_project(conn: &Connection, p: &Project, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO project({PROJECT_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)"
        ),
        params![
            p.id, p.name, p.root_path, p.description, p.position,
            p.created_at, p.updated_at, p.deleted_at, p.revision
        ],
    )?;
    Ok(())
}

pub fn create_project(conn: &Connection, p: &Project) -> AppResult<()> {
    p.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_project(&tx, p, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_project(conn: &Connection, p: &Project) -> AppResult<()> {
    insert_project(conn, p, true)
}

pub fn get_project(conn: &Connection, id: &str) -> AppResult<Option<Project>> {
    let mut stmt = conn.prepare("SELECT * FROM project WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_project)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_projects(conn: &Connection) -> AppResult<Vec<Project>> {
    let mut stmt =
        conn.prepare("SELECT * FROM project WHERE deleted_at IS NULL ORDER BY position, created_at")?;
    let rows = stmt.query_map([], map_project)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_project(conn: &Connection, id: &str) -> AppResult<()> {
    get_project(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE project SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Container (Stage B) ----------

fn map_container(row: &Row<'_>) -> rusqlite::Result<Container> {
    Ok(Container {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        kind: row.get("kind")?,
        title: row.get("title")?,
        relative_path: row.get("relative_path")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

pub fn create_container(conn: &Connection, c: &Container) -> AppResult<()> {
    c.validate()?;
    conn.execute(
        "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,deleted_at,revision)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            c.id,
            c.project_id,
            c.kind,
            c.title,
            c.relative_path,
            c.created_at,
            c.updated_at,
            c.deleted_at,
            c.revision
        ],
    )?;
    Ok(())
}

pub fn get_container(conn: &Connection, id: &str) -> AppResult<Option<Container>> {
    let mut stmt = conn.prepare("SELECT * FROM container WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_container)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

/// Committed revision for every container row (including soft-deleted ones),
/// keyed by container id. Used by pruning to skip uncommitted snapshots.
pub fn container_revisions(conn: &Connection) -> AppResult<HashMap<String, i64>> {
    let mut stmt = conn.prepare("SELECT id, revision FROM container")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, revision) = row?;
        out.insert(id, revision);
    }
    Ok(out)
}

pub fn list_containers(conn: &Connection, project_id: &str) -> AppResult<Vec<Container>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM container WHERE project_id=?1 AND deleted_at IS NULL ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([project_id], map_container)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Soft-delete a container row. Callers that need NotFound on a missing or
/// already-deleted row go through the Create studio service.
pub fn soft_delete_container(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE container SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    Ok(())
}

/// Bump a live container's updated_at and revision after its file was rewritten.
pub fn touch_container(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE container SET updated_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    Ok(())
}

/// Every soft-deleted container row (newest deletion first), optionally
/// limited to one project. Used by the Create Trash view.
pub fn list_trashed_containers(
    conn: &Connection,
    project_id: Option<&str>,
) -> AppResult<Vec<Container>> {
    let mut out = Vec::new();
    match project_id {
        Some(pid) => {
            let mut stmt = conn.prepare(
                "SELECT * FROM container WHERE deleted_at IS NOT NULL AND project_id=?1 ORDER BY deleted_at DESC, id",
            )?;
            let rows = stmt.query_map([pid], map_container)?;
            for r in rows {
                out.push(r?);
            }
        }
        None => {
            let mut stmt = conn.prepare(
                "SELECT * FROM container WHERE deleted_at IS NOT NULL ORDER BY deleted_at DESC, id",
            )?;
            let rows = stmt.query_map([], map_container)?;
            for r in rows {
                out.push(r?);
            }
        }
    }
    Ok(out)
}

/// Update a live container's title and relative path (rename) inside the
/// caller's transaction.
pub fn update_container_rename_in(
    conn: &Connection,
    id: &str,
    title: &str,
    relative_path: &str,
) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE container SET title=?1, relative_path=?2, updated_at=?3, revision=revision+1 WHERE id=?4 AND deleted_at IS NULL",
        params![title, relative_path, now, id],
    )?;
    Ok(())
}

/// Move a live container row to another project and path inside the caller's
/// transaction.
pub fn move_container_row_in(
    conn: &Connection,
    id: &str,
    project_id: &str,
    relative_path: &str,
) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE container SET project_id=?1, relative_path=?2, updated_at=?3, revision=revision+1 WHERE id=?4 AND deleted_at IS NULL",
        params![project_id, relative_path, now, id],
    )?;
    Ok(())
}

/// Clear `deleted_at` and set the restored path for a trashed container row
/// inside the caller's transaction.
pub fn restore_container_row_in(
    conn: &Connection,
    id: &str,
    relative_path: &str,
) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE container SET deleted_at=NULL, relative_path=?1, updated_at=?2, revision=revision+1 WHERE id=?3 AND deleted_at IS NOT NULL",
        params![relative_path, now, id],
    )?;
    Ok(())
}

// ---------- Task ----------

fn map_task(row: &Row<'_>) -> rusqlite::Result<Task> {
    Ok(Task {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        parent_task_id: row.get("parent_task_id")?,
        title: row.get("title")?,
        status: crate::core::domain::TaskStatus::parse(&row.get::<_, String>("status")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        priority: crate::core::domain::Priority::parse(&row.get::<_, String>("priority")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        estimate_minutes: row.get("estimate_minutes")?,
        position: row.get("position")?,
        start_date: row.get("start_date")?,
        due_date: row.get("due_date")?,
        recurrence_freq: match row.get::<_, Option<String>>("recurrence_freq")? {
            Some(s) => Some(
                RecurrenceFreq::parse(&s)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
            ),
            None => None,
        },
        recurrence_interval: row.get("recurrence_interval")?,
        recurrence_until: row.get("recurrence_until")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const TASK_COLS: &str = "id,project_id,parent_task_id,title,status,priority,estimate_minutes,position,start_date,due_date,recurrence_freq,recurrence_interval,recurrence_until,created_at,updated_at,deleted_at,revision";

/// Row insert shared with the `automation` service, which owns its own
/// transaction so task writes and rule side effects commit together.
pub(crate) fn insert_task(conn: &Connection, t: &Task, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!("{verb} INTO task({TASK_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)"),
        params![
            t.id, t.project_id, t.parent_task_id, t.title, t.status.as_str(),
            t.priority.as_str(), t.estimate_minutes, t.position, t.start_date,
            t.due_date, t.recurrence_freq.map(|f| f.as_str()), t.recurrence_interval,
            t.recurrence_until, t.created_at, t.updated_at, t.deleted_at, t.revision
        ],
    )?;
    Ok(())
}

pub fn create_task(conn: &Connection, t: &Task) -> AppResult<()> {
    t.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_task(&tx, t, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_task(conn: &Connection, t: &Task) -> AppResult<()> {
    insert_task(conn, t, true)
}

pub fn get_task(conn: &Connection, id: &str) -> AppResult<Option<Task>> {
    let mut stmt = conn.prepare("SELECT * FROM task WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_task)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_tasks(conn: &Connection, project_id: &str) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM task WHERE project_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_task)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_all_tasks(conn: &Connection) -> AppResult<Vec<Task>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM task WHERE deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map([], map_task)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Raw status write without its own transaction, so the `automation` service
/// can combine a transition with its rule side effects atomically.
pub(crate) fn write_task_status(
    conn: &Connection,
    id: &str,
    status: TaskStatus,
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE task SET status=?1, updated_at=?2, revision=revision+1 WHERE id=?3",
        params![status.as_str(), now, id],
    )?;
    Ok(())
}

pub fn set_task_status(
    conn: &Connection,
    id: &str,
    status: TaskStatus,
) -> AppResult<Task> {
    get_task(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    write_task_status(&tx, id, status, now)?;
    let after = get_task(&tx, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    tx.commit()?;
    Ok(after)
}

/// Sets or clears a task's due date (Stage A: weekly planner). Returns the
/// updated task; a missing or soft-deleted task is `NotFound`.
pub fn set_task_due_date(
    conn: &Connection,
    id: &str,
    due_date: Option<i64>,
) -> AppResult<Task> {
    get_task(conn, id)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE task SET due_date=?1, updated_at=?2, revision=revision+1 WHERE id=?3",
        params![due_date, now, id],
    )?;
    let after = get_task(&tx, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    tx.commit()?;
    Ok(after)
}

/// Writes a task's repeat rule (Stage A). `freq = None` clears the rule; the
/// stored interval/until must then be the empty defaults (1 / None), which the
/// command ensures and `Task::validate` enforces.
pub fn set_task_recurrence(
    conn: &Connection,
    id: &str,
    freq: Option<RecurrenceFreq>,
    interval: i64,
    until: Option<i64>,
) -> AppResult<Task> {
    let before = get_task(conn, id)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    let mut changed = before.clone();
    changed.recurrence_freq = freq;
    changed.recurrence_interval = interval;
    changed.recurrence_until = until;
    changed.validate()?;
    changed.updated_at = now_ms();
    changed.revision += 1;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE task SET recurrence_freq=?1, recurrence_interval=?2, recurrence_until=?3, updated_at=?4, revision=?5 WHERE id=?6",
        params![
            changed.recurrence_freq.map(|f| f.as_str()),
            changed.recurrence_interval,
            changed.recurrence_until,
            changed.updated_at,
            changed.revision,
            id
        ],
    )?;
    tx.commit()?;
    get_task(conn, id)?.ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))
}

// ---------- Note ----------

fn map_note(row: &Row<'_>) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        title: row.get("title")?,
        relative_path: row.get("relative_path")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const NOTE_COLS: &str = "id,project_id,title,relative_path,created_at,updated_at,deleted_at,revision";

fn insert_note(conn: &Connection, n: &Note, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!("{verb} INTO note({NOTE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"),
        params![
            n.id, n.project_id, n.title, n.relative_path,
            n.created_at, n.updated_at, n.deleted_at, n.revision
        ],
    )?;
    Ok(())
}

pub fn create_note(conn: &Connection, n: &Note) -> AppResult<()> {
    n.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_note(&tx, n, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_note(conn: &Connection, n: &Note) -> AppResult<()> {
    insert_note(conn, n, true)
}

pub fn get_note(conn: &Connection, id: &str) -> AppResult<Option<Note>> {
    let mut stmt = conn.prepare("SELECT * FROM note WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_note)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_notes(conn: &Connection, project_id: &str) -> AppResult<Vec<Note>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM note WHERE project_id=?1 AND deleted_at IS NULL ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([project_id], map_note)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Next gap-ordered position for project/task lists (D-030: steps of 1024).
pub fn next_position(conn: &Connection, entity_type: &str) -> AppResult<i64> {
    let table = match entity_type {
        "project" => "project",
        "task" => "task",
        "milestone" => "milestone",
        "phase" => "phase",
        "rule" => "rule",
        _ => {
            return Err(AppError::new(
                ErrorKind::Validation,
                format!("no position ordering for entity type: {entity_type}"),
            ))
        }
    };
    let max: Option<i64> = conn.query_row(
        &format!("SELECT MAX(position) FROM {table}"),
        [],
        |r| r.get(0),
    )?;
    Ok(match max {
        Some(m) => m + 1024,
        None => 0,
    })
}

// ---------- Project relocation + deleted-project restore (Phase 5, D-034) ----------

pub fn update_project_root(conn: &Connection, id: &str, new_root: &str) -> AppResult<Project> {
    let before = get_project(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    let mut changed = before.clone();
    changed.root_path = new_root.to_string();
    changed.validate()?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE project SET root_path=?1, updated_at=?2, revision=revision+1 WHERE id=?3",
        params![new_root, now, id],
    )?;
    let after = get_project(&tx, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    tx.commit()?;
    Ok(after)
}

pub fn list_deleted_projects(conn: &Connection) -> AppResult<Vec<Project>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM project WHERE deleted_at IS NOT NULL ORDER BY updated_at DESC, id",
    )?;
    let rows = stmt.query_map([], map_project)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn restore_project(conn: &Connection, id: &str) -> AppResult<()> {
    let before = get_project(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    if before.deleted_at.is_none() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "project is not deleted",
        ));
    }
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE project SET deleted_at=NULL, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- File references (Phase 5) ----------

fn map_file_ref(row: &Row<'_>) -> rusqlite::Result<FileRef> {
    Ok(FileRef {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        relative_path: row.get("relative_path")?,
        name: row.get("name")?,
        size_bytes: row.get("size_bytes")?,
        mtime: row.get("mtime")?,
        content_hash: row.get("content_hash")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const FILE_REF_COLS: &str =
    "id,project_id,relative_path,name,size_bytes,mtime,content_hash,created_at,updated_at,deleted_at,revision";

pub fn create_file_ref(conn: &Connection, f: &FileRef) -> AppResult<()> {
    f.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("INSERT INTO file_ref({FILE_REF_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"),
        params![
            f.id, f.project_id, f.relative_path, f.name, f.size_bytes, f.mtime,
            f.content_hash, f.created_at, f.updated_at, f.deleted_at, f.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_file_ref(conn: &Connection, f: &FileRef) -> AppResult<()> {
    conn.execute(
        &format!("INSERT OR REPLACE INTO file_ref({FILE_REF_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"),
        params![
            f.id, f.project_id, f.relative_path, f.name, f.size_bytes, f.mtime,
            f.content_hash, f.created_at, f.updated_at, f.deleted_at, f.revision
        ],
    )?;
    Ok(())
}

pub fn get_file_ref(conn: &Connection, id: &str) -> AppResult<Option<FileRef>> {
    let mut stmt = conn.prepare("SELECT * FROM file_ref WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_file_ref)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_file_refs(conn: &Connection, project_id: &str) -> AppResult<Vec<FileRef>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM file_ref WHERE project_id=?1 AND deleted_at IS NULL ORDER BY relative_path",
    )?;
    let rows = stmt.query_map([project_id], map_file_ref)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn touch_file_ref(
    conn: &Connection,
    id: &str,
    size_bytes: i64,
    mtime: i64,
) -> AppResult<()> {
    get_file_ref(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "file_ref not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE file_ref SET size_bytes=?1, mtime=?2, updated_at=?3, revision=revision+1 WHERE id=?4",
        params![size_bytes, mtime, now, id],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn soft_delete_file_ref(conn: &Connection, id: &str) -> AppResult<()> {
    get_file_ref(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "file_ref not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE file_ref SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Milestone (Stage A) ----------

fn map_milestone(row: &Row<'_>) -> rusqlite::Result<Milestone> {
    Ok(Milestone {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        phase_id: row.get("phase_id")?,
        name: row.get("name")?,
        due_date: row.get("due_date")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const MILESTONE_COLS: &str =
    "id,project_id,phase_id,name,due_date,position,created_at,updated_at,deleted_at,revision";

fn insert_milestone(conn: &Connection, m: &Milestone, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO milestone({MILESTONE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)"
        ),
        params![
            m.id, m.project_id, m.phase_id, m.name, m.due_date, m.position,
            m.created_at, m.updated_at, m.deleted_at, m.revision
        ],
    )?;
    Ok(())
}

pub fn create_milestone(conn: &Connection, m: &Milestone) -> AppResult<()> {
    m.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_milestone(&tx, m, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_milestone(conn: &Connection, m: &Milestone) -> AppResult<()> {
    insert_milestone(conn, m, true)
}

pub fn get_milestone(conn: &Connection, id: &str) -> AppResult<Option<Milestone>> {
    let mut stmt = conn.prepare("SELECT * FROM milestone WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_milestone)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_milestones(conn: &Connection, project_id: &str) -> AppResult<Vec<Milestone>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM milestone WHERE project_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_milestone)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_milestone(conn: &Connection, id: &str) -> AppResult<()> {
    get_milestone(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "milestone not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE milestone SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Phase (Stage A) ----------

fn map_phase(row: &Row<'_>) -> rusqlite::Result<Phase> {
    Ok(Phase {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        name: row.get("name")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const PHASE_COLS: &str = "id,project_id,name,position,created_at,updated_at,deleted_at,revision";

fn insert_phase(conn: &Connection, p: &Phase, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!("{verb} INTO phase({PHASE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"),
        params![
            p.id, p.project_id, p.name, p.position,
            p.created_at, p.updated_at, p.deleted_at, p.revision
        ],
    )?;
    Ok(())
}

pub fn create_phase(conn: &Connection, p: &Phase) -> AppResult<()> {
    p.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_phase(&tx, p, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_phase(conn: &Connection, p: &Phase) -> AppResult<()> {
    insert_phase(conn, p, true)
}

pub fn get_phase(conn: &Connection, id: &str) -> AppResult<Option<Phase>> {
    let mut stmt = conn.prepare("SELECT * FROM phase WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_phase)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_phases(conn: &Connection, project_id: &str) -> AppResult<Vec<Phase>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM phase WHERE project_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_phase)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_phase(conn: &Connection, id: &str) -> AppResult<()> {
    get_phase(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "phase not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE phase SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Task dependency (Stage A) ----------

fn map_task_dependency(row: &Row<'_>) -> rusqlite::Result<TaskDependency> {
    Ok(TaskDependency {
        id: row.get("id")?,
        task_id: row.get("task_id")?,
        depends_on_task_id: row.get("depends_on_task_id")?,
        kind: row.get("kind")?,
        created_at: row.get("created_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const TASK_DEPENDENCY_COLS: &str =
    "id,task_id,depends_on_task_id,kind,created_at,deleted_at,revision";

fn insert_task_dependency(
    conn: &Connection,
    d: &TaskDependency,
    replace: bool,
) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO task_dependency({TASK_DEPENDENCY_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7)"
        ),
        params![
            d.id, d.task_id, d.depends_on_task_id, d.kind,
            d.created_at, d.deleted_at, d.revision
        ],
    )?;
    Ok(())
}

pub fn create_task_dependency(conn: &Connection, d: &TaskDependency) -> AppResult<()> {
    d.validate()?;
    // Refuse a self-dependency even if validation is bypassed (defensive).
    if d.task_id == d.depends_on_task_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "a task cannot depend on itself",
        ));
    }
    let tx = conn.unchecked_transaction()?;
    insert_task_dependency(&tx, d, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_task_dependency(conn: &Connection, d: &TaskDependency) -> AppResult<()> {
    insert_task_dependency(conn, d, true)
}

pub fn get_task_dependency(conn: &Connection, id: &str) -> AppResult<Option<TaskDependency>> {
    let mut stmt = conn.prepare("SELECT * FROM task_dependency WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_task_dependency)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_task_dependencies(
    conn: &Connection,
    task_id: &str,
) -> AppResult<Vec<TaskDependency>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM task_dependency WHERE task_id=?1 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map([task_id], map_task_dependency)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Active dependencies of every live task in a project, in one query
/// (portfolio health uses this instead of one query per task).
pub fn list_project_dependencies(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<TaskDependency>> {
    let mut stmt = conn.prepare(
        "SELECT d.* FROM task_dependency d JOIN task t ON t.id = d.task_id
         WHERE t.project_id=?1 AND t.deleted_at IS NULL AND d.deleted_at IS NULL
         ORDER BY d.created_at, d.id",
    )?;
    let rows = stmt.query_map([project_id], map_task_dependency)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_dependents(
    conn: &Connection,
    depends_on_task_id: &str,
) -> AppResult<Vec<TaskDependency>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM task_dependency WHERE depends_on_task_id=?1 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map([depends_on_task_id], map_task_dependency)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn delete_task_dependency(conn: &Connection, id: &str) -> AppResult<()> {
    get_task_dependency(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task dependency not found"))?;
    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM task_dependency WHERE id=?1", params![id])?;
    tx.commit()?;
    Ok(())
}

// ---------- Time entry (Stage A) ----------

fn map_time_entry(row: &Row<'_>) -> rusqlite::Result<TimeEntry> {
    Ok(TimeEntry {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        task_id: row.get("task_id")?,
        start_ts: row.get("start_ts")?,
        end_ts: row.get("end_ts")?,
        comment: row.get("comment")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const TIME_ENTRY_COLS: &str =
    "id,project_id,task_id,start_ts,end_ts,comment,created_at,updated_at,deleted_at,revision";

fn insert_time_entry(conn: &Connection, e: &TimeEntry, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO time_entry({TIME_ENTRY_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)"
        ),
        params![
            e.id, e.project_id, e.task_id, e.start_ts, e.end_ts, e.comment,
            e.created_at, e.updated_at, e.deleted_at, e.revision
        ],
    )?;
    Ok(())
}

pub fn create_time_entry(conn: &Connection, e: &TimeEntry) -> AppResult<()> {
    e.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_time_entry(&tx, e, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_time_entry(conn: &Connection, e: &TimeEntry) -> AppResult<()> {
    insert_time_entry(conn, e, true)
}

pub fn get_time_entry(conn: &Connection, id: &str) -> AppResult<Option<TimeEntry>> {
    let mut stmt = conn.prepare("SELECT * FROM time_entry WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_time_entry)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_time_entries(conn: &Connection, project_id: &str) -> AppResult<Vec<TimeEntry>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM time_entry WHERE project_id=?1 AND deleted_at IS NULL ORDER BY start_ts DESC, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_time_entry)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn list_time_entries_for_task(
    conn: &Connection,
    task_id: &str,
) -> AppResult<Vec<TimeEntry>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM time_entry WHERE task_id=?1 AND deleted_at IS NULL ORDER BY start_ts DESC, created_at",
    )?;
    let rows = stmt.query_map([task_id], map_time_entry)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn stop_time_entry(conn: &Connection, id: &str) -> AppResult<TimeEntry> {
    let entry = get_time_entry(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "time entry not found"))?;
    if entry.end_ts.is_some() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "time entry is already stopped",
        ));
    }
    let stopped = entry.stop();
    let tx = conn.unchecked_transaction()?;
    insert_time_entry(&tx, &stopped, true)?;
    tx.commit()?;
    Ok(stopped)
}

// ---------- Decision log (Stage A) ----------

fn map_decision(row: &Row<'_>) -> rusqlite::Result<Decision> {
    Ok(Decision {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        title: row.get("title")?,
        body: row.get("body")?,
        decided_at: row.get("decided_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const DECISION_COLS: &str =
    "id,project_id,title,body,decided_at,created_at,updated_at,deleted_at,revision";

fn insert_decision(conn: &Connection, d: &Decision, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO decision_log({DECISION_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)"
        ),
        params![
            d.id, d.project_id, d.title, d.body, d.decided_at,
            d.created_at, d.updated_at, d.deleted_at, d.revision
        ],
    )?;
    Ok(())
}

pub fn create_decision(conn: &Connection, d: &Decision) -> AppResult<()> {
    d.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_decision(&tx, d, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_decision(conn: &Connection, d: &Decision) -> AppResult<()> {
    insert_decision(conn, d, true)
}

pub fn get_decision(conn: &Connection, id: &str) -> AppResult<Option<Decision>> {
    let mut stmt = conn.prepare("SELECT * FROM decision_log WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_decision)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_decisions(conn: &Connection, project_id: &str) -> AppResult<Vec<Decision>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM decision_log WHERE project_id=?1 AND deleted_at IS NULL ORDER BY decided_at DESC, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_decision)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

// ---------- Saved views (Stage A) ----------

fn map_saved_view(row: &Row<'_>) -> rusqlite::Result<SavedView> {
    Ok(SavedView {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        name: row.get("name")?,
        filter_json: row.get("filter_json")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const SAVED_VIEW_COLS: &str =
    "id,project_id,name,filter_json,position,created_at,updated_at,deleted_at,revision";

fn insert_saved_view(conn: &Connection, v: &SavedView, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO saved_view({SAVED_VIEW_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)"
        ),
        params![
            v.id, v.project_id, v.name, v.filter_json, v.position,
            v.created_at, v.updated_at, v.deleted_at, v.revision
        ],
    )?;
    Ok(())
}

pub fn create_saved_view(conn: &Connection, v: &SavedView) -> AppResult<()> {
    v.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_saved_view(&tx, v, false)?;
    tx.commit()?;
    Ok(())
}

pub fn upsert_saved_view(conn: &Connection, v: &SavedView) -> AppResult<()> {
    insert_saved_view(conn, v, true)
}

pub fn get_saved_view(conn: &Connection, id: &str) -> AppResult<Option<SavedView>> {
    let mut stmt = conn.prepare("SELECT * FROM saved_view WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_saved_view)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_saved_views(conn: &Connection, project_id: &str) -> AppResult<Vec<SavedView>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM saved_view WHERE project_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_saved_view)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_saved_view(conn: &Connection, id: &str) -> AppResult<()> {
    get_saved_view(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "saved view not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE saved_view SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Research studio: note updates ----------

/// Bump a live note's updated_at and revision after its file was rewritten.
pub fn touch_note(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE note SET updated_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    Ok(())
}

/// Rename a note's title (row only; the file is untouched).
pub fn update_note_title(conn: &Connection, id: &str, title: &str) -> AppResult<Note> {
    let title = crate::core::research::validate_title(title)?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE note SET title=?1, updated_at=?2, revision=revision+1 WHERE id=?3 AND deleted_at IS NULL",
        params![title, now, id],
    )?;
    tx.commit()?;
    get_note(conn, id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))
}

/// Move a note's file reference to a new relative path (same folder rename).
pub fn update_note_path(conn: &Connection, id: &str, relative_path: &str) -> AppResult<Note> {
    crate::core::domain::validate_relative_path(relative_path)?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE note SET relative_path=?1, updated_at=?2, revision=revision+1 WHERE id=?3 AND deleted_at IS NULL",
        params![relative_path, now, id],
    )?;
    tx.commit()?;
    get_note(conn, id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "note not found"))
}

/// Soft-delete a note row. The caller moves the file to Trash first when present.
pub fn soft_delete_note(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE note SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Research studio: tags ----------

fn map_tag(row: &Row<'_>) -> rusqlite::Result<Tag> {
    Ok(Tag {
        id: row.get("id")?,
        name: row.get("name")?,
        created_at: row.get("created_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

/// Live tag whose name matches case-insensitively, if any.
pub fn get_tag_by_name_ci(conn: &Connection, name: &str) -> AppResult<Option<Tag>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM tag WHERE deleted_at IS NULL AND lower(name)=lower(?1) ORDER BY created_at, id LIMIT 1",
    )?;
    let mut rows = stmt.query_map([name], map_tag)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn create_tag(conn: &Connection, tag: &Tag) -> AppResult<()> {
    tag.validate()?;
    conn.execute(
        "INSERT INTO tag(id,name,created_at,deleted_at,revision) VALUES(?1,?2,?3,?4,?5)",
        params![tag.id, tag.name, tag.created_at, tag.deleted_at, tag.revision],
    )?;
    Ok(())
}

/// Live tags attached to one entity, ordered by name (case-insensitive).
pub fn list_tags_for_entity(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
) -> AppResult<Vec<Tag>> {
    let mut stmt = conn.prepare(
        "SELECT t.* FROM tag t JOIN tagging g ON g.tag_id=t.id \
         WHERE g.entity_type=?1 AND g.entity_id=?2 AND g.deleted_at IS NULL \
           AND t.deleted_at IS NULL ORDER BY lower(t.name), t.id",
    )?;
    let rows = stmt.query_map(params![entity_type, entity_id], map_tag)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Distinct live tags used on this project's notes and sources.
pub fn list_project_tags(conn: &Connection, project_id: &str) -> AppResult<Vec<Tag>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT t.* FROM tag t JOIN tagging g ON g.tag_id=t.id \
         WHERE t.deleted_at IS NULL AND g.deleted_at IS NULL AND ( \
           (g.entity_type='note' AND EXISTS (SELECT 1 FROM note n WHERE n.id=g.entity_id AND n.project_id=?1 AND n.deleted_at IS NULL)) \
           OR (g.entity_type='research_source' AND EXISTS (SELECT 1 FROM research_source s WHERE s.id=g.entity_id AND s.project_id=?1 AND s.deleted_at IS NULL)) \
         ) ORDER BY lower(t.name), t.id",
    )?;
    let rows = stmt.query_map([project_id], map_tag)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Replace an entity's tags in one transaction: soft-delete the current
/// tagging rows, then insert fresh rows for `tag_ids` (deduplicated).
pub fn replace_entity_tags(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    tag_ids: &[String],
) -> AppResult<()> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE tagging SET deleted_at=?1, revision=revision+1 \
         WHERE entity_type=?2 AND entity_id=?3 AND deleted_at IS NULL",
        params![now, entity_type, entity_id],
    )?;
    let mut seen: Vec<&String> = Vec::new();
    for tag_id in tag_ids {
        if seen.contains(&tag_id) {
            continue;
        }
        seen.push(tag_id);
        tx.execute(
            "INSERT INTO tagging(id,tag_id,entity_id,entity_type,created_at,deleted_at,revision) \
             VALUES(?1,?2,?3,?4,?5,NULL,0)",
            params![new_id(), tag_id, entity_id, entity_type, now],
        )?;
    }
    tx.commit()?;
    Ok(())
}

// ---------- Research studio: sources ----------

fn map_research_source(row: &Row<'_>) -> rusqlite::Result<ResearchSource> {
    Ok(ResearchSource {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        title: row.get("title")?,
        authors: row.get("authors")?,
        year: row.get("year")?,
        source_type: row.get("source_type")?,
        url: row.get("url")?,
        doi: row.get("doi")?,
        publisher: row.get("publisher")?,
        status: row.get("status")?,
        reading_note_id: row.get("reading_note_id")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const SOURCE_COLS: &str = "id,project_id,title,authors,year,source_type,url,doi,publisher,status,reading_note_id,created_at,updated_at,deleted_at,revision";

fn insert_research_source(conn: &Connection, s: &ResearchSource) -> AppResult<()> {
    conn.execute(
        &format!("INSERT INTO research_source({SOURCE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15)"),
        params![
            s.id, s.project_id, s.title, s.authors, s.year, s.source_type, s.url, s.doi,
            s.publisher, s.status, s.reading_note_id, s.created_at, s.updated_at, s.deleted_at,
            s.revision
        ],
    )?;
    Ok(())
}

pub fn create_research_source(conn: &Connection, s: &ResearchSource) -> AppResult<()> {
    s.validate()?;
    let tx = conn.unchecked_transaction()?;
    insert_research_source(&tx, s)?;
    tx.commit()?;
    Ok(())
}

pub fn get_research_source(conn: &Connection, id: &str) -> AppResult<Option<ResearchSource>> {
    let mut stmt = conn.prepare("SELECT * FROM research_source WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_research_source)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_research_sources(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<ResearchSource>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM research_source WHERE project_id=?1 AND deleted_at IS NULL ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([project_id], map_research_source)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Overwrite a source's editable fields and bump its revision.
pub fn update_research_source(conn: &Connection, s: &ResearchSource) -> AppResult<ResearchSource> {
    s.validate()?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE research_source SET title=?1, authors=?2, year=?3, source_type=?4, url=?5, \
         doi=?6, publisher=?7, status=?8, reading_note_id=?9, updated_at=?10, revision=revision+1 \
         WHERE id=?11 AND deleted_at IS NULL",
        params![
            s.title, s.authors, s.year, s.source_type, s.url, s.doi, s.publisher, s.status,
            s.reading_note_id, now, s.id
        ],
    )?;
    tx.commit()?;
    get_research_source(conn, &s.id)?
        .filter(|x| x.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "research source not found"))
}

pub fn soft_delete_research_source(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE research_source SET deleted_at=?1, updated_at=?1, revision=revision+1 \
         WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Settings key/value (editor settings, E2) ----------

/// Read one settings row; `None` when the key has never been written.
pub fn get_setting(conn: &Connection, key: &str) -> AppResult<Option<String>> {
    let mut stmt = conn.prepare("SELECT value FROM settings WHERE key=?1")?;
    let mut rows = stmt.query_map([key], |row| row.get::<_, String>(0))?;
    match rows.next() {
        Some(value) => Ok(Some(value?)),
        None => Ok(None),
    }
}

/// Insert or replace one settings row with the current timestamp.
pub fn set_setting(conn: &Connection, key: &str, value: &str) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO settings(key, value, updated_at) VALUES(?1, ?2, ?3) \
         ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
        params![key, value, now],
    )?;
    Ok(())
}

// ---------- Build studio (Stage D) ----------

use crate::core::build::{
    BuildIssue, BuildRelease, BuildRepo, BuildSnippet, CommitLink, DevCommand,
    DevCommandRun, EnvNote, IssueStatus, MatchRule, ReleaseStatus, Severity,
};

fn map_build_repo(row: &Row<'_>) -> rusqlite::Result<BuildRepo> {
    Ok(BuildRepo {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        name: row.get("name")?,
        path: row.get("path")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const BUILD_REPO_COLS: &str =
    "id,project_id,name,path,created_at,updated_at,deleted_at,revision";

pub fn create_build_repo(conn: &Connection, r: &BuildRepo) -> AppResult<()> {
    r.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("INSERT INTO build_repo({BUILD_REPO_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"),
        params![
            r.id, r.project_id, r.name, r.path, r.created_at, r.updated_at,
            r.deleted_at, r.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn get_build_repo(conn: &Connection, id: &str) -> AppResult<Option<BuildRepo>> {
    let mut stmt = conn.prepare("SELECT * FROM build_repo WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_build_repo)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_build_repos(conn: &Connection, project_id: &str) -> AppResult<Vec<BuildRepo>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_repo WHERE project_id=?1 AND deleted_at IS NULL ORDER BY name, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_build_repo)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Live repo (if any) linked to `path` under a project — the duplicate guard.
pub fn find_live_build_repo_by_path(
    conn: &Connection,
    project_id: &str,
    path: &str,
) -> AppResult<Option<BuildRepo>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_repo WHERE project_id=?1 AND path=?2 AND deleted_at IS NULL",
    )?;
    let mut rows = stmt.query_map(params![project_id, path], map_build_repo)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn soft_delete_build_repo(conn: &Connection, id: &str) -> AppResult<()> {
    get_build_repo(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "build repository not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_repo SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_dev_command(row: &Row<'_>) -> rusqlite::Result<DevCommand> {
    Ok(DevCommand {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        repo_id: row.get("repo_id")?,
        name: row.get("name")?,
        command: row.get("command")?,
        working_dir: row.get("working_dir")?,
        timeout_seconds: row.get("timeout_seconds")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const DEV_COMMAND_COLS: &str =
    "id,project_id,repo_id,name,command,working_dir,timeout_seconds,created_at,updated_at,deleted_at,revision";

pub fn create_dev_command(conn: &Connection, c: &DevCommand) -> AppResult<()> {
    c.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!(
            "INSERT INTO dev_command({DEV_COMMAND_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"
        ),
        params![
            c.id, c.project_id, c.repo_id, c.name, c.command, c.working_dir,
            c.timeout_seconds, c.created_at, c.updated_at, c.deleted_at, c.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn get_dev_command(conn: &Connection, id: &str) -> AppResult<Option<DevCommand>> {
    let mut stmt = conn.prepare("SELECT * FROM dev_command WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_dev_command)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_dev_commands(conn: &Connection, project_id: &str) -> AppResult<Vec<DevCommand>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM dev_command WHERE project_id=?1 AND deleted_at IS NULL ORDER BY name, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_dev_command)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_dev_command(conn: &Connection, id: &str) -> AppResult<()> {
    get_dev_command(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "dev command not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE dev_command SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_dev_command_run(row: &Row<'_>) -> rusqlite::Result<DevCommandRun> {
    Ok(DevCommandRun {
        id: row.get("id")?,
        command_id: row.get("command_id")?,
        started_at: row.get("started_at")?,
        finished_at: row.get("finished_at")?,
        exit_code: row.get("exit_code")?,
        timed_out: row.get::<_, i64>("timed_out")? != 0,
        truncated: row.get::<_, i64>("truncated")? != 0,
        output: row.get("output")?,
        created_at: row.get("created_at")?,
        revision: row.get("revision")?,
    })
}

pub fn create_dev_command_run(conn: &Connection, r: &DevCommandRun) -> AppResult<()> {
    r.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO dev_command_run(id,command_id,started_at,finished_at,exit_code,timed_out,truncated,output,created_at,revision) \
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            r.id, r.command_id, r.started_at, r.finished_at, r.exit_code,
            i64::from(r.timed_out), i64::from(r.truncated), r.output,
            r.created_at, r.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_dev_command_runs(
    conn: &Connection,
    command_id: &str,
    limit: i64,
) -> AppResult<Vec<DevCommandRun>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM dev_command_run WHERE command_id=?1 ORDER BY started_at DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![command_id, limit], map_dev_command_run)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn map_commit_link(row: &Row<'_>) -> rusqlite::Result<CommitLink> {
    Ok(CommitLink {
        id: row.get("id")?,
        repo_id: row.get("repo_id")?,
        task_id: row.get("task_id")?,
        commit_hash: row.get("commit_hash")?,
        subject: row.get("subject")?,
        matched_by: MatchRule::parse(&row.get::<_, String>("matched_by")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const COMMIT_LINK_COLS: &str =
    "id,repo_id,task_id,commit_hash,subject,matched_by,created_at,updated_at,deleted_at,revision";

pub fn create_commit_link(conn: &Connection, l: &CommitLink) -> AppResult<()> {
    l.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("INSERT INTO commit_link({COMMIT_LINK_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)"),
        params![
            l.id, l.repo_id, l.task_id, l.commit_hash, l.subject,
            l.matched_by.as_str(), l.created_at, l.updated_at, l.deleted_at,
            l.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_commit_links(conn: &Connection, repo_id: &str) -> AppResult<Vec<CommitLink>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM commit_link WHERE repo_id=?1 AND deleted_at IS NULL ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([repo_id], map_commit_link)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Live link for one (repo, commit, task) triple — the duplicate guard.
pub fn find_live_commit_link(
    conn: &Connection,
    repo_id: &str,
    commit_hash: &str,
    task_id: &str,
) -> AppResult<Option<CommitLink>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM commit_link WHERE repo_id=?1 AND commit_hash=?2 AND task_id=?3 AND deleted_at IS NULL",
    )?;
    let mut rows = stmt.query_map(params![repo_id, commit_hash, task_id], map_commit_link)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn get_commit_link(conn: &Connection, id: &str) -> AppResult<Option<CommitLink>> {
    let mut stmt = conn.prepare("SELECT * FROM commit_link WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_commit_link)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn soft_delete_commit_link(conn: &Connection, id: &str) -> AppResult<()> {
    let mut stmt = conn.prepare("SELECT id FROM commit_link WHERE id=?1")?;
    let exists = stmt.exists([id])?;
    if !exists {
        return Err(AppError::new(ErrorKind::NotFound, "commit link not found"));
    }
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE commit_link SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_build_issue(row: &Row<'_>) -> rusqlite::Result<BuildIssue> {
    Ok(BuildIssue {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        repo_id: row.get("repo_id")?,
        task_id: row.get("task_id")?,
        title: row.get("title")?,
        body: row.get("body")?,
        severity: Severity::parse(&row.get::<_, String>("severity")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        status: IssueStatus::parse(&row.get::<_, String>("status")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        environment: row.get("environment")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const BUILD_ISSUE_COLS: &str =
    "id,project_id,repo_id,task_id,title,body,severity,status,environment,created_at,updated_at,deleted_at,revision";

pub fn create_build_issue(conn: &Connection, i: &BuildIssue) -> AppResult<()> {
    i.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!(
            "INSERT INTO build_issue({BUILD_ISSUE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)"
        ),
        params![
            i.id, i.project_id, i.repo_id, i.task_id, i.title, i.body,
            i.severity.as_str(), i.status.as_str(), i.environment, i.created_at,
            i.updated_at, i.deleted_at, i.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn get_build_issue(conn: &Connection, id: &str) -> AppResult<Option<BuildIssue>> {
    let mut stmt = conn.prepare("SELECT * FROM build_issue WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_build_issue)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_build_issues(
    conn: &Connection,
    project_id: &str,
    status: Option<IssueStatus>,
) -> AppResult<Vec<BuildIssue>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_issue WHERE project_id=?1 AND deleted_at IS NULL \
         AND (?2 IS NULL OR status=?2) ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map(params![project_id, status.map(|s| s.as_str())], map_build_issue)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn set_build_issue_status(
    conn: &Connection,
    id: &str,
    status: IssueStatus,
) -> AppResult<BuildIssue> {
    get_build_issue(conn, id)?
        .filter(|i| i.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "issue not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_issue SET status=?1, updated_at=?2, revision=revision+1 WHERE id=?3",
        params![status.as_str(), now, id],
    )?;
    tx.commit()?;
    get_build_issue(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "issue not found"))
}

pub fn soft_delete_build_issue(conn: &Connection, id: &str) -> AppResult<()> {
    get_build_issue(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "issue not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_issue SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_build_release(row: &Row<'_>) -> rusqlite::Result<BuildRelease> {
    Ok(BuildRelease {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        repo_id: row.get("repo_id")?,
        version: row.get("version")?,
        status: ReleaseStatus::parse(&row.get::<_, String>("status")?)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?,
        notes: row.get("notes")?,
        known_issues: row.get("known_issues")?,
        checks_json: row.get("checks_json")?,
        released_at: row.get("released_at")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const BUILD_RELEASE_COLS: &str =
    "id,project_id,repo_id,version,status,notes,known_issues,checks_json,released_at,created_at,updated_at,deleted_at,revision";

pub fn create_build_release(conn: &Connection, r: &BuildRelease) -> AppResult<()> {
    r.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!(
            "INSERT INTO build_release({BUILD_RELEASE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)"
        ),
        params![
            r.id, r.project_id, r.repo_id, r.version, r.status.as_str(), r.notes,
            r.known_issues, r.checks_json, r.released_at, r.created_at,
            r.updated_at, r.deleted_at, r.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn get_build_release(conn: &Connection, id: &str) -> AppResult<Option<BuildRelease>> {
    let mut stmt = conn.prepare("SELECT * FROM build_release WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_build_release)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_build_releases(conn: &Connection, project_id: &str) -> AppResult<Vec<BuildRelease>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_release WHERE project_id=?1 AND deleted_at IS NULL ORDER BY created_at DESC",
    )?;
    let rows = stmt.query_map([project_id], map_build_release)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Update a release's status and checks. `released_at` is stamped by the
/// caller on transition to Released and left untouched otherwise.
pub fn update_build_release(
    conn: &Connection,
    id: &str,
    status: ReleaseStatus,
    checks_json: &str,
    released_at: Option<i64>,
) -> AppResult<BuildRelease> {
    crate::core::build::parse_release_checks(checks_json)?;
    get_build_release(conn, id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "release not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_release SET status=?1, checks_json=?2, released_at=?3, updated_at=?4, revision=revision+1 WHERE id=?5",
        params![status.as_str(), checks_json, released_at, now, id],
    )?;
    tx.commit()?;
    get_build_release(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "release not found"))
}

pub fn soft_delete_build_release(conn: &Connection, id: &str) -> AppResult<()> {
    get_build_release(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "release not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_release SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_build_snippet(row: &Row<'_>) -> rusqlite::Result<BuildSnippet> {
    Ok(BuildSnippet {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        repo_id: row.get("repo_id")?,
        title: row.get("title")?,
        language: row.get("language")?,
        code: row.get("code")?,
        source_ref: row.get("source_ref")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const BUILD_SNIPPET_COLS: &str =
    "id,project_id,repo_id,title,language,code,source_ref,created_at,updated_at,deleted_at,revision";

pub fn get_build_snippet(conn: &Connection, id: &str) -> AppResult<Option<BuildSnippet>> {
    let mut stmt = conn.prepare("SELECT * FROM build_snippet WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_build_snippet)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn create_build_snippet(conn: &Connection, s: &BuildSnippet) -> AppResult<()> {
    s.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!(
            "INSERT INTO build_snippet({BUILD_SNIPPET_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"
        ),
        params![
            s.id, s.project_id, s.repo_id, s.title, s.language, s.code,
            s.source_ref, s.created_at, s.updated_at, s.deleted_at, s.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_build_snippets(conn: &Connection, project_id: &str) -> AppResult<Vec<BuildSnippet>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_snippet WHERE project_id=?1 AND deleted_at IS NULL ORDER BY updated_at DESC, title",
    )?;
    let rows = stmt.query_map([project_id], map_build_snippet)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_build_snippet(conn: &Connection, id: &str) -> AppResult<()> {
    let mut stmt = conn.prepare("SELECT id FROM build_snippet WHERE id=?1")?;
    if !stmt.exists([id])? {
        return Err(AppError::new(ErrorKind::NotFound, "snippet not found"));
    }
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_snippet SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

fn map_env_note(row: &Row<'_>) -> rusqlite::Result<EnvNote> {
    Ok(EnvNote {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        repo_id: row.get("repo_id")?,
        title: row.get("title")?,
        body: row.get("body")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const ENV_NOTE_COLS: &str =
    "id,project_id,repo_id,title,body,created_at,updated_at,deleted_at,revision";

pub fn get_env_note(conn: &Connection, id: &str) -> AppResult<Option<EnvNote>> {
    let mut stmt = conn.prepare("SELECT * FROM build_env_note WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_env_note)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn create_env_note(conn: &Connection, n: &EnvNote) -> AppResult<()> {
    n.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        &format!("INSERT INTO build_env_note({ENV_NOTE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)"),
        params![
            n.id, n.project_id, n.repo_id, n.title, n.body, n.created_at,
            n.updated_at, n.deleted_at, n.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_env_notes(conn: &Connection, project_id: &str) -> AppResult<Vec<EnvNote>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM build_env_note WHERE project_id=?1 AND deleted_at IS NULL ORDER BY updated_at DESC, title",
    )?;
    let rows = stmt.query_map([project_id], map_env_note)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_env_note(conn: &Connection, id: &str) -> AppResult<()> {
    let mut stmt = conn.prepare("SELECT id FROM build_env_note WHERE id=?1")?;
    if !stmt.exists([id])? {
        return Err(AppError::new(ErrorKind::NotFound, "environment note not found"));
    }
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE build_env_note SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

// ---------- Container library: recents and pins (E8) ----------

/// Record that a container was opened: upsert one row per container (time
/// updated, `open_count` incremented) and prune the oldest rows beyond
/// `keep` so the table never grows past the recent cap.
pub fn record_container_opened(
    conn: &Connection,
    container_id: &str,
    window_label: Option<&str>,
    keep: usize,
) -> AppResult<()> {
    let keep = keep.clamp(1, 500) as i64;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO container_recent(container_id,last_opened_at,open_count,window_label) VALUES(?1,?2,1,?3) \
         ON CONFLICT(container_id) DO UPDATE SET last_opened_at=excluded.last_opened_at, open_count=open_count+1, window_label=excluded.window_label",
        params![container_id, now, window_label],
    )?;
    tx.execute(
        "DELETE FROM container_recent WHERE container_id NOT IN (SELECT container_id FROM container_recent ORDER BY last_opened_at DESC, container_id DESC LIMIT ?1)",
        params![keep],
    )?;
    tx.commit()?;
    Ok(())
}

/// Recent rows (container id, last opened time, open count), newest first.
pub fn list_container_recent(
    conn: &Connection,
    limit: usize,
) -> AppResult<Vec<(String, i64, i64)>> {
    let limit = limit.clamp(1, 500) as i64;
    let mut stmt = conn.prepare(
        "SELECT container_id,last_opened_at,open_count FROM container_recent ORDER BY last_opened_at DESC, container_id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![limit], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, i64>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Pin or unpin a container. Pinning an already pinned container keeps its
/// first pin time; unpinning removes the row.
pub fn set_container_pin(conn: &Connection, container_id: &str, pinned: bool) -> AppResult<()> {
    if pinned {
        conn.execute(
            "INSERT INTO container_pin(container_id,pinned_at) VALUES(?1,?2) ON CONFLICT(container_id) DO NOTHING",
            params![container_id, now_ms()],
        )?;
    } else {
        conn.execute(
            "DELETE FROM container_pin WHERE container_id=?1",
            params![container_id],
        )?;
    }
    Ok(())
}

/// All pin rows (container id, pinned time), newest pin first.
pub fn list_container_pins(conn: &Connection) -> AppResult<Vec<(String, i64)>> {
    let mut stmt =
        conn.prepare("SELECT container_id,pinned_at FROM container_pin ORDER BY pinned_at DESC, container_id")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Live containers of live projects (trashed containers and deleted projects
/// excluded), optionally limited to one project.
pub fn list_live_containers_for_library(
    conn: &Connection,
    project_id: Option<&str>,
) -> AppResult<Vec<Container>> {
    let mut out = Vec::new();
    match project_id {
        Some(pid) => {
            let mut stmt = conn.prepare(
                "SELECT c.* FROM container c JOIN project p ON p.id=c.project_id \
                 WHERE c.deleted_at IS NULL AND p.deleted_at IS NULL AND c.project_id=?1 \
                 ORDER BY c.created_at, c.id",
            )?;
            let rows = stmt.query_map([pid], map_container)?;
            for r in rows {
                out.push(r?);
            }
        }
        None => {
            let mut stmt = conn.prepare(
                "SELECT c.* FROM container c JOIN project p ON p.id=c.project_id \
                 WHERE c.deleted_at IS NULL AND p.deleted_at IS NULL \
                 ORDER BY c.created_at, c.id",
            )?;
            let rows = stmt.query_map([], map_container)?;
            for r in rows {
                out.push(r?);
            }
        }
    }
    Ok(out)
}

// ---------- Container activity (E3) ----------

fn map_container_activity(row: &Row<'_>) -> rusqlite::Result<ContainerActivity> {
    Ok(ContainerActivity {
        id: row.get("id")?,
        container_id: row.get("container_id")?,
        project_id: row.get("project_id")?,
        kind: row.get("kind")?,
        actor: row.get("actor")?,
        detail: row.get("detail")?,
        version_id: row.get("version_id")?,
        window_label: row.get("window_label")?,
        created_at: row.get("created_at")?,
    })
}

/// Insert one activity row inside the caller's transaction and prune the
/// oldest rows beyond the 500-row per-container cap.
pub fn insert_container_activity_in(conn: &Connection, activity: &ContainerActivity) -> AppResult<()> {
    conn.execute(
        "INSERT INTO container_activity (id, container_id, project_id, kind, actor, detail, version_id, window_label, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            activity.id,
            activity.container_id,
            activity.project_id,
            activity.kind,
            activity.actor,
            activity.detail,
            activity.version_id,
            activity.window_label,
            activity.created_at
        ],
    )?;
    conn.execute(
        "DELETE FROM container_activity WHERE container_id=?1 AND id NOT IN (SELECT id FROM container_activity WHERE container_id=?1 ORDER BY created_at DESC, id DESC LIMIT 500)",
        params![activity.container_id],
    )?;
    Ok(())
}

/// Insert one activity row for a container and prune the oldest rows beyond
/// the 500-row per-container cap (one transaction).
pub fn insert_container_activity(conn: &Connection, activity: &ContainerActivity) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    insert_container_activity_in(&tx, activity)?;
    tx.commit()?;
    Ok(())
}

/// Newest activity row that records a disk state (saved / restored version /
/// external change / missing / reappeared). Used to detect an external change
/// once per distinct disk state.
pub fn latest_container_disk_activity(
    conn: &Connection,
    container_id: &str,
) -> AppResult<Option<ContainerActivity>> {
    let mut stmt = conn.prepare(
        "SELECT id, container_id, project_id, kind, actor, detail, version_id, window_label, created_at FROM container_activity WHERE container_id=?1 AND kind IN ('saved','restored_version','external_change','file_missing','file_reappeared') ORDER BY created_at DESC, id DESC LIMIT 1",
    )?;
    let mut rows = stmt.query_map(params![container_id], map_container_activity)?;
    match rows.next() {
        Some(row) => Ok(Some(row?)),
        None => Ok(None),
    }
}

/// Newest activity rows for a container (1..=500, default cap 500).
pub fn list_container_activity(
    conn: &Connection,
    container_id: &str,
    limit: usize,
) -> AppResult<Vec<ContainerActivity>> {
    let limit = limit.clamp(1, 500) as i64;
    let mut stmt = conn.prepare(
        "SELECT id, container_id, project_id, kind, actor, detail, version_id, window_label, created_at FROM container_activity WHERE container_id=?1 ORDER BY created_at DESC, id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![container_id, limit], map_container_activity)?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

// ---------- Research upgrade: pins, recents, saved views, restore ----------

pub fn set_research_pin(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    pinned: bool,
) -> AppResult<()> {
    let tx = conn.unchecked_transaction()?;
    if pinned {
        tx.execute(
            "INSERT INTO research_pin(entity_type,entity_id,pinned_at) VALUES(?1,?2,?3) \
             ON CONFLICT(entity_type,entity_id) DO UPDATE SET pinned_at=excluded.pinned_at",
            params![entity_type, entity_id, now_ms()],
        )?;
    } else {
        tx.execute(
            "DELETE FROM research_pin WHERE entity_type=?1 AND entity_id=?2",
            params![entity_type, entity_id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// (entity_type, entity_id, pinned_at) for live notes/sources of a project.
pub fn list_research_pins(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<(String, String, i64)>> {
    let mut stmt = conn.prepare(
        "SELECT p.entity_type,p.entity_id,p.pinned_at FROM research_pin p \
         WHERE (p.entity_type='note' AND EXISTS (SELECT 1 FROM note n WHERE n.id=p.entity_id AND n.project_id=?1 AND n.deleted_at IS NULL)) \
            OR (p.entity_type='research_source' AND EXISTS (SELECT 1 FROM research_source s WHERE s.id=p.entity_id AND s.project_id=?1 AND s.deleted_at IS NULL)) \
         ORDER BY p.pinned_at DESC, p.entity_id",
    )?;
    let rows = stmt.query_map([project_id], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub fn record_research_opened(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "INSERT INTO research_recent(entity_type,entity_id,last_opened_at,open_count) VALUES(?1,?2,?3,1) \
         ON CONFLICT(entity_type,entity_id) DO UPDATE SET last_opened_at=excluded.last_opened_at, open_count=open_count+1",
        params![entity_type, entity_id, now],
    )?;
    Ok(())
}

/// (entity_type, entity_id, last_opened_at, open_count), newest first, capped.
pub fn list_research_recent(
    conn: &Connection,
    project_id: &str,
    limit: usize,
) -> AppResult<Vec<(String, String, i64, i64)>> {
    let limit = limit.clamp(1, 50) as i64;
    let mut stmt = conn.prepare(
        "SELECT r.entity_type,r.entity_id,r.last_opened_at,r.open_count FROM research_recent r \
         WHERE (r.entity_type='note' AND EXISTS (SELECT 1 FROM note n WHERE n.id=r.entity_id AND n.project_id=?1 AND n.deleted_at IS NULL)) \
            OR (r.entity_type='research_source' AND EXISTS (SELECT 1 FROM research_source s WHERE s.id=r.entity_id AND s.project_id=?1 AND s.deleted_at IS NULL)) \
         ORDER BY r.last_opened_at DESC, r.entity_id LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![project_id, limit], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn map_research_saved_view(row: &Row<'_>) -> rusqlite::Result<ResearchSavedView> {
    Ok(ResearchSavedView {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        kind: row.get("kind")?,
        name: row.get("name")?,
        filter_json: row.get("filter_json")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

pub fn create_research_saved_view(conn: &Connection, v: &ResearchSavedView) -> AppResult<()> {
    v.validate()?;
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO research_saved_view(id,project_id,kind,name,filter_json,position,created_at,updated_at,deleted_at,revision) \
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        params![
            v.id, v.project_id, v.kind, v.name, v.filter_json, v.position, v.created_at,
            v.updated_at, v.deleted_at, v.revision
        ],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn list_research_saved_views(
    conn: &Connection,
    project_id: &str,
    kind: &str,
) -> AppResult<Vec<ResearchSavedView>> {
    if kind != "notes" && kind != "sources" {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("unknown research saved view kind: {kind}"),
        ));
    }
    let mut stmt = conn.prepare(
        "SELECT * FROM research_saved_view WHERE project_id=?1 AND kind=?2 AND deleted_at IS NULL \
         ORDER BY position, created_at, id",
    )?;
    let rows = stmt.query_map(params![project_id, kind], map_research_saved_view)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_research_saved_view(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE research_saved_view SET deleted_at=?1, updated_at=?1, revision=revision+1 \
         WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Clear a note's soft-delete (restore). The file may be missing afterwards;
/// the editor's explicit Create-file flow handles that.
pub fn restore_note(conn: &Connection, id: &str) -> AppResult<Note> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE note SET deleted_at=NULL, updated_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NOT NULL",
        params![now, id],
    )?;
    tx.commit()?;
    get_note(conn, id)?
        .filter(|n| n.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "deleted note not found"))
}

/// Soft-deleted notes of a project (for the restore list).
pub fn list_deleted_notes(conn: &Connection, project_id: &str) -> AppResult<Vec<Note>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM note WHERE project_id=?1 AND deleted_at IS NOT NULL ORDER BY deleted_at DESC, id",
    )?;
    let rows = stmt.query_map([project_id], map_note)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Clear a source's soft-delete (restore).
pub fn restore_research_source(conn: &Connection, id: &str) -> AppResult<ResearchSource> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE research_source SET deleted_at=NULL, updated_at=?1, revision=revision+1 \
         WHERE id=?2 AND deleted_at IS NOT NULL",
        params![now, id],
    )?;
    tx.commit()?;
    get_research_source(conn, id)?
        .filter(|s| s.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "deleted research source not found"))
}

/// Soft-deleted sources of a project (for the restore list).
pub fn list_deleted_research_sources(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<ResearchSource>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM research_source WHERE project_id=?1 AND deleted_at IS NOT NULL \
         ORDER BY deleted_at DESC, id",
    )?;
    let rows = stmt.query_map([project_id], map_research_source)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Re-point one link's source endpoint (source merge, U4).
pub fn repoint_link_source(conn: &Connection, link_id: &str, new_source_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE artifact_link SET source_id=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![new_source_id, link_id],
    )?;
    Ok(())
}

/// Re-point one link's target endpoint (source merge, U4).
pub fn repoint_link_target(conn: &Connection, link_id: &str, new_target_id: &str) -> AppResult<()> {
    conn.execute(
        "UPDATE artifact_link SET target_id=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![new_target_id, link_id],
    )?;
    Ok(())
}

// ---------- Build studio AI chat (BN-9) ----------

use crate::core::build::{AiAuditEntry, AiChatMessage, AiChatSession};
use rusqlite::OptionalExtension;

fn map_ai_chat_session(r: &rusqlite::Row<'_>) -> rusqlite::Result<AiChatSession> {
    Ok(AiChatSession {
        id: r.get("id")?,
        project_id: r.get("project_id")?,
        title: r.get("title")?,
        created_at: r.get("created_at")?,
        updated_at: r.get("updated_at")?,
        deleted_at: r.get("deleted_at")?,
        revision: r.get("revision")?,
    })
}

fn map_ai_chat_message(r: &rusqlite::Row<'_>) -> rusqlite::Result<AiChatMessage> {
    Ok(AiChatMessage {
        id: r.get("id")?,
        session_id: r.get("session_id")?,
        role: r.get("role")?,
        content: r.get("content")?,
        attachments_json: r.get("attachments_json")?,
        created_at: r.get("created_at")?,
        revision: r.get("revision")?,
    })
}

fn map_ai_audit_entry(r: &rusqlite::Row<'_>) -> rusqlite::Result<AiAuditEntry> {
    Ok(AiAuditEntry {
        id: r.get("id")?,
        project_id: r.get("project_id")?,
        session_id: r.get("session_id")?,
        provider_host: r.get("provider_host")?,
        model: r.get("model")?,
        attachment_summary: r.get("attachment_summary")?,
        prompt_chars: r.get("prompt_chars")?,
        response_chars: r.get("response_chars")?,
        created_at: r.get("created_at")?,
    })
}

pub fn create_ai_chat_session(conn: &Connection, session: &AiChatSession) -> AppResult<()> {
    conn.execute(
        "INSERT INTO ai_chat_session (id, project_id, title, created_at, updated_at, deleted_at, revision) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            session.id,
            session.project_id,
            session.title,
            session.created_at,
            session.updated_at,
            session.deleted_at,
            session.revision,
        ],
    )?;
    Ok(())
}

pub fn get_ai_chat_session(conn: &Connection, id: &str) -> AppResult<Option<AiChatSession>> {
    Ok(conn
        .query_row(
            "SELECT * FROM ai_chat_session WHERE id=?1",
            [id],
            map_ai_chat_session,
        )
        .optional()?)
}

pub fn list_ai_chat_sessions(conn: &Connection, project_id: &str) -> AppResult<Vec<AiChatSession>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM ai_chat_session WHERE project_id=?1 AND deleted_at IS NULL \
         ORDER BY updated_at DESC, id DESC",
    )?;
    let rows = stmt.query_map([project_id], map_ai_chat_session)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn soft_delete_ai_chat_session(conn: &Connection, id: &str) -> AppResult<()> {
    let now = now_ms();
    conn.execute(
        "UPDATE ai_chat_session SET deleted_at=?1, updated_at=?1, revision=revision+1 \
         WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    Ok(())
}

pub fn touch_ai_chat_session(conn: &Connection, id: &str, now: i64) -> AppResult<()> {
    conn.execute(
        "UPDATE ai_chat_session SET updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    Ok(())
}

pub fn create_ai_chat_message(conn: &Connection, msg: &AiChatMessage) -> AppResult<()> {
    conn.execute(
        "INSERT INTO ai_chat_message (id, session_id, role, content, attachments_json, created_at, revision) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            msg.id,
            msg.session_id,
            msg.role,
            msg.content,
            msg.attachments_json,
            msg.created_at,
            msg.revision,
        ],
    )?;
    Ok(())
}

pub fn list_ai_chat_messages(conn: &Connection, session_id: &str) -> AppResult<Vec<AiChatMessage>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM ai_chat_message WHERE session_id=?1 ORDER BY created_at ASC, id ASC",
    )?;
    let rows = stmt.query_map([session_id], map_ai_chat_message)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn create_ai_audit(conn: &Connection, entry: &AiAuditEntry) -> AppResult<()> {
    conn.execute(
        "INSERT INTO ai_audit \
         (id, project_id, session_id, provider_host, model, attachment_summary, prompt_chars, response_chars, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            entry.id,
            entry.project_id,
            entry.session_id,
            entry.provider_host,
            entry.model,
            entry.attachment_summary,
            entry.prompt_chars,
            entry.response_chars,
            entry.created_at,
        ],
    )?;
    Ok(())
}

pub fn list_ai_audit(
    conn: &Connection,
    project_id: &str,
    limit: i64,
) -> AppResult<Vec<AiAuditEntry>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM ai_audit WHERE project_id=?1 ORDER BY created_at DESC, id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![project_id, limit], map_ai_audit_entry)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}
