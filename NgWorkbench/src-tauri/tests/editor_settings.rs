//! Per-editor settings tests (E2): pure defaults/ranges/round-trip, strict
//! validation, invalid-stored fallback, and the SQLCipher settings table
//! round-trip (existing `settings` key/value table, no migration).

use std::path::PathBuf;

use ngworkbench_lib::core::editor_settings::{
    self, CanvasSettings, DocumentSettings, EditorSettingsValues, SlidesSettings,
    SpreadsheetSettings, AUTOSAVE_MAX_SECONDS, AUTOSAVE_MIN_SECONDS, NUMBER_DISPLAYS,
    SLIDE_THEMES,
};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::core::settings;
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;
use serde_json::{json, Value};

const KEY: [u8; 32] = [33u8; 32];

fn temp_conn(name: &str) -> (PathBuf, Connection) {
    let dir = std::env::temp_dir().join(format!("ngw-settings-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
    (dir, conn)
}

fn cleanup(dir: PathBuf, conn: Connection) {
    drop(conn);
    let _ = std::fs::remove_dir_all(&dir);
}

fn doc_json() -> Value {
    json!({
        "wordWrap": true,
        "fontSize": 14,
        "tabSize": 2,
        "autosaveSeconds": 15,
        "trimTrailingSpaces": false
    })
}

fn slides_json() -> Value {
    json!({ "theme": "paper", "wordLimit": 40, "autosaveSeconds": 15 })
}

fn spreadsheet_json() -> Value {
    json!({
        "fontSize": 13,
        "autosaveSeconds": 15,
        "numberDisplay": "general",
        "freezeHeader": false
    })
}

fn canvas_json() -> Value {
    json!({ "autosaveSeconds": 15, "snapDefault": true })
}

#[test]
fn defaults_match_the_documented_values() {
    assert_eq!(
        editor_settings::document_defaults(),
        DocumentSettings {
            word_wrap: true,
            font_size: 14,
            tab_size: 2,
            autosave_seconds: 15,
            trim_trailing_spaces: false,
        }
    );
    assert_eq!(
        editor_settings::slides_defaults(),
        SlidesSettings {
            theme: "paper".to_string(),
            word_limit: 40,
            autosave_seconds: 15,
        }
    );
    assert_eq!(
        editor_settings::spreadsheet_defaults(),
        SpreadsheetSettings {
            font_size: 13,
            autosave_seconds: 15,
            number_display: "general".to_string(),
            freeze_header: false,
        }
    );
    assert_eq!(
        editor_settings::canvas_defaults(),
        CanvasSettings {
            autosave_seconds: 15,
            snap_default: true,
        }
    );
    assert_eq!(
        editor_settings::parse_input("document", &doc_json()).unwrap(),
        EditorSettingsValues::Document(editor_settings::document_defaults())
    );
    assert_eq!(
        editor_settings::parse_input("slides", &slides_json()).unwrap(),
        EditorSettingsValues::Slides(editor_settings::slides_defaults())
    );
    assert_eq!(
        editor_settings::parse_input("spreadsheet", &spreadsheet_json()).unwrap(),
        EditorSettingsValues::Spreadsheet(editor_settings::spreadsheet_defaults())
    );
    assert_eq!(
        editor_settings::parse_input("canvas", &canvas_json()).unwrap(),
        EditorSettingsValues::Canvas(editor_settings::canvas_defaults())
    );
}

#[test]
fn every_kind_round_trips_through_json() {
    let cases = [
        ("document", doc_json()),
        ("slides", slides_json()),
        ("spreadsheet", spreadsheet_json()),
        ("canvas", canvas_json()),
    ];
    for (kind, input) in cases {
        let values = editor_settings::parse_input(kind, &input).unwrap();
        let stored = editor_settings::serialize(kind, &values).unwrap();
        let parsed: Value = serde_json::from_str(&stored).unwrap();
        assert_eq!(parsed, input, "canonical JSON for {kind}");
        assert_eq!(editor_settings::parse_input(kind, &parsed).unwrap(), values);

        let payload = editor_settings::parse_stored(kind, Some(&stored)).unwrap();
        assert_eq!(payload.kind, kind);
        assert!(!payload.invalid_stored);
        assert_eq!(payload.settings, values);
    }
}

#[test]
fn boundary_values_are_accepted() {
    for font in [12u32, 24] {
        let mut value = doc_json();
        value["fontSize"] = json!(font);
        assert!(editor_settings::parse_input("document", &value).is_ok());
    }
    for tab in [2u32, 4, 8] {
        let mut value = doc_json();
        value["tabSize"] = json!(tab);
        assert!(editor_settings::parse_input("document", &value).is_ok());
    }
    for autosave in [AUTOSAVE_MIN_SECONDS, AUTOSAVE_MAX_SECONDS] {
        let mut value = doc_json();
        value["autosaveSeconds"] = json!(autosave);
        assert!(editor_settings::parse_input("document", &value).is_ok());
        let mut value = canvas_json();
        value["autosaveSeconds"] = json!(autosave);
        assert!(editor_settings::parse_input("canvas", &value).is_ok());
    }
    for limit in [10u32, 200] {
        let mut value = slides_json();
        value["wordLimit"] = json!(limit);
        assert!(editor_settings::parse_input("slides", &value).is_ok());
    }
    for theme in SLIDE_THEMES {
        let mut value = slides_json();
        value["theme"] = json!(theme);
        assert!(editor_settings::parse_input("slides", &value).is_ok());
    }
    for mode in NUMBER_DISPLAYS {
        let mut value = spreadsheet_json();
        value["numberDisplay"] = json!(mode);
        assert!(editor_settings::parse_input("spreadsheet", &value).is_ok());
    }
    for font in [12u32, 20] {
        let mut value = spreadsheet_json();
        value["fontSize"] = json!(font);
        assert!(editor_settings::parse_input("spreadsheet", &value).is_ok());
    }
    let mut value = canvas_json();
    value["snapDefault"] = json!(false);
    assert!(editor_settings::parse_input("canvas", &value).is_ok());
}

#[test]
fn out_of_range_values_are_rejected() {
    let cases: Vec<(&str, Value)> = vec![
        ("document", {
            let mut v = doc_json();
            v["fontSize"] = json!(11);
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["fontSize"] = json!(25);
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["tabSize"] = json!(3);
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["autosaveSeconds"] = json!(4);
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["autosaveSeconds"] = json!(301);
            v
        }),
        ("slides", {
            let mut v = slides_json();
            v["wordLimit"] = json!(9);
            v
        }),
        ("slides", {
            let mut v = slides_json();
            v["wordLimit"] = json!(201);
            v
        }),
        ("slides", {
            let mut v = slides_json();
            v["autosaveSeconds"] = json!(301);
            v
        }),
        ("spreadsheet", {
            let mut v = spreadsheet_json();
            v["fontSize"] = json!(11);
            v
        }),
        ("spreadsheet", {
            let mut v = spreadsheet_json();
            v["fontSize"] = json!(21);
            v
        }),
        ("spreadsheet", {
            let mut v = spreadsheet_json();
            v["autosaveSeconds"] = json!(4);
            v
        }),
        ("canvas", {
            let mut v = canvas_json();
            v["autosaveSeconds"] = json!(4);
            v
        }),
        ("canvas", {
            let mut v = canvas_json();
            v["autosaveSeconds"] = json!(301);
            v
        }),
    ];
    for (kind, value) in cases {
        let error = editor_settings::parse_input(kind, &value).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Validation, "{kind}: {value}");
    }
}

#[test]
fn unknown_choices_and_bad_shapes_are_rejected() {
    let cases: Vec<(&str, Value)> = vec![
        ("slides", {
            let mut v = slides_json();
            v["theme"] = json!("neon");
            v
        }),
        ("spreadsheet", {
            let mut v = spreadsheet_json();
            v["numberDisplay"] = json!("fixed5");
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["extra"] = json!(true);
            v
        }),
        ("canvas", {
            let mut v = canvas_json();
            v.as_object_mut().unwrap().remove("snapDefault");
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["fontSize"] = json!("14");
            v
        }),
        ("document", {
            let mut v = doc_json();
            v["fontSize"] = json!(14.5);
            v
        }),
        ("slides", {
            let mut v = slides_json();
            v["wordLimit"] = json!(-1);
            v
        }),
        ("canvas", {
            let mut v = canvas_json();
            v["snapDefault"] = json!("yes");
            v
        }),
    ];
    for (kind, value) in cases {
        let error = editor_settings::parse_input(kind, &value).unwrap_err();
        assert_eq!(error.kind, ErrorKind::Validation, "{kind}: {value}");
    }
}

#[test]
fn missing_or_invalid_stored_json_falls_back_with_flag() {
    let defaults = EditorSettingsValues::Document(editor_settings::document_defaults());

    let missing = editor_settings::parse_stored("document", None).unwrap();
    assert_eq!(missing.settings, defaults);
    assert!(!missing.invalid_stored);

    for bad in [
        "{not json",
        "null",
        "[]",
        r#"{"wordWrap":true}"#,
        r#"{"wordWrap":true,"fontSize":99,"tabSize":2,"autosaveSeconds":15,"trimTrailingSpaces":false}"#,
        r#"{"wordWrap":true,"fontSize":14,"tabSize":2,"autosaveSeconds":15,"trimTrailingSpaces":false,"unknown":1}"#,
    ] {
        let payload = editor_settings::parse_stored("document", Some(bad)).unwrap();
        assert_eq!(payload.settings, defaults, "stored: {bad}");
        assert!(payload.invalid_stored, "stored: {bad}");
    }

    let error = editor_settings::parse_stored("not-a-kind", None).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
}

#[test]
fn settings_keys_and_serialize_match_kind() {
    for kind in editor_settings::EDITOR_KINDS {
        assert_eq!(
            editor_settings::settings_key(kind).unwrap(),
            format!("editor.settings.{kind}")
        );
    }
    assert_eq!(
        editor_settings::settings_key("builder").unwrap_err().kind,
        ErrorKind::Validation
    );
    let values = EditorSettingsValues::Canvas(editor_settings::canvas_defaults());
    let error = editor_settings::serialize("document", &values).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
}

#[test]
fn db_editor_settings_round_trip_in_the_settings_table() {
    let (dir, conn) = temp_conn("roundtrip");

    let loaded = settings::get_editor_settings(&conn, "document").unwrap();
    assert!(!loaded.invalid_stored);
    assert_eq!(
        loaded.settings,
        EditorSettingsValues::Document(editor_settings::document_defaults())
    );

    let mut custom = doc_json();
    custom["fontSize"] = json!(20);
    custom["wordWrap"] = json!(false);
    custom["tabSize"] = json!(4);
    custom["trimTrailingSpaces"] = json!(true);
    let saved = settings::set_editor_settings(&conn, "document", &custom).unwrap();
    assert!(!saved.invalid_stored);
    assert_eq!(
        saved.settings,
        EditorSettingsValues::Document(DocumentSettings {
            word_wrap: false,
            font_size: 20,
            tab_size: 4,
            autosave_seconds: 15,
            trim_trailing_spaces: true,
        })
    );

    let raw = repositories::get_setting(&conn, "editor.settings.document")
        .unwrap()
        .unwrap();
    let raw_value: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(raw_value["fontSize"], json!(20));
    let updated_at: i64 = conn
        .query_row(
            "SELECT updated_at FROM settings WHERE key='editor.settings.document'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(updated_at > 0);

    let loaded = settings::get_editor_settings(&conn, "document").unwrap();
    assert!(!loaded.invalid_stored);
    assert_eq!(loaded.settings, saved.settings);

    // Other kinds keep their own rows and defaults.
    let slides = settings::set_editor_settings(
        &conn,
        "slides",
        &json!({ "theme": "ink", "wordLimit": 80, "autosaveSeconds": 30 }),
    )
    .unwrap();
    assert_eq!(
        slides.settings,
        EditorSettingsValues::Slides(SlidesSettings {
            theme: "ink".to_string(),
            word_limit: 80,
            autosave_seconds: 30,
        })
    );
    let document_again = settings::get_editor_settings(&conn, "document").unwrap();
    assert_eq!(document_again.settings, saved.settings);
    let spreadsheet = settings::get_editor_settings(&conn, "spreadsheet").unwrap();
    assert_eq!(
        spreadsheet.settings,
        EditorSettingsValues::Spreadsheet(editor_settings::spreadsheet_defaults())
    );

    // A second save overwrites the same key.
    let overwritten = settings::set_editor_settings(
        &conn,
        "document",
        &doc_json(),
    )
    .unwrap();
    assert_eq!(
        overwritten.settings,
        EditorSettingsValues::Document(editor_settings::document_defaults())
    );
    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM settings", [], |row| row.get(0))
        .unwrap();
    assert_eq!(count, 2, "one row per written editor kind");
    cleanup(dir, conn);
}

#[test]
fn db_invalid_stored_json_falls_back_and_reset_clears_the_flag() {
    let (dir, conn) = temp_conn("fallback");
    repositories::set_setting(&conn, "editor.settings.slides", "not json").unwrap();

    let loaded = settings::get_editor_settings(&conn, "slides").unwrap();
    assert!(loaded.invalid_stored);
    assert_eq!(
        loaded.settings,
        EditorSettingsValues::Slides(editor_settings::slides_defaults())
    );

    let reset = settings::set_editor_settings(&conn, "slides", &slides_json()).unwrap();
    assert!(!reset.invalid_stored);
    let loaded = settings::get_editor_settings(&conn, "slides").unwrap();
    assert!(!loaded.invalid_stored);
    assert_eq!(loaded.settings, reset.settings);
    cleanup(dir, conn);
}

#[test]
fn db_invalid_input_is_refused_and_keeps_the_stored_value() {
    let (dir, conn) = temp_conn("refuse");
    let valid = json!({
        "fontSize": 16,
        "autosaveSeconds": 45,
        "numberDisplay": "percent",
        "freezeHeader": true
    });
    let saved = settings::set_editor_settings(&conn, "spreadsheet", &valid).unwrap();

    let bad = json!({
        "fontSize": 99,
        "autosaveSeconds": 45,
        "numberDisplay": "percent",
        "freezeHeader": true
    });
    let error = settings::set_editor_settings(&conn, "spreadsheet", &bad).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
    let loaded = settings::get_editor_settings(&conn, "spreadsheet").unwrap();
    assert_eq!(loaded.settings, saved.settings);

    let error = settings::set_editor_settings(&conn, "unknown", &json!({})).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
    let error = settings::get_editor_settings(&conn, "unknown").unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
    cleanup(dir, conn);
}
