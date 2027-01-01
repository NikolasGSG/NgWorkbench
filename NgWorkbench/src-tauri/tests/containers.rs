//! Pure Create studio container rule tests (Stage B). No I/O.

use std::collections::HashSet;

use ngworkbench_lib::core::containers::{
    collision_free_relative_path, current_os, default_relative_path, open_command, slugify,
    template_by_id, ContainerKind, TEMPLATES,
};
use ngworkbench_lib::error::ErrorKind;

#[test]
fn kinds_round_trip_names_folders_and_extensions() {
    let expected = [
        (ContainerKind::Document, "document", "documents", "md"),
        (ContainerKind::Slides, "slides", "slides", "md"),
        (ContainerKind::Spreadsheet, "spreadsheet", "spreadsheets", "csv"),
        (ContainerKind::Canvas, "canvas", "canvases", "canvas"),
    ];
    assert_eq!(ContainerKind::ALL.len(), 4);
    for (kind, name, folder, ext) in expected {
        assert_eq!(kind.as_str(), name);
        assert_eq!(ContainerKind::parse(name).unwrap(), kind);
        assert_eq!(kind.folder(), folder);
        assert_eq!(kind.extension(), ext);
        assert!(ContainerKind::ALL.contains(&kind));
    }
    for bad in ["slideshow", "", "Document", "documents"] {
        let err = ContainerKind::parse(bad).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation);
    }
}

#[test]
fn starter_content_is_plain_documented_text() {
    assert_eq!(ContainerKind::Document.starter_content("My Doc"), "# My Doc\n\n");

    let slides = ContainerKind::Slides.starter_content("Deck");
    assert!(slides.starts_with("# Deck\n"));
    assert!(slides.contains("\n## Slide 1\n"));

    let sheet = ContainerKind::Spreadsheet.starter_content("Plan \"A\"");
    assert_eq!(sheet, "Item,Notes\n\"Plan \"\"A\"\"\",\n");
    assert_eq!(sheet.lines().count(), 2);

    let canvas = ContainerKind::Canvas.starter_content("Board");
    let json: serde_json::Value = serde_json::from_str(&canvas).unwrap();
    assert_eq!(json["nodes"], serde_json::json!([]));
    assert_eq!(json["edges"], serde_json::json!([]));
    assert_eq!(json.as_object().unwrap().len(), 2);
}

#[test]
fn slugify_makes_safe_lowercase_slugs() {
    assert_eq!(slugify("My Project: Plan!"), "my-project-plan");
    assert_eq!(slugify("  Hello --- World  "), "hello-world");
    assert_eq!(slugify("Plan A/B"), "plan-a-b");
    assert_eq!(slugify("Café Notes"), "café-notes");
    assert_eq!(slugify("2026 Budget"), "2026-budget");
    assert_eq!(slugify("!!!"), "untitled");
    assert_eq!(slugify("   "), "untitled");
    assert_eq!(slugify(""), "untitled");
}

#[test]
fn slugify_caps_length_without_trailing_separator() {
    let long = "word ".repeat(40);
    let slug = slugify(&long);
    assert!(slug.chars().count() <= 48);
    assert!(!slug.ends_with('-'));
    assert!(slug.starts_with("word-word"));
    let single = "a".repeat(80);
    assert_eq!(slugify(&single).chars().count(), 48);
}

#[test]
fn default_paths_use_the_kind_folder_and_extension() {
    assert_eq!(
        default_relative_path(ContainerKind::Document, "My Doc"),
        "documents/my-doc.md"
    );
    assert_eq!(
        default_relative_path(ContainerKind::Slides, "Kickoff Deck"),
        "slides/kickoff-deck.md"
    );
    assert_eq!(
        default_relative_path(ContainerKind::Spreadsheet, "Budget 2026"),
        "spreadsheets/budget-2026.csv"
    );
    assert_eq!(
        default_relative_path(ContainerKind::Canvas, "Idea Board"),
        "canvases/idea-board.canvas"
    );
    assert_eq!(
        default_relative_path(ContainerKind::Document, "!!!"),
        "documents/untitled.md"
    );
}

#[test]
fn collision_free_paths_append_numeric_suffixes() {
    let taken = ["documents/notes.md", "documents/notes-2.md"];
    let exists = |p: &str| taken.contains(&p);
    assert_eq!(
        collision_free_relative_path("documents/notes.md", exists),
        "documents/notes-3.md"
    );
    assert_eq!(
        collision_free_relative_path("documents/fresh.md", exists),
        "documents/fresh.md"
    );
    let no_dir = |p: &str| p == "notes.md" || p == "notes-2.md";
    assert_eq!(collision_free_relative_path("notes.md", no_dir), "notes-3.md");
    let multi_ext = |p: &str| p == "canvases/a.b.canvas";
    assert_eq!(
        collision_free_relative_path("canvases/a.b.canvas", multi_ext),
        "canvases/a.b-2.canvas"
    );
}

#[test]
fn open_command_builds_per_os_commands() {
    assert_eq!(
        open_command("macos", "/p/doc.md"),
        ("open".to_string(), vec!["/p/doc.md".to_string()])
    );
    assert_eq!(
        open_command("windows", "C:\\p\\doc.md"),
        (
            "cmd".to_string(),
            vec![
                "/C".to_string(),
                "start".to_string(),
                String::new(),
                "C:\\p\\doc.md".to_string()
            ]
        )
    );
    assert_eq!(
        open_command("linux", "/p/doc.md"),
        ("xdg-open".to_string(), vec!["/p/doc.md".to_string()])
    );
    assert_eq!(
        open_command("freebsd", "/p/doc.md"),
        ("xdg-open".to_string(), vec!["/p/doc.md".to_string()])
    );
    assert!(["macos", "windows", "linux"].contains(&current_os()));
}

#[test]
fn built_in_templates_are_three_valid_sets() {
    assert_eq!(TEMPLATES.len(), 3);
    let mut ids: Vec<&str> = TEMPLATES.iter().map(|t| t.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 3);

    let mut titles = HashSet::new();
    for t in TEMPLATES {
        assert!(!t.name.is_empty());
        assert!(!t.description.is_empty());
        assert!(t.items.len() >= 2, "{} needs at least two items", t.id);
        for item in t.items {
            assert!(!item.title.trim().is_empty());
            assert!(
                titles.insert((t.id, item.title)),
                "duplicate item title in {}",
                t.id
            );
        }
    }

    assert_eq!(template_by_id("project-kickoff").unwrap().id, "project-kickoff");
    assert_eq!(
        template_by_id("documentation-pack").unwrap().id,
        "documentation-pack"
    );
    assert_eq!(template_by_id("study-pack").unwrap().id, "study-pack");
    assert!(template_by_id("nope").is_none());
    assert!(template_by_id("").is_none());

    // The built-in set covers all four container kinds.
    let mut kinds: Vec<&str> = TEMPLATES
        .iter()
        .flat_map(|t| t.items.iter())
        .map(|i| i.kind.as_str())
        .collect();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(kinds, vec!["canvas", "document", "slides", "spreadsheet"]);
}
