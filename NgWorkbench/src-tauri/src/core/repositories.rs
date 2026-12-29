//! Repositories (P-02): SQL access for domain entities. Every local mutation
//! enqueues a sync op in the SAME transaction (D-018) so the cache and outbox
//! never diverge. The server is authoritative; these write the local cache.

use rusqlite::{params, Connection, Row};
use serde_json::Value;

use crate::core::domain::{now_ms, Note, Project, Task};
use crate::core::sync::{self, Op};
use crate::error::{AppError, AppResult, ErrorKind};

/// Fixed whitelist mapping entity type → cache table (static names, no inject).
pub fn entity_table(entity_type: &str) -> Option<&'static str> {
    match entity_type {
        "project" => Some("project"),
        "task" => Some("task"),
        "note" => Some("note"),
        "milestone" => Some("milestone"),
        "phase" => Some("phase"),
        "category" => Some("category"),
        "template" => Some("template"),
        "checklist_item" => Some("checklist_item"),
        "decision_log" => Some("decision_log"),
        "file_ref" => Some("file_ref"),
        "time_entry" => Some("time_entry"),
        "tag" => Some("tag"),
        "artifact_link" => Some("artifact_link"),
        _ => None,
    }
}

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
    sync::enqueue(&tx, &Op::new(&p.id, "project", p.revision, serde_json::to_value(p)?))?;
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
    let before = get_project(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE project SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    let after = get_project(&tx, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    sync::enqueue(&tx, &Op::new(id, "project", before.revision, serde_json::to_value(&after)?))?;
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

fn insert_task(conn: &Connection, t: &Task, replace: bool) -> AppResult<()> {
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
    sync::enqueue(&tx, &Op::new(&t.id, "task", t.revision, serde_json::to_value(t)?))?;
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
    sync::enqueue(&tx, &Op::new(&n.id, "note", n.revision, serde_json::to_value(n)?))?;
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

// ---------- Sync helpers used by the sync engine ----------

pub fn set_revision(conn: &Connection, entity_type: &str, id: &str, revision: i64) -> AppResult<()> {
    if let Some(table) = entity_table(entity_type) {
        conn.execute(
            &format!("UPDATE {table} SET revision=?1 WHERE id=?2"),
            params![revision, id],
        )?;
    }
    Ok(())
}

/// Apply a pulled remote change to the cache (upsert full entity state).
pub fn apply_remote(conn: &Connection, entity_type: &str, payload: &Value, revision: i64) -> AppResult<()> {
    match entity_type {
        "project" => {
            let mut p: Project = serde_json::from_value(payload.clone())?;
            p.revision = revision;
            upsert_project(conn, &p)?;
        }
        "task" => {
            let mut t: Task = serde_json::from_value(payload.clone())?;
            t.revision = revision;
            upsert_task(conn, &t)?;
        }
        "note" => {
            let mut n: Note = serde_json::from_value(payload.clone())?;
            n.revision = revision;
            upsert_note(conn, &n)?;
        }
        _ => {}
    }
    Ok(())
}