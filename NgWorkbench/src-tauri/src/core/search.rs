//! FTS5 search (Phase 5, D-034/O-08): metadata index over projects, tasks,
//! notes, and file names. Rebuild-on-search plus an explicit rebuild
//! command keeps the 1-user index correct without per-mutation plumbing;
//! ranking is FTS5 bm25 (ascending = most relevant first). User query text
//! is tokenised and quoted, so FTS operators can never alter semantics.

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::error::AppResult;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SearchHit {
    pub entity_type: String,
    pub entity_id: String,
    pub title: String,
    pub snippet: String,
    pub rank: f64,
}

/// Rebuild the whole index from active cache records. Returns row count.
pub fn rebuild_index(conn: &Connection) -> AppResult<usize> {
    let mut rows: Vec<(String, String, String, String)> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id,name,description FROM project WHERE deleted_at IS NULL ORDER BY id",
        )?;
        let found = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in found {
            let (id, title, body) = row?;
            rows.push(("project".to_string(), id, title, body));
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT id,title,status,priority FROM task WHERE deleted_at IS NULL ORDER BY id",
        )?;
        let found = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
            ))
        })?;
        for row in found {
            let (id, title, status, priority) = row?;
            rows.push((
                "task".to_string(),
                id,
                title,
                format!("{status} {priority}"),
            ));
        }
    }
    {
        let mut stmt =
            conn.prepare("SELECT id,title,relative_path FROM note WHERE deleted_at IS NULL ORDER BY id")?;
        let found = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in found {
            let (id, title, body) = row?;
            rows.push(("note".to_string(), id, title, body));
        }
    }
    {
        // Research sources (Stage C): metadata only; note bodies are covered
        // by the Research studio's own literal search, not this index.
        let mut stmt = conn.prepare(
            "SELECT id,title,authors||' '||url||' '||doi||' '||publisher FROM research_source WHERE deleted_at IS NULL ORDER BY id",
        )?;
        let found = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in found {
            let (id, title, body) = row?;
            rows.push(("research_source".to_string(), id, title, body));
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT id,name,relative_path FROM file_ref WHERE deleted_at IS NULL ORDER BY id",
        )?;
        let found = stmt.query_map([], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
        })?;
        for row in found {
            let (id, title, body) = row?;
            rows.push(("file_ref".to_string(), id, title, body));
        }
    }

    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM search_index", [])?;
    for (entity_type, entity_id, title, body) in &rows {
        tx.execute(
            "INSERT INTO search_index(entity_type,entity_id,title,body) VALUES(?1,?2,?3,?4)",
            params![entity_type, entity_id, title, body],
        )?;
    }
    tx.commit()?;
    Ok(rows.len())
}

pub fn search(conn: &Connection, query: &str) -> AppResult<Vec<SearchHit>> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let match_expr = tokens
        .iter()
        .map(|t| format!("\"{t}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let mut stmt = conn.prepare(
        "SELECT entity_type, entity_id, title,
                snippet(search_index, 3, '[', ']', '...', 10),
                bm25(search_index)
         FROM search_index WHERE search_index MATCH ?1
         ORDER BY bm25(search_index) ASC, entity_type, entity_id
         LIMIT 50",
    )?;
    let rows = stmt.query_map([match_expr], |r| {
        Ok(SearchHit {
            entity_type: r.get(0)?,
            entity_id: r.get(1)?,
            title: r.get(2)?,
            snippet: r.get(3)?,
            rank: r.get(4)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}
