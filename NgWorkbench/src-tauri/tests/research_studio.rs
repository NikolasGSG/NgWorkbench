//! Research studio service tests (Stage C): file-backed notes against the
//! encrypted cache plus a temporary project folder, sources, tags,
//! reference checks, literal search, drafts, and backups.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::{ArtifactLink, Decision, Note, Project};
use ngworkbench_lib::core::graph;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{create_note as insert_note, create_project};
use ngworkbench_lib::core::{research, research_studio};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [33u8; 32];

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    trash: PathBuf,
    app_data: PathBuf,
    conn: Connection,
    project: Project,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ngw-research-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let trash = dir.join("trash");
        let app_data = dir.join("app-data");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Research", root.to_str().unwrap()).unwrap();
        create_project(&conn, &project).unwrap();
        Self {
            dir,
            root,
            trash,
            app_data,
            conn,
            project,
        }
    }

    fn note_path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn create_note_writes_starter_file_and_row() {
    let f = Fixture::new("create");
    let info = research_studio::create_research_note(&f.conn, &f.project, "My Idea", None).unwrap();
    assert_eq!(info.relative_path, "notes/my-idea.md");
    assert!(info.exists);
    assert_eq!(std::fs::read_to_string(f.note_path("notes/my-idea.md")).unwrap(), "# My Idea\n\n");

    let second =
        research_studio::create_research_note(&f.conn, &f.project, "My Idea", Some("idea")).unwrap();
    assert_eq!(second.relative_path, "notes/my-idea-2.md");
    let starter = std::fs::read_to_string(f.note_path("notes/my-idea-2.md")).unwrap();
    assert!(starter.contains("## Idea"), "starter: {starter}");

    let listed = research_studio::list_note_infos(&f.conn, &f.project).unwrap();
    assert_eq!(listed.len(), 2);

    let err = research_studio::create_research_note(&f.conn, &f.project, "X", Some("bogus"))
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn legacy_missing_file_note_lists_as_missing_and_can_be_created() {
    let f = Fixture::new("legacy");
    let ghost = Note::new(&f.project.id, "Ghost", "notes/ghost.md").unwrap();
    insert_note(&f.conn, &ghost).unwrap();
    let infos = research_studio::list_note_infos(&f.conn, &f.project).unwrap();
    assert_eq!(infos.len(), 1);
    assert!(!infos[0].exists);
    assert_eq!(infos[0].size_bytes, None);

    // Read refuses with NotFound; save refuses with Conflict (never recreates).
    let err = research_studio::read_note_content(&f.conn, &ghost.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = research_studio::save_note_content(&f.conn, &ghost.id, "text", Some(1), Some(4), None)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("missing"), "msg: {}", err.message);
    assert!(!f.note_path("notes/ghost.md").exists());

    let created = research_studio::create_note_file(&f.conn, &ghost.id, None).unwrap();
    assert_eq!(created.content, "# Ghost\n\n");
    assert!(f.note_path("notes/ghost.md").is_file());

    // Create-file refuses when the file now exists.
    let err = research_studio::create_note_file(&f.conn, &ghost.id, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    f.cleanup();
}

#[test]
fn save_roundtrip_and_external_change_conflict() {
    let f = Fixture::new("save");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Doc", None).unwrap();
    let read = research_studio::read_note_content(&f.conn, &info.id).unwrap();
    let saved = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "# Doc\n\nNew body\n",
        Some(read.mtime),
        Some(read.size_bytes),
        Some(&f.app_data),
    )
    .unwrap();
    assert_eq!(saved.revision, info.revision + 1);
    // Backup of the previous bytes exists under app data.
    let backup_dir = f.app_data.join("editor").join("backups").join(&info.id);
    let backups: Vec<_> = std::fs::read_dir(&backup_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .collect();
    assert_eq!(backups.len(), 1);
    assert_eq!(
        std::fs::read_to_string(backups[0].path()).unwrap(),
        "# Doc\n\n",
        "backup holds the pre-save bytes"
    );

    // External edit (different size) -> Conflict, nothing written by our save.
    std::fs::write(f.note_path(&info.relative_path), "externally changed, longer").unwrap();
    let err = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "# Doc\n\nMine\n",
        Some(saved.mtime),
        Some(saved.size_bytes),
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("changed on disk"), "msg: {}", err.message);
    assert_eq!(
        std::fs::read_to_string(f.note_path(&info.relative_path)).unwrap(),
        "externally changed, longer"
    );

    // Stale mtime alone also conflicts.
    let err = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "x",
        Some(saved.mtime + 60_000),
        Some(saved.size_bytes),
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    f.cleanup();
}

#[test]
fn backup_failure_aborts_save_without_touching_disk() {
    let f = Fixture::new("backupfail");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Doc", None).unwrap();
    let read = research_studio::read_note_content(&f.conn, &info.id).unwrap();
    // Block the backups dir with a regular file so the backup copy fails.
    let backups_root = f.app_data.join("editor");
    std::fs::create_dir_all(&backups_root).unwrap();
    std::fs::write(backups_root.join("backups"), "not a dir").unwrap();
    let err = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "new",
        Some(read.mtime),
        Some(read.size_bytes),
        Some(&f.app_data),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(std::fs::read_to_string(f.note_path(&info.relative_path)).unwrap(), "# Doc\n\n");
    f.cleanup();
}

#[test]
fn rename_title_and_file_and_delete_to_trash() {
    let f = Fixture::new("rename");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Alpha", None).unwrap();
    let renamed = research_studio::update_note_title(&f.conn, &info.id, "Beta").unwrap();
    assert_eq!(renamed.title, "Beta");
    assert_eq!(renamed.relative_path, "notes/alpha.md", "title rename leaves the file");

    let renamed = research_studio::rename_note_file(&f.conn, &info.id).unwrap();
    assert_eq!(renamed.relative_path, "notes/beta.md");
    assert!(!f.note_path("notes/alpha.md").exists());
    assert!(f.note_path("notes/beta.md").is_file());

    let dest = research_studio::delete_note_to(&f.conn, &info.id, &f.trash).unwrap();
    assert!(dest.is_some(), "file moved to trash");
    assert!(f.note_path("notes/beta.md").exists() == false);
    assert!(research_studio::list_note_infos(&f.conn, &f.project).unwrap().is_empty());
    f.cleanup();
}

#[test]
fn tags_dedupe_case_insensitively_and_replace() {
    let f = Fixture::new("tags");
    let info = research_studio::create_research_note(&f.conn, &f.project, "T", None).unwrap();
    let tags = research_studio::set_entity_tags(
        &f.conn,
        "note",
        &info.id,
        &[" Rust ".to_string(), "rust".to_string(), "Math".to_string()],
    )
    .unwrap();
    assert_eq!(tags.len(), 2);
    assert_eq!(tags[0].name, "Math");
    assert_eq!(tags[1].name, "Rust", "first-seen casing kept");

    let project_tags = research_studio::list_project_tags(&f.conn, &f.project).unwrap();
    assert_eq!(project_tags.len(), 2);

    let cleared =
        research_studio::set_entity_tags(&f.conn, "note", &info.id, &[]).unwrap();
    assert!(cleared.is_empty());
    // The tag rows themselves survive for reuse.
    assert!(research_studio::list_project_tags(&f.conn, &f.project).unwrap().is_empty());

    let err = research_studio::set_entity_tags(&f.conn, "note", "missing-id", &["x".into()])
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = research_studio::set_entity_tags(
        &f.conn,
        "note",
        &info.id,
        &["x".repeat(49)],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("tag"), "msg: {}", err.message);
    f.cleanup();
}

#[test]
fn source_create_makes_reading_note_and_delete_keeps_it() {
    let f = Fixture::new("source");
    let source = research_studio::create_research_source(
        &f.conn,
        &f.project,
        "Example Study",
        "Doe, J.",
        Some(2024),
        "paper",
        "https://example.invalid/study",
        "10.0000/example.1",
        "",
        "reading",
    )
    .unwrap();
    let note_id = source.reading_note_id.clone().expect("reading note linked");
    let note = research_studio::read_note_content(&f.conn, &note_id).unwrap();
    assert_eq!(note.relative_path, "notes/example-study-reading.md");
    assert!(note.content.contains("## Excerpt (source words)"), "{}", note.content);
    assert!(note.content.contains("## My notes"), "{}", note.content);
    assert!(note.content.contains("Doe, J. (2024)"), "citation line: {}", note.content);

    let updated = research_studio::update_research_source(
        &f.conn,
        &source.id,
        "Example Study",
        "Doe, J.",
        Some(2025),
        "paper",
        "https://example.invalid/study",
        "10.0000/example.1",
        "ACME",
        "read",
    )
    .unwrap();
    assert_eq!(updated.year, Some(2025));
    assert_eq!(updated.revision, source.revision + 1);
    assert_eq!(updated.reading_note_id.as_deref(), Some(note_id.as_str()));

    let err = research_studio::create_research_source(
        &f.conn,
        &f.project,
        "Bad",
        "",
        Some(10000),
        "paper",
        "",
        "",
        "",
        "to_read",
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("year"), "msg: {}", err.message);

    research_studio::delete_research_source(&f.conn, &source.id).unwrap();
    assert!(research_studio::list_research_sources(&f.conn, &f.project).unwrap().is_empty());
    // The reading note row + file survive source deletion.
    assert!(research_studio::read_note_content(&f.conn, &note_id).is_ok());
    assert!(f.note_path("notes/example-study-reading.md").is_file());
    f.cleanup();
}

#[test]
fn checks_report_every_group() {
    let f = Fixture::new("checks");
    // Linked note with a missing file (broken link below), plus a true orphan.
    let orphan = research_studio::create_research_note(&f.conn, &f.project, "Orphan", None).unwrap();
    std::fs::remove_file(f.note_path(&orphan.relative_path)).unwrap();
    let lonely =
        research_studio::create_research_note(&f.conn, &f.project, "Lonely", None).unwrap();
    // Duplicate path pair (rows inserted directly; files may be missing).
    let dup_a = Note::new(&f.project.id, "Dup A", "notes/shared.md").unwrap();
    let dup_b = Note::new(&f.project.id, "Dup B", "notes/shared.md").unwrap();
    insert_note(&f.conn, &dup_a).unwrap();
    insert_note(&f.conn, &dup_b).unwrap();
    // Source missing details.
    let source = research_studio::create_research_source(
        &f.conn,
        &f.project,
        "Thin Source",
        "",
        None,
        "web",
        "",
        "",
        "",
        "to_read",
    )
    .unwrap();
    // Unlinked decision.
    let decision = Decision::new(&f.project.id, "Ship it", "because").unwrap();
    ngworkbench_lib::core::repositories::create_decision(&f.conn, &decision).unwrap();
    // Broken link from the orphan note to a missing task.
    let link = ArtifactLink::new(&orphan.id, "note", "missing-task", "task", "references").unwrap();
    graph::create_link(&f.conn, &link).unwrap();

    let checks = research_studio::get_research_checks(&f.conn, &f.project).unwrap();
    assert!(checks.missing_files.iter().any(|n| n.id == orphan.id), "missing: {:?}", checks.missing_files.iter().map(|n| &n.id).collect::<Vec<_>>());
    assert_eq!(checks.duplicate_paths.len(), 1);
    assert_eq!(checks.duplicate_paths[0].relative_path, "notes/shared.md");
    assert!(checks.sources_missing_details.iter().any(|s| s.id == source.id));
    assert!(checks.unlinked_decisions.iter().any(|d| d.id == decision.id));
    assert!(checks.orphan_notes.iter().any(|n| n.id == lonely.id));
    assert!(!checks.orphan_notes.iter().any(|n| n.id == orphan.id), "linked note is not an orphan");
    assert!(checks.broken_links.iter().any(|l| l.id == link.id), "broken: {:?}", checks.broken_links);

    // Linking the decision clears only that group.
    let relink = ArtifactLink::new(&decision.id, "decision_log", &orphan.id, "note", "supports").unwrap();
    graph::create_link(&f.conn, &relink).unwrap();
    let checks = research_studio::get_research_checks(&f.conn, &f.project).unwrap();
    assert!(!checks.unlinked_decisions.iter().any(|d| d.id == decision.id));
    f.cleanup();
}

#[test]
fn search_matches_note_bodies_and_sources_and_counts_skips() {
    let f = Fixture::new("search");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Garden", None).unwrap();
    std::fs::write(
        f.note_path(&info.relative_path),
        "# Garden\n\nQuantum gardening notes.\nMore quantum text.\n",
    )
    .unwrap();
    let ghost = Note::new(&f.project.id, "Ghost", "notes/ghost.md").unwrap();
    insert_note(&f.conn, &ghost).unwrap();
    let source = research_studio::create_research_source(
        &f.conn,
        &f.project,
        "Quantum Study",
        "Roe, K.",
        Some(2023),
        "paper",
        "",
        "",
        "",
        "to_read",
    )
    .unwrap();

    let result = research_studio::search_research(&f.conn, &f.project, "quantum").unwrap();
    assert_eq!(result.skipped_files, 1, "missing ghost file skipped");
    // Garden note body, the source hit, and the source's reading-note body
    // (its heading/citation contain "Quantum") all match.
    assert_eq!(result.hits.len(), 3, "hits: {:?}", result.hits.iter().map(|h| &h.entity_id).collect::<Vec<_>>());
    let garden_hit = result.hits.iter().find(|h| h.entity_id == info.id).expect("garden hit");
    assert_eq!(garden_hit.line, Some(3));
    assert!(result.hits.iter().any(|h| h.entity_id == source.id && h.entity_type == "research_source"));

    // Multi-token AND is literal and case-insensitive.
    let result = research_studio::search_research(&f.conn, &f.project, "QUANTUM GARDENING").unwrap();
    assert!(result.hits.iter().any(|h| h.entity_type == "note"));
    let result = research_studio::search_research(&f.conn, &f.project, "\" OR 1").unwrap();
    assert!(result.hits.is_empty());
    f.cleanup();
}

#[test]
fn drafts_are_per_window_and_validated() {
    let f = Fixture::new("drafts");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Drafty", None).unwrap();
    let read = research_studio::read_note_content(&f.conn, &info.id).unwrap();
    research_studio::save_note_draft(
        &f.app_data,
        &f.conn,
        &info.id,
        "main",
        "unsaved main text",
        Some(read.mtime),
        Some(read.size_bytes),
    )
    .unwrap();
    research_studio::save_note_draft(
        &f.app_data,
        &f.conn,
        &info.id,
        "workspace-2",
        "unsaved second window",
        Some(read.mtime),
        Some(read.size_bytes),
    )
    .unwrap();
    let drafts = research_studio::list_note_drafts(&f.app_data, &f.conn, &info.id).unwrap();
    assert_eq!(drafts.len(), 2);
    assert!(drafts.iter().any(|d| d.window_label == "main" && d.content == "unsaved main text"));

    research_studio::discard_note_draft(&f.app_data, &info.id, "main").unwrap();
    let drafts = research_studio::list_note_drafts(&f.app_data, &f.conn, &info.id).unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].window_label, "workspace-2");

    // Drafts never touched the project file.
    assert_eq!(
        std::fs::read_to_string(f.note_path(&info.relative_path)).unwrap(),
        "# Drafty\n\n"
    );

    let err = research_studio::save_note_draft(
        &f.app_data,
        &f.conn,
        &info.id,
        "../escape",
        "x",
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn pure_rules_slug_templates_and_matching() {
    assert_eq!(research::slugify("  Héllo,  World! "), "héllo-world");
    assert_eq!(research::slugify("!!!"), "untitled");
    assert_eq!(research::default_note_path("My Note"), "notes/my-note.md");
    assert_eq!(
        research::default_reading_note_path("My Note"),
        "notes/my-note-reading.md"
    );
    assert_eq!(
        research::collision_free_path("notes/a.md", |c| c == "notes/a.md" || c == "notes/a-2.md"),
        "notes/a-3.md"
    );
    let starter = research::template_starter(Some("meeting"), "Sync").unwrap();
    assert!(starter.contains("## Agenda"));
    assert!(research::template_starter(Some("nope"), "Sync").is_err());
    assert!(research::template_starter(None, "Sync").unwrap().starts_with("# Sync"));

    let matches = research::find_matches("one\nTwo QUANTUM tokens\nthree", "quantum tokens", 5);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].line, 2);
    assert!(research::find_matches("abc", "  ", 5).is_empty());
    assert_eq!(research::validate_tag_name("  ok  ").unwrap(), "ok");
    assert!(research::validate_tag_name("   ").is_err());
    assert!(research::validate_path_segment("main", "window").is_ok());
    assert!(research::validate_path_segment("a/b", "window").is_err());
}

#[test]
fn note_versions_snapshot_list_read_and_restore() {
    let f = Fixture::new("history");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Versioned", None).unwrap();
    let read = research_studio::read_note_content(&f.conn, &info.id).unwrap();
    let saved = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "# Versioned\n\nSecond body\n",
        Some(read.mtime),
        Some(read.size_bytes),
        Some(&f.app_data),
    )
    .unwrap();

    let versions = research_studio::list_note_versions(&f.app_data, &f.conn, &info.id).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].revision, saved.revision);
    let content =
        research_studio::read_note_version(&f.app_data, &f.conn, &info.id, &versions[0].id).unwrap();
    assert_eq!(content, "# Versioned\n\nSecond body\n");

    // Traversal-shaped version ids are refused.
    let err = research_studio::read_note_version(&f.app_data, &f.conn, &info.id, "../escape.snapshot")
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // Edit again, then restore the snapshot through the safe save.
    let again = research_studio::save_note_content(
        &f.conn,
        &info.id,
        "# Versioned\n\nThird body\n",
        Some(saved.mtime),
        Some(saved.size_bytes),
        Some(&f.app_data),
    )
    .unwrap();
    let restored = research_studio::restore_note_version(
        &f.app_data,
        &f.conn,
        &info.id,
        &versions[0].id,
        Some(again.mtime),
        Some(again.size_bytes),
    )
    .unwrap();
    assert_eq!(restored.content, "# Versioned\n\nSecond body\n");
    assert_eq!(restored.revision, again.revision + 1);
    // History now holds the second save + the restore (two snapshots).
    let versions = research_studio::list_note_versions(&f.app_data, &f.conn, &info.id).unwrap();
    assert_eq!(versions.len(), 3, "initial-save, third-body, restore snapshots: {versions:?}");
    f.cleanup();
}

#[test]
fn pins_recents_saved_views_and_restore() {
    let f = Fixture::new("pins");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Pinned Note", None).unwrap();
    research_studio::record_research_opened(&f.conn, "note", &info.id).unwrap();
    research_studio::record_research_opened(&f.conn, "note", &info.id).unwrap();
    research_studio::set_research_pinned(&f.conn, "note", &info.id, true).unwrap();

    let pins = research_studio::list_research_pins(&f.conn, &f.project).unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].title, "Pinned Note");
    let recent = research_studio::list_research_recent(&f.conn, &f.project, 10).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].open_count, 2);

    let view = research_studio::create_research_saved_view(
        &f.conn,
        &f.project,
        "notes",
        "Fresh notes",
        r#"{"text":"pin"}"#,
    )
    .unwrap();
    let views = research_studio::list_research_saved_views_svc(&f.conn, &f.project, "notes").unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].id, view.id);
    research_studio::delete_research_saved_view(&f.conn, &view.id).unwrap();
    assert!(research_studio::list_research_saved_views_svc(&f.conn, &f.project, "notes")
        .unwrap()
        .is_empty());

    // Restore resurrects soft-deleted rows (file was trashed; row comes back).
    research_studio::delete_note_to(&f.conn, &info.id, &f.trash).unwrap();
    assert!(research_studio::list_note_infos(&f.conn, &f.project).unwrap().is_empty());
    let restored = research_studio::restore_note_svc(&f.conn, &info.id).unwrap();
    assert!(!restored.exists, "trashed file stays trashed; row is restored");
    assert_eq!(restored.title, "Pinned Note");

    // Pinning a missing entity is NotFound.
    let err = research_studio::set_research_pinned(&f.conn, "note", "missing-id", true).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}

#[test]
fn delete_link_removes_it_from_backlinks_and_broken() {
    let f = Fixture::new("dellink");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Linked", None).unwrap();
    let link = ArtifactLink::new(&info.id, "note", "missing-task", "task", "references").unwrap();
    graph::create_link(&f.conn, &link).unwrap();
    assert_eq!(graph::outgoing(&f.conn, &info.id, "note").unwrap().len(), 1);
    graph::delete_link(&f.conn, &link.id).unwrap();
    assert!(graph::outgoing(&f.conn, &info.id, "note").unwrap().is_empty());
    assert!(graph::broken_links(&f.conn).unwrap().is_empty());
    f.cleanup();
}

#[test]
fn bibtex_import_dedupes_and_reports_errors() {
    let f = Fixture::new("bibimport");
    let content = "% comment line\n\
        @article{doe2024,\n\
          author = {Doe, Jane and Roe, Ken},\n\
          title = {A {Braced} Study},\n\
          year = {2024},\n\
          doi = {10.1000/XYZ},\n\
          journal = {Journal of Examples}\n\
        }\n\
        @misc{dup,\n\
          title = {A Braced Study},\n\
          year = 2024,\n\
          doi = {https://doi.org/10.1000/xyz}\n\
        }\n\
        @book{notitle,\n\
          author = {Nobody}\n\
        }\n";
    let report = research_studio::import_bibtex_content(&f.conn, &f.project, content).unwrap();
    assert_eq!(report.created, 1);
    assert_eq!(report.skipped_duplicates, 1);
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("line 14"), "error: {}", report.errors[0]);

    let sources = research_studio::list_research_sources(&f.conn, &f.project).unwrap();
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].title, "A Braced Study");
    assert_eq!(sources[0].authors, "Doe, Jane; Roe, Ken");
    assert_eq!(sources[0].publisher, "Journal of Examples");
    assert_eq!(sources[0].source_type, "article");
    // The reading note was auto-created for the imported source.
    let note_id = sources[0].reading_note_id.clone().unwrap();
    assert!(research_studio::read_note_content(&f.conn, &note_id).is_ok());

    // Malformed BibTeX aborts with a line-numbered Validation error.
    let err = research_studio::import_bibtex_content(&f.conn, &f.project, "@article{x, title = {oops")
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("BibTeX line"), "msg: {}", err.message);
    f.cleanup();
}

#[test]
fn bibtex_export_is_collision_free_and_round_trips() {
    let f = Fixture::new("bibexport");
    let _ = research_studio::create_research_source(
        &f.conn,
        &f.project,
        "Export Me",
        "Doe, J.",
        Some(2024),
        "paper",
        "https://example.invalid/x",
        "10.1/abc",
        "ACME",
        "to_read",
    )
    .unwrap();
    let dest = f.dir.join("out");
    let first = research_studio::export_bibtex(&f.conn, &f.project, dest.to_str().unwrap()).unwrap();
    let second = research_studio::export_bibtex(&f.conn, &f.project, dest.to_str().unwrap()).unwrap();
    assert_ne!(first, second);
    assert!(first.ends_with("research.bib"), "first: {first}");
    assert!(second.ends_with("research 2.bib"), "second: {second}");
    let body = std::fs::read_to_string(&first).unwrap();
    assert!(body.contains("@article{doe2024,"), "body: {body}");
    assert!(body.contains("doi = {10.1/abc}"), "body: {body}");
    // Round-trip: importing the export into the same project dedupes by DOI.
    let report = research_studio::import_bibtex_content(&f.conn, &f.project, &body).unwrap();
    assert_eq!(report.created, 0);
    assert_eq!(report.skipped_duplicates, 1);
    f.cleanup();
}

#[test]
fn merge_sources_unions_tags_repoints_links_and_soft_deletes_drop() {
    let f = Fixture::new("merge");
    let keep = research_studio::create_research_source(
        &f.conn, &f.project, "Keep Title", "Doe, J.", Some(2024), "paper", "", "10.1/same", "", "to_read",
    )
    .unwrap();
    let drop = research_studio::create_research_source(
        &f.conn, &f.project, "Keep Title", "Doe, J.", Some(2024), "paper", "", "10.1/same", "", "to_read",
    )
    .unwrap();
    research_studio::set_entity_tags(&f.conn, "research_source", &keep.id, &["alpha".into()]).unwrap();
    research_studio::set_entity_tags(&f.conn, "research_source", &drop.id, &["beta".into()]).unwrap();
    let note = research_studio::create_research_note(&f.conn, &f.project, "Target Note", None).unwrap();
    // Both link to the same note with the same relation: one survives.
    for source_id in [&keep.id, &drop.id] {
        let link = ArtifactLink::new(source_id, "research_source", &note.id, "note", "references").unwrap();
        graph::create_link(&f.conn, &link).unwrap();
    }

    let merged = research_studio::merge_research_sources(&f.conn, &keep.id, &drop.id).unwrap();
    assert_eq!(merged.id, keep.id);
    let tags = research_studio::list_entity_tags(&f.conn, "research_source", &keep.id).unwrap();
    assert_eq!(tags.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), vec!["alpha", "beta"]);
    let out = graph::outgoing(&f.conn, &keep.id, "research_source").unwrap();
    assert_eq!(out.len(), 1, "duplicate link collapsed");
    let remaining = research_studio::list_research_sources(&f.conn, &f.project).unwrap();
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].id, keep.id);
    // The dropped source's reading note survives as a standalone note.
    let drop_reading = drop.reading_note_id.clone().unwrap();
    assert!(research_studio::read_note_content(&f.conn, &drop_reading).is_ok());

    // Self-merge is refused.
    let err = research_studio::merge_research_sources(&f.conn, &keep.id, &keep.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn project_links_scope_and_create_from_content() {
    let f = Fixture::new("graph");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Graph Note", None).unwrap();
    let other = research_studio::create_research_note(&f.conn, &f.project, "Other Note", None).unwrap();
    let link = ArtifactLink::new(&info.id, "note", &other.id, "note", "references").unwrap();
    graph::create_link(&f.conn, &link).unwrap();
    // A link in another project must not leak into this project's graph.
    let other_project = Project::new("Elsewhere", f.root.to_str().unwrap()).unwrap();
    create_project(&f.conn, &other_project).unwrap();
    let foreign = Note::new(&other_project.id, "Foreign", "notes/foreign.md").unwrap();
    insert_note(&f.conn, &foreign).unwrap();
    let foreign_link = ArtifactLink::new(&foreign.id, "note", &info.id, "note", "references").unwrap();
    graph::create_link(&f.conn, &foreign_link).unwrap();

    let scoped = research_studio::list_project_links(&f.conn, &f.project).unwrap();
    // Both endpoints' projects count: the foreign->local link touches this
    // project via its target, the local->local link via its source.
    assert_eq!(scoped.len(), 2);
    assert!(scoped.iter().any(|l| l.id == link.id));

    let created = research_studio::create_note_from_content(
        &f.conn,
        &f.project,
        "Synthesis: Graph",
        "# Synthesis: Graph\n\nBody.\n",
    )
    .unwrap();
    assert_eq!(created.relative_path, "notes/synthesis-graph.md");
    assert_eq!(
        std::fs::read_to_string(f.note_path(&created.relative_path)).unwrap(),
        "# Synthesis: Graph\n\nBody.\n"
    );
    let too_big = "x".repeat(2 * 1024 * 1024 + 1);
    let err = research_studio::create_note_from_content(&f.conn, &f.project, "Huge", &too_big).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn fts_search_picks_up_external_edits() {
    let f = Fixture::new("fts");
    let info = research_studio::create_research_note(&f.conn, &f.project, "Indexed", None).unwrap();
    std::fs::write(f.note_path(&info.relative_path), "# Indexed\n\nalpha body text\n").unwrap();

    let first = research_studio::search_research(&f.conn, &f.project, "alpha").unwrap();
    assert!(first.hits.iter().any(|h| h.entity_id == info.id && h.line == Some(3)), "{first:?}");

    // External edit changes size, so the meta check re-indexes on next search.
    std::fs::write(f.note_path(&info.relative_path), "# Indexed\n\nbeta takes over completely now\n").unwrap();
    let gone = research_studio::search_research(&f.conn, &f.project, "alpha").unwrap();
    assert!(!gone.hits.iter().any(|h| h.entity_id == info.id));
    let found = research_studio::search_research(&f.conn, &f.project, "beta takes").unwrap();
    assert!(found.hits.iter().any(|h| h.entity_id == info.id), "{found:?}");

    // Title-only hit still resolves (line falls back to None).
    let by_title = research_studio::search_research(&f.conn, &f.project, "Indexed").unwrap();
    assert!(by_title.hits.iter().any(|h| h.entity_id == info.id));
    f.cleanup();
}

#[test]
fn folder_import_adopts_markdown_and_skips_existing_and_invalid() {
    let f = Fixture::new("folderimport");
    let source = f.dir.join("incoming");
    std::fs::create_dir_all(source.join("sub")).unwrap();
    std::fs::write(source.join("one.md"), "# First Note\n\nBody one.\n").unwrap();
    std::fs::write(source.join("sub").join("two.md"), "No heading here.\n").unwrap();
    std::fs::write(source.join("bad.md"), [0xff, 0xfe, 0x00]).unwrap();
    std::fs::write(source.join("skip.txt"), "# Not Markdown\n").unwrap();
    // Pre-existing destination: notes/one.md already a live note path.
    let existing = research_studio::create_research_note(&f.conn, &f.project, "One", None).unwrap();
    assert_eq!(existing.relative_path, "notes/one.md");

    let report = research_studio::import_notes_from_folder(
        &f.conn,
        &f.project,
        source.to_str().unwrap(),
        "notes",
    )
    .unwrap();
    assert_eq!(report.imported, 1, "{report:?}");
    assert_eq!(report.skipped_existing, 1);
    assert_eq!(report.skipped_invalid, 1);
    assert_eq!(report.paths, vec!["notes/sub/two.md".to_string()]);
    let infos = research_studio::list_note_infos(&f.conn, &f.project).unwrap();
    assert_eq!(infos.len(), 2);
    assert!(infos.iter().any(|n| n.title == "two"));

    // Missing source folder is a typed NotFound.
    let err = research_studio::import_notes_from_folder(
        &f.conn,
        &f.project,
        f.dir.join("nope").to_str().unwrap(),
        "notes",
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}
