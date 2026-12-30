//! Phase 3 client cache: schema creation, versioned forward-only migrations,
//! safety copy before upgrade, restart persistence, integrity, foreign keys.

use std::path::{Path, PathBuf};

use ngworkbench_lib::core::persistence::{
    open_cache, open_encrypted, user_version, LATEST_SCHEMA_VERSION,
};
use rusqlite::Connection;

const KEY: [u8; 32] = [5u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-p3-{}-{}.db", name, std::process::id()));
    cleanup(&p);
    p
}

fn cleanup(p: &Path) {
    let _ = std::fs::remove_file(p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    if let Some(parent) = p.parent() {
        if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
            if let Ok(entries) = std::fs::read_dir(parent) {
                for e in entries.flatten() {
                    let n = e.file_name();
                    let n = n.to_string_lossy();
                    if n.starts_with(stem) && n.contains(".safety-") {
                        let _ = std::fs::remove_file(e.path());
                    }
                }
            }
        }
    }
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    let n: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name=?1",
            [name],
            |r| r.get(0),
        )
        .unwrap();
    n > 0
}

#[test]
fn fresh_cache_creates_full_schema_and_latest_version() {
    let p = tmp("fresh");
    let conn = open_cache(&p, &KEY).unwrap();
    assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
    for t in [
        "category", "template", "project", "phase", "milestone", "task",
        "task_dependency", "checklist_item", "note", "file_ref", "time_entry",
        "tag", "tagging", "decision_log", "artifact_link", "settings",
        "window_session", "rule", "rule_action", "rule_proposal", "rule_run",
        "saved_view",
    ] {
        assert!(table_exists(&conn, t), "missing table {t}");
    }
    let integrity: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(integrity, "ok");
    drop(conn);
    cleanup(&p);
}

#[test]
fn restart_preserves_data_and_migration_is_idempotent() {
    let p = tmp("restart");
    {
        let conn = open_cache(&p, &KEY).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','Demo','/tmp/demo',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        let name: String = conn
            .query_row("SELECT name FROM project WHERE id='p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Demo");
    }
    cleanup(&p);
}

#[test]
fn migration_from_v1_applies_v2_keeps_data_and_makes_safety_copy() {
    let p = tmp("upgrade");
    // Simulate an existing v1 store: apply only migration 0001, stamp version 1.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        conn.execute_batch(include_str!("../migrations/0001_initial.sql"))
            .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','Legacy','/tmp/legacy',1,1,0)",
            [],
        )
        .unwrap();
    }
    // Upgrade to latest via open_cache.
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(table_exists(&conn, "settings"), "v2 settings table missing");
        assert!(table_exists(&conn, "window_session"));
        let name: String = conn
            .query_row("SELECT name FROM project WHERE id='p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "Legacy", "v1 data must survive the upgrade");
    }
    // A safety copy must exist before the upgrade AND be a valid encrypted
    // snapshot openable with the same key, holding the pre-upgrade (v1) data.
    let stem = p.file_stem().unwrap().to_string_lossy().to_string();
    let safety_path = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|path| {
            let n = path.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with(&stem) && n.contains(".safety-")
        })
        .expect("expected a safety copy before migration");
    let snap = open_encrypted(&safety_path, &KEY).unwrap();
    let name: String = snap
        .query_row("SELECT name FROM project WHERE id='p1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(name, "Legacy", "safety copy must hold pre-upgrade data");
    assert!(
        !table_exists(&snap, "settings"),
        "safety copy must be the v1 snapshot, not the upgraded schema"
    );
    drop(snap);
    cleanup(&p);
}

#[test]
fn migration_from_v4_adds_rule_tables_keeps_data_and_makes_safety_copy() {
    let p = tmp("upgrade-v4");
    // Simulate an existing v4 store: apply migrations 0001-0004, stamp version 4.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 4).unwrap();
        assert!(!table_exists(&conn, "rule"));
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','V4','/tmp/v4',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO task(id,project_id,title,created_at,updated_at,revision) VALUES('t1','p1','Old task',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        for t in ["rule", "rule_action", "rule_proposal", "rule_run", "saved_view"] {
            assert!(table_exists(&conn, t), "missing table {t}");
        }
        let title: String = conn
            .query_row("SELECT title FROM task WHERE id='t1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(title, "Old task", "v4 data must survive the upgrade");
    }
    let stem = p.file_stem().unwrap().to_string_lossy().to_string();
    let safety_path = std::fs::read_dir(p.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .find(|path| {
            let n = path.file_name().unwrap().to_string_lossy().to_string();
            n.starts_with(&stem) && n.contains(".safety-")
        })
        .expect("expected a safety copy before migration");
    let snap = open_encrypted(&safety_path, &KEY).unwrap();
    assert!(!table_exists(&snap, "rule"), "safety copy must be the v4 snapshot");
    let title: String = snap
        .query_row("SELECT title FROM task WHERE id='t1'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(title, "Old task", "safety copy must hold pre-upgrade data");
    drop(snap);
    cleanup(&p);
}

#[test]
fn wrong_key_is_rejected() {
    let p = tmp("wrongkey");
    {
        let _conn = open_cache(&p, &KEY).unwrap();
    }
    let wrong = [9u8; 32];
    assert!(open_cache(&p, &wrong).is_err());
    cleanup(&p);
}

#[test]
fn foreign_keys_are_enforced() {
    let p = tmp("fk");
    let conn = open_cache(&p, &KEY).unwrap();
    let res = conn.execute(
        "INSERT INTO task(id,project_id,title,created_at,updated_at,revision) VALUES('t1','no-such-project','X',1,1,0)",
        [],
    );
    assert!(res.is_err(), "FK violation must be rejected");
    drop(conn);
    cleanup(&p);
}