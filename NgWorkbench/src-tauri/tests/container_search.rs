//! Cross-container search tests (E9, C14): index refresh on create, save,
//! external edit, rename, move, trash, and restore; skipped files; FTS
//! quoting; limits; project scope; location data.

use std::path::PathBuf;

use ngworkbench_lib::core::container_search;
use ngworkbench_lib::core::create_studio;
use ngworkbench_lib::core::domain::Project;
use ngworkbench_lib::core::editor_workspace;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{create_project, soft_delete_project};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [51u8; 32];

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    app_data: PathBuf,
    conn: Connection,
    project: Project,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ngw-csearch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let app_data = dir.join("appdata");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Alpha Project", root.to_str().unwrap()).unwrap();
        create_project(&conn, &project).unwrap();
        Self {
            dir,
            root,
            app_data,
            conn,
            project,
        }
    }

    fn container(&self, kind: &str, title: &str) -> create_studio::ContainerInfo {
        create_studio::create_container(&self.conn, &self.project, kind, title).unwrap()
    }

    fn second_project(&self, name: &str) -> (Project, PathBuf) {
        let root = self.dir.join(name.to_lowercase().replace(' ', "-"));
        std::fs::create_dir_all(&root).unwrap();
        let project = Project::new(name, root.to_str().unwrap()).unwrap();
        create_project(&self.conn, &project).unwrap();
        (project, root)
    }

    fn search(&self, scope: Option<&str>, query: &str) -> container_search::ContainerSearchResult {
        container_search::search_containers(&self.conn, scope, query).unwrap()
    }

    fn write_file(&self, relative: &str, content: &str) {
        let path = self.root.join(relative);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn hit_ids(result: &container_search::ContainerSearchResult) -> Vec<&str> {
    result.hits.iter().map(|h| h.container_id.as_str()).collect()
}

#[test]
fn indexes_all_four_kinds_and_returns_locations_and_snippets() {
    let f = Fixture::new("kinds");
    let doc = f.container("document", "Brief");
    let slides = f.container("slides", "Pitch");
    let sheet = f.container("spreadsheet", "Budget");
    let canvas = f.container("canvas", "Map");
    f.write_file("documents/brief.md", "# Brief\n\nFind the **needle** here.\nSecond needle line.\n");
    f.write_file("slides/pitch.md", "# Pitch\n\n## The needle slide\n- first bullet\n- another needle\n");
    f.write_file("spreadsheets/budget.csv", "Item,Note\nA,\"quoted, needle\nin second line\"\n");
    f.write_file(
        "canvases/map.canvas",
        r#"{"nodes":[{"id":"n1","title":"Needle node","x":0,"y":0},{"id":"n2","title":"Other","x":10,"y":0}],"edges":[{"id":"e1","from":"n1","to":"n2","label":"needle link"}]}"#,
    );

    let result = f.search(Some(&f.project.id), "needle");
    assert_eq!(result.query, "needle");
    assert_eq!(result.skipped_count, 0);
    assert_eq!(result.hits.len(), 4);
    for hit in &result.hits {
        assert_eq!(hit.project_name, "Alpha Project");
        assert_eq!(hit.project_id, f.project.id);
        assert!(!hit.relative_path.is_empty());
        assert!(
            hit.snippet.to_ascii_lowercase().contains("[needle]"),
            "snippet brackets the match: {}",
            hit.snippet
        );
    }
    let by_id = |id: &str| result.hits.iter().find(|h| h.container_id == id).unwrap();
    let d = by_id(&doc.id);
    assert_eq!(d.kind, "document");
    assert_eq!(d.title, "Brief");
    assert_eq!(d.match_count, 2);
    assert_eq!(d.match_indexes.len(), 2);
    // Char offsets point at the literal matches in the body.
    let content = "# Brief\n\nFind the **needle** here.\nSecond needle line.\n";
    let chars: Vec<char> = content.chars().collect();
    for &offset in &d.match_indexes {
        let start: String = chars[offset..offset + 6].iter().collect();
        assert_eq!(start.to_ascii_lowercase(), "needle");
    }
    assert_eq!(by_id(&slides.id).match_count, 2, "slide title and bullet");
    assert_eq!(by_id(&slides.id).kind, "slides");
    assert_eq!(by_id(&sheet.id).match_count, 1);
    assert_eq!(by_id(&sheet.id).kind, "spreadsheet");
    assert_eq!(by_id(&canvas.id).match_count, 2, "node title and edge label");
    assert_eq!(by_id(&canvas.id).kind, "canvas");

    // Case-insensitive match and FTS operator characters stay literal.
    assert_eq!(f.search(Some(&f.project.id), "NEEDLE").hits.len(), 4);
    let quoted = f.search(Some(&f.project.id), "\"needle\" AND");
    assert!(quoted.hits.is_empty(), "quotes and operators are not FTS syntax");
    let star = f.search(Some(&f.project.id), "need*");
    assert!(star.hits.is_empty());
    let plain = f.search(Some(&f.project.id), "needle node");
    assert_eq!(hit_ids(&plain), vec![canvas.id.as_str()]);

    // Token-separated multi-word query: FTS matches the words, the literal
    // phrase is absent, so the hit falls back to the first word for its count
    // and snippet instead of reporting 0 matches.
    let split = f.search(Some(&f.project.id), "needle brief");
    assert_eq!(hit_ids(&split), vec![doc.id.as_str()]);
    assert_eq!(split.hits[0].match_count, 2);
    assert!(split.hits[0].snippet.to_ascii_lowercase().contains("[needle]"));
    f.cleanup();
}

#[test]
fn refresh_tracks_create_save_external_edit_rename_move_trash_restore() {
    let f = Fixture::new("lifecycle");
    let doc = f.container("document", "Notes");
    let q = f.search(Some(&f.project.id), "zebra");
    assert!(q.hits.is_empty(), "no match before the text exists");

    // Save through the editor marks the index stale; next search sees it.
    let content = create_studio::read_container_content(&f.conn, &doc.id).unwrap();
    editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &doc.id,
        "# Notes\n\nA zebra appears.\n",
        Some(content.mtime),
        Some(content.size_bytes),
        Some("main"),
    )
    .unwrap();
    let q = f.search(Some(&f.project.id), "zebra");
    assert_eq!(hit_ids(&q), vec![doc.id.as_str()]);
    assert_eq!(q.hits[0].match_count, 1);

    // Second search with no file change re-indexes nothing.
    let refreshed = container_search::refresh(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(refreshed.indexed, 0);
    assert_eq!(refreshed.skipped_count, 0);

    // External edit (new mtime/size) updates the snippet on the next search.
    std::thread::sleep(std::time::Duration::from_millis(5));
    f.write_file("documents/notes.md", "# Notes\n\nA zebra changed to stripes.\n");
    let q = f.search(Some(&f.project.id), "stripes");
    assert_eq!(hit_ids(&q), vec![doc.id.as_str()]);
    let q = f.search(Some(&f.project.id), "zebra");
    assert_eq!(q.hits[0].snippet.contains("zebra"), true);
    let q = f.search(Some(&f.project.id), "appears");
    assert!(q.hits.is_empty(), "stale body is replaced");
    let refreshed = container_search::refresh(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(refreshed.indexed, 0, "meta matches after the search refreshed it");

    // Rename (title-only) invalidates and the new title is indexed.
    create_studio::rename_container(&f.conn, &doc.id, "Renamed Notes", false).unwrap();
    let q = f.search(Some(&f.project.id), "stripes");
    assert_eq!(q.hits[0].title, "Renamed Notes");

    // Trash removes the container from results; restore brings it back.
    create_studio::trash_container(&f.conn, &f.app_data, &doc.id).unwrap();
    let q = f.search(Some(&f.project.id), "stripes");
    assert!(q.hits.is_empty());
    create_studio::restore_container(&f.conn, &f.app_data, &doc.id).unwrap();
    let q = f.search(Some(&f.project.id), "stripes");
    assert_eq!(hit_ids(&q), vec![doc.id.as_str()]);
    f.cleanup();
}

#[test]
fn skips_missing_binary_and_oversized_files_with_a_count() {
    let f = Fixture::new("skips");
    let good = f.container("document", "Good");
    f.write_file("documents/good.md", "visible needle\n");
    let missing = f.container("document", "Missing");
    std::fs::remove_file(f.root.join(missing.relative_path.clone())).unwrap();
    let binary = f.container("document", "Binary");
    std::fs::write(f.root.join(&binary.relative_path), [0xff, 0xfe, 0x00, 0x01]).unwrap();
    let nul = f.container("document", "Nul");
    std::fs::write(f.root.join(&nul.relative_path), b"text\0more needle").unwrap();
    let big = f.container("document", "Big");
    let mut big_content = "needle ".to_string();
    big_content.push_str(&"x".repeat(2 * 1024 * 1024));
    std::fs::write(f.root.join(&big.relative_path), big_content).unwrap();

    let q = f.search(Some(&f.project.id), "needle");
    assert_eq!(hit_ids(&q), vec![good.id.as_str()]);
    assert_eq!(q.skipped_count, 4, "missing, binary, NUL, oversized");
    // An explicit refresh reports the same skips.
    let refreshed = container_search::refresh(&f.conn, Some(&f.project.id)).unwrap();
    assert_eq!(refreshed.skipped_count, 4);
    f.cleanup();
}

#[test]
fn scopes_by_project_names_projects_and_respects_limits_and_refusals() {
    let f = Fixture::new("scope");
    let first = f.container("document", "First doc");
    f.write_file("documents/first-doc.md", "shared token\n");
    let (second, second_root) = f.second_project("Beta Project");
    let other = create_studio::create_container(&f.conn, &second, "document", "Other doc").unwrap();
    std::fs::write(second_root.join("documents/other-doc.md"), "shared token\n").unwrap();

    // Active project scope: only that project's containers.
    let scoped = f.search(Some(&f.project.id), "shared");
    assert_eq!(hit_ids(&scoped), vec![first.id.as_str()]);
    let scoped2 = f.search(Some(&second.id), "shared");
    assert_eq!(hit_ids(&scoped2), vec![other.id.as_str()]);

    // No scope: all live projects, each hit names its project.
    let all = f.search(None, "shared");
    assert_eq!(all.hits.len(), 2);
    let names: Vec<&str> = all.hits.iter().map(|h| h.project_name.as_str()).collect();
    assert!(names.contains(&"Alpha Project"));
    assert!(names.contains(&"Beta Project"));

    // A deleted project is hidden everywhere.
    soft_delete_project(&f.conn, &second.id).unwrap();
    let all = f.search(None, "shared");
    assert_eq!(hit_ids(&all), vec![first.id.as_str()]);
    let scoped2 = f.search(Some(&second.id), "shared");
    assert!(scoped2.hits.is_empty());

    // FTS quoting: a query with a double quote still searches its tokens.
    f.write_file("documents/first-doc.md", "shared \"quoted\" token\n");
    let q = f.search(Some(&f.project.id), "\"quoted\"");
    assert_eq!(hit_ids(&q), vec![first.id.as_str()]);
    assert_eq!(q.hits[0].match_count, 1);

    // Limits: at most 20 literal match offsets per hit.
    let many: String = (0..25).map(|i| format!("token {i}\n")).collect();
    f.write_file("documents/first-doc.md", &many);
    let q = f.search(Some(&f.project.id), "token");
    assert_eq!(q.hits[0].match_count, 25);
    assert_eq!(q.hits[0].match_indexes.len(), 20);

    // Query validation.
    let err = container_search::search_containers(&f.conn, None, " a ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let long = "x".repeat(container_search::MAX_QUERY_CHARS + 1);
    let err = container_search::search_containers(&f.conn, None, &long).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let quotes_only = f.search(None, "\"\"").hits.len();
    assert_eq!(quotes_only, 0);

    // Invalidate drops the row; the next search re-indexes the file.
    container_search::invalidate(&f.conn, &first.id).unwrap();
    let meta: i64 = f
        .conn
        .query_row(
            "SELECT count(*) FROM container_search_meta WHERE container_id=?1",
            [&first.id],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(meta, 0);
    let q = f.search(Some(&f.project.id), "token");
    assert_eq!(hit_ids(&q), vec![first.id.as_str()]);
    f.cleanup();
}

#[test]
fn move_updates_index_and_hits_cap_at_one_hundred_containers() {
    let f = Fixture::new("move");
    let (second, _) = f.second_project("Target Project");
    let doc = f.container("document", "Movable");
    f.write_file("documents/movable.md", "wombat text\n");
    assert_eq!(hit_ids(&f.search(Some(&f.project.id), "wombat")), vec![doc.id.as_str()]);
    create_studio::move_container(&f.conn, &doc.id, &second.id).unwrap();
    assert!(f.search(Some(&f.project.id), "wombat").hits.is_empty());
    let moved = f.search(Some(&second.id), "wombat");
    assert_eq!(hit_ids(&moved), vec![doc.id.as_str()]);
    assert_eq!(moved.hits[0].project_name, "Target Project");
    assert!(moved.hits[0].relative_path.starts_with("documents/"));

    // 105 matching containers: the result stops at 100 hits.
    for i in 0..105 {
        let info = f.container("document", &format!("Cap {i:03}"));
        f.write_file(&info.relative_path, &format!("capybara item {i}\n"));
    }
    let q = f.search(Some(&f.project.id), "capybara");
    assert_eq!(q.hits.len(), container_search::MAX_HITS);
    assert_eq!(q.hits.len(), 100);
    f.cleanup();
}
