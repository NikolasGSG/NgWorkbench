//! Key/value settings service over the existing `settings` table (Phase 3
//! store; editor settings since E2). Pure rules live in
//! `core::editor_settings`; SQL lives in `repositories`.

use rusqlite::Connection;
use serde_json::Value;

use crate::core::editor_settings::{self, EditorSettingsPayload};
use crate::core::repositories;
use crate::error::AppResult;

/// Load one editor kind's settings. Missing rows use the defaults; invalid
/// stored JSON falls back to the defaults with `invalid_stored = true` so the
/// editor can show a notice and offer Reset to defaults.
pub fn get_editor_settings(conn: &Connection, kind: &str) -> AppResult<EditorSettingsPayload> {
    let key = editor_settings::settings_key(kind)?;
    let stored = repositories::get_setting(conn, &key)?;
    editor_settings::parse_stored(kind, stored.as_deref())
}

/// Validate and store one editor kind's settings; returns the canonical value.
/// Invalid input is refused and leaves the stored value unchanged.
pub fn set_editor_settings(
    conn: &Connection,
    kind: &str,
    value: &Value,
) -> AppResult<EditorSettingsPayload> {
    let key = editor_settings::settings_key(kind)?;
    let parsed = editor_settings::parse_input(kind, value)?;
    let json = editor_settings::serialize(kind, &parsed)?;
    repositories::set_setting(conn, &key, &json)?;
    Ok(EditorSettingsPayload {
        kind: kind.to_string(),
        settings: parsed,
        invalid_stored: false,
    })
}
