//! Phase 5: filesystem service (scan/rescan/relocate/import/trash/queue),
//! FTS5 search, cache backup export/validate/restore guard, integration
//! registry, deleted-project restore (D-034 decisions).

use std::path::{Path, PathBuf};

use ngworkbench_lib::core::backup::{ensure_restore_allowed, export_cache, validate_backup};
use ngworkbench_lib::core::domain::{FileRef, Note, Project, Task};
use ngworkbench_lib::core::files::{
    import_file, list_file_backup_queue, queue_changed_files, relocate_project, rescan_project,
    scan_project, trash_file_to,
};
use ngworkbench_lib::core::integrations::list_ports;
use ngworkbench_lib::core::persistence::{open_cache, user_version, LATEST_SCHEMA_VERSION};
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::core::search;
use ngworkbench_lib::core::sync;

const KEY: [u8; 32] = [5u8; 32];

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ngw-p5-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn tmpdb(name: &str) -> PathBuf {
    // Separate directory from the project-root fixture of the same name:
    // tmpdir() wipes/recreates, so sharing would delete the project files.
    let d = tmpdir(&format!("{name}-db"));
    d.join("cache.db")
}

fn write(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn project(conn: &rusqlite::Connection, root: &Path) -> Project {
    let p = Project::new("Demo", root.to_str().unwrap()).unwrap();
    repositories::create_project(conn, &p).unwrap();
    p
}

#[test]
fn schema_v3_has_search_and_backup_queue_tables() {
    let p = tmpdb("v3");
    let conn = open_cache(&p, &KEY).unwrap();
    assert_eq!(LATEST_SCHEMA_VERSION, 3);
    assert_eq!(user_version(&conn).unwrap(), 3);
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name IN ('search_index','file_backup_queue')",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
}

#[test]
fn scan_skips_hidden_and_git_and_sorts_relative_paths() {
    let root = tmpdir("scan").join("root");
    write(&root.join("b.txt"), "b");
    write(&root.join("sub/a.md"), "a");
    write(&root.join(".hidden"), "h");
    write(&root.join(".git/config"), "g");
    let entries = scan_project(&root).unwrap();
    let rels: Vec<&str> = entries.iter().map(|e| e.relative_path.as_str()).collect();
    assert_eq!(rels, vec!["b.txt", "sub/a.md"]);
    assert_eq!(entries[0].size_bytes, 1);
    assert!(entries[0].mtime > 0);
}

#[test]
fn rescan_reports_added_changed_missing_and_keeps_missing_ref() {
    let dir = tmpdir("rescan");
    let root = dir.join("root");
    write(&root.join("a.txt"), "one");
    write(&root.join("sub/b.md"), "bee");
    let p = tmpdb("rescan");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root);

    let r1 = rescan_project(&conn, &proj).unwrap();
    assert_eq!(r1.added, vec!["a.txt", "sub/b.md"]);
    assert!(r1.changed.is_empty() && r1.missing.is_empty());
    assert_eq!(r1.unchanged, 0);

    write(&root.join("a.txt"), "one-but-longer");
    write(&root.join("c.txt"), "see");
    std::fs::remove_file(root.join("sub/b.md")).unwrap();
    let r2 = rescan_project(&conn, &proj).unwrap();
    assert_eq!(r2.added, vec!["c.txt"]);
    assert_eq!(r2.changed, vec!["a.txt"]);
    assert_eq!(r2.missing, vec!["sub/b.md"]);
    assert_eq!(r2.unchanged, 0);

    // The missing ref is kept (D-034), still listed as an active file_ref.
    let refs = repositories::list_file_refs(&conn, &proj.id).unwrap();
    assert_eq!(refs.len(), 3);
    assert!(refs.iter().any(|f| f.relative_path == "sub/b.md"));
}

#[test]
fn relocate_updates_root_only_and_rescans_relative_refs() {
    let dir = tmpdir("relocate");
    let root1 = dir.join("root1");
    write(&root1.join("a.txt"), "alpha");
    let p = tmpdb("relocate");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root1);
    rescan_project(&conn, &proj).unwrap();

    let root2 = dir.join("root2");
    std::fs::rename(&root1, &root2).unwrap();
    write(&root2.join("extra.txt"), "extra");
    let report = relocate_project(&conn, &proj, root2.to_str().unwrap()).unwrap();
    assert_eq!(report.added, vec!["extra.txt"]);
    assert_eq!(report.unchanged, 1);
    assert!(report.missing.is_empty());

    let stored = repositories::get_project(&conn, &proj.id).unwrap().unwrap();
    assert_eq!(stored.root_path, root2.to_str().unwrap());
    let refs = repositories::list_file_refs(&conn, &proj.id).unwrap();
    assert_eq!(refs.len(), 2);
    assert!(refs.iter().all(|f| !f.relative_path.starts_with('/')));
}

#[test]
fn import_never_overwrites_and_uses_deterministic_suffixes() {
    let dir = tmpdir("import");
    let root = dir.join("root");
    write(&root.join("imports/report.txt"), "orig");
    let outside = dir.join("elsewhere/report.txt");
    write(&outside, "new-content");
    let p = tmpdb("import");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root);

    let first = import_file(&conn, &proj, &outside, "imports").unwrap();
    assert_eq!(first.relative_path, "imports/report 2.txt");
    assert_eq!(
        std::fs::read_to_string(root.join("imports/report.txt")).unwrap(),
        "orig"
    );
    assert_eq!(
        std::fs::read_to_string(root.join(&first.relative_path)).unwrap(),
        "new-content"
    );

    let second = import_file(&conn, &proj, &outside, "imports").unwrap();
    assert_eq!(second.relative_path, "imports/report 3.txt");
}

#[test]
fn trash_moves_file_out_and_soft_deletes_ref_with_collision_suffix() {
    let dir = tmpdir("trash");
    let root = dir.join("root");
    write(&root.join("a.txt"), "trash-me");
    let trash_dir = dir.join("Trash");
    write(&trash_dir.join("a.txt"), "already-there");
    let p = tmpdb("trash");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root);
    rescan_project(&conn, &proj).unwrap();
    let file_ref = repositories::list_file_refs(&conn, &proj.id).unwrap()[0].clone();

    let dest = trash_file_to(&conn, &proj, &file_ref, &trash_dir).unwrap();
    assert!(Path::new(&dest).ends_with("a 2.txt"));
    assert_eq!(std::fs::read_to_string(&dest).unwrap(), "trash-me");
    assert!(!root.join("a.txt").exists());
    assert_eq!(
        std::fs::read_to_string(trash_dir.join("a.txt")).unwrap(),
        "already-there"
    );
    let stored = repositories::get_file_ref(&conn, &file_ref.id).unwrap().unwrap();
    assert!(stored.deleted_at.is_some());
    assert!(repositories::list_file_refs(&conn, &proj.id).unwrap().is_empty());
}

#[test]
fn queue_changed_files_detects_size_changes_once() {
    let dir = tmpdir("queue");
    let root = dir.join("root");
    write(&root.join("a.txt"), "one");
    let p = tmpdb("queue");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root);
    rescan_project(&conn, &proj).unwrap();
    // Nothing has been queued for backup yet, so the first pass queues it.
    assert_eq!(queue_changed_files(&conn, &proj).unwrap(), 1);
    assert_eq!(queue_changed_files(&conn, &proj).unwrap(), 0);

    write(&root.join("a.txt"), "one-but-longer");
    assert_eq!(queue_changed_files(&conn, &proj).unwrap(), 1);
    let queued = list_file_backup_queue(&conn, &proj.id).unwrap();
    assert_eq!(queued.len(), 1);
    assert_eq!(queued[0].relative_path, "a.txt");
    assert_eq!(queued[0].state, "pending");
    assert_eq!(queue_changed_files(&conn, &proj).unwrap(), 0);
}

#[test]
fn search_covers_metadata_with_bm25_and_sanitised_query() {
    let dir = tmpdir("search");
    let root = dir.join("root");
    let p = tmpdb("search");
    let conn = open_cache(&p, &KEY).unwrap();
    let mut proj = project(&conn, &root);
    proj.description = "quantum gardening".to_string();
    repositories::upsert_project(&conn, &proj).unwrap();

    let task = Task::new(&proj.id, "Write specification draft").unwrap();
    repositories::create_task(&conn, &task).unwrap();
    let zebra = Task::new(&proj.id, "Zebraunicorn musings").unwrap();
    repositories::create_task(&conn, &zebra).unwrap();
    let note = Note::new(&proj.id, "Specification notes", "notes/spec.md").unwrap();
    repositories::create_note(&conn, &note).unwrap();
    let file_ref = FileRef::new(&proj.id, "specification-brief.txt", "specification-brief.txt", Some(3), Some(1)).unwrap();
    repositories::create_file_ref(&conn, &file_ref).unwrap();

    let indexed = search::rebuild_index(&conn).unwrap();
    assert_eq!(indexed, 5);

    let hits = search::search(&conn, "specification").unwrap();
    let types: Vec<&str> = hits.iter().map(|h| h.entity_type.as_str()).collect();
    assert!(types.contains(&"task"), "hits: {types:?}");
    assert!(types.contains(&"note"), "hits: {types:?}");
    assert!(types.contains(&"file_ref"), "hits: {types:?}");
    assert!(hits.windows(2).all(|w| w[0].rank <= w[1].rank));

    let gardening = search::search(&conn, "gardening").unwrap();
    assert_eq!(gardening.len(), 1);
    assert_eq!(gardening[0].entity_type, "project");

    assert!(search::search(&conn, "").unwrap().is_empty());
    assert!(search::search(&conn, "   ").unwrap().is_empty());
    // FTS operators in user text are literal tokens, never a syntax error.
    assert!(search::search(&conn, "specification\" OR \"zzzz").is_ok());

    conn.execute("UPDATE task SET deleted_at=1 WHERE id=?1", [&zebra.id]).unwrap();
    search::rebuild_index(&conn).unwrap();
    assert!(search::search(&conn, "zebraunicorn").unwrap().is_empty());
}

#[test]
fn backup_export_validate_and_overwrite_refusal() {
    let dir = tmpdir("backup");
    let root = dir.join("root");
    let p = tmpdb("backup");
    let conn = open_cache(&p, &KEY).unwrap();
    let _proj = project(&conn, &root);

    let dest = dir.join("exports/cache-backup.db");
    export_cache(&conn, &p, &dest).unwrap();
    assert!(dest.exists());
    assert!(export_cache(&conn, &p, &dest).is_err(), "overwrite must be refused");

    let info = validate_backup(&dest, &KEY).unwrap();
    assert_eq!(info.schema_version, LATEST_SCHEMA_VERSION);
    assert!(info.integrity_ok);
    assert_eq!(info.project_count, 1);
    assert!(validate_backup(&dest, &[9u8; 32]).is_err());
}

#[test]
fn restore_guard_blocks_while_outbox_pending() {
    let dir = tmpdir("guard");
    let root = dir.join("root");
    let p = tmpdb("guard");
    let conn = open_cache(&p, &KEY).unwrap();
    let _proj = project(&conn, &root);
    assert!(ensure_restore_allowed(&conn).is_err());
    for op in sync::pending_ops(&conn).unwrap() {
        sync::mark_synced(&conn, &op.op_id).unwrap();
    }
    ensure_restore_allowed(&conn).unwrap();
}

#[test]
fn restore_deleted_project_roundtrip() {
    let dir = tmpdir("restore");
    let root = dir.join("root");
    let p = tmpdb("restore");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = project(&conn, &root);
    repositories::soft_delete_project(&conn, &proj.id).unwrap();
    assert!(repositories::list_projects(&conn).unwrap().is_empty());
    let deleted = repositories::list_deleted_projects(&conn).unwrap();
    assert_eq!(deleted.len(), 1);
    assert_eq!(deleted[0].id, proj.id);

    repositories::restore_project(&conn, &proj.id).unwrap();
    let restored = repositories::get_project(&conn, &proj.id).unwrap().unwrap();
    assert!(restored.deleted_at.is_none());
    assert_eq!(repositories::list_projects(&conn).unwrap().len(), 1);
}

#[test]
fn integration_registry_is_static_and_disconnected() {
    let ports = list_ports();
    let ids: Vec<&str> = ports.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["browser", "spotify", "vscode"]);
    for port in &ports {
        assert_eq!(port.status, "disconnected");
        assert!(!port.capabilities.is_empty());
        assert!(port.last_error.is_none());
    }
}
