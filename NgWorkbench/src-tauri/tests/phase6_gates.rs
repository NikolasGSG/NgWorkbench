//! Phase 6 acceptance gates (client milestone): local outage durability,
//! restore drill, and at-rest secrecy of the encrypted cache. All local only
//! — no host, no sync, no network exists in this milestone.

use std::path::{Path, PathBuf};

use ngworkbench_lib::core::backup::{export_cache, validate_backup};
use ngworkbench_lib::core::domain::{Project, Task};
use ngworkbench_lib::core::keys;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories;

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
fn outage_writes_continue_and_survive_restart() {
    let db = tmpdir("outage").join("cache.db");
    let key = [5u8; 32];
    {
        let conn = open_cache(&db, &key).unwrap();
        let (project, _task) = seed_project_task(&conn);
        // No host: local writes apply durably, nothing is pending anywhere.
        assert_eq!(repositories::get_project(&conn, &project.id).unwrap().unwrap().name, "GateDemo");
    }
    let conn = open_cache(&db, &key).unwrap();
    assert_eq!(repositories::list_projects(&conn).unwrap().len(), 1);
}

#[test]
fn restore_drill_export_mutate_then_swap_returns_to_backup_point() {
    let dir = tmpdir("drill");
    let db_path = dir.join("cache.db");
    let backup_path = dir.join("backup.db");
    let key = [5u8; 32];

    let conn = open_cache(&db_path, &key).unwrap();
    let a = Project::new("PointA", "/tmp/a").unwrap();
    repositories::create_project(&conn, &a).unwrap();
    export_cache(&conn, &db_path, &backup_path).unwrap();
    let info = validate_backup(&backup_path, &key).unwrap();
    assert_eq!(info.project_count, 1);
    assert!(info.integrity_ok);

    let b = Project::new("PointB", "/tmp/b").unwrap();
    repositories::create_project(&conn, &b).unwrap();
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
