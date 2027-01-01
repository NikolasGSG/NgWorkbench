//! Draft store tests (E3): atomic per-window drafts under app data, stale
//! base detection, size cap, name safety, corrupt-file skipping, and draft
//! activity rows with the 500-row per-container cap.

use std::path::PathBuf;

use ngworkbench_lib::core::create_studio;
use ngworkbench_lib::core::domain::{ContainerActivity, Project};
use ngworkbench_lib::core::editor_store::{
    self, ACTIVITY_DRAFT_DISCARDED, ACTIVITY_DRAFT_RECOVERED, DRAFT_VERSION,
};
use ngworkbench_lib::core::files::MAX_TEXT_FILE_BYTES;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;
use serde_json::Value;

const KEY: [u8; 32] = [41u8; 32];

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    app_data: PathBuf,
    conn: Connection,
    project: Project,
    container_id: String,
    relative_path: String,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ngw-editor-store-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let app_data = dir.join("appdata");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Editors", root.to_str().unwrap()).unwrap();
        repositories::create_project(&conn, &project).unwrap();
        let info = create_studio::create_container(&conn, &project, "document", "Draft Doc").unwrap();
        Self {
            dir,
            root,
            app_data,
            conn,
            project,
            container_id: info.id,
            relative_path: info.relative_path,
        }
    }

    fn read_content(&self) -> create_studio::ContainerContent {
        create_studio::read_container_content(&self.conn, &self.container_id).unwrap()
    }

    fn draft_dir(&self) -> PathBuf {
        self.app_data.join("editor").join("drafts").join(&self.container_id)
    }

    fn draft_file(&self, window: &str) -> PathBuf {
        self.draft_dir().join(format!("{window}.json"))
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn save(f: &Fixture, window: &str, content: &str) -> editor_store::ContainerDraft {
    let doc = f.read_content();
    editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        window,
        content,
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap()
}

#[test]
fn draft_round_trip_is_atomic_and_self_describing() {
    let f = Fixture::new("roundtrip");
    let doc = f.read_content();
    let draft = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "main",
        "# Draft text\n",
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap();
    assert_eq!(draft.version, DRAFT_VERSION);
    assert_eq!(draft.container_id, f.container_id);
    assert_eq!(draft.project_id, f.project.id);
    assert_eq!(draft.kind, "document");
    assert_eq!(draft.relative_path, f.relative_path);
    assert_eq!(draft.window_label, "main");
    assert_eq!(draft.base_mtime, Some(doc.mtime));
    assert_eq!(draft.base_size, Some(doc.size_bytes));
    assert_eq!(draft.content, "# Draft text\n");
    assert!(draft.saved_at > 0);
    assert!(!draft.stale);

    // One plain file per window, no temp files left behind.
    let dir = f.draft_dir();
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, vec!["main.json".to_string()]);

    // Stored JSON is self-describing and does not store the computed flag.
    let raw = std::fs::read_to_string(f.draft_file("main")).unwrap();
    let value: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(value["version"], 1);
    assert_eq!(value["containerId"], f.container_id.as_str());
    assert_eq!(value["projectId"], f.project.id.as_str());
    assert_eq!(value["kind"], "document");
    assert_eq!(value["relativePath"], f.relative_path.as_str());
    assert_eq!(value["windowLabel"], "main");
    assert_eq!(value["baseMtime"], doc.mtime);
    assert_eq!(value["baseSize"], doc.size_bytes);
    assert_eq!(value["savedAt"], draft.saved_at);
    assert_eq!(value["content"], "# Draft text\n");
    assert!(value.get("stale").is_none());

    // The draft never touches the project file.
    let disk = std::fs::read_to_string(f.root.join(&f.relative_path)).unwrap();
    assert_eq!(disk, doc.content);

    let read = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    assert_eq!(read, draft);
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed, vec![draft]);
    f.cleanup();
}

#[test]
fn drafts_are_isolated_per_window() {
    let f = Fixture::new("isolation");
    assert!(editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id)
        .unwrap()
        .is_empty());

    let main = save(&f, "main", "main draft");
    std::thread::sleep(std::time::Duration::from_millis(5));
    let second = save(&f, "workspace-2", "second window draft");

    assert_eq!(main.window_label, "main");
    assert_eq!(second.window_label, "workspace-2");
    assert_ne!(main.saved_at, second.saved_at);
    assert!(f.draft_file("main").is_file());
    assert!(f.draft_file("workspace-2").is_file());

    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0].window_label, "workspace-2");
    assert_eq!(listed[1].window_label, "main");
    let read_main = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    assert_eq!(read_main.content, "main draft");
    let read_second =
        editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "workspace-2").unwrap();
    assert_eq!(read_second.content, "second window draft");

    editor_store::discard_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    assert!(!f.draft_file("main").exists());
    assert!(f.draft_file("workspace-2").is_file());
    let missing = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].window_label, "workspace-2");
    f.cleanup();
}

#[test]
fn stale_base_is_reported_after_disk_change() {
    let f = Fixture::new("stale");
    let fresh = save(&f, "main", "first draft");
    assert!(!fresh.stale);
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert!(!listed[0].stale);

    // The file changes on disk after the draft was taken (different size).
    let doc = f.read_content();
    std::fs::write(f.root.join(&f.relative_path), "# changed on disk\n").unwrap();
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert!(listed[0].stale, "draft base no longer matches disk");
    let read = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    assert!(read.stale);
    assert_eq!(read.content, "first draft", "stale draft is kept");

    // Saving with the old base keeps the stale flag.
    let still_stale = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "main",
        "first draft, more edits",
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap();
    assert!(still_stale.stale);

    // Refreshing the base clears the flag.
    let disk = create_studio::read_container_content(&f.conn, &f.container_id).unwrap();
    let refreshed = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "main",
        "second draft",
        Some(disk.mtime),
        Some(disk.size_bytes),
    )
    .unwrap();
    assert!(!refreshed.stale);

    // A missing file also makes a based draft stale.
    std::fs::remove_file(f.root.join(&f.relative_path)).unwrap();
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert!(listed[0].stale);

    // A draft taken while the file is missing has no base and is fresh while
    // the file stays missing; once a file appears it becomes stale.
    let missing_base = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "workspace-2",
        "recreate from draft",
        None,
        None,
    )
    .unwrap();
    assert!(!missing_base.stale);
    std::fs::write(f.root.join(&f.relative_path), "# back on disk\n").unwrap();
    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    let recreated = listed
        .iter()
        .find(|d| d.window_label == "workspace-2")
        .unwrap();
    assert!(recreated.stale, "a draft with no base is stale once a file exists");
    f.cleanup();
}

#[test]
fn draft_size_cap_is_enforced() {
    let f = Fixture::new("cap");
    let doc = f.read_content();
    let too_big = "a".repeat(MAX_TEXT_FILE_BYTES + 1);
    let error = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "main",
        &too_big,
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
    assert!(
        !f.draft_file("main").exists(),
        "oversize drafts write nothing"
    );
    assert!(editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id)
        .unwrap()
        .is_empty());

    let at_cap = "a".repeat(MAX_TEXT_FILE_BYTES);
    let saved = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "main",
        &at_cap,
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap();
    assert_eq!(saved.content.len(), MAX_TEXT_FILE_BYTES);
    assert!(f.draft_file("main").is_file());
    f.cleanup();
}

#[test]
fn invalid_names_are_rejected_before_touching_disk() {
    let f = Fixture::new("names");
    let doc = f.read_content();
    for bad in ["", "  ", "../escape", "a/b", "a\\b", ".hidden", ".", ".."] {
        let error = editor_store::save_container_draft(
            &f.app_data,
            &f.conn,
            &f.container_id,
            bad,
            "text",
            Some(doc.mtime),
            Some(doc.size_bytes),
        )
        .unwrap_err();
        assert_eq!(error.kind, ErrorKind::Validation, "window label must be rejected: {bad:?}");
    }
    let long = "a".repeat(129);
    let error = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        &long,
        "text",
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation);
    let unicode = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "fenêtre",
        "text",
        Some(doc.mtime),
        Some(doc.size_bytes),
    )
    .unwrap_err();
    assert_eq!(unicode.kind, ErrorKind::Validation);

    // No draft folder, no escaped file beside the drafts root.
    assert!(!f.draft_dir().exists());
    assert!(!f.app_data.join("editor").join("escape.json").exists());
    assert!(!f.app_data.join("escape.json").exists());
    assert!(!f.app_data.join("editor").join("drafts").join("escape").exists());

    // Missing / unknown container ids never create folders or read drafts.
    let error = editor_store::save_container_draft(
        &f.app_data,
        &f.conn,
        "../escape",
        "main",
        "text",
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(error.kind, ErrorKind::NotFound);
    assert!(editor_store::list_container_drafts(&f.app_data, &f.conn, "../escape").is_err());
    assert!(editor_store::read_container_draft(&f.app_data, &f.conn, "missing", "main").is_err());
    assert!(!f.app_data.join("editor").join("drafts").join("escape").exists());
    f.cleanup();
}

#[test]
fn corrupt_hidden_and_foreign_drafts_are_skipped_by_list() {
    let f = Fixture::new("corrupt");
    let main = save(&f, "main", "good draft");
    let dir = f.draft_dir();
    std::fs::write(dir.join("broken.json"), "{not json").unwrap();
    std::fs::write(dir.join(".main.json.ngw-tmp-1-1"), "temp").unwrap();
    std::fs::write(dir.join("notes.txt"), "ignored").unwrap();
    std::fs::write(dir.join("Bad Name.json"), "ignored").unwrap();
    let wrong_version = serde_json::json!({
        "version": 99,
        "containerId": f.container_id,
        "projectId": f.project.id,
        "kind": "document",
        "relativePath": f.relative_path,
        "windowLabel": "workspace-9",
        "baseMtime": null,
        "baseSize": null,
        "savedAt": 1,
        "content": "old format"
    });
    std::fs::write(dir.join("workspace-9.json"), wrong_version.to_string()).unwrap();
    let foreign = serde_json::json!({
        "version": 1,
        "containerId": "another-container",
        "projectId": f.project.id,
        "kind": "document",
        "relativePath": f.relative_path,
        "windowLabel": "workspace-8",
        "baseMtime": null,
        "baseSize": null,
        "savedAt": 1,
        "content": "foreign"
    });
    std::fs::write(dir.join("workspace-8.json"), foreign.to_string()).unwrap();

    let listed = editor_store::list_container_drafts(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0], main);

    let broken = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "broken").unwrap_err();
    assert_eq!(broken.kind, ErrorKind::Validation);
    let missing = editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "workspace-9").unwrap_err();
    assert_eq!(missing.kind, ErrorKind::Validation);
    let bad_name =
        editor_store::read_container_draft(&f.app_data, &f.conn, &f.container_id, "Bad Name").unwrap_err();
    assert_eq!(bad_name.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn discard_logs_activity_only_when_a_draft_existed() {
    let f = Fixture::new("discard-activity");
    save(&f, "main", "a");
    save(&f, "workspace-2", "b");

    editor_store::discard_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    let rows = repositories::list_container_activity(&f.conn, &f.container_id, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, ACTIVITY_DRAFT_DISCARDED);
    assert_eq!(rows[0].actor, "app");
    assert_eq!(rows[0].container_id, f.container_id);
    assert_eq!(rows[0].project_id, f.project.id);
    assert_eq!(rows[0].window_label.as_deref(), Some("main"));
    assert!(rows[0].detail.contains("main"));

    // Discarding a missing draft is quiet: no error and no new row.
    editor_store::discard_container_draft(&f.app_data, &f.conn, &f.container_id, "main").unwrap();
    let rows = repositories::list_container_activity(&f.conn, &f.container_id, 10).unwrap();
    assert_eq!(rows.len(), 1);

    editor_store::discard_container_draft(&f.app_data, &f.conn, &f.container_id, "workspace-2").unwrap();
    let rows = repositories::list_container_activity(&f.conn, &f.container_id, 10).unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].window_label.as_deref(), Some("workspace-2"));
    f.cleanup();
}

#[test]
fn recover_logs_activity_and_activity_is_capped_at_500() {
    let f = Fixture::new("recover-activity");
    editor_store::record_draft_recovered(&f.conn, &f.container_id, "main").unwrap();
    let rows = repositories::list_container_activity(&f.conn, &f.container_id, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, ACTIVITY_DRAFT_RECOVERED);
    assert_eq!(rows[0].actor, "app");
    assert_eq!(rows[0].window_label.as_deref(), Some("main"));
    assert!(rows[0].detail.contains("Recovered draft"));

    let bad = editor_store::record_draft_recovered(&f.conn, &f.container_id, "../bad").unwrap_err();
    assert_eq!(bad.kind, ErrorKind::Validation);
    let missing = editor_store::record_draft_recovered(&f.conn, "no-such-container", "main").unwrap_err();
    assert_eq!(missing.kind, ErrorKind::NotFound);

    // 505 more rows through the repository: the per-container cap keeps 500.
    for index in 0..505 {
        let activity = ContainerActivity::new(
            &f.container_id,
            &f.project.id,
            "draft_discarded",
            "app",
            &format!("entry-{index}"),
            None,
            Some("main"),
        )
        .unwrap();
        repositories::insert_container_activity(&f.conn, &activity).unwrap();
    }
    let count: i64 = f
        .conn
        .query_row(
            "SELECT COUNT(*) FROM container_activity WHERE container_id=?1",
            [&f.container_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 500, "activity is capped at 500 rows per container");
    let listed = repositories::list_container_activity(&f.conn, &f.container_id, 1000).unwrap();
    assert_eq!(listed.len(), 500, "listing clamps to the cap");
    assert_eq!(listed[0].detail, "entry-504", "newest row first");
    assert!(
        listed.iter().all(|row| row.detail != "entry-0"),
        "oldest rows are pruned"
    );
    let limited = repositories::list_container_activity(&f.conn, &f.container_id, 2).unwrap();
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[0].detail, "entry-504");
    assert_eq!(limited[1].detail, "entry-503");

    // Actor CHECK and container FK hold at the SQL layer too.
    let bad_actor = f.conn.execute(
        "INSERT INTO container_activity(id,container_id,project_id,kind,actor,created_at) VALUES('bad-actor',?1,?2,'draft_discarded','robot',1)",
        rusqlite::params![f.container_id, f.project.id],
    );
    assert!(bad_actor.is_err());
    let orphan = f.conn.execute(
        "INSERT INTO container_activity(id,container_id,project_id,kind,actor,created_at) VALUES('orphan','no-container',?1,'draft_discarded','app',1)",
        rusqlite::params![f.project.id],
    );
    assert!(orphan.is_err());
    f.cleanup();
}
