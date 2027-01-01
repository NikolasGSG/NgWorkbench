//! Pure per-editor settings rules (Editors upgrade E2, C5): typed defaults,
//! allowed ranges, strict validation, and JSON parse/serialize. No I/O.
//! Stored as typed JSON in the existing `settings` table under
//! `editor.settings.<kind>`; the frontend mirrors these rules in
//! `src/studios/create/editor-settings.ts`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{AppError, AppResult, ErrorKind};

pub const EDITOR_KINDS: [&str; 4] = ["document", "slides", "spreadsheet", "canvas"];
pub const SLIDE_THEMES: [&str; 4] = ["paper", "forest", "ink", "sunset"];
pub const NUMBER_DISPLAYS: [&str; 8] = [
    "general",
    "fixed0",
    "fixed1",
    "fixed2",
    "fixed3",
    "fixed4",
    "thousands",
    "percent",
];
pub const AUTOSAVE_MIN_SECONDS: u32 = 5;
pub const AUTOSAVE_MAX_SECONDS: u32 = 300;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DocumentSettings {
    pub word_wrap: bool,
    pub font_size: u32,
    pub tab_size: u32,
    pub autosave_seconds: u32,
    pub trim_trailing_spaces: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SlidesSettings {
    pub theme: String,
    pub word_limit: u32,
    pub autosave_seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SpreadsheetSettings {
    pub font_size: u32,
    pub autosave_seconds: u32,
    pub number_display: String,
    pub freeze_header: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanvasSettings {
    pub autosave_seconds: u32,
    pub snap_default: bool,
}

/// One kind's typed settings. Serialized untagged, so the wire shape is the
/// bare per-kind object (`{ "wordWrap": true, ... }`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum EditorSettingsValues {
    Document(DocumentSettings),
    Slides(SlidesSettings),
    Spreadsheet(SpreadsheetSettings),
    Canvas(CanvasSettings),
}

/// Wire payload for both settings commands: the kind, the canonical settings,
/// and whether invalid stored JSON had to be replaced by defaults.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EditorSettingsPayload {
    pub kind: String,
    pub settings: EditorSettingsValues,
    pub invalid_stored: bool,
}

fn validation(message: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Validation, message)
}

fn check_number(field: &str, value: u32, min: u32, max: u32) -> AppResult<()> {
    if value < min || value > max {
        return Err(validation(format!(
            "{field} must be a whole number between {min} and {max}"
        )));
    }
    Ok(())
}

fn check_choice(field: &str, value: &str, allowed: &[&str]) -> AppResult<()> {
    if !allowed.contains(&value) {
        return Err(validation(format!(
            "{field} must be one of: {}",
            allowed.join(", ")
        )));
    }
    Ok(())
}

pub fn document_defaults() -> DocumentSettings {
    DocumentSettings {
        word_wrap: true,
        font_size: 14,
        tab_size: 2,
        autosave_seconds: 15,
        trim_trailing_spaces: false,
    }
}

pub fn slides_defaults() -> SlidesSettings {
    SlidesSettings {
        theme: "paper".to_string(),
        word_limit: 40,
        autosave_seconds: 15,
    }
}

pub fn spreadsheet_defaults() -> SpreadsheetSettings {
    SpreadsheetSettings {
        font_size: 13,
        autosave_seconds: 15,
        number_display: "general".to_string(),
        freeze_header: false,
    }
}

pub fn canvas_defaults() -> CanvasSettings {
    CanvasSettings {
        autosave_seconds: 15,
        snap_default: true,
    }
}

/// Settings table key for one editor kind; unknown kinds are refused.
pub fn settings_key(kind: &str) -> AppResult<String> {
    if !EDITOR_KINDS.contains(&kind) {
        return Err(validation(format!("unknown editor kind: {kind}")));
    }
    Ok(format!("editor.settings.{kind}"))
}

/// Defaults for one editor kind.
pub fn defaults_for(kind: &str) -> AppResult<EditorSettingsValues> {
    match kind {
        "document" => Ok(EditorSettingsValues::Document(document_defaults())),
        "slides" => Ok(EditorSettingsValues::Slides(slides_defaults())),
        "spreadsheet" => Ok(EditorSettingsValues::Spreadsheet(spreadsheet_defaults())),
        "canvas" => Ok(EditorSettingsValues::Canvas(canvas_defaults())),
        _ => Err(validation(format!("unknown editor kind: {kind}"))),
    }
}

fn validate_document(s: &DocumentSettings) -> AppResult<()> {
    check_number("fontSize", s.font_size, 12, 24)?;
    if !matches!(s.tab_size, 2 | 4 | 8) {
        return Err(validation("tabSize must be 2, 4, or 8"));
    }
    check_number(
        "autosaveSeconds",
        s.autosave_seconds,
        AUTOSAVE_MIN_SECONDS,
        AUTOSAVE_MAX_SECONDS,
    )
}

fn validate_slides(s: &SlidesSettings) -> AppResult<()> {
    check_choice("theme", &s.theme, &SLIDE_THEMES)?;
    check_number("wordLimit", s.word_limit, 10, 200)?;
    check_number(
        "autosaveSeconds",
        s.autosave_seconds,
        AUTOSAVE_MIN_SECONDS,
        AUTOSAVE_MAX_SECONDS,
    )
}

fn validate_spreadsheet(s: &SpreadsheetSettings) -> AppResult<()> {
    check_number("fontSize", s.font_size, 12, 20)?;
    check_choice("numberDisplay", &s.number_display, &NUMBER_DISPLAYS)?;
    check_number(
        "autosaveSeconds",
        s.autosave_seconds,
        AUTOSAVE_MIN_SECONDS,
        AUTOSAVE_MAX_SECONDS,
    )
}

fn validate_canvas(s: &CanvasSettings) -> AppResult<()> {
    check_number(
        "autosaveSeconds",
        s.autosave_seconds,
        AUTOSAVE_MIN_SECONDS,
        AUTOSAVE_MAX_SECONDS,
    )
}

/// Strictly parse and validate one kind's settings input. Unknown fields,
/// missing fields, wrong types, and out-of-range values are refused.
pub fn parse_input(kind: &str, input: &Value) -> AppResult<EditorSettingsValues> {
    match kind {
        "document" => {
            let parsed: DocumentSettings = serde_json::from_value(input.clone())
                .map_err(|e| validation(format!("invalid document settings: {e}")))?;
            validate_document(&parsed)?;
            Ok(EditorSettingsValues::Document(parsed))
        }
        "slides" => {
            let parsed: SlidesSettings = serde_json::from_value(input.clone())
                .map_err(|e| validation(format!("invalid slides settings: {e}")))?;
            validate_slides(&parsed)?;
            Ok(EditorSettingsValues::Slides(parsed))
        }
        "spreadsheet" => {
            let parsed: SpreadsheetSettings = serde_json::from_value(input.clone())
                .map_err(|e| validation(format!("invalid spreadsheet settings: {e}")))?;
            validate_spreadsheet(&parsed)?;
            Ok(EditorSettingsValues::Spreadsheet(parsed))
        }
        "canvas" => {
            let parsed: CanvasSettings = serde_json::from_value(input.clone())
                .map_err(|e| validation(format!("invalid canvas settings: {e}")))?;
            validate_canvas(&parsed)?;
            Ok(EditorSettingsValues::Canvas(parsed))
        }
        _ => Err(validation(format!("unknown editor kind: {kind}"))),
    }
}

/// Parse a value stored in the settings table. A missing value uses the
/// defaults with no notice; malformed, wrong-shaped, or out-of-range stored
/// JSON falls back to the defaults with `invalid_stored = true`.
pub fn parse_stored(kind: &str, stored: Option<&str>) -> AppResult<EditorSettingsPayload> {
    let defaults = defaults_for(kind)?;
    let Some(text) = stored else {
        return Ok(EditorSettingsPayload {
            kind: kind.to_string(),
            settings: defaults,
            invalid_stored: false,
        });
    };
    let parsed = serde_json::from_str::<Value>(text)
        .map_err(|e| validation(format!("invalid stored settings: {e}")))
        .and_then(|value| parse_input(kind, &value));
    match parsed {
        Ok(settings) => Ok(EditorSettingsPayload {
            kind: kind.to_string(),
            settings,
            invalid_stored: false,
        }),
        Err(_) => Ok(EditorSettingsPayload {
            kind: kind.to_string(),
            settings: defaults,
            invalid_stored: true,
        }),
    }
}

/// Canonical JSON for a validated settings value; the value must match the kind.
pub fn serialize(kind: &str, values: &EditorSettingsValues) -> AppResult<String> {
    let matches = matches!(
        (kind, values),
        ("document", EditorSettingsValues::Document(_))
            | ("slides", EditorSettingsValues::Slides(_))
            | ("spreadsheet", EditorSettingsValues::Spreadsheet(_))
            | ("canvas", EditorSettingsValues::Canvas(_))
    );
    if !matches {
        return Err(validation(format!(
            "settings do not match editor kind: {kind}"
        )));
    }
    serde_json::to_string(values)
        .map_err(|e| validation(format!("could not serialize settings: {e}")))
}
