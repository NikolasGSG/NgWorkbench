//! Artifact graph repository (D-016): typed edges over any items, backlink
//! queries, soft-delete filtering, broken-target detection. Persistence is the
//! only database access point; this module issues SQL against the cache.

use rusqlite::{params, Connection, Row};

use crate::core::domain::ArtifactLink;
use crate::error::AppResult;

fn map_row(row: &Row<'_>) -> rusqlite::Result<ArtifactLink> {
    Ok(ArtifactLink {
        id: row.get("id")?,
        source_id: row.get("source_id")?,
        source_type: row.get("source_type")?,
        target_id: row.get("target_id")?,
        target_type: row.get("target_type")?,
        relation: row.get("relation")?,
        created_at: row.get("created_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

pub fn insert_link(conn: &Connection, link: &ArtifactLink) -> AppResult<()> {
    link.validate()?;
    conn.execute(
        "INSERT INTO artifact_link(id,source_id,source_type,target_id,target_type,relation,created_at,deleted_at,revision)
         VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
        params![
            link.id, link.source_id, link.source_type, link.target_id,
            link.target_type, link.relation, link.created_at, link.deleted_at, link.revision
        ],
    )?;
    Ok(())
}

pub fn outgoing(conn: &Connection, source_id: &str, source_type: &str) -> AppResult<Vec<ArtifactLink>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM artifact_link WHERE source_id=?1 AND source_type=?2 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![source_id, source_type], map_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

pub fn backlinks(conn: &Connection, target_id: &str, target_type: &str) -> AppResult<Vec<ArtifactLink>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM artifact_link WHERE target_id=?1 AND target_type=?2 AND deleted_at IS NULL ORDER BY created_at",
    )?;
    let rows = stmt.query_map(params![target_id, target_type], map_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Active links whose target row is missing or soft-deleted in its entity table.
/// Unknown/future studio target types cannot be verified and are not flagged.
pub fn broken_links(conn: &Connection) -> AppResult<Vec<ArtifactLink>> {
    let mut stmt = conn.prepare("SELECT * FROM artifact_link WHERE deleted_at IS NULL")?;
    let rows = stmt.query_map([], map_row)?;
    let mut broken = Vec::new();
    for r in rows {
        let link = r?;
        if !target_exists(conn, &link.target_type, &link.target_id)? {
            broken.push(link);
        }
    }
    Ok(broken)
}

fn target_exists(conn: &Connection, target_type: &str, target_id: &str) -> AppResult<bool> {
    // Fixed whitelist → static table name (no injection); id is parameterized.
    let table = match target_type {
        "project" => "project",
        "task" => "task",
        "note" => "note",
        "research_source" => "research_source",
        "container" => "container",
        "milestone" => "milestone",
        "phase" => "phase",
        "decision_log" => "decision_log",
        "file_ref" => "file_ref",
        "category" => "category",
        "template" => "template",
        "checklist_item" => "checklist_item",
        "time_entry" => "time_entry",
        "tag" => "tag",
        _ => return Ok(true),
    };
    let n: i64 = conn.query_row(
        &format!("SELECT count(*) FROM {table} WHERE id=?1 AND deleted_at IS NULL"),
        [target_id],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Create a link in the local authoritative DB (relocalized by D-038).
pub fn create_link(conn: &Connection, link: &ArtifactLink) -> AppResult<()> {
    link.validate()?;
    insert_link(conn, link)
}

/// Every live link, oldest first (project-scoped filtering is the caller's job).
pub fn list_all_links(conn: &Connection) -> AppResult<Vec<ArtifactLink>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM artifact_link WHERE deleted_at IS NULL ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([], map_row)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

/// Soft-delete one link by id (remove-link actions in Research/Inspector UI).
pub fn delete_link(conn: &Connection, id: &str) -> AppResult<()> {
    let now = crate::core::domain::now_ms();
    conn.execute(
        "UPDATE artifact_link SET deleted_at=?1, revision=revision+1 WHERE id=?2 AND deleted_at IS NULL",
        params![now, id],
    )?;
    Ok(())
}