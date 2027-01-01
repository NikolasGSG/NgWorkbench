//! Per-window workspace session state (D-014 / D-032): the logical state of
//! one window (active project/studio, ordered artifact tabs, inspector)
//! persisted in `window_session` and restored on launch. Pure tab open/close
//! rules live in the frontend (`src/workspace/state.ts`); this module owns
//! storage shape, sanitisation against the cache, and cross-window lookup.

use std::collections::HashSet;

use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

use crate::core::domain::now_ms;
use crate::error::{AppError, AppResult, ErrorKind};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TabRef {
    pub entity_type: String,
    pub entity_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub active_project_id: Option<String>,
    pub active_studio: String,
    pub tabs: Vec<TabRef>,
    pub active_tab: Option<TabRef>,
    pub inspector_open: bool,
}

impl Default for WindowState {
    fn default() -> Self {
        Self {
            active_project_id: None,
            active_studio: "plan".to_string(),
            tabs: Vec::new(),
            active_tab: None,
            inspector_open: true,
        }
    }
}

/// Shape normalisation without DB access: dedupe tabs (first occurrence
/// wins), default an empty studio, and keep `active_tab` inside `tabs`.
fn normalize_shape(state: &mut WindowState) {
    if state.active_studio.trim().is_empty() {
        state.active_studio = "plan".to_string();
    }
    let mut seen = HashSet::new();
    state.tabs.retain(|t| seen.insert((t.entity_type.clone(), t.entity_id.clone())));
    let active_ok = state
        .active_tab
        .as_ref()
        .map(|a| state.tabs.contains(a))
        .unwrap_or(false);
    if !active_ok {
        state.active_tab = state.tabs.last().cloned();
    }
}

pub fn save_window_session(conn: &Connection, label: &str, state: &WindowState) -> AppResult<()> {
    if label.trim().is_empty() {
        return Err(AppError::new(
            ErrorKind::Validation,
            "window label must not be empty",
        ));
    }
    let mut normalized = state.clone();
    normalize_shape(&mut normalized);
    let now = now_ms();
    conn.execute(
        "INSERT INTO window_session(label,active_project_id,state,updated_at) VALUES(?1,?2,?3,?4)
         ON CONFLICT(label) DO UPDATE SET active_project_id=excluded.active_project_id,
           state=excluded.state, updated_at=excluded.updated_at",
        params![
            label,
            normalized.active_project_id,
            serde_json::to_string(&normalized)?,
            now
        ],
    )?;
    Ok(())
}

/// Load a stored session. A missing row or corrupt JSON is `None` — the
/// caller falls back to `WindowState::default()` (D-032 restoration rule).
pub fn load_window_session(conn: &Connection, label: &str) -> AppResult<Option<WindowState>> {
    let stored: Option<String> = conn
        .query_row(
            "SELECT state FROM window_session WHERE label=?1",
            [label],
            |r| r.get(0),
        )
        .ok();
    let Some(raw) = stored else {
        return Ok(None);
    };
    let mut state: WindowState = match serde_json::from_str(&raw) {
        Ok(s) => s,
        Err(_) => return Ok(None),
    };
    normalize_shape(&mut state);
    Ok(Some(state))
}

fn build_file_tab_active(conn: &Connection, tab_id: &str) -> AppResult<bool> {
    let Some((repo_id, relative_path)) = crate::core::build::parse_build_file_tab_id(tab_id)
    else {
        return Ok(false);
    };
    if crate::core::domain::validate_relative_path(&relative_path).is_err() {
        return Ok(false);
    }
    let root: String = match conn.query_row(
        "SELECT path FROM build_repo WHERE id=?1 AND deleted_at IS NULL",
        [&repo_id],
        |r| r.get(0),
    ) {
        Ok(root) => root,
        Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(false),
        Err(e) => return Err(e.into()),
    };
    let root_path = std::path::Path::new(&root);
    let Ok(canon_root) = root_path.canonicalize() else {
        return Ok(false);
    };
    let file = canon_root.join(&relative_path);
    let Ok(canon_file) = file.canonicalize() else {
        return Ok(false);
    };
    Ok(canon_file.is_file() && canon_file.starts_with(&canon_root))
}

fn tab_target_active(conn: &Connection, tab: &TabRef) -> AppResult<bool> {
    if tab.entity_type == "build_file" {
        return build_file_tab_active(conn, &tab.entity_id);
    }
    let table = match tab.entity_type.as_str() {
        "project" => "project",
        "task" => "task",
        "note" => "note",
        "research_source" => "research_source",
        "decision_log" => "decision_log",
        "container" => "container",
        _ => return Ok(false),
    };
    let n: i64 = conn.query_row(
        &format!("SELECT count(*) FROM {table} WHERE id=?1 AND deleted_at IS NULL"),
        [&tab.entity_id],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Drop tabs whose target is missing or soft-deleted, and clear an active
/// project that no longer exists (D-032 restoration rules).
pub fn sanitize_window_state(conn: &Connection, state: &WindowState) -> AppResult<WindowState> {
    let mut clean = state.clone();
    let mut kept = Vec::new();
    for tab in &clean.tabs {
        if tab_target_active(conn, tab)? {
            kept.push(tab.clone());
        }
    }
    clean.tabs = kept;
    if let Some(project_id) = &clean.active_project_id {
        let project_ok = tab_target_active(
            conn,
            &TabRef {
                entity_type: "project".to_string(),
                entity_id: project_id.clone(),
            },
        )?;
        if !project_ok {
            clean.active_project_id = None;
        }
    }
    normalize_shape(&mut clean);
    Ok(clean)
}

/// First window (excluding `exclude_label`) whose stored tabs contain the
/// artifact, in label order for determinism. Used by clarified D-014
/// default-open focusing across windows.
pub fn find_artifact_window(
    conn: &Connection,
    entity_type: &str,
    entity_id: &str,
    exclude_label: &str,
) -> AppResult<Option<String>> {
    let mut stmt = conn.prepare("SELECT label,state FROM window_session ORDER BY label")?;
    let rows = stmt.query_map([], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (label, raw) = row?;
        if label == exclude_label {
            continue;
        }
        if let Ok(state) = serde_json::from_str::<WindowState>(&raw) {
            if state
                .tabs
                .iter()
                .any(|t| t.entity_type == entity_type && t.entity_id == entity_id)
            {
                return Ok(Some(label));
            }
        }
    }
    Ok(None)
}
