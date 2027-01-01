//! Cross-container search service (E9, C14): an encrypted FTS5 index over
//! Create container text, kept fresh on each search by comparing
//! `container_search_meta` mtime/size against the file on disk. Missing,
//! unreadable, binary (invalid UTF-8 or NUL), and >2 MiB files are skipped and
//! counted. Query text is split into tokens and quoted, so FTS operators can
//! never change the meaning of a query. The cache DB holds the index; project
//! files are only read, never written.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection};
use serde::Serialize;

use crate::core::{files, repositories};
use crate::error::{AppError, AppResult, ErrorKind};

/// Minimum trimmed query length in characters (C14).
pub const MIN_QUERY_CHARS: usize = 2;
/// Maximum trimmed query length in characters.
pub const MAX_QUERY_CHARS: usize = 200;
/// Maximum container hits returned for one query (C14: 100 total).
pub const MAX_HITS: usize = 100;
/// Maximum literal match offsets returned per container hit (C14: 20).
pub const MAX_MATCHES_PER_HIT: usize = 20;
/// Files larger than this are skipped (C14: 2 MiB).
pub const MAX_INDEXED_BYTES: u64 = 2 * 1024 * 1024;

/// One container that matched, with its match facts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerSearchHit {
    pub container_id: String,
    pub project_id: String,
    pub project_name: String,
    pub title: String,
    pub kind: String,
    pub relative_path: String,
    /// Text around the first literal match with `[` `]` around the match.
    pub snippet: String,
    /// Total literal (case-insensitive) matches in the file.
    pub match_count: usize,
    /// Character offsets (0-based) of up to 20 literal matches.
    pub match_indexes: Vec<usize>,
}

/// Query results with the count of files skipped during refresh.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerSearchResult {
    pub query: String,
    pub hits: Vec<ContainerSearchHit>,
    pub skipped_count: usize,
}

/// Outcome of an explicit index refresh.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerSearchRefresh {
    pub indexed: usize,
    pub skipped_count: usize,
}

/// Drop any cached index entry for one container (called after saves,
/// renames, moves, Trash, and restore so the next search re-reads it).
pub fn invalidate(conn: &Connection, container_id: &str) -> AppResult<()> {
    conn.execute(
        "DELETE FROM container_search_fts WHERE container_id=?1",
        params![container_id],
    )?;
    conn.execute(
        "DELETE FROM container_search_meta WHERE container_id=?1",
        params![container_id],
    )?;
    Ok(())
}

/// Trim and validate a query string (C14: minimum 2 characters).
fn clean_query(query: &str) -> AppResult<String> {
    let trimmed = query.trim();
    let count = trimmed.chars().count();
    if count < MIN_QUERY_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("type at least {MIN_QUERY_CHARS} characters to search"),
        ));
    }
    if count > MAX_QUERY_CHARS {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!("the search text is too long (limit {MAX_QUERY_CHARS} characters)"),
        ));
    }
    Ok(trimmed.to_string())
}

/// Quoted FTS5 expression: each whitespace token becomes a quoted phrase, so
/// FTS operators and punctuation cannot change the query meaning. `None` when
/// no token remains (for example a query of only quote marks).
fn fts_expression(query: &str) -> Option<String> {
    let tokens: Vec<String> = query
        .split_whitespace()
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }
    Some(
        tokens
            .iter()
            .map(|t| format!("\"{t}\""))
            .collect::<Vec<_>>()
            .join(" "),
    )
}

/// Per-character lowercase that never changes the character count, so folded
/// offsets map 1:1 back to the original text.
fn fold_chars(s: &str) -> Vec<char> {
    s.chars()
        .map(|c| {
            let mut lower = c.to_lowercase();
            let first = lower.next().unwrap_or(c);
            if lower.next().is_some() {
                c
            } else {
                first
            }
        })
        .collect()
}

/// Literal, case-insensitive, non-overlapping matches of `query` in `body`:
/// up to `MAX_MATCHES_PER_HIT` character offsets and the total count.
fn literal_matches(body: &str, query: &str) -> (Vec<usize>, usize) {
    let hay = fold_chars(body);
    let needle = fold_chars(query.trim());
    if needle.is_empty() || needle.len() > hay.len() {
        return (Vec::new(), 0);
    }
    let mut offsets = Vec::new();
    let mut total = 0usize;
    let mut i = 0usize;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()] == needle[..] {
            total += 1;
            if offsets.len() < MAX_MATCHES_PER_HIT {
                offsets.push(i);
            }
            i += needle.len();
        } else {
            i += 1;
        }
    }
    (offsets, total)
}

fn flatten_snippet(chars: &[char]) -> String {
    chars
        .iter()
        .map(|c| if *c == '\n' || *c == '\r' || *c == '\t' { ' ' } else { *c })
        .collect()
}

/// Snippet around the first literal match with `[` `]` around it; when no
/// literal match exists, the first 160 characters.
fn build_snippet(body: &str, query: &str, first_offset: Option<usize>) -> String {
    let chars: Vec<char> = body.chars().collect();
    let needle_len = fold_chars(query.trim()).len().max(1);
    if let Some(start) = first_offset {
        if start + needle_len <= chars.len() {
            let from = start.saturating_sub(50);
            let end = (start + needle_len + 70).min(chars.len());
            let mut out = String::new();
            if from > 0 {
                out.push('…');
            }
            out.push_str(&flatten_snippet(&chars[from..start]));
            out.push('[');
            out.push_str(&flatten_snippet(&chars[start..start + needle_len]));
            out.push(']');
            out.push_str(&flatten_snippet(&chars[start + needle_len..end]));
            if end < chars.len() {
                out.push('…');
            }
            return out;
        }
    }
    let end = 160.min(chars.len());
    let mut out = flatten_snippet(&chars[..end]);
    if end < chars.len() {
        out.push('…');
    }
    out
}

/// Refresh the search index for a scope (`None` = every live project).
/// Returns the number of containers re-indexed and the number of files
/// skipped because they were missing, unreadable, binary, or too large.
pub fn refresh(conn: &Connection, project_id: Option<&str>) -> AppResult<ContainerSearchRefresh> {
    // Rows for containers that are no longer live in this scope (trashed
    // containers, deleted projects) leave the index.
    for table in ["container_search_fts", "container_search_meta"] {
        let sql = format!(
            "DELETE FROM {table} WHERE container_id IN (\
             SELECT c.id FROM container c JOIN project p ON p.id=c.project_id \
             WHERE (?1 IS NULL OR c.project_id=?1) \
             AND (c.deleted_at IS NOT NULL OR p.deleted_at IS NOT NULL))"
        );
        conn.execute(&sql, params![project_id])?;
    }

    let projects: HashMap<String, String> = repositories::list_projects(conn)?
        .into_iter()
        .map(|p| (p.id, p.root_path))
        .collect();
    let containers = repositories::list_live_containers_for_library(conn, project_id)?;

    let mut indexed = 0usize;
    let mut skipped = 0usize;
    let tx = conn.unchecked_transaction()?;
    for container in &containers {
        let Some(root) = projects.get(&container.project_id) else {
            invalidate(&tx, &container.id)?;
            skipped += 1;
            continue;
        };
        let root = Path::new(root);
        let stat = match files::stat_under_root(root, &container.relative_path) {
            Ok(Some(stat)) => stat,
            _ => {
                invalidate(&tx, &container.id)?;
                skipped += 1;
                continue;
            }
        };
        if stat.size_bytes < 0 || stat.size_bytes as u64 > MAX_INDEXED_BYTES {
            invalidate(&tx, &container.id)?;
            skipped += 1;
            continue;
        }
        let meta: Option<(i64, i64)> = tx
            .query_row(
                "SELECT mtime,size_bytes FROM container_search_meta WHERE container_id=?1",
                params![container.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok();
        if meta == Some((stat.mtime, stat.size_bytes)) {
            continue;
        }
        let content = match files::read_text_file(root, &container.relative_path) {
            Ok((content, _)) => content,
            Err(_) => {
                invalidate(&tx, &container.id)?;
                skipped += 1;
                continue;
            }
        };
        if content.contains('\0') {
            invalidate(&tx, &container.id)?;
            skipped += 1;
            continue;
        }
        tx.execute(
            "DELETE FROM container_search_fts WHERE container_id=?1",
            params![container.id],
        )?;
        tx.execute(
            "INSERT INTO container_search_fts(container_id,title,body) VALUES(?1,?2,?3)",
            params![container.id, container.title, content],
        )?;
        tx.execute(
            "INSERT INTO container_search_meta(container_id,mtime,size_bytes,indexed_at) VALUES(?1,?2,?3,?4) \
             ON CONFLICT(container_id) DO UPDATE SET mtime=excluded.mtime, size_bytes=excluded.size_bytes, indexed_at=excluded.indexed_at",
            params![container.id, stat.mtime, stat.size_bytes, now_ms()],
        )?;
        indexed += 1;
    }
    tx.commit()?;
    Ok(ContainerSearchRefresh {
        indexed,
        skipped_count: skipped,
    })
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Refresh the scope, then query the index. Returns at most `MAX_HITS`
/// container hits, each with up to `MAX_MATCHES_PER_HIT` literal match offsets.
pub fn search_containers(
    conn: &Connection,
    project_id: Option<&str>,
    query: &str,
) -> AppResult<ContainerSearchResult> {
    let query = clean_query(query)?;
    let refreshed = refresh(conn, project_id)?;
    let mut result = ContainerSearchResult {
        query: query.clone(),
        hits: Vec::new(),
        skipped_count: refreshed.skipped_count,
    };
    let Some(expression) = fts_expression(&query) else {
        return Ok(result);
    };

    let mut stmt = conn.prepare(
        "SELECT container_search_fts.container_id, c.project_id, p.name, c.title, c.kind, \
                c.relative_path, container_search_fts.body \
         FROM container_search_fts \
         JOIN container c ON c.id = container_search_fts.container_id \
         JOIN project p ON p.id = c.project_id \
         WHERE container_search_fts MATCH ?1 \
           AND c.deleted_at IS NULL AND p.deleted_at IS NULL \
           AND (?2 IS NULL OR c.project_id = ?2) \
         ORDER BY bm25(container_search_fts) ASC, c.title COLLATE NOCASE ASC, \
                  container_search_fts.container_id ASC \
         LIMIT ?3",
    )?;
    let rows = stmt.query_map(params![expression, project_id, MAX_HITS as i64], |r| {
        Ok((
            r.get::<_, String>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
        ))
    })?;
    for row in rows {
        let (container_id, project_id, project_name, title, kind, relative_path, body) = row?;
        // Literal matches of the whole query first; when the words are split in
        // the file (an FTS token hit with no literal phrase), fall back to the
        // first word so the hit still reports a real match count and snippet.
        let (mut match_indexes, mut match_count) = literal_matches(&body, &query);
        let mut needle: &str = &query;
        if match_count == 0 {
            if let Some(word) = query.split_whitespace().next() {
                if word != query {
                    let (indexes, count) = literal_matches(&body, word);
                    match_indexes = indexes;
                    match_count = count;
                    needle = word;
                }
            }
        }
        let snippet = build_snippet(&body, needle, match_indexes.first().copied());
        result.hits.push(ContainerSearchHit {
            container_id,
            project_id,
            project_name,
            title,
            kind,
            relative_path,
            snippet,
            match_count,
            match_indexes,
        });
    }
    Ok(result)
}
