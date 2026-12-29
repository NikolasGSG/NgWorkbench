//! Phase 6 acceptance gates (client milestone): host-outage durability,
//! wipe-and-resync rebuild, version negotiation, restore drill, and
//! at-rest secrecy of the encrypted cache. All against MockHost/offline —
//! no network exists in this milestone (real host at S3).

use std::path::{Path, PathBuf};

use ngworkbench_lib::core::backup::{ensure_restore_allowed, export_cache, validate_backup};
use ngworkbench_lib::core::domain::{Project, Task};
use ngworkbench_lib::core::keys;
use ngworkbench_lib::core::persistence::{open_cache, LATEST_SCHEMA_VERSION};
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::core::sync::{self, HostApi, MockHost};
use ngworkbench_lib::error::ErrorKind;

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ngw-p6-{}-{}", name, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn contains(bytes: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && bytes.windows(needle.len()).any(|w| w == needle)
}

fn seed_project_task(conn: &rusqlite::Connection) -> (Project, Task) {
    let project = Project::new("GateDemo", "/tmp/gate-demo").unwrap();
    repositories::create_project(conn, &project).unwrap();
    let task = Task::new(&project.id, "Gate task").unwrap();
    repositories::create_task(conn, &task).unwrap();
    (project, task)
}

#[test]
fn outage_writes_continue_and_survive_restart_with_outbox_pending() {
    let db = tmpdir("outage").join("cache.db");
    let key = [5u8; 32];
    {
        let conn = open_cache(&db, &key).unwrap();
        let (project, _task) = seed_project_task(&conn);
        // Host unreachable: no push attempted, ops stay durably pending.
        assert_eq!(sync::pending_count(&conn).unwrap(), 2);
        assert_eq!(repositories::get_project(&conn, &project.id).unwrap().unwrap().name, "GateDemo");
    }
    let conn = open_cache(&db, &key).unwrap();
    assert_eq!(repositories::list_projects(&conn).unwrap().len(), 1);
    assert_eq!(sync::pending_count(&conn).unwrap(), 2);
}

#[test]
fn wipe_and_resync_rebuilds_fresh_cache_from_host_pull() {
    let dir = tmpdir("resync");
    let key = [5u8; 32];
    let mut host = MockHost::new(sync::PROTOCOL_VERSION, LATEST_SCHEMA_VERSION);
    {
        let conn = open_cache(&dir.join("one.db"), &key).unwrap();
        seed_project_task(&conn);
        let report = sync::push_pending(&conn, &mut host).unwrap();
        assert_eq!(report.synced, 2);
        assert_eq!(report.conflicts, 0);
    }
    // Fresh cache: pull rebuilds project+task and advances the cursor.
    let conn2 = open_cache(&dir.join("two.db"), &key).unwrap();
    let applied = sync::pull_changes(&conn2, &host).unwrap();
    assert_eq!(applied, 2);
    let projects = repositories::list_projects(&conn2).unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(projects[0].name, "GateDemo");
    assert_eq!(repositories::list_tasks(&conn2, &projects[0].id).unwrap().len(), 1);
    assert!(!sync::get_cursor(&conn2).unwrap().is_empty());
    // A second pull applies nothing (cursor consumed).
    assert_eq!(sync::pull_changes(&conn2, &host).unwrap(), 0);
}

#[test]
fn version_negotiation_accepts_current_and_rejects_mismatches_explicitly() {
    let host = MockHost::new(sync::PROTOCOL_VERSION, LATEST_SCHEMA_VERSION);
    let ok = sync::negotiate(&host, LATEST_SCHEMA_VERSION).unwrap();
    assert!(ok.compatible);
    sync::require_compatible(&ok).unwrap();

    let old_schema = sync::negotiate(&host, LATEST_SCHEMA_VERSION - 1).unwrap();
    assert!(!old_schema.compatible);
    let err = sync::require_compatible(&old_schema).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    let other_protocol = MockHost::new(sync::PROTOCOL_VERSION + 1, LATEST_SCHEMA_VERSION);
    let bad_protocol = sync::negotiate(&other_protocol, LATEST_SCHEMA_VERSION).unwrap();
    assert!(!bad_protocol.compatible);
    assert_eq!(sync::require_compatible(&bad_protocol).unwrap_err().kind, ErrorKind::Conflict);
    // Handshake itself never mutates the client cache.
    let _ = host.handshake(sync::PROTOCOL_VERSION, LATEST_SCHEMA_VERSION).unwrap();
}

#[test]
fn restore_drill_export_mutate_guard_then_swap_returns_to_backup_point() {
    let dir = tmpdir("drill");
    let db_path = dir.join("cache.db");
    let backup_path = dir.join("backup.db");
    let key = [5u8; 32];
    let mut host = MockHost::new(sync::PROTOCOL_VERSION, LATEST_SCHEMA_VERSION);

    let conn = open_cache(&db_path, &key).unwrap();
    let a = Project::new("PointA", "/tmp/a").unwrap();
    repositories::create_project(&conn, &a).unwrap();
    export_cache(&conn, &db_path, &backup_path).unwrap();
    let info = validate_backup(&backup_path, &key).unwrap();
    assert_eq!(info.project_count, 1);
    assert!(info.integrity_ok);

    let b = Project::new("PointB", "/tmp/b").unwrap();
    repositories::create_project(&conn, &b).unwrap();
    // Guard: restore is refused while unsynced ops exist (D-018).
    assert_eq!(ensure_restore_allowed(&conn).unwrap_err().kind, ErrorKind::Conflict);
    // Drain via host push (mock), then the guard passes.
    let report = sync::push_pending(&conn, &mut host).unwrap();
    assert_eq!(report.synced, 2);
    ensure_restore_allowed(&conn).unwrap();
    drop(conn);

    // The DbState restore swap, at file level: replace cache with backup.
    for suffix in ["db-wal", "db-shm"] {
        let _ = std::fs::remove_file(db_path.with_extension(suffix));
    }
    std::fs::copy(&backup_path, &db_path).unwrap();
    let restored = open_cache(&db_path, &key).unwrap();
    let names: Vec<String> = repositories::list_projects(&restored)
        .unwrap()
        .iter()
        .map(|p| p.name.clone())
        .collect();
    assert_eq!(names, vec!["PointA".to_string()]);
    assert!(validate_backup(&backup_path, &[9u8; 32]).is_err());
}

#[test]
fn encrypted_cache_contains_no_plaintext_or_key_material() {
    let db_path = tmpdir("secrecy").join("cache.db");
    let key = [7u8; 32];
    {
        let conn = open_cache(&db_path, &key).unwrap();
        let project = Project::new("PlaintextCanaryXYZ", "/tmp/canary").unwrap();
        repositories::create_project(&conn, &project).unwrap();
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);").unwrap();
    }
    let bytes = std::fs::read(&db_path).unwrap();
    assert!(!contains(&bytes, b"PlaintextCanaryXYZ"), "plaintext leaked into cache file");
    assert!(!contains(&bytes, key.as_slice()), "raw key bytes present in cache file");
    let hex = keys::hex_encode(&key);
    assert!(!contains(&bytes, hex.as_bytes()), "hex key present in cache file");
    assert!(Path::new(&db_path).exists());
}
