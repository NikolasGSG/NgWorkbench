//! Create studio service tests (Stage B): containers against the encrypted
//! SQLite cache plus a temporary project folder on disk.

use std::path::PathBuf;

use ngworkbench_lib::core::create_studio;
use ngworkbench_lib::core::domain::{Container, Project};
use ngworkbench_lib::core::editor_store;
use ngworkbench_lib::core::editor_workspace::{self, SaveOutcome};
use ngworkbench_lib::core::files::MAX_TEXT_FILE_BYTES;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    create_container as insert_container, create_project, list_container_activity,
    soft_delete_container,
};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [21u8; 32];

struct Fixture {
    dir: PathBuf,
    root: PathBuf,
    app_data: PathBuf,
    conn: Connection,
    project: Project,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ngw-studio-{}-{}", name, std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let app_data = dir.join("appdata");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Studio", root.to_str().unwrap()).unwrap();
        create_project(&conn, &project).unwrap();
        Self {
            dir,
            root,
            app_data,
            conn,
            project,
        }
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn create_container_writes_starter_file_and_row() {
    let f = Fixture::new("create");
    let info = create_studio::create_container(&f.conn, &f.project, "document", "  My Doc  ").unwrap();
    assert_eq!(info.project_id, f.project.id);
    assert_eq!(info.kind, "document");
    assert_eq!(info.title, "My Doc");
    assert_eq!(info.relative_path, "documents/my-doc.md");
    assert!(info.exists);
    assert!(info.size_bytes.unwrap() > 0);
    assert!(info.mtime.unwrap() > 0);
    assert_eq!(info.revision, 0);
    let content = std::fs::read_to_string(f.root.join("documents/my-doc.md")).unwrap();
    assert_eq!(content, "# My Doc\n\n");

    let listed = create_studio::list_containers(&f.conn, &f.project).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0], info);
    let got = create_studio::get_container(&f.conn, &info.id).unwrap();
    assert_eq!(got, info);
    f.cleanup();
}

#[test]
fn create_container_avoids_paths_taken_on_disk_or_in_the_database() {
    let f = Fixture::new("collide");
    let first = create_studio::create_container(&f.conn, &f.project, "document", "Notes").unwrap();
    let second = create_studio::create_container(&f.conn, &f.project, "document", "Notes").unwrap();
    assert_eq!(first.relative_path, "documents/notes.md");
    assert_eq!(second.relative_path, "documents/notes-2.md");
    assert_ne!(first.id, second.id);

    // A user file already on disk but not in the database is never overwritten.
    std::fs::create_dir_all(f.root.join("documents")).unwrap();
    std::fs::write(f.root.join("documents/plan.md"), "user bytes").unwrap();
    let disk = create_studio::create_container(&f.conn, &f.project, "document", "Plan").unwrap();
    assert_eq!(disk.relative_path, "documents/plan-2.md");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/plan.md")).unwrap(),
        "user bytes"
    );

    // A row whose file is missing on disk still reserves its path.
    let ghost = Container::new(
        &f.project.id,
        "spreadsheet",
        "Budget",
        "spreadsheets/budget.csv",
    )
    .unwrap();
    insert_container(&f.conn, &ghost).unwrap();
    let next =
        create_studio::create_container(&f.conn, &f.project, "spreadsheet", "Budget").unwrap();
    assert_eq!(next.relative_path, "spreadsheets/budget-2.csv");
    assert!(!f.root.join("spreadsheets/budget.csv").exists());
    assert!(f.root.join("spreadsheets/budget-2.csv").is_file());
    f.cleanup();
}

#[test]
fn create_container_validates_kind_title_and_root() {
    let f = Fixture::new("validate");
    let err = create_studio::create_container(&f.conn, &f.project, "slideshow", "Deck").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = create_studio::create_container(&f.conn, &f.project, "document", "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let long_title = "x".repeat(121);
    let err =
        create_studio::create_container(&f.conn, &f.project, "document", &long_title).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(create_studio::list_containers(&f.conn, &f.project)
        .unwrap()
        .is_empty());

    let mut moved = f.project.clone();
    moved.root_path = f.dir.join("missing-root").to_string_lossy().to_string();
    let err = create_studio::create_container(&f.conn, &moved, "canvas", "Board").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(create_studio::list_containers(&f.conn, &f.project)
        .unwrap()
        .is_empty());
    f.cleanup();
}

#[test]
fn containers_report_missing_files_and_unknown_ids() {
    let f = Fixture::new("missing");
    let info = create_studio::create_container(&f.conn, &f.project, "canvas", "Sketch").unwrap();
    assert_eq!(info.relative_path, "canvases/sketch.canvas");
    std::fs::remove_file(f.root.join("canvases/sketch.canvas")).unwrap();
    let listed = create_studio::list_containers(&f.conn, &f.project).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].exists);
    assert_eq!(listed[0].size_bytes, None);
    assert_eq!(listed[0].mtime, None);
    let got = create_studio::get_container(&f.conn, &info.id).unwrap();
    assert!(!got.exists);

    let err = create_studio::get_container(&f.conn, "no-such-container").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    // A project whose folder vanished still lists containers as missing files.
    let mut gone = f.project.clone();
    gone.root_path = f.dir.join("vanished").to_string_lossy().to_string();
    let listed = create_studio::list_containers(&f.conn, &gone).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].exists);
    f.cleanup();
}

#[test]
fn trash_and_restore_round_trip() {
    let f = Fixture::new("trash-restore");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "First").unwrap();
    let b = create_studio::create_container(&f.conn, &f.project, "spreadsheet", "Second").unwrap();

    let outcome = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert_eq!(outcome.container_id, a.id);
    assert!(outcome.leftover_source_path.is_none());
    assert!(outcome.notice.is_none());
    let trash_path = PathBuf::from(outcome.trash_path.clone().unwrap());
    assert!(trash_path.starts_with(f.app_data.join("editor").join("trash").join(&a.id)));
    assert_eq!(trash_path.file_name().unwrap(), "first.md");
    assert_eq!(std::fs::read_to_string(&trash_path).unwrap(), "# First\n\n");
    let record = std::fs::read_to_string(f.app_data.join("editor/trash").join(&a.id).join(".trash.json")).unwrap();
    assert!(record.contains("\"containerId\""));
    assert!(record.contains("\"originalRelativePath\": \"documents/first.md\""));
    assert!(record.contains("\"title\": \"First\""));
    assert!(!f.root.join("documents/first.md").exists());
    let listed = create_studio::list_containers(&f.conn, &f.project).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, b.id);
    let err = create_studio::get_container(&f.conn, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    let trashed = create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap();
    assert_eq!(trashed.len(), 1);
    let entry = &trashed[0];
    assert_eq!(entry.id, a.id);
    assert_eq!(entry.project_name, "Studio");
    assert_eq!(entry.title, "First");
    assert_eq!(entry.original_relative_path.as_deref(), Some("documents/first.md"));
    assert_eq!(entry.file_name.as_deref(), Some("first.md"));
    assert!(entry.trashed_at.is_some());
    assert!(!entry.legacy);
    assert!(entry.bytes_available);
    assert!(entry.can_restore);
    assert!(entry.reason.is_none());
    let kinds: Vec<String> = list_container_activity(&f.conn, &a.id, 50)
        .unwrap()
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert!(kinds.contains(&"trashed".to_string()));

    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert!(!restored.file_missing);
    assert!(restored.notice.is_none());
    assert_eq!(restored.container.id, a.id);
    assert_eq!(restored.container.relative_path, "documents/first.md");
    assert!(restored.container.exists);
    assert_eq!(std::fs::read_to_string(f.root.join("documents/first.md")).unwrap(), "# First\n\n");
    assert!(!f.app_data.join("editor/trash").join(&a.id).exists());
    assert!(create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap().is_empty());
    let kinds: Vec<String> = list_container_activity(&f.conn, &a.id, 50)
        .unwrap()
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert!(kinds.contains(&"restored".to_string()));

    // A missing source is an error and leaves the row live.
    std::fs::remove_file(f.root.join("documents/first.md")).unwrap();
    let err = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(create_studio::get_container(&f.conn, &a.id).is_ok());
    assert!(create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap().is_empty());
    assert!(!f.app_data.join("editor/trash").join(&a.id).exists());
    f.cleanup();
}

#[test]
fn trash_db_failure_rolls_back_staged_trash_and_keeps_source() {
    let f = Fixture::new("trash-db-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Keep").unwrap();
    trigger_fail_activity(&f.conn, "trashed");
    let err = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    drop_fail_activity(&f.conn);
    // Row and source stay live; the staged Trash entry is removed again.
    let live = create_studio::get_container(&f.conn, &a.id).unwrap();
    assert_eq!(live.relative_path, "documents/keep.md");
    assert!(f.root.join("documents/keep.md").is_file());
    assert!(!f.app_data.join("editor/trash").join(&a.id).exists());
    let kinds: Vec<String> = list_container_activity(&f.conn, &a.id, 50)
        .unwrap()
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert!(!kinds.contains(&"trashed".to_string()));
    f.cleanup();
}

#[cfg(unix)]
#[test]
fn trash_leftover_source_notice_and_restore_collision() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("trash-leftover");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Stuck").unwrap();
    let docs = f.root.join("documents");
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o555)).unwrap();
    let outcome = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(outcome.trash_path.is_some());
    let leftover = outcome.leftover_source_path.clone().unwrap();
    assert!(leftover.ends_with("documents/stuck.md"));
    assert!(outcome.notice.as_deref().unwrap().contains("could not be removed"));
    // The row is trashed and the Trash copy is safe; both copies exist.
    assert!(create_studio::get_container(&f.conn, &a.id).is_err());
    assert!(f.root.join("documents/stuck.md").is_file());
    assert!(PathBuf::from(outcome.trash_path.unwrap()).is_file());
    // Restore never overwrites the leftover file: it uses a suffix.
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert!(!restored.file_missing);
    assert_eq!(restored.container.relative_path, "documents/stuck-2.md");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/stuck.md")).unwrap(), "# Stuck\n\n");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/stuck-2.md")).unwrap(), "# Stuck\n\n");
    f.cleanup();
}

#[test]
fn restore_collision_suffix_metadata_only_and_refusals() {
    let f = Fixture::new("restore-edge");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Notes").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    // A new container takes the original path while the old row is trashed.
    let b = create_studio::create_container(&f.conn, &f.project, "document", "Notes").unwrap();
    assert_eq!(b.relative_path, "documents/notes.md");
    std::fs::write(f.root.join("documents/notes.md"), "newer notes\n").unwrap();
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert_eq!(restored.container.relative_path, "documents/notes-2.md");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/notes-2.md")).unwrap(), "# Notes\n\n");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/notes.md")).unwrap(), "newer notes\n");

    // Missing Trash bytes: metadata-only restore reports a missing file.
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    let trash_dir = f.app_data.join("editor/trash").join(&a.id);
    std::fs::remove_file(trash_dir.join("notes-2.md")).unwrap();
    let listed = create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].bytes_available);
    assert!(listed[0].can_restore);
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert!(restored.file_missing);
    assert!(!restored.container.exists);
    assert!(!f.root.join("documents/notes-2.md").exists());
    assert!(create_studio::read_container_content(&f.conn, &a.id).is_err());

    // Legacy deletion (soft-deleted row, no Trash record): listed as
    // unavailable and refused by restore, keeping the entry.
    let legacy = Container::new(&f.project.id, "document", "Old", "documents/old.md").unwrap();
    insert_container(&f.conn, &legacy).unwrap();
    soft_delete_container(&f.conn, &legacy.id).unwrap();
    let listed = create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap();
    let entry = listed.iter().find(|e| e.id == legacy.id).unwrap();
    assert!(entry.legacy);
    assert!(!entry.can_restore);
    assert!(!entry.bytes_available);
    assert!(entry.reason.as_deref().unwrap().contains("cannot be restored"));
    let err = create_studio::restore_container(&f.conn, &f.app_data, &legacy.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(!f.root.join("documents/old.md").exists());
    assert!(create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id))
        .unwrap()
        .iter()
        .any(|e| e.id == legacy.id));

    // Invalid Trash record: listed as unavailable, restore refused, entry kept.
    let c = create_studio::create_container(&f.conn, &f.project, "document", "Bad").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &c.id).unwrap();
    let record = f.app_data.join("editor/trash").join(&c.id).join(".trash.json");
    std::fs::write(&record, "not json").unwrap();
    let listed = create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap();
    let entry = listed.iter().find(|e| e.id == c.id).unwrap();
    assert!(!entry.can_restore);
    assert!(entry.reason.as_deref().unwrap().contains("not valid"));
    let err = create_studio::restore_container(&f.conn, &f.app_data, &c.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(f.app_data.join("editor/trash").join(&c.id).exists());

    // Missing project root: listed as unavailable, restore refused, entry kept.
    let d = create_studio::create_container(&f.conn, &f.project, "document", "Gone").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &d.id).unwrap();
    let moved_root = f.dir.join("project-moved");
    std::fs::rename(&f.root, &moved_root).unwrap();
    let listed = create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id)).unwrap();
    let entry = listed.iter().find(|e| e.id == d.id).unwrap();
    assert!(!entry.can_restore);
    assert!(entry.reason.as_deref().unwrap().contains("project folder"));
    let err = create_studio::restore_container(&f.conn, &f.app_data, &d.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(f.app_data.join("editor/trash").join(&d.id).exists());
    std::fs::rename(&moved_root, &f.root).unwrap();
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &d.id).unwrap();
    assert!(!restored.file_missing);
    assert_eq!(restored.container.relative_path, "documents/gone.md");

    let err = create_studio::restore_container(&f.conn, &f.app_data, &b.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound, "a live container cannot be restored");
    f.cleanup();
}

#[test]
fn restore_db_failure_removes_restored_file_and_keeps_trash() {
    let f = Fixture::new("restore-db-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Fragile").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    trigger_fail_activity(&f.conn, "restored");
    let err = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    drop_fail_activity(&f.conn);
    assert!(!f.root.join("documents/fragile.md").exists());
    assert!(create_studio::get_container(&f.conn, &a.id).is_err());
    let trash_dir = f.app_data.join("editor/trash").join(&a.id);
    assert!(trash_dir.join(".trash.json").is_file());
    assert!(trash_dir.join("fragile.md").is_file());
    // A later retry succeeds with the same bytes.
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert!(!restored.file_missing);
    assert_eq!(std::fs::read_to_string(f.root.join("documents/fragile.md")).unwrap(), "# Fragile\n\n");
    f.cleanup();
}

#[test]
fn duplicate_container_copies_bytes_history_and_suffixes() {
    let f = Fixture::new("duplicate");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    std::fs::write(f.root.join("documents/brief.md"), "# Brief\n\nHello\n").unwrap();
    let copy = create_studio::duplicate_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert_ne!(copy.id, a.id);
    assert_eq!(copy.project_id, f.project.id);
    assert_eq!(copy.kind, "document");
    assert_eq!(copy.title, "Brief copy");
    assert_eq!(copy.relative_path, "documents/brief-copy.md");
    assert!(copy.exists);
    assert_eq!(copy.revision, 0);
    assert_eq!(std::fs::read(f.root.join("documents/brief-copy.md")).unwrap(), b"# Brief\n\nHello\n");
    assert_eq!(std::fs::read(f.root.join("documents/brief.md")).unwrap(), b"# Brief\n\nHello\n");
    assert_eq!(create_studio::list_containers(&f.conn, &f.project).unwrap().len(), 2);
    // Initial r0 snapshot with source `duplicate`; no links or drafts.
    let versions = editor_store::list_committed_versions(&f.app_data, &copy.id, 0).unwrap();
    assert_eq!(versions.len(), 1);
    assert_eq!(versions[0].revision, 0);
    assert_eq!(versions[0].source, "duplicate");
    assert_eq!(versions[0].size_bytes, 15);
    assert!(editor_store::list_container_drafts(&f.app_data, &f.conn, &copy.id).unwrap().is_empty());
    // Both rows log `duplicated`.
    let source_kinds: Vec<String> = list_container_activity(&f.conn, &a.id, 50)
        .unwrap()
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert!(source_kinds.contains(&"duplicated".to_string()));
    let copy_activity = list_container_activity(&f.conn, &copy.id, 50).unwrap();
    assert_eq!(copy_activity.len(), 1);
    assert_eq!(copy_activity[0].kind, "duplicated");
    // The original keeps its id, path, and revision.
    let original = create_studio::get_container(&f.conn, &a.id).unwrap();
    assert_eq!(original.relative_path, "documents/brief.md");
    assert_eq!(original.revision, 0);

    // A second copy of the same source gets a numbered suffix.
    let copy2 = create_studio::duplicate_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert_eq!(copy2.title, "Brief copy");
    assert_eq!(copy2.relative_path, "documents/brief-copy-2.md");

    // Binary bytes are copied exactly with no snapshot.
    let bin = create_studio::create_container(&f.conn, &f.project, "canvas", "Raw").unwrap();
    std::fs::write(f.root.join("canvases/raw.canvas"), [0xffu8, 0x00, 0x80]).unwrap();
    let bin_copy = create_studio::duplicate_container(&f.conn, &f.app_data, &bin.id).unwrap();
    assert_eq!(std::fs::read(f.root.join(&bin_copy.relative_path)).unwrap(), [0xffu8, 0x00, 0x80]);
    assert!(editor_store::list_committed_versions(&f.app_data, &bin_copy.id, 0).unwrap().is_empty());

    // Missing source is NotFound and creates nothing.
    std::fs::remove_file(f.root.join("documents/brief.md")).unwrap();
    let err = create_studio::duplicate_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(!f.root.join("documents/brief-copy-3.md").exists());

    // Files over 32 MiB are refused before any copy.
    let big = create_studio::create_container(&f.conn, &f.project, "document", "Huge").unwrap();
    let big_path = f.root.join("documents/huge.md");
    let file = std::fs::OpenOptions::new().write(true).open(&big_path).unwrap();
    file.set_len(create_studio::MAX_DUPLICATE_BYTES + 1).unwrap();
    let err = create_studio::duplicate_container(&f.conn, &f.app_data, &big.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(!f.root.join("documents/huge-copy.md").exists());
    f.cleanup();
}

#[test]
fn duplicate_db_failure_removes_copy_and_snapshot() {
    let f = Fixture::new("duplicate-db-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Solo").unwrap();
    trigger_fail_activity(&f.conn, "duplicated");
    let err = create_studio::duplicate_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    drop_fail_activity(&f.conn);
    let names: Vec<String> = std::fs::read_dir(f.root.join("documents"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, vec!["solo.md".to_string()]);
    assert_eq!(create_studio::list_containers(&f.conn, &f.project).unwrap().len(), 1);
    // No orphaned snapshot: the history root holds no snapshot files.
    let history = f.app_data.join("editor/history");
    let mut snapshot_files = 0;
    if let Ok(dirs) = std::fs::read_dir(&history) {
        for dir in dirs.flatten() {
            if let Ok(files) = std::fs::read_dir(dir.path()) {
                snapshot_files += files.flatten().count();
            }
        }
    }
    assert_eq!(snapshot_files, 0);
    f.cleanup();
}

#[test]
fn rename_container_updates_title_file_and_suffixes() {
    let f = Fixture::new("rename");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    std::fs::write(f.root.join("documents/brief.md"), "bytes stay\n").unwrap();

    // Title only: the file keeps its name.
    let renamed = create_studio::rename_container(&f.conn, &a.id, "  Plan  ", false).unwrap();
    assert_eq!(renamed.title, "Plan");
    assert_eq!(renamed.relative_path, "documents/brief.md");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(), "bytes stay\n");

    // Title and file: same folder, new slug, same extension, bytes preserved.
    let renamed = create_studio::rename_container(&f.conn, &a.id, "Roadmap", true).unwrap();
    assert_eq!(renamed.title, "Roadmap");
    assert_eq!(renamed.relative_path, "documents/roadmap.md");
    assert!(!f.root.join("documents/brief.md").exists());
    assert_eq!(std::fs::read_to_string(f.root.join("documents/roadmap.md")).unwrap(), "bytes stay\n");
    let kinds: Vec<String> = list_container_activity(&f.conn, &a.id, 50)
        .unwrap()
        .into_iter()
        .map(|row| row.kind)
        .collect();
    assert!(kinds.contains(&"renamed".to_string()));

    // A colliding target gets a suffix; the existing file is untouched.
    let b = create_studio::create_container(&f.conn, &f.project, "document", "Beta").unwrap();
    std::fs::write(f.root.join("documents/beta.md"), "other\n").unwrap();
    let renamed_b = create_studio::rename_container(&f.conn, &a.id, "Beta", true).unwrap();
    assert_eq!(renamed_b.relative_path, "documents/beta-2.md");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/beta.md")).unwrap(), "other\n");
    assert_eq!(std::fs::read_to_string(f.root.join("documents/beta-2.md")).unwrap(), "bytes stay\n");
    assert_eq!(create_studio::get_container(&f.conn, &b.id).unwrap().relative_path, "documents/beta.md");

    // Renaming to the same title slug leaves the file in place.
    let same = create_studio::rename_container(&f.conn, &a.id, "Beta", true).unwrap();
    assert_eq!(same.relative_path, "documents/beta-2.md");

    // A missing file blocks the file rename but not a title-only rename.
    std::fs::remove_file(f.root.join("documents/beta-2.md")).unwrap();
    let err = create_studio::rename_container(&f.conn, &a.id, "Ghost", true).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(create_studio::get_container(&f.conn, &a.id).unwrap().title, "Beta");
    let ghost = create_studio::rename_container(&f.conn, &a.id, "Ghost", false).unwrap();
    assert_eq!(ghost.title, "Ghost");
    assert_eq!(ghost.relative_path, "documents/beta-2.md");

    // Title validation.
    let err = create_studio::rename_container(&f.conn, &b.id, "   ", false).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let long = "x".repeat(121);
    let err = create_studio::rename_container(&f.conn, &b.id, &long, false).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    f.cleanup();
}

#[test]
fn rename_db_failure_renames_the_file_back() {
    let f = Fixture::new("rename-db-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "spreadsheet", "Budget").unwrap();
    std::fs::write(f.root.join("spreadsheets/budget.csv"), "a,b\n1,2\n").unwrap();
    trigger_fail_activity(&f.conn, "renamed");
    let err = create_studio::rename_container(&f.conn, &a.id, "Costs", true).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    drop_fail_activity(&f.conn);
    let row = create_studio::get_container(&f.conn, &a.id).unwrap();
    assert_eq!(row.title, "Budget");
    assert_eq!(row.relative_path, "spreadsheets/budget.csv");
    assert!(f.root.join("spreadsheets/budget.csv").is_file());
    assert!(!f.root.join("spreadsheets/costs.csv").exists());
    assert_eq!(std::fs::read_to_string(f.root.join("spreadsheets/budget.csv")).unwrap(), "a,b\n1,2\n");
    f.cleanup();
}

fn add_project(f: &Fixture, name: &str, folder: &str) -> Project {
    let root = f.dir.join(folder);
    std::fs::create_dir_all(&root).unwrap();
    let project = Project::new(name, root.to_str().unwrap()).unwrap();
    create_project(&f.conn, &project).unwrap();
    project
}

#[test]
fn move_container_copies_to_target_project_and_removes_source() {
    let f = Fixture::new("move");
    let target = add_project(&f, "Second", "project-two");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    let source_path = f.root.join("documents/brief.md");
    std::fs::write(&source_path, "# Brief\n\nmoved bytes\n").unwrap();
    let source_mtime = std::fs::metadata(&source_path).unwrap().modified().unwrap();

    let outcome = create_studio::move_container(&f.conn, &a.id, &target.id).unwrap();
    assert!(outcome.leftover_source_path.is_none());
    assert!(outcome.notice.is_none());
    assert_eq!(outcome.container.id, a.id);
    assert_eq!(outcome.container.project_id, target.id);
    assert_eq!(outcome.container.relative_path, "documents/brief.md");
    assert!(outcome.container.exists);
    let dest_path = f.dir.join("project-two/documents/brief.md");
    assert_eq!(std::fs::read_to_string(&dest_path).unwrap(), "# Brief\n\nmoved bytes\n");
    assert_eq!(std::fs::metadata(&dest_path).unwrap().modified().unwrap(), source_mtime);
    assert!(!source_path.exists());
    assert!(create_studio::list_containers(&f.conn, &f.project).unwrap().is_empty());
    assert_eq!(create_studio::list_containers(&f.conn, &target).unwrap().len(), 1);
    assert_eq!(create_studio::get_container(&f.conn, &a.id).unwrap().project_id, target.id);
    // History stays with the container id (nothing moved or deleted).
    let activity = list_container_activity(&f.conn, &a.id, 50).unwrap();
    assert_eq!(activity[0].kind, "moved");
    assert_eq!(activity[0].project_id, target.id);
    assert!(activity[0].detail.contains("Second"));

    // A colliding target path gets a suffix and never overwrites.
    let occupied = create_studio::create_container(&f.conn, &target, "document", "Brief").unwrap();
    assert_eq!(occupied.relative_path, "documents/brief-2.md");
    let b = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    std::fs::write(f.root.join("documents/brief.md"), "second bytes\n").unwrap();
    let moved_b = create_studio::move_container(&f.conn, &b.id, &target.id).unwrap();
    assert_eq!(moved_b.container.relative_path, "documents/brief-3.md");
    assert_eq!(std::fs::read_to_string(f.dir.join("project-two/documents/brief-2.md")).unwrap(), "# Brief\n\n");
    assert_eq!(std::fs::read_to_string(f.dir.join("project-two/documents/brief-3.md")).unwrap(), "second bytes\n");

    // Same project is refused.
    let c = create_studio::create_container(&f.conn, &f.project, "document", "Stay").unwrap();
    let err = create_studio::move_container(&f.conn, &c.id, &f.project.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // Missing target project, missing target root, and missing source keep both sides.
    let err = create_studio::move_container(&f.conn, &c.id, "no-such-project").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let target_root = f.dir.join("project-two");
    let parked_root = f.dir.join("project-two-parked");
    std::fs::rename(&target_root, &parked_root).unwrap();
    let err = create_studio::move_container(&f.conn, &c.id, &target.id).unwrap_err();
    std::fs::rename(&parked_root, &target_root).unwrap();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(f.root.join("documents/stay.md").is_file());
    assert_eq!(create_studio::get_container(&f.conn, &c.id).unwrap().project_id, f.project.id);
    std::fs::remove_file(f.root.join("documents/stay.md")).unwrap();
    let err = create_studio::move_container(&f.conn, &c.id, &target.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(!f.dir.join("project-two/documents/stay.md").exists());
    f.cleanup();
}

#[cfg(unix)]
#[test]
fn move_leftover_source_is_reported_without_loss() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("move-leftover");
    let target = add_project(&f, "Second", "project-two");
    let a = create_studio::create_container(&f.conn, &f.project, "canvas", "Board").unwrap();
    std::fs::write(f.root.join("canvases/board.canvas"), "{\"nodes\":[],\"edges\":[]}\n").unwrap();
    let docs = f.root.join("canvases");
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o555)).unwrap();
    let outcome = create_studio::move_container(&f.conn, &a.id, &target.id).unwrap();
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();
    let leftover = outcome.leftover_source_path.clone().unwrap();
    assert!(leftover.ends_with("canvases/board.canvas"));
    assert!(outcome.notice.as_deref().unwrap().contains("could not be removed"));
    assert_eq!(outcome.container.project_id, target.id);
    assert!(f.root.join("canvases/board.canvas").is_file());
    assert!(f.dir.join("project-two/canvases/board.canvas").is_file());
    f.cleanup();
}

#[test]
fn move_db_failure_removes_target_copy_and_keeps_source() {
    let f = Fixture::new("move-db-fail");
    let target = add_project(&f, "Second", "project-two");
    let a = create_studio::create_container(&f.conn, &f.project, "slides", "Deck").unwrap();
    trigger_fail_activity(&f.conn, "moved");
    let err = create_studio::move_container(&f.conn, &a.id, &target.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    drop_fail_activity(&f.conn);
    assert!(f.root.join("slides/deck.md").is_file());
    assert!(!f.dir.join("project-two/slides/deck.md").exists());
    let row = create_studio::get_container(&f.conn, &a.id).unwrap();
    assert_eq!(row.project_id, f.project.id);
    assert_eq!(row.relative_path, "slides/deck.md");
    f.cleanup();
}

#[cfg(unix)]
#[test]
fn trash_copy_failure_keeps_row_and_source_live() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("trash-copy-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Record").unwrap();
    let source = f.root.join("documents/record.md");
    // An unreadable source makes the byte copy fail before any record exists.
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o000)).unwrap();
    let err = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    std::fs::set_permissions(&source, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(err.kind, ErrorKind::Io);
    assert!(create_studio::get_container(&f.conn, &a.id).is_ok());
    assert!(source.is_file());
    let dir = f.app_data.join("editor/trash").join(&a.id);
    if dir.exists() {
        let entries: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
            .collect();
        assert!(entries.is_empty(), "no files may stay staged: {entries:?}");
    }
    assert!(create_studio::list_trashed_containers(&f.conn, &f.app_data, Some(&f.project.id))
        .unwrap()
        .is_empty());
    f.cleanup();
}

#[cfg(unix)]
#[test]
fn restore_copy_failure_keeps_row_trashed_and_trash_intact() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("restore-copy-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Copy").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    let docs = f.root.join("documents");
    std::fs::create_dir_all(&docs).unwrap();
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o555)).unwrap();
    let err = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap_err();
    std::fs::set_permissions(&docs, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(err.kind, ErrorKind::Io);
    assert!(create_studio::get_container(&f.conn, &a.id).is_err());
    let trash_dir = f.app_data.join("editor/trash").join(&a.id);
    assert!(trash_dir.join(".trash.json").is_file());
    assert!(trash_dir.join("copy.md").is_file());
    assert!(!docs.join("copy.md").exists());
    // A retry after the folder is writable succeeds.
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    assert_eq!(std::fs::read_to_string(docs.join("copy.md")).unwrap(), "# Copy\n\n");
    assert!(!restored.file_missing);
    f.cleanup();
}

#[cfg(unix)]
#[test]
fn restore_cleanup_failure_reports_notice_and_next_trash_replaces_entry() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new("restore-cleanup-fail");
    let a = create_studio::create_container(&f.conn, &f.project, "document", "Keep").unwrap();
    create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    let trash_root = f.app_data.join("editor/trash");
    std::fs::set_permissions(&trash_root, std::fs::Permissions::from_mode(0o555)).unwrap();
    let restored = create_studio::restore_container(&f.conn, &f.app_data, &a.id).unwrap();
    std::fs::set_permissions(&trash_root, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!restored.file_missing);
    assert!(restored.notice.as_deref().unwrap().contains("could not be removed"));
    assert_eq!(restored.container.relative_path, "documents/keep.md");
    assert!(f.root.join("documents/keep.md").is_file());

    // The next delete clears the stale entry first: one record, one bytes file.
    let outcome = create_studio::trash_container(&f.conn, &f.app_data, &a.id).unwrap();
    let dir = f.app_data.join("editor/trash").join(&a.id);
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names, vec![".trash.json".to_string(), "keep.md".to_string()]);
    assert!(outcome.notice.is_none());
    assert!(!f.root.join("documents/keep.md").exists());
    f.cleanup();
}

fn trigger_fail_activity(conn: &Connection, kind: &str) {
    conn.execute_batch(&format!(
        "CREATE TRIGGER fail_activity BEFORE INSERT ON container_activity WHEN NEW.kind='{kind}' BEGIN SELECT RAISE(ABORT,'boom'); END;"
    ))
    .unwrap();
}

fn drop_fail_activity(conn: &Connection) {
    conn.execute_batch("DROP TRIGGER IF EXISTS fail_activity;")
        .unwrap();
}

#[test]
fn export_container_copies_without_overwriting() {
    let f = Fixture::new("export");
    let info = create_studio::create_container(&f.conn, &f.project, "slides", "Pitch Deck").unwrap();
    let out_dir = f.dir.join("exports");
    let first =
        create_studio::export_container(&f.conn, &info.id, out_dir.to_str().unwrap()).unwrap();
    assert_eq!(PathBuf::from(&first), out_dir.join("pitch-deck.md"));
    assert_eq!(
        std::fs::read_to_string(&first).unwrap(),
        "# Pitch Deck\n\n## Slide 1\n\n- Point one\n"
    );
    let second =
        create_studio::export_container(&f.conn, &info.id, out_dir.to_str().unwrap()).unwrap();
    assert_eq!(PathBuf::from(&second), out_dir.join("pitch-deck 2.md"));
    assert_eq!(
        std::fs::read_to_string(&second).unwrap(),
        std::fs::read_to_string(&first).unwrap()
    );
    // The project file is untouched and both exports are kept.
    assert!(f.root.join("slides/pitch-deck.md").is_file());
    assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 2);

    let err = create_studio::export_container(&f.conn, &info.id, "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    std::fs::remove_file(f.root.join("slides/pitch-deck.md")).unwrap();
    let err =
        create_studio::export_container(&f.conn, &info.id, out_dir.to_str().unwrap()).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(std::fs::read_dir(&out_dir).unwrap().count(), 2);
    f.cleanup();
}

#[test]
fn open_container_external_reports_missing_files_without_launching() {
    let f = Fixture::new("open");
    let info = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    std::fs::remove_file(f.root.join("documents/brief.md")).unwrap();
    let err = create_studio::open_container_external(&f.conn, &info.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = create_studio::open_container_external(&f.conn, "nope").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    // A successful launch would start the OS default application, so it is
    // not exercised headless; the command builder is unit-tested in
    // tests/containers.rs and the launch itself needs an owner check.
    f.cleanup();
}

#[test]
fn apply_template_creates_every_item_and_never_overwrites() {
    let f = Fixture::new("template");
    assert_eq!(create_studio::list_templates().len(), 3);
    let created = create_studio::apply_template(&f.conn, &f.project, "study-pack").unwrap();
    assert_eq!(created.len(), 4);
    let kinds: Vec<&str> = created.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, vec!["document", "document", "spreadsheet", "canvas"]);
    assert_eq!(created[0].relative_path, "documents/lecture-notes.md");
    assert_eq!(created[1].relative_path, "documents/summary.md");
    assert_eq!(created[2].relative_path, "spreadsheets/flashcards.csv");
    assert_eq!(created[3].relative_path, "canvases/concept-map.canvas");
    for c in &created {
        assert!(c.exists, "{} must exist on disk", c.relative_path);
    }
    let before = std::fs::read_to_string(f.root.join("documents/lecture-notes.md")).unwrap();

    let again = create_studio::apply_template(&f.conn, &f.project, "study-pack").unwrap();
    assert_eq!(again.len(), 4);
    assert_eq!(again[0].relative_path, "documents/lecture-notes-2.md");
    assert_eq!(again[3].relative_path, "canvases/concept-map-2.canvas");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/lecture-notes.md")).unwrap(),
        before
    );
    assert_eq!(
        create_studio::list_containers(&f.conn, &f.project)
            .unwrap()
            .len(),
        8
    );

    let err = create_studio::apply_template(&f.conn, &f.project, "nope").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}

fn save(
    f: &Fixture,
    id: &str,
    content: &str,
    expected: Option<(i64, i64)>,
    window: Option<&str>,
) -> SaveOutcome {
    editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        id,
        content,
        expected.map(|e| e.0),
        expected.map(|e| e.1),
        window,
    )
    .unwrap()
}

fn expect_saved(outcome: SaveOutcome) -> create_studio::ContainerContent {
    match outcome {
        SaveOutcome::Saved { content, .. } => content,
        SaveOutcome::Conflict { conflict } => panic!("unexpected conflict: {conflict:?}"),
    }
}

fn conflict_reason(outcome: SaveOutcome) -> String {
    match outcome {
        SaveOutcome::Conflict { conflict } => conflict.reason,
        SaveOutcome::Saved { .. } => panic!("unexpected saved outcome"),
    }
}

#[test]
fn editor_content_reads_saves_and_detects_external_changes() {
    let f = Fixture::new("editor");
    let info = create_studio::create_container(&f.conn, &f.project, "document", "Brief").unwrap();
    let read = create_studio::read_container_content(&f.conn, &info.id).unwrap();
    assert_eq!(read.id, info.id);
    assert_eq!(read.kind, "document");
    assert_eq!(read.relative_path, "documents/brief.md");
    assert_eq!(read.content, "# Brief\n\n");
    assert_eq!(read.size_bytes, 9);
    assert!(read.mtime > 0);
    assert_eq!(read.revision, 0);

    // Sleep so the new mtime is strictly later than the read mtime.
    std::thread::sleep(std::time::Duration::from_millis(15));
    let saved = expect_saved(save(
        &f,
        &info.id,
        "# Brief\n\nEdited text.\n",
        Some((read.mtime, read.size_bytes)),
        Some("main"),
    ));
    assert_eq!(saved.content, "# Brief\n\nEdited text.\n");
    assert_eq!(saved.revision, 1);
    assert_eq!(saved.size_bytes, 22);
    assert!(
        saved.mtime > read.mtime,
        "a successful save reports the new file mtime"
    );
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(),
        "# Brief\n\nEdited text.\n"
    );
    let listed = create_studio::list_containers(&f.conn, &f.project).unwrap();
    assert_eq!(listed[0].size_bytes, Some(saved.size_bytes));
    assert_eq!(listed[0].revision, 1);
    // No temp files are left behind in the folder.
    let mut names: Vec<String> = std::fs::read_dir(f.root.join("documents"))
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names, vec!["brief.md".to_string()]);

    // A stale mtime is a conflict outcome: nothing is written or bumped.
    let reason = conflict_reason(save(
        &f,
        &info.id,
        "stale write",
        Some((read.mtime, read.size_bytes)),
        Some("main"),
    ));
    assert_eq!(reason, "changed");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(),
        "# Brief\n\nEdited text.\n"
    );
    assert_eq!(
        create_studio::get_container(&f.conn, &info.id).unwrap().revision,
        1,
        "a refused save does not bump the revision"
    );

    // An external edit changes the mtime; saving from the old state conflicts.
    std::thread::sleep(std::time::Duration::from_millis(15));
    std::fs::write(f.root.join("documents/brief.md"), "outside edit\n").unwrap();
    let reason = conflict_reason(save(
        &f,
        &info.id,
        "editor text",
        Some((saved.mtime, saved.size_bytes)),
        Some("main"),
    ));
    assert_eq!(reason, "changed");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(),
        "outside edit\n"
    );

    // Reloading picks up the external text; then saving succeeds.
    let reloaded = create_studio::read_container_content(&f.conn, &info.id).unwrap();
    assert_eq!(reloaded.content, "outside edit\n");
    let saved_again = expect_saved(save(
        &f,
        &info.id,
        "merged\n",
        Some((reloaded.mtime, reloaded.size_bytes)),
        Some("main"),
    ));
    assert_eq!(saved_again.revision, 2);
    assert_eq!(saved_again.content, "merged\n");

    // A save with no known base (for example a draft made while the file was
    // missing) conflicts on a readable file instead of overwriting it.
    let reason = conflict_reason(save(&f, &info.id, "forced\n", None, Some("main")));
    assert_eq!(reason, "changed");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(),
        "merged\n"
    );
    let forced = expect_saved(save(
        &f,
        &info.id,
        "forced\n",
        Some((saved_again.mtime, saved_again.size_bytes)),
        Some("main"),
    ));
    assert_eq!(forced.revision, 3);
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/brief.md")).unwrap(),
        "forced\n"
    );
    f.cleanup();
}

#[test]
fn editor_content_rejects_binary_oversized_and_missing_files() {
    let f = Fixture::new("editor-limits");
    let info = create_studio::create_container(&f.conn, &f.project, "document", "Limits").unwrap();
    let path = f.root.join("documents/limits.md");

    // Binary content is refused on read and cannot be overwritten; nothing is
    // decoded, rewritten, or backed up.
    std::fs::write(&path, [0xffu8, 0xfe, 0x00, 0x80]).unwrap();
    let err = create_studio::read_container_content(&f.conn, &info.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let reason = conflict_reason(save(&f, &info.id, "editor text", None, Some("main")));
    assert_eq!(reason, "unreadable");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        [0xffu8, 0xfe, 0x00, 0x80]
    );

    // Over the limit: refused on read; an oversized disk file is never
    // overwritten; content over the limit is refused with Validation.
    std::fs::write(&path, "a".repeat(MAX_TEXT_FILE_BYTES + 1)).unwrap();
    let err = create_studio::read_container_content(&f.conn, &info.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let reason = conflict_reason(save(&f, &info.id, "editor", None, Some("main")));
    assert_eq!(reason, "too_large");
    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        MAX_TEXT_FILE_BYTES as u64 + 1
    );
    let too_big = "b".repeat(MAX_TEXT_FILE_BYTES + 1);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &info.id,
        &too_big,
        None,
        None,
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(
        create_studio::get_container(&f.conn, &info.id).unwrap().revision,
        0,
        "a refused save does not bump the revision"
    );

    // Exactly the limit is accepted once the disk file is a normal text file.
    std::fs::write(&path, "small\n").unwrap();
    let small = create_studio::read_container_content(&f.conn, &info.id).unwrap();
    let exact = "c".repeat(MAX_TEXT_FILE_BYTES);
    let saved = expect_saved(save(
        &f,
        &info.id,
        &exact,
        Some((small.mtime, small.size_bytes)),
        Some("main"),
    ));
    assert_eq!(saved.size_bytes, MAX_TEXT_FILE_BYTES as i64);
    let read = create_studio::read_container_content(&f.conn, &info.id).unwrap();
    assert_eq!(read.content.len(), MAX_TEXT_FILE_BYTES);

    // A missing file: read is NotFound; a normal save is a conflict and never
    // recreates it; only an explicit recreate writes.
    std::fs::remove_file(&path).unwrap();
    let err = create_studio::read_container_content(&f.conn, &info.id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let reason = conflict_reason(save(
        &f,
        &info.id,
        "fresh\n",
        Some((saved.mtime, saved.size_bytes)),
        Some("main"),
    ));
    assert_eq!(reason, "missing");
    assert!(!path.exists(), "a conflicting save never recreates a missing file");
    let reason = conflict_reason(save(&f, &info.id, "fresh\n", None, Some("main")));
    assert_eq!(reason, "missing");
    assert!(!path.exists());
    let recreated = expect_saved(
        editor_workspace::recreate_container_content(
            &f.app_data,
            &f.conn,
            &info.id,
            "fresh\n",
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(recreated.size_bytes, 6);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "fresh\n");

    // Unknown container ids are NotFound for read and save.
    let err = create_studio::read_container_content(&f.conn, "nope").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        "nope",
        "x",
        None,
        None,
        None,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    f.cleanup();
}
