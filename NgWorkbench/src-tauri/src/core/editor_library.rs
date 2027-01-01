//! Create studio library service (E8, C15): recorded opens, pins, and the
//! combined library listing used by the Create Pinned/Recent groups and the
//! shell quick open. Recents and pins live in the cache DB
//! (`container_recent`, `container_pin`). Trashed containers and deleted
//! projects are excluded from the listing; pins stay in the database while a
//! container is in the Trash, so Restore brings the pin back.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::Connection;
use serde::Serialize;

use crate::core::create_studio::{self, ContainerInfo};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

/// Recent rows kept in the cache DB (oldest rows are pruned on write, §6.4).
pub const RECENT_KEEP: usize = 50;
/// Recent entries shown in the Create studio Recent group (§6.4).
pub const RECENT_SHOWN: usize = 10;

/// One live container with its library facts.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    pub container: ContainerInfo,
    pub pinned: bool,
    pub pinned_at: Option<i64>,
    pub last_opened_at: Option<i64>,
    pub open_count: i64,
}

/// Live containers in scope, ordered for quick open: pinned first (newest pin
/// first, then title), then recently opened (newest open first, then title),
/// then the rest by title.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContainerLibrary {
    pub entries: Vec<LibraryEntry>,
}

fn window_segment(value: &str) -> AppResult<String> {
    let trimmed = value.trim();
    let ok = !trimmed.is_empty()
        && trimmed.len() <= 128
        && trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if ok {
        Ok(trimmed.to_string())
    } else {
        Err(AppError::new(
            ErrorKind::Validation,
            format!("window label is not valid: {value}"),
        ))
    }
}

fn sort_key(entry: &LibraryEntry) -> (u8, i64, String, String) {
    let title = entry.container.title.to_lowercase();
    match (entry.pinned, entry.pinned_at, entry.last_opened_at) {
        (true, at, _) => (0, -(at.unwrap_or(0)), title, entry.container.id.clone()),
        (false, _, Some(at)) => (1, -at, title, entry.container.id.clone()),
        (false, _, None) => (2, 0, title, entry.container.id.clone()),
    }
}

fn sort_entries(entries: &mut [LibraryEntry]) {
    entries.sort_by_key(sort_key);
}

/// Record that a live container was opened by the given window. Recent
/// duplicates update their time and open count instead of adding rows.
pub fn record_container_opened(
    conn: &Connection,
    id: &str,
    window_label: Option<&str>,
) -> AppResult<()> {
    let (container, _project) = create_studio::load_live(conn, id)?;
    let window = match window_label {
        Some(label) => Some(window_segment(label)?),
        None => None,
    };
    repositories::record_container_opened(conn, &container.id, window.as_deref(), RECENT_KEEP)
}

/// Pin or unpin a live container. A pin is a plain row without a user field;
/// trashing the container keeps the row hidden until Restore.
pub fn set_container_pinned(conn: &Connection, id: &str, pinned: bool) -> AppResult<()> {
    let (container, _project) = create_studio::load_live(conn, id)?;
    repositories::set_container_pin(conn, &container.id, pinned)
}

/// Library listing for the Create studio and quick open. `project_id` limits
/// the listing to one live project; `None` lists every live project.
pub fn list_container_library(
    conn: &Connection,
    project_id: Option<&str>,
) -> AppResult<ContainerLibrary> {
    let containers = repositories::list_live_containers_for_library(conn, project_id)?;
    let pins: HashMap<String, i64> = repositories::list_container_pins(conn)?.into_iter().collect();
    let recents: HashMap<String, (i64, i64)> = repositories::list_container_recent(conn, RECENT_KEEP)?
        .into_iter()
        .map(|(id, at, count)| (id, (at, count)))
        .collect();
    let mut roots: HashMap<String, String> = HashMap::new();
    let mut entries = Vec::with_capacity(containers.len());
    for container in containers {
        if !roots.contains_key(&container.project_id) {
            let root = repositories::get_project(conn, &container.project_id)?
                .map(|p| p.root_path)
                .unwrap_or_default();
            roots.insert(container.project_id.clone(), root);
        }
        let root = roots
            .get(&container.project_id)
            .map(String::as_str)
            .unwrap_or("");
        let info = create_studio::info(Path::new(root), &container)?;
        let pinned_at = pins.get(&container.id).copied();
        let recent = recents.get(&container.id).copied();
        entries.push(LibraryEntry {
            container: info,
            pinned: pinned_at.is_some(),
            pinned_at,
            last_opened_at: recent.map(|(at, _)| at),
            open_count: recent.map(|(_, count)| count).unwrap_or(0),
        });
    }
    sort_entries(&mut entries);
    Ok(ContainerLibrary { entries })
}
