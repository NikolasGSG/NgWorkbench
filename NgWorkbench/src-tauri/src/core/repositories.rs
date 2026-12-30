//! Repositories (P-02): SQL access for domain entities in the local
//! authoritative cache (relocalized by D-038; formerly cache writes that
//! enqueued sync ops for a remote host — that machinery is removed).

use rusqlite::{params, Connection, Row};

use crate::core::domain::{
    now_ms, Decision, FileRef, Milestone, Note, Phase, Project, SavedView, Task, TaskDependency,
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
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const TASK_COLS: &str = "id,project_id,parent_task_id,title,status,priority,estimate_minutes,position,start_date,due_date,created_at,updated_at,deleted_at,revision";

/// Row insert shared with the `automation` service, which owns its own
/// transaction so task writes and rule side effects commit together.
pub(crate) fn insert_task(conn: &Connection, t: &Task, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!("{verb} INTO task({TASK_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)"),
        params![
            t.id, t.project_id, t.parent_task_id, t.title, t.status.as_str(),
            t.priority.as_str(), t.estimate_minutes, t.position, t.start_date,
            t.due_date, t.created_at, t.updated_at, t.deleted_at, t.revision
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
