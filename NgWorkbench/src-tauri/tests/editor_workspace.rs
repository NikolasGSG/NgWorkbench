//! Safe-save workspace tests (E4): SaveOutcome, mtime+size conflict checks,
//! missing-file conflicts, exact-byte backups, snapshots, injected failures,
//! overwrite/recreate/save-as-copy, disk detection activity, and pruning caps.

use std::path::PathBuf;
use std::time::Duration;

use ngworkbench_lib::core::create_studio;
use ngworkbench_lib::core::domain::{ContainerActivity, Project};
use ngworkbench_lib::core::editor_store;
use ngworkbench_lib::core::editor_workspace::{
    self, ContainerConflict, SaveFaults, SaveOutcome,
    ACTIVITY_BACKUP_CREATED, ACTIVITY_EXTERNAL_CHANGE, ACTIVITY_FILE_MISSING,
    ACTIVITY_FILE_REAPPEARED, ACTIVITY_RESTORED_VERSION, ACTIVITY_SAVED, REASON_CHANGED,
    REASON_MISSING, REASON_TOO_LARGE, REASON_UNREADABLE,
};
use ngworkbench_lib::core::files::MAX_TEXT_FILE_BYTES;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [43u8; 32];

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
        let dir = std::env::temp_dir().join(format!(
            "ngw-editor-workspace-{}-{}",
            name,
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let root = dir.join("project");
        let app_data = dir.join("appdata");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&app_data).unwrap();
        let conn = open_cache(&dir.join("cache.db"), &KEY).unwrap();
        let project = Project::new("Editors", root.to_str().unwrap()).unwrap();
        repositories::create_project(&conn, &project).unwrap();
        let info =
            create_studio::create_container(&conn, &project, "document", "Draft Doc").unwrap();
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

    fn read(&self) -> create_studio::ContainerContent {
        create_studio::read_container_content(&self.conn, &self.container_id).unwrap()
    }

    fn path(&self) -> PathBuf {
        self.root.join(&self.relative_path)
    }

    fn save(&self, content: &str, expected: Option<(i64, i64)>, window: Option<&str>) -> SaveOutcome {
        editor_workspace::save_container_content(
            &self.app_data,
            &self.conn,
            &self.container_id,
            content,
            expected.map(|e| e.0),
            expected.map(|e| e.1),
            window,
        )
        .unwrap()
    }

    fn snapshot_names(&self, container_id: &str) -> Vec<String> {
        let dir = self.app_data.join("editor/history").join(container_id);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| !n.starts_with('.'))
            .collect();
        names.sort();
        names
    }

    fn backup_files(&self, container_id: &str) -> Vec<PathBuf> {
        let dir = self.app_data.join("editor/backups").join(container_id);
        let Ok(entries) = std::fs::read_dir(&dir) else {
            return Vec::new();
        };
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file())
            .filter(|p| {
                p.file_name()
                    .map(|n| !n.to_string_lossy().starts_with('.'))
                    .unwrap_or(false)
            })
            .collect();
        files.sort();
        files
    }

    fn draft_file(&self, window: &str) -> PathBuf {
        self.app_data
            .join("editor/drafts")
            .join(&self.container_id)
            .join(format!("{window}.json"))
    }

    fn save_draft(&self, window: &str, content: &str) {
        let doc = self.read();
        editor_store::save_container_draft(
            &self.app_data,
            &self.conn,
            &self.container_id,
            window,
            content,
            Some(doc.mtime),
            Some(doc.size_bytes),
        )
        .unwrap();
    }

    fn activity(&self) -> Vec<ContainerActivity> {
        repositories::list_container_activity(&self.conn, &self.container_id, 500).unwrap()
    }

    fn activity_kinds(&self) -> Vec<String> {
        self.activity().into_iter().map(|a| a.kind).collect()
    }

    fn cleanup(self) {
        drop(self.conn);
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn saved(outcome: SaveOutcome) -> create_studio::ContainerContent {
    match outcome {
        SaveOutcome::Saved { content, .. } => content,
        SaveOutcome::Conflict { conflict } => panic!("unexpected conflict: {conflict:?}"),
    }
}

fn conflict(outcome: SaveOutcome) -> ContainerConflict {
    match outcome {
        SaveOutcome::Conflict { conflict } => conflict,
        SaveOutcome::Saved { content, .. } => {
            panic!("unexpected save: {} r{}", content.relative_path, content.revision)
        }
    }
}

fn sleep_ms(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

#[test]
fn save_writes_file_snapshot_backup_activity_and_clears_draft() {
    let f = Fixture::new("save");
    let doc = f.read();
    f.save_draft("main", "draft text");
    assert!(f.draft_file("main").is_file());

    sleep_ms(15);
    let first = "# Draft Doc\n\nSaved body.\n";
    let saved1 = saved(f.save(first, Some((doc.mtime, doc.size_bytes)), Some("main")));
    assert_eq!(saved1.revision, 1);
    assert_eq!(saved1.content, first);
    assert_eq!(saved1.relative_path, f.relative_path);
    assert!(saved1.mtime > doc.mtime);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), first);
    assert!(
        !f.draft_file("main").exists(),
        "a successful save clears this window's draft"
    );

    // Exact-bytes backup of the replaced file.
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(&backups[0]).unwrap(), doc.content.as_bytes());
    assert_eq!(
        std::fs::read_to_string(&backups[0]).unwrap(),
        doc.content.as_str()
    );

    // Snapshot for the new revision.
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with("-r1-save.snapshot"), "{names:?}");
    assert_eq!(
        std::fs::read_to_string(f.app_data.join("editor/history").join(&f.container_id).join(&names[0]))
            .unwrap(),
        first
    );
    let committed =
        editor_store::committed_snapshot_files(&f.app_data, &f.container_id, saved1.revision);
    assert_eq!(committed.len(), 1);

    // Activity rows: saved (with disk marker) and backup created.
    let rows = f.activity();
    let saved_row = rows.iter().find(|a| a.kind == ACTIVITY_SAVED).unwrap();
    assert_eq!(saved_row.actor, "app");
    assert_eq!(saved_row.window_label.as_deref(), Some("main"));
    assert!(saved_row.detail.contains("[disk:mtime="), "{}", saved_row.detail);
    assert!(saved_row.detail.contains("size="), "{}", saved_row.detail);
    assert!(rows.iter().any(|a| a.kind == ACTIVITY_BACKUP_CREATED));

    // Second save replaces the newer content and adds another snapshot/backup.
    sleep_ms(15);
    let second = "# Draft Doc\n\nSecond.\n";
    let saved2 = saved(f.save(second, Some((saved1.mtime, saved1.size_bytes)), Some("main")));
    assert_eq!(saved2.revision, 2);
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 2);
    assert!(names[0].contains("-r1-save.snapshot"));
    assert!(names[1].contains("-r2-save.snapshot"));
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 2);
    assert_eq!(std::fs::read(&backups[1]).unwrap(), first.as_bytes());

    // Disk state command reports the current readable file.
    let state = editor_workspace::get_container_disk_state(&f.conn, &f.container_id).unwrap();
    assert!(state.exists);
    assert_eq!(state.content.as_deref(), Some(second));
    assert_eq!(state.size_bytes, Some(saved2.size_bytes));
    assert_eq!(state.mtime, Some(saved2.mtime));
    assert!(state.read_error.is_none());

    // Reading the unchanged file adds no external-change row.
    assert_eq!(f.read().content, second);
    assert!(!f.activity_kinds().iter().any(|k| k == ACTIVITY_EXTERNAL_CHANGE));
    f.cleanup();
}

#[test]
fn save_conflicts_on_mtime_and_size_without_writing() {
    let f = Fixture::new("conflict");
    let doc = f.read();
    let original = doc.content.clone();
    f.save_draft("main", "draft text");

    // Same-size external edit with a later mtime: still a conflict.
    sleep_ms(15);
    let same_size: String = {
        let mut chars: Vec<char> = original.chars().collect();
        let last = chars.len() - 1;
        chars[last] = 'X';
        chars.into_iter().collect()
    };
    assert_eq!(same_size.len(), original.len());
    std::fs::write(f.path(), &same_size).unwrap();
    let disk_mtime = std::fs::metadata(f.path())
        .unwrap()
        .modified()
        .unwrap()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    assert_ne!(disk_mtime, doc.mtime);

    let c = conflict(f.save("stale edit", Some((doc.mtime, doc.size_bytes)), Some("main")));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, Some(doc.mtime));
    assert_eq!(c.expected_size, Some(doc.size_bytes));
    assert!(c.disk.exists);
    assert_eq!(c.disk.content.as_deref(), Some(same_size.as_str()));
    assert_eq!(c.disk.mtime, Some(disk_mtime));
    assert_eq!(c.disk.size_bytes, Some(same_size.len() as i64));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), same_size);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.backup_files(&f.container_id).is_empty(), "a conflict creates no backup");
    assert!(f.snapshot_names(&f.container_id).is_empty(), "a conflict creates no snapshot");
    assert!(f.draft_file("main").is_file(), "a conflict keeps the draft");

    // Size mismatch alone (same mtime as disk) is also a conflict.
    let c = conflict(f.save(
        "size edit",
        Some((disk_mtime, same_size.len() as i64 + 1)),
        Some("main"),
    ));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, Some(disk_mtime));
    assert_eq!(c.expected_size, Some(same_size.len() as i64 + 1));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), same_size);

    // Mtime mismatch alone (same size as disk) is also a conflict.
    let c = conflict(f.save(
        "mtime edit",
        Some((disk_mtime - 1, same_size.len() as i64)),
        Some("main"),
    ));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), same_size);
    assert!(f.backup_files(&f.container_id).is_empty());
    assert!(f.snapshot_names(&f.container_id).is_empty());
    assert!(f.draft_file("main").is_file());
    f.cleanup();
}

#[test]
fn missing_file_is_a_conflict_and_never_recreated_silently() {
    let f = Fixture::new("missing");
    let doc = f.read();
    let saved1 = saved(f.save("baseline\n", Some((doc.mtime, doc.size_bytes)), Some("main")));
    f.save_draft("main", "draft text");
    assert_eq!(f.backup_files(&f.container_id).len(), 1);

    std::fs::remove_file(f.path()).unwrap();
    let c = conflict(f.save("new text\n", Some((saved1.mtime, saved1.size_bytes)), Some("main")));
    assert_eq!(c.reason, REASON_MISSING);
    assert_eq!(c.expected_mtime, Some(saved1.mtime));
    assert_eq!(c.expected_size, Some(saved1.size_bytes));
    assert!(!c.disk.exists);
    assert!(c.disk.content.is_none());
    assert!(c.disk.read_error.is_none());
    assert!(!f.path().exists(), "normal save must not recreate a missing file");
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 1);
    assert_eq!(f.backup_files(&f.container_id).len(), 1, "no backup for a missing file");
    assert_eq!(f.snapshot_names(&f.container_id).len(), 1, "no snapshot for a missing file");
    assert!(f.draft_file("main").is_file());
    let rows = f.activity();
    assert!(rows
        .iter()
        .any(|a| a.kind == ACTIVITY_FILE_MISSING && a.actor == "external"));

    // A recreate re-checks absence, writes the file, snapshots, clears draft.
    let recreated = saved(
        editor_workspace::recreate_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "recreated\n",
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(recreated.revision, 2);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "recreated\n");
    assert_eq!(f.backup_files(&f.container_id).len(), 1, "recreate makes no backup");
    assert_eq!(f.snapshot_names(&f.container_id).len(), 2);
    assert!(f.snapshot_names(&f.container_id)[1].contains("-r2-save.snapshot"));
    assert!(!f.draft_file("main").exists());

    // Recreate refuses when the file exists again; nothing is overwritten.
    let c = conflict(
        editor_workspace::recreate_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "overwrite attempt",
            None,
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, None);
    assert_eq!(c.expected_size, None);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "recreated\n");
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 2);
    f.cleanup();
}

#[test]
fn unreadable_and_oversized_disk_states_are_never_overwritten() {
    let f = Fixture::new("limits");
    f.save_draft("main", "draft text");

    // Binary disk content: unreadable, never backed up or overwritten.
    let binary = [0xffu8, 0xfe, 0x00, 0x80];
    std::fs::write(f.path(), binary).unwrap();
    let state = editor_workspace::get_container_disk_state(&f.conn, &f.container_id).unwrap();
    assert!(state.exists);
    assert!(state.content.is_none());
    assert!(state.read_error.is_some());
    assert_eq!(state.size_bytes, Some(4));
    assert!(state.mtime.is_some());

    let c = conflict(f.save("editor text", None, Some("main")));
    assert_eq!(c.reason, REASON_UNREADABLE);
    assert!(c.disk.content.is_none());
    let seen = (state.mtime.unwrap(), state.size_bytes.unwrap());
    let c = conflict(
        editor_workspace::overwrite_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "editor text",
            seen.0,
            seen.1,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_UNREADABLE);
    let c = conflict(
        editor_workspace::recreate_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "editor text",
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_UNREADABLE);
    assert_eq!(std::fs::read(f.path()).unwrap(), binary);
    assert!(f.backup_files(&f.container_id).is_empty());
    assert!(f.snapshot_names(&f.container_id).is_empty());
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());

    // Oversized disk content: too_large, never overwritten or backed up.
    let oversized = "a".repeat(MAX_TEXT_FILE_BYTES + 1);
    std::fs::write(f.path(), &oversized).unwrap();
    let state = editor_workspace::get_container_disk_state(&f.conn, &f.container_id).unwrap();
    assert_eq!(state.size_bytes, Some(MAX_TEXT_FILE_BYTES as i64 + 1));
    assert!(state.content.is_none());
    assert!(state.read_error.is_some());
    let c = conflict(f.save("editor text", None, Some("main")));
    assert_eq!(c.reason, REASON_TOO_LARGE);
    let seen = (state.mtime.unwrap(), state.size_bytes.unwrap());
    let c = conflict(
        editor_workspace::overwrite_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "editor text",
            seen.0,
            seen.1,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_TOO_LARGE);
    assert_eq!(
        std::fs::metadata(f.path()).unwrap().len(),
        MAX_TEXT_FILE_BYTES as u64 + 1
    );
    assert!(f.backup_files(&f.container_id).is_empty());
    assert!(f.snapshot_names(&f.container_id).is_empty());

    // Oversized editor content is a Validation error, not a conflict.
    let too_big = "b".repeat(MAX_TEXT_FILE_BYTES + 1);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &f.container_id,
        &too_big,
        None,
        None,
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());
    f.cleanup();
}

#[test]
fn backup_failure_aborts_before_the_target_or_draft_changes() {
    let f = Fixture::new("backup-fail");
    let doc = f.read();
    let original = doc.content.clone();
    f.save_draft("main", "draft text");

    // A regular file where the backups folder should be makes the backup fail.
    std::fs::create_dir_all(f.app_data.join("editor")).unwrap();
    std::fs::write(f.app_data.join("editor/backups"), "blocker").unwrap();
    sleep_ms(15);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "new text\n",
        Some(doc.mtime),
        Some(doc.size_bytes),
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), original);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());
    assert!(f.snapshot_names(&f.container_id).is_empty());
    assert!(f.activity().is_empty());
    f.cleanup();
}

#[test]
fn snapshot_failure_aborts_before_the_target_changes() {
    let f = Fixture::new("snapshot-fail");
    let doc = f.read();
    let original = doc.content.clone();
    f.save_draft("main", "draft text");

    // A regular file where the history folder should be makes the snapshot fail.
    std::fs::create_dir_all(f.app_data.join("editor")).unwrap();
    std::fs::write(f.app_data.join("editor/history"), "blocker").unwrap();
    sleep_ms(15);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "new text\n",
        Some(doc.mtime),
        Some(doc.size_bytes),
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), original);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());
    // The backup was written before the snapshot failed; it is harmless and
    // holds the original exact bytes.
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(&backups[0]).unwrap(), original.as_bytes());
    assert!(f.activity().is_empty());
    f.cleanup();
}

#[test]
fn rename_failure_leaves_file_draft_and_db_intact() {
    let f = Fixture::new("rename-fail");
    let doc = f.read();
    let original = doc.content.clone();
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let err = editor_workspace::save_container_content_with_faults(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "new text\n",
        Some(doc.mtime),
        Some(doc.size_bytes),
        Some("main"),
        SaveFaults {
            replace: true,
            ..SaveFaults::default()
        },
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Io);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), original);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());
    // The snapshot temp was removed; no snapshot is listed.
    assert!(f.snapshot_names(&f.container_id).is_empty());
    assert!(editor_store::committed_snapshot_files(&f.app_data, &f.container_id, 0).is_empty());
    assert!(f.activity().is_empty());
    // No project temp files remain.
    let names: Vec<String> = std::fs::read_dir(f.root.join("documents"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, vec!["draft-doc.md".to_string()]);
    f.cleanup();
}

#[test]
fn commit_failure_after_rename_keeps_draft_and_hides_uncommitted_snapshot() {
    let f = Fixture::new("commit-fail");
    let doc = f.read();
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let err = editor_workspace::save_container_content_with_faults(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "written but not committed\n",
        Some(doc.mtime),
        Some(doc.size_bytes),
        Some("main"),
        SaveFaults {
            commit: true,
            ..SaveFaults::default()
        },
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    // The file has the new text, the DB row and activity did not commit, the
    // draft is kept, and the finalized higher-revision snapshot is hidden.
    assert_eq!(
        std::fs::read_to_string(f.path()).unwrap(),
        "written but not committed\n"
    );
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(f.draft_file("main").is_file());
    assert_eq!(f.snapshot_names(&f.container_id).len(), 1, "finalized snapshot exists on disk");
    assert!(
        editor_store::committed_snapshot_files(&f.app_data, &f.container_id, 0).is_empty(),
        "revision above the DB revision is never listed"
    );
    assert!(f.activity().is_empty(), "saved and backup activity rolled back");

    // The next open reads the new disk text; the next save cleans the orphan.
    let reopened = f.read();
    assert_eq!(reopened.content, "written but not committed\n");
    sleep_ms(15);
    let retried = saved(f.save(
        "retried\n",
        Some((reopened.mtime, reopened.size_bytes)),
        Some("main"),
    ));
    assert_eq!(retried.revision, 1);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "retried\n");
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 1, "the uncommitted snapshot was cleaned: {names:?}");
    assert!(names[0].contains("-r1-save.snapshot"));
    let history_path = f.app_data.join("editor/history").join(&f.container_id).join(&names[0]);
    assert_eq!(std::fs::read_to_string(history_path).unwrap(), "retried\n");
    assert!(f.draft_file("main").exists() == false);

    // A real database failure (trigger) after the rename also keeps the draft
    // and rolls back the revision bump.
    let current = f.read();
    f.save_draft("main", "draft text 2");
    f.conn
        .execute_batch(
            "CREATE TRIGGER fail_container_update BEFORE UPDATE ON container BEGIN SELECT RAISE(ABORT, 'forced failure'); END;",
        )
        .unwrap();
    sleep_ms(15);
    let err = editor_workspace::save_container_content(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "trigger blocked\n",
        Some(current.mtime),
        Some(current.size_bytes),
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Db);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "trigger blocked\n");
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 1);
    assert!(f.draft_file("main").is_file());
    assert_eq!(
        editor_store::committed_snapshot_files(&f.app_data, &f.container_id, 1).len(),
        1,
        "the uncommitted r2 snapshot is hidden"
    );
    f.conn.execute_batch("DROP TRIGGER fail_container_update;").unwrap();
    f.cleanup();
}

#[test]
fn overwrite_rechecks_seen_state_and_backs_up_before_writing() {
    let f = Fixture::new("overwrite");
    let doc = f.read();
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let outside = "# Draft Doc\n\nOutside.\n";
    std::fs::write(f.path(), outside).unwrap();

    // Seen state from before the external edit is stale → fresh conflict.
    let c = conflict(
        editor_workspace::overwrite_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "# Draft Doc\n\nMine.\n",
            doc.mtime,
            doc.size_bytes,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, Some(doc.mtime));
    assert_eq!(c.expected_size, Some(doc.size_bytes));
    assert_eq!(c.disk.content.as_deref(), Some(outside));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside);
    assert!(f.backup_files(&f.container_id).is_empty());
    assert!(f.draft_file("main").is_file());

    // Seen state from the loaded conflict view → overwrite succeeds.
    let state = editor_workspace::get_container_disk_state(&f.conn, &f.container_id).unwrap();
    sleep_ms(15);
    let overwritten = saved(
        editor_workspace::overwrite_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "# Draft Doc\n\nMine.\n",
            state.mtime.unwrap(),
            state.size_bytes.unwrap(),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(overwritten.revision, 1);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "# Draft Doc\n\nMine.\n");
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 1);
    assert_eq!(std::fs::read(&backups[0]).unwrap(), outside.as_bytes());
    assert_eq!(f.snapshot_names(&f.container_id).len(), 1);
    assert!(!f.draft_file("main").exists());
    let kinds = f.activity_kinds();
    assert!(kinds.iter().any(|k| k == ACTIVITY_SAVED));
    assert!(kinds.iter().any(|k| k == ACTIVITY_BACKUP_CREATED));

    // A second external change during resolution returns another conflict.
    sleep_ms(15);
    let outside2 = "# Draft Doc\n\nOutside 2.\n";
    std::fs::write(f.path(), outside2).unwrap();
    let c = conflict(
        editor_workspace::overwrite_container_content(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "# Draft Doc\n\nMine 2.\n",
            state.mtime.unwrap(),
            state.size_bytes.unwrap(),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.disk.content.as_deref(), Some(outside2));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside2);
    assert_eq!(f.backup_files(&f.container_id).len(), 1);
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 1);
    f.cleanup();
}

#[test]
fn save_as_copy_creates_a_new_container_and_leaves_the_original_alone() {
    let f = Fixture::new("copy");
    f.save_draft("main", "draft text");
    f.save_draft("workspace-2", "other window draft");

    sleep_ms(15);
    let outside = "# Draft Doc\n\nOutside.\n";
    std::fs::write(f.path(), outside).unwrap();

    let copy1 = saved(
        editor_workspace::save_container_content_as_copy(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "my local copy\n",
            Some("main"),
        )
        .unwrap(),
    );
    assert_ne!(copy1.id, f.container_id);
    assert_eq!(copy1.title, "Draft Doc copy");
    assert_eq!(copy1.relative_path, "documents/draft-doc-copy.md");
    assert_eq!(copy1.content, "my local copy\n");
    assert_eq!(copy1.revision, 0);
    assert_eq!(copy1.size_bytes, "my local copy\n".len() as i64);
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/draft-doc-copy.md")).unwrap(),
        "my local copy\n"
    );
    assert_eq!(
        std::fs::read_to_string(f.path()).unwrap(),
        outside,
        "the original disk file is untouched"
    );
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 0);
    assert!(!f.draft_file("main").exists(), "the original window's draft is cleared");
    assert!(f.draft_file("workspace-2").is_file(), "other window drafts stay");

    // The new container has an r0 duplicate snapshot and a saved activity row
    // that gives the new container its disk baseline.
    let names = f.snapshot_names(&copy1.id);
    assert_eq!(names.len(), 1);
    assert!(names[0].ends_with("-r0-duplicate.snapshot"), "{names:?}");
    let snapshot_path = f.app_data.join("editor/history").join(&copy1.id).join(&names[0]);
    assert_eq!(std::fs::read_to_string(snapshot_path).unwrap(), "my local copy\n");
    let copy_activity = repositories::list_container_activity(&f.conn, &copy1.id, 50).unwrap();
    assert!(copy_activity
        .iter()
        .any(|a| a.kind == ACTIVITY_SAVED && a.detail.contains("as a copy of")));
    assert_eq!(create_studio::list_containers(&f.conn, &f.project).unwrap().len(), 2);

    // A second copy never overwrites the first one and gets a suffix.
    let copy2 = saved(
        editor_workspace::save_container_content_as_copy(
            &f.app_data,
            &f.conn,
            &f.container_id,
            "second copy\n",
            None,
        )
        .unwrap(),
    );
    assert_ne!(copy2.id, copy1.id);
    assert_ne!(copy2.id, f.container_id);
    assert_eq!(copy2.relative_path, "documents/draft-doc-copy-2.md");
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/draft-doc-copy.md")).unwrap(),
        "my local copy\n"
    );
    assert_eq!(
        std::fs::read_to_string(f.root.join("documents/draft-doc-copy-2.md")).unwrap(),
        "second copy\n"
    );
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside);
    f.cleanup();
}

#[test]
fn detection_logs_external_change_missing_and_reappeared_once_per_state() {
    let f = Fixture::new("detect");
    // No baseline yet: the first open logs nothing.
    let doc = f.read();
    assert!(f.activity().is_empty());

    let saved1 = saved(f.save("baseline\n", Some((doc.mtime, doc.size_bytes)), Some("main")));
    let kinds = f.activity_kinds();
    assert!(kinds.iter().any(|k| k == ACTIVITY_SAVED));
    assert!(kinds.iter().any(|k| k == ACTIVITY_BACKUP_CREATED));
    assert!(!kinds.iter().any(|k| k == ACTIVITY_EXTERNAL_CHANGE));
    let baseline_rows = f.activity().len();
    f.read();
    assert_eq!(f.activity().len(), baseline_rows, "unchanged disk adds no row");

    // External edit detected on open, once per distinct state.
    sleep_ms(15);
    let external = "external change with more bytes\n";
    std::fs::write(f.path(), external).unwrap();
    assert_eq!(f.read().content, external);
    let rows = f.activity();
    let change = rows.iter().find(|a| a.kind == ACTIVITY_EXTERNAL_CHANGE).unwrap();
    assert_eq!(change.actor, "external");
    assert!(change.detail.contains("Outside change detected"));
    assert!(change.detail.contains(&format!("{} bytes", external.len())));
    assert!(change.detail.contains(&format!("{} bytes", saved1.size_bytes)));
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_EXTERNAL_CHANGE).count(),
        1
    );
    f.read();
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_EXTERNAL_CHANGE).count(),
        1,
        "the same disk state is logged once"
    );
    // The disk state command reports the current state without a duplicate row.
    let state = editor_workspace::get_container_disk_state(&f.conn, &f.container_id).unwrap();
    assert_eq!(state.content.as_deref(), Some(external));
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_EXTERNAL_CHANGE).count(),
        1
    );

    // Missing file: read fails and logs file_missing once.
    std::fs::remove_file(f.path()).unwrap();
    let err = create_studio::read_container_content(&f.conn, &f.container_id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let rows = f.activity();
    let missing = rows.iter().find(|a| a.kind == ACTIVITY_FILE_MISSING).unwrap();
    assert_eq!(missing.actor, "external");
    assert!(missing.detail.contains("[disk:missing]"));
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_FILE_MISSING).count(),
        1
    );
    let err = create_studio::read_container_content(&f.conn, &f.container_id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_FILE_MISSING).count(),
        1,
        "still missing adds no row"
    );

    // File reappears: one file_reappeared row.
    let back = "back again\n";
    std::fs::write(f.path(), back).unwrap();
    assert_eq!(f.read().content, back);
    let rows = f.activity();
    let reappeared = rows.iter().find(|a| a.kind == ACTIVITY_FILE_REAPPEARED).unwrap();
    assert_eq!(reappeared.actor, "external");
    f.read();
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_FILE_REAPPEARED).count(),
        1
    );

    // A conflict save also detects the external state, once.
    sleep_ms(15);
    let external2 = "another external edit\n";
    std::fs::write(f.path(), external2).unwrap();
    let c = conflict(f.save("mine", Some((saved1.mtime, saved1.size_bytes)), Some("main")));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_EXTERNAL_CHANGE).count(),
        2
    );
    let c = conflict(f.save("mine", Some((saved1.mtime, saved1.size_bytes)), Some("main")));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(
        f.activity_kinds().iter().filter(|k| *k == ACTIVITY_EXTERNAL_CHANGE).count(),
        2,
        "repeating the same conflict adds no row"
    );
    f.cleanup();
}

#[test]
fn storage_caps_prune_oldest_first_and_keep_newest_version_and_drafts() {
    let f = Fixture::new("prune");
    let f2 = create_studio::create_container(&f.conn, &f.project, "document", "Other").unwrap();
    f.save_draft("main", "draft text");

    let write_snapshot = |container: &str, time: i64, revision: i64, content: &str| {
        let prepared = editor_store::prepare_snapshot(
            &f.app_data,
            container,
            time,
            revision,
            "save",
            content,
        )
        .unwrap();
        editor_store::finalize_snapshot(prepared).unwrap();
    };
    for rev in 0..5 {
        write_snapshot(&f.container_id, 1000 + rev, rev, "0123456789");
    }
    // Count cap: keep 3 newest of 5.
    let report = editor_store::prune_versions_with(&f.app_data, &f.container_id, 3, 1000);
    assert!(!report.over());
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 3);
    assert!(names[0].contains("-r2-save.snapshot"));
    assert!(names[2].contains("-r4-save.snapshot"));

    // Byte cap: four 10-byte snapshots, cap 25 → two newest stay (20 bytes).
    for rev in 10..14 {
        write_snapshot(&f.container_id, 2000 + rev, rev, "0123456789");
    }
    let report = editor_store::prune_versions_with(&f.app_data, &f.container_id, 50, 25);
    assert!(!report.over());
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 2);
    assert!(names[0].contains("-r12-save.snapshot"));
    assert!(names[1].contains("-r13-save.snapshot"));

    // Overage is reported when the newest version alone is over the cap and
    // can never be removed.
    let report = editor_store::prune_versions_with(&f.app_data, &f.container_id, 50, 5);
    assert_eq!(report.over_bytes, 5);
    assert!(report.over());
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 1, "older versions go; the newest version is never removed");
    assert!(names[0].contains("-r13-save.snapshot"));

    // Backups: keep the newest 2 of 4.
    for rev in 0..4 {
        editor_store::write_backup(&f.app_data, &f.container_id, rev, b"0123456789").unwrap();
    }
    let report = editor_store::prune_backups_with(&f.app_data, &f.container_id, 2, 1000);
    assert!(!report.over());
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 2);
    let names: Vec<String> = backups
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().to_string())
        .collect();
    assert!(names[0].contains("-r2.bak"));
    assert!(names[1].contains("-r3.bak"));

    // Global quota: entries across two containers, newest version per
    // container protected, drafts untouched. Remove the backups from the
    // previous step so only the five snapshots count.
    for backup in f.backup_files(&f.container_id) {
        std::fs::remove_file(backup).unwrap();
    }
    for name in f.snapshot_names(&f.container_id) {
        let _ = std::fs::remove_file(
            f.app_data.join("editor/history").join(&f.container_id).join(name),
        );
    }
    for name in f.snapshot_names(&f2.id) {
        let _ = std::fs::remove_file(f.app_data.join("editor/history").join(&f2.id).join(name));
    }
    write_snapshot(&f.container_id, 100, 0, "0123456789");
    write_snapshot(&f.container_id, 200, 1, "0123456789");
    write_snapshot(&f.container_id, 300, 2, "0123456789");
    write_snapshot(&f2.id, 150, 0, "0123456789");
    write_snapshot(&f2.id, 250, 1, "0123456789");
    // 50 bytes total, quota 25 → remove 100, 150, 200 → 20 bytes left.
    let report = editor_store::prune_global_quota_with(&f.app_data, 25);
    assert!(!report.over());
    let first: Vec<String> = editor_store::committed_snapshot_files(&f.app_data, &f.container_id, 99)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let second: Vec<String> = editor_store::committed_snapshot_files(&f.app_data, &f2.id, 99)
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(first.len(), 1);
    assert!(first[0].contains("-r2-save.snapshot"));
    assert_eq!(second.len(), 1);
    assert!(second[0].contains("-r1-save.snapshot"));
    assert!(f.draft_file("main").is_file(), "drafts are never pruned");

    // Global overage when every remaining entry is protected.
    let report = editor_store::prune_global_quota_with(&f.app_data, 5);
    assert_eq!(report.over_bytes, 15);
    assert!(report.over());
    f.cleanup();
}

#[test]
fn missing_file_before_any_save_is_logged_once_on_open() {
    let f = Fixture::new("detect-first-missing");
    std::fs::remove_file(f.path()).unwrap();
    let err = create_studio::read_container_content(&f.conn, &f.container_id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let rows = f.activity();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].kind, ACTIVITY_FILE_MISSING);
    assert_eq!(rows[0].actor, "external");
    assert!(rows[0].detail.contains("[disk:missing]"));
    // The same state is not logged again.
    let err = create_studio::read_container_content(&f.conn, &f.container_id).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(f.activity().len(), 1);
    // The file reappears: one file_reappeared row.
    std::fs::write(f.path(), "back\n").unwrap();
    assert_eq!(f.read().content, "back\n");
    let kinds = f.activity_kinds();
    assert_eq!(kinds.iter().filter(|k| *k == ACTIVITY_FILE_REAPPEARED).count(), 1);
    f.cleanup();
}

#[test]
fn save_outcome_serializes_with_the_documented_wire_shape() {
    let f = Fixture::new("wire");
    let doc = f.read();
    sleep_ms(15);
    let ok = f.save("saved text\n", Some((doc.mtime, doc.size_bytes)), Some("main"));
    let value = serde_json::to_value(&ok).unwrap();
    assert_eq!(value["status"], "saved");
    assert_eq!(value["content"]["content"], "saved text\n");
    assert_eq!(value["content"]["relativePath"].is_null(), true);
    assert_eq!(value["content"]["relative_path"], "documents/draft-doc.md");
    assert!(value.get("notice").is_none(), "no notice key without an overage");

    // Conflict outcome shape: status, conflict.reason, expectedMtime/Size, disk.
    let saved1 = match ok {
        SaveOutcome::Saved { content, .. } => content,
        other => panic!("unexpected {other:?}"),
    };
    sleep_ms(15);
    std::fs::write(f.path(), "outside text\n").unwrap();
    let conflict = f.save("mine", Some((saved1.mtime, saved1.size_bytes)), Some("main"));
    let value = serde_json::to_value(&conflict).unwrap();
    assert_eq!(value["status"], "conflict");
    assert_eq!(value["conflict"]["reason"], "changed");
    assert_eq!(value["conflict"]["expectedMtime"], saved1.mtime);
    assert_eq!(value["conflict"]["expectedSize"], saved1.size_bytes);
    assert_eq!(value["conflict"]["disk"]["exists"], true);
    assert_eq!(value["conflict"]["disk"]["content"], "outside text\n");
    assert_eq!(value["conflict"]["disk"]["sizeBytes"], 13);
    assert!(value["conflict"]["disk"]["mtime"].is_number());
    assert!(value["conflict"]["disk"]["readError"].is_null());
    f.cleanup();
}

#[test]
fn pre_rename_conflict_removes_the_backup_and_leaves_committed_files_intact() {
    let f = Fixture::new("race");
    let doc = f.read();
    let v1 = saved(f.save("v1\n", Some((doc.mtime, doc.size_bytes)), Some("main")));
    let snapshots_before = f.snapshot_names(&f.container_id);
    let backups_before = f.backup_files(&f.container_id);
    assert_eq!(backups_before.len(), 1, "the v1 save backed up the starter file");
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let outcome = editor_workspace::save_container_content_with_faults(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "lost\n",
        Some(v1.mtime),
        Some(v1.size_bytes),
        Some("main"),
        SaveFaults {
            conflict_before_replace: true,
            ..SaveFaults::default()
        },
    )
    .unwrap();
    let c = conflict(outcome);
    let race = "outside race write with a different length\n";
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.disk.content.as_deref(), Some(race));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), race);
    assert_eq!(f.backup_files(&f.container_id), backups_before, "no new backup left behind");
    assert_eq!(f.snapshot_names(&f.container_id), snapshots_before, "no new snapshot left behind");
    assert_eq!(create_studio::get_container(&f.conn, &f.container_id).unwrap().revision, 1);
    assert_eq!(
        f.activity().iter().filter(|a| a.kind == ACTIVITY_SAVED).count(),
        1,
        "no second saved activity row is logged"
    );
    assert!(f.draft_file("main").is_file());
    f.cleanup();
}

#[test]
fn save_without_a_base_conflicts_when_the_file_is_readable() {
    let f = Fixture::new("no-base");
    let doc = f.read();
    f.save("base\n", Some((doc.mtime, doc.size_bytes)), Some("main"));
    let backups_before = f.backup_files(&f.container_id);
    let snapshots_before = f.snapshot_names(&f.container_id);
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let outside = "reappeared file with text\n";
    std::fs::write(f.path(), outside).unwrap();
    let c = conflict(f.save("draft from missing file\n", None, Some("main")));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, None);
    assert_eq!(c.expected_size, None);
    assert_eq!(c.disk.content.as_deref(), Some(outside));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside);
    assert_eq!(f.backup_files(&f.container_id), backups_before);
    assert_eq!(f.snapshot_names(&f.container_id), snapshots_before);
    assert!(f.draft_file("main").is_file());
    f.cleanup();
}

#[test]
fn uncommitted_snapshots_do_not_evict_committed_versions_and_are_cleaned() {
    let f = Fixture::new("orphan-prune");
    let doc = f.read();
    f.save("first\n", Some((doc.mtime, doc.size_bytes)), Some("main"));
    let history = f.app_data.join("editor/history").join(&f.container_id);
    let committed = f.snapshot_names(&f.container_id);
    assert_eq!(committed.len(), 1);
    let orphan_name = "9999999999999-r2-save.snapshot";
    let orphan = history.join(orphan_name);

    // A failed-save leftover (revision above the DB revision) is larger and
    // newer than the committed version. Per-container prune must ignore it:
    // the committed newest version stays protected and is not evicted.
    std::fs::write(&orphan, "orphan snapshot with much larger content than r1\n").unwrap();
    let report =
        editor_store::prune_versions_at_revision_with(&f.app_data, &f.container_id, 1, 1, 1);
    assert_eq!(report.over_bytes, "first\n".len() as u64 - 1);
    assert!(f.snapshot_names(&f.container_id).contains(&committed[0]));

    // Global prune with DB revisions excludes the orphan from the quota and
    // never protects it as the newest version (quota 0 keeps only protected
    // committed versions).
    let revisions = repositories::container_revisions(&f.conn).unwrap();
    assert_eq!(revisions.get(&f.container_id), Some(&1));
    let report = editor_store::prune_global_quota_committed_with(&f.app_data, &revisions, 0);
    assert_eq!(report.over_bytes, "first\n".len() as u64);
    assert!(f.snapshot_names(&f.container_id).contains(&committed[0]));

    // Open cleanup removes the leftover and keeps committed history.
    editor_workspace::cleanup_uncommitted_for_container(&f.app_data, &f.conn, &f.container_id);
    assert_eq!(f.snapshot_names(&f.container_id), committed);

    // A conflicting save also removes the leftover before its conflict check.
    std::fs::write(&orphan, "orphan third\n").unwrap();
    let current = f.read();
    sleep_ms(15);
    std::fs::write(f.path(), "outside edit\n").unwrap();
    let c = conflict(f.save(
        "mine\n",
        Some((current.mtime, current.size_bytes)),
        Some("main"),
    ));
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(f.snapshot_names(&f.container_id), committed);
    f.cleanup();
}

#[test]
fn versions_list_newest_first_reports_bad_snapshots_and_reads_exact_text() {
    let f = Fixture::new("versions-list");
    let doc = f.read();
    sleep_ms(15);
    let v1 = saved(f.save("version one\n", Some((doc.mtime, doc.size_bytes)), Some("main")));
    sleep_ms(15);
    let _v2 = saved(f.save(
        "version two\n",
        Some((v1.mtime, v1.size_bytes)),
        Some("main"),
    ));
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.limit, 50);
    assert_eq!(listed.max_bytes, 32 * 1024 * 1024);
    assert_eq!(listed.versions.len(), 2);
    assert_eq!(listed.versions[0].revision, 2);
    assert_eq!(listed.versions[0].source, "save");
    assert_eq!(listed.versions[0].size_bytes, "version two\n".len() as i64);
    assert!(listed.versions[0].error.is_none());
    assert!(listed.versions[0].saved_at >= listed.versions[1].saved_at);
    assert_eq!(listed.versions[1].revision, 1);
    assert_eq!(listed.versions[1].size_bytes, "version one\n".len() as i64);

    // Wire shape: camelCase keys, error is null for a good snapshot.
    let value = serde_json::to_value(&listed).unwrap();
    assert_eq!(value["maxBytes"], 32 * 1024 * 1024);
    assert_eq!(value["versions"][0]["savedAt"].is_number(), true);
    assert_eq!(value["versions"][0]["sizeBytes"], "version two\n".len() as i64);
    assert_eq!(value["versions"][0]["error"].is_null(), true);
    assert_eq!(value["versions"][0]["source"], "save");

    // Exact text read; version ids must be strict canonical snapshot names.
    let v1_id = listed.versions[1].id.clone();
    assert_eq!(
        editor_workspace::read_container_version(&f.app_data, &f.conn, &f.container_id, &v1_id)
            .unwrap(),
        "version one\n"
    );
    for bad in [
        "../x.snapshot",
        ".hidden",
        "",
        "1700000000000-r1-save.txt",
        "01-r1-save.snapshot",
        "1-r1-other.snapshot",
        "1-r9-save.snapshot",
    ] {
        let err = editor_workspace::read_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            bad,
        )
        .unwrap_err();
        assert!(
            matches!(err.kind, ErrorKind::Validation | ErrorKind::NotFound),
            "{bad}: {err:?}"
        );
    }

    // An uncommitted higher-revision snapshot is hidden and cleaned on list.
    let history = f.app_data.join("editor/history").join(&f.container_id);
    let orphan = history.join("9999999999999-r3-save.snapshot");
    std::fs::write(&orphan, "failed save leftover\n").unwrap();
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.versions.len(), 2);
    assert!(!orphan.exists(), "list cleans uncommitted leftovers");
    let err = editor_workspace::read_container_version(
        &f.app_data,
        &f.conn,
        &f.container_id,
        "9999999999999-r3-save.snapshot",
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    // A corrupt committed snapshot is an error entry: listed, not readable,
    // not restorable, and the disk file stays unchanged.
    sleep_ms(15);
    let v3 = saved(f.save(
        "version three\n",
        Some((_v2.mtime, _v2.size_bytes)),
        Some("main"),
    ));
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let r2_id = listed
        .versions
        .iter()
        .find(|v| v.revision == 2)
        .unwrap()
        .id
        .clone();
    let r3_id = listed
        .versions
        .iter()
        .find(|v| v.revision == 3)
        .unwrap()
        .id
        .clone();
    let snapshots_before = f.snapshot_names(&f.container_id);
    std::fs::write(history.join(&r2_id), [0xff, 0xfe, 0x00]).unwrap();
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let r2 = listed.versions.iter().find(|v| v.revision == 2).unwrap();
    assert!(
        r2.error.as_deref().unwrap_or("").contains("UTF-8"),
        "{:?}",
        r2.error
    );
    let err = editor_workspace::read_container_version(&f.app_data, &f.conn, &f.container_id, &r2_id)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = editor_workspace::restore_container_version(
        &f.app_data,
        &f.conn,
        &f.container_id,
        &r2_id,
        Some(v3.mtime),
        Some(v3.size_bytes),
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "version three\n");

    // An oversized snapshot is also an error entry (size checked first).
    std::fs::write(
        history.join(&r3_id),
        vec![b'a'; MAX_TEXT_FILE_BYTES as usize + 1],
    )
    .unwrap();
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let r3 = listed.versions.iter().find(|v| v.revision == 3).unwrap();
    assert!(
        r3.error.as_deref().unwrap_or("").contains("larger than"),
        "{:?}",
        r3.error
    );
    let err = editor_workspace::read_container_version(&f.app_data, &f.conn, &f.container_id, &r3_id)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // A snapshot deleted after listing: read and restore return NotFound.
    std::fs::remove_file(history.join(&v1_id)).unwrap();
    let err = editor_workspace::read_container_version(&f.app_data, &f.conn, &f.container_id, &v1_id)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = editor_workspace::restore_container_version(
        &f.app_data,
        &f.conn,
        &f.container_id,
        &v1_id,
        Some(v3.mtime),
        Some(v3.size_bytes),
        Some("main"),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "version three\n");
    assert!(snapshots_before.contains(&v1_id));
    f.cleanup();
}

#[test]
fn restore_through_safe_save_adds_version_backup_activity_and_clears_draft() {
    let f = Fixture::new("restore");
    let doc = f.read();
    let v1_text = "# Draft Doc\n\nFirst saved body.\n\nShared line.\n";
    let v2_text = "# Draft Doc\n\nSecond saved body here.\n\nShared line.\n";
    sleep_ms(15);
    let v1 = saved(f.save(v1_text, Some((doc.mtime, doc.size_bytes)), Some("main")));
    sleep_ms(15);
    let v2 = saved(f.save(v2_text, Some((v1.mtime, v1.size_bytes)), Some("main")));
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let v1_id = listed
        .versions
        .iter()
        .find(|v| v.revision == 1)
        .unwrap()
        .id
        .clone();
    let snapshots_before = f.snapshot_names(&f.container_id);
    let activity_before = f.activity().len();
    f.save_draft("main", "draft text");

    sleep_ms(15);
    let restored = saved(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            Some(v2.mtime),
            Some(v2.size_bytes),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(restored.revision, 3);
    assert_eq!(restored.content, v1_text);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), v1_text);
    assert!(restored.mtime > v2.mtime);
    assert!(
        !f.draft_file("main").exists(),
        "restore clears this window's draft"
    );

    // New snapshot with source restore contains the restored text; old
    // history is never rewritten.
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 3);
    let new_id = names
        .iter()
        .find(|n| n.ends_with("-r3-restore.snapshot"))
        .unwrap()
        .clone();
    for old in &snapshots_before {
        assert!(names.contains(old), "history is never rewritten");
    }
    let history = f.app_data.join("editor/history").join(&f.container_id);
    assert_eq!(
        std::fs::read_to_string(history.join(&new_id)).unwrap(),
        v1_text
    );

    // Backup holds the exact bytes that were replaced (v2).
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), 3, "starter, v1, and v2 backups");
    assert!(
        backups
            .iter()
            .any(|p| std::fs::read_to_string(p).unwrap() == v2_text),
        "restore backs up the bytes it replaces"
    );

    // Activity: restored_version row with version id + disk marker, plus
    // backup_created; the restore updates the disk baseline so opening does
    // not log a spurious external change.
    let rows = f.activity();
    let restored_row = rows
        .iter()
        .find(|a| a.kind == ACTIVITY_RESTORED_VERSION)
        .expect("restored version activity row");
    assert_eq!(restored_row.actor, "app");
    assert_eq!(restored_row.version_id.as_deref(), Some(v1_id.as_str()));
    assert_eq!(restored_row.window_label.as_deref(), Some("main"));
    assert!(
        restored_row.detail.contains("Restored version"),
        "{}",
        restored_row.detail
    );
    assert!(
        restored_row.detail.contains("[disk:mtime="),
        "{}",
        restored_row.detail
    );
    assert_eq!(
        rows.iter()
            .filter(|a| a.kind == ACTIVITY_BACKUP_CREATED)
            .count(),
        3
    );
    // restored_version + backup_created + draft_discarded (the draft existed).
    assert_eq!(rows.len(), activity_before + 3);
    let value = serde_json::to_value(restored_row).unwrap();
    assert_eq!(value["containerId"], f.container_id.as_str());
    assert_eq!(value["projectId"], f.project.id.as_str());
    assert_eq!(value["versionId"], v1_id.as_str());
    assert_eq!(value["windowLabel"], "main");
    assert!(value["createdAt"].is_number());
    assert!(value.get("container_id").is_none());
    let rows_before_open = f.activity().len();
    let _ = f.read();
    assert_eq!(
        f.activity().len(),
        rows_before_open,
        "restore updates the disk detection baseline"
    );

    // History lists the restored revision first with source restore.
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    assert_eq!(listed.versions.len(), 3);
    assert_eq!(listed.versions[0].id, new_id);
    assert_eq!(listed.versions[0].source, "restore");
    assert_eq!(listed.versions[0].revision, 3);

    // Pruning after restore removes the oldest version, never the newest.
    let report =
        editor_store::prune_versions_at_revision_with(&f.app_data, &f.container_id, 3, 2, u64::MAX);
    assert!(!report.over());
    let names = f.snapshot_names(&f.container_id);
    assert_eq!(names.len(), 2);
    assert!(names.contains(&new_id), "newest restored version is kept");
    assert!(!names.contains(&v1_id), "oldest version is pruned first");
    f.cleanup();
}

#[test]
fn restore_conflict_checks_disk_then_retries_with_seen_state() {
    let f = Fixture::new("restore-conflict");
    let doc = f.read();
    let v1_text = "one\n";
    let v2_text = "two\n";
    sleep_ms(15);
    let v1 = saved(f.save(v1_text, Some((doc.mtime, doc.size_bytes)), Some("main")));
    sleep_ms(15);
    let v2 = saved(f.save(v2_text, Some((v1.mtime, v1.size_bytes)), Some("main")));
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let v1_id = listed
        .versions
        .iter()
        .find(|v| v.revision == 1)
        .unwrap()
        .id
        .clone();
    let snapshots_before = f.snapshot_names(&f.container_id);
    let backups_before = f.backup_files(&f.container_id);
    let saved_rows_before = f
        .activity()
        .iter()
        .filter(|a| a.kind == ACTIVITY_SAVED)
        .count();

    // External change after the base was read: restore conflicts, writes
    // nothing, keeps the draft, and adds no snapshot, backup, or restore row.
    sleep_ms(15);
    let outside = "outside change\n";
    std::fs::write(f.path(), outside).unwrap();
    f.save_draft("main", "draft text");
    let c = conflict(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            Some(v2.mtime),
            Some(v2.size_bytes),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.disk.content.as_deref(), Some(outside));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside);
    assert_eq!(f.snapshot_names(&f.container_id), snapshots_before);
    assert_eq!(f.backup_files(&f.container_id), backups_before);
    assert!(f.draft_file("main").is_file());
    assert_eq!(
        f.activity()
            .iter()
            .filter(|a| a.kind == ACTIVITY_RESTORED_VERSION)
            .count(),
        0
    );

    // A second change before the retry returns a fresh conflict.
    let seen_mtime = c.disk.mtime.unwrap();
    let seen_size = c.disk.size_bytes.unwrap();
    sleep_ms(15);
    let outside2 = "outside change two\n";
    std::fs::write(f.path(), outside2).unwrap();
    let c2 = conflict(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            Some(seen_mtime),
            Some(seen_size),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c2.reason, REASON_CHANGED);
    assert_eq!(c2.disk.content.as_deref(), Some(outside2));
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), outside2);
    assert_eq!(f.snapshot_names(&f.container_id), snapshots_before);

    // Retrying with the fresh seen mtime+size overwrites through the safe
    // save: backup of the outside bytes, new restore snapshot, draft clear.
    let restored = saved(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            c2.disk.mtime,
            c2.disk.size_bytes,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(restored.revision, 3);
    assert_eq!(restored.content, v1_text);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), v1_text);
    assert!(
        f.snapshot_names(&f.container_id)
            .iter()
            .any(|n| n.ends_with("-r3-restore.snapshot"))
    );
    let backups = f.backup_files(&f.container_id);
    assert_eq!(backups.len(), backups_before.len() + 1);
    assert!(
        backups
            .iter()
            .any(|p| std::fs::read_to_string(p).unwrap() == outside2),
        "backup holds the bytes overwritten by restore"
    );
    assert!(!f.draft_file("main").exists());
    assert_eq!(
        f.activity()
            .iter()
            .filter(|a| a.kind == ACTIVITY_RESTORED_VERSION)
            .count(),
        1
    );
    assert_eq!(
        f.activity()
            .iter()
            .filter(|a| a.kind == ACTIVITY_SAVED)
            .count(),
        saved_rows_before
    );
    f.cleanup();
}

#[test]
fn restore_handles_missing_file_with_explicit_recreate_or_copy_state() {
    let f = Fixture::new("restore-missing");
    let doc = f.read();
    let v1_text = "first\n";
    sleep_ms(15);
    let v1 = saved(f.save(v1_text, Some((doc.mtime, doc.size_bytes)), Some("main")));
    let listed =
        editor_workspace::list_container_versions(&f.app_data, &f.conn, &f.container_id).unwrap();
    let v1_id = listed.versions[0].id.clone();
    let snapshots_before = f.snapshot_names(&f.container_id);

    // Missing disk with a base: conflict missing, nothing written.
    std::fs::remove_file(f.path()).unwrap();
    let c = conflict(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            Some(v1.mtime),
            Some(v1.size_bytes),
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_MISSING);
    assert!(!f.path().exists());
    assert_eq!(f.snapshot_names(&f.container_id), snapshots_before);
    assert_eq!(
        f.activity()
            .iter()
            .filter(|a| a.kind == ACTIVITY_RESTORED_VERSION)
            .count(),
        0
    );

    // Recreate mode (no expected base) refuses while a file is present.
    std::fs::write(f.path(), "back on disk\n").unwrap();
    let c = conflict(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            None,
            None,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(c.reason, REASON_CHANGED);
    assert_eq!(c.expected_mtime, None);
    assert_eq!(c.expected_size, None);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), "back on disk\n");

    // Missing again: recreate mode writes the version with no backup.
    std::fs::remove_file(f.path()).unwrap();
    let backups_before = f.backup_files(&f.container_id);
    let restored = saved(
        editor_workspace::restore_container_version(
            &f.app_data,
            &f.conn,
            &f.container_id,
            &v1_id,
            None,
            None,
            Some("main"),
        )
        .unwrap(),
    );
    assert_eq!(restored.revision, 2);
    assert_eq!(restored.content, v1_text);
    assert_eq!(std::fs::read_to_string(f.path()).unwrap(), v1_text);
    assert_eq!(
        f.backup_files(&f.container_id),
        backups_before,
        "recreate makes no backup"
    );
    assert!(
        f.snapshot_names(&f.container_id)
            .iter()
            .any(|n| n.ends_with("-r2-restore.snapshot"))
    );
    let rows = f.activity();
    assert_eq!(
        rows.iter()
            .filter(|a| a.kind == ACTIVITY_RESTORED_VERSION)
            .count(),
        1
    );
    assert_eq!(
        rows.iter().filter(|a| a.kind == ACTIVITY_SAVED).count(),
        1,
        "only the original save logs a saved row"
    );
    f.cleanup();
}

#[test]
fn activity_query_orders_newest_first_clamps_limit_and_keeps_trashed_rows() {
    let f = Fixture::new("activity-query");
    let doc = f.read();
    sleep_ms(15);
    let v1 = saved(f.save("one\n", Some((doc.mtime, doc.size_bytes)), Some("main")));
    sleep_ms(15);
    let _ = saved(f.save("two\n", Some((v1.mtime, v1.size_bytes)), Some("main")));
    sleep_ms(15);
    std::fs::write(f.path(), "outside!\n").unwrap();
    let _ = create_studio::read_container_content(&f.conn, &f.container_id).unwrap();
    let all =
        editor_workspace::list_container_activity(&f.conn, &f.container_id, None).unwrap();
    assert!(
        all.len() >= 5,
        "{:?}",
        all.iter().map(|a| a.kind.clone()).collect::<Vec<_>>()
    );
    assert_eq!(all[0].kind, ACTIVITY_EXTERNAL_CHANGE);
    assert_eq!(all[0].actor, "external");
    for pair in all.windows(2) {
        assert!(
            (pair[0].created_at, pair[0].id.as_str())
                >= (pair[1].created_at, pair[1].id.as_str()),
            "rows are newest first"
        );
    }
    let two = editor_workspace::list_container_activity(&f.conn, &f.container_id, Some(2)).unwrap();
    assert_eq!(two.len(), 2);
    assert_eq!(two[0].id, all[0].id);
    assert_eq!(two[1].id, all[1].id);
    let zero =
        editor_workspace::list_container_activity(&f.conn, &f.container_id, Some(0)).unwrap();
    assert_eq!(zero.len(), 1);
    let huge =
        editor_workspace::list_container_activity(&f.conn, &f.container_id, Some(10_000)).unwrap();
    assert_eq!(huge.len(), all.len());
    let err =
        editor_workspace::list_container_activity(&f.conn, "missing-container", None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    // Activity for a trashed container stays visible.
    f.conn
        .execute(
            "UPDATE container SET deleted_at=?1 WHERE id=?2",
            rusqlite::params![1_i64, f.container_id],
        )
        .unwrap();
    let kept =
        editor_workspace::list_container_activity(&f.conn, &f.container_id, None).unwrap();
    assert_eq!(kept.len(), all.len());
    f.cleanup();
}
