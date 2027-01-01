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
        "saved_view", "container", "container_activity", "container_recent", "container_pin",
        "container_search_meta", "container_search_fts",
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
fn migration_from_v6_adds_recurrence_columns_and_keeps_tasks() {
    let p = tmp("upgrade-v6");
    // Simulate an existing v6 store: apply migrations 0001-0006, stamp version 6.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 6).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','V6','/tmp/v6',1,1,0)",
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
        let row: (String, Option<String>, i64, Option<i64>) = conn
            .query_row(
                "SELECT title, recurrence_freq, recurrence_interval, recurrence_until FROM task WHERE id='t1'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row, ("Old task".to_string(), None, 1, None));
    }
    cleanup(&p);
}

#[test]
fn migration_from_v7_adds_the_container_table_and_keeps_data() {
    let p = tmp("upgrade-v7");
    // Simulate an existing v7 store: apply migrations 0001-0007, stamp version 7.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 7).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','V7','/tmp/v7',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO note(id,project_id,title,relative_path,created_at,updated_at,revision) VALUES('n1','p1','Old note','notes/old.md',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(
            table_exists(&conn, "container"),
            "migration 0008 must add the container table"
        );
        let title: String = conn
            .query_row("SELECT title FROM note WHERE id='n1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(title, "Old note", "existing rows survive the upgrade");

        // The kind CHECK constraint is enforced by SQLite itself.
        let bad = conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c1','p1','unknown','Bad','x.md',1,1,0)",
            [],
        );
        assert!(bad.is_err(), "unknown container kinds must be rejected");
        // Foreign keys are enforced for containers too.
        let orphan = conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c2','no-project','document','Orphan','x.md',1,1,0)",
            [],
        );
        assert!(orphan.is_err(), "containers need an existing project");
        conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c3','p1','canvas','Good','canvases/good.canvas',1,1,0)",
            [],
        )
        .unwrap();
        let (kind, revision): (String, i64) = conn
            .query_row(
                "SELECT kind, revision FROM container WHERE id='c3'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!((kind.as_str(), revision), ("canvas", 0));
    }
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

#[test]
fn migration_from_v9_adds_build_tables_and_keeps_data() {
    let p = tmp("upgrade-v9");
    // Simulate an existing v9 store (Research claimed 0009): apply 0001-0009.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
            include_str!("../migrations/0008_containers.sql"),
            include_str!("../migrations/0009_research_sources.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 9).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','V9','/tmp/v9',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        for table in [
            "build_repo",
            "dev_command",
            "dev_command_run",
            "commit_link",
            "build_issue",
            "build_release",
            "build_snippet",
            "build_env_note",
        ] {
            assert!(table_exists(&conn, table), "migration 0010 must add {table}");
        }
        let name: String = conn
            .query_row("SELECT name FROM project WHERE id='p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "V9", "existing rows survive the upgrade");

        // CHECK + FK enforcement on the new tables.
        let bad = conn.execute(
            "INSERT INTO build_issue(id,project_id,title,severity,created_at,updated_at,revision) VALUES('i1','p1','Bad','urgent',1,1,0)",
            [],
        );
        assert!(bad.is_err(), "unknown severities must be rejected");
        let orphan = conn.execute(
            "INSERT INTO build_repo(id,project_id,name,path,created_at,updated_at,revision) VALUES('r1','no-project','X','/tmp/x',1,1,0)",
            [],
        );
        assert!(orphan.is_err(), "repos need an existing project");
        conn.execute(
            "INSERT INTO build_repo(id,project_id,name,path,created_at,updated_at,revision) VALUES('r1','p1','Repo','/tmp/x',1,1,0)",
            [],
        )
        .unwrap();
    }
    cleanup(&p);
}

#[test]
fn migration_from_v10_adds_container_activity_and_keeps_data() {
    let p = tmp("upgrade-v10");
    // Simulate an existing v10 store (Build claimed 0010): apply 0001-0010.
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
            include_str!("../migrations/0008_containers.sql"),
            include_str!("../migrations/0009_research_sources.sql"),
            include_str!("../migrations/0010_build_studio.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 10).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p1','V10','/tmp/v10',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c1','p1','document','Doc','documents/doc.md',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(LATEST_SCHEMA_VERSION >= 11);
        assert!(table_exists(&conn, "container_activity"), "migration 0011 must add container_activity");
        let index: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='index' AND name='idx_container_activity_container'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(index, 1, "activity index must exist");
        let name: String = conn
            .query_row("SELECT name FROM project WHERE id='p1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "V10", "existing projects survive the upgrade");
        let container: String = conn
            .query_row("SELECT relative_path FROM container WHERE id='c1'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(container, "documents/doc.md", "existing containers survive the upgrade");

        // CHECK + FK enforcement on the new table.
        let bad_actor = conn.execute(
            "INSERT INTO container_activity(id,container_id,project_id,kind,actor,created_at) VALUES('a1','c1','p1','draft_discarded','robot',1)",
            [],
        );
        assert!(bad_actor.is_err(), "unknown actors must be rejected");
        let orphan = conn.execute(
            "INSERT INTO container_activity(id,container_id,project_id,kind,actor,created_at) VALUES('a2','no-container','p1','draft_discarded','app',1)",
            [],
        );
        assert!(orphan.is_err(), "activity rows need an existing container");
        conn.execute(
            "INSERT INTO container_activity(id,container_id,project_id,kind,actor,detail,window_label,created_at) VALUES('a3','c1','p1','draft_discarded','app','Discarded draft','main',1)",
            [],
        )
        .unwrap();
    }
    cleanup(&p);
}

#[test]
fn migration_from_v12_adds_build_ai_tables_and_keeps_data() {
    let p = tmp("upgrade-v12");
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
            include_str!("../migrations/0008_containers.sql"),
            include_str!("../migrations/0009_research_sources.sql"),
            include_str!("../migrations/0010_build_studio.sql"),
            include_str!("../migrations/0011_container_activity.sql"),
            include_str!("../migrations/0012_research_upgrade.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 12).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p12','V12','/tmp/v12',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(LATEST_SCHEMA_VERSION >= 13);
        assert!(table_exists(&conn, "ai_chat_session"));
        assert!(table_exists(&conn, "ai_chat_message"));
        assert!(table_exists(&conn, "ai_audit"));

        let name: String = conn
            .query_row("SELECT name FROM project WHERE id='p12'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(name, "V12");

        // Role CHECK + FK enforcement.
        conn.execute(
            "INSERT INTO ai_chat_session(id,project_id,title,created_at,updated_at,revision) VALUES('s1','p12','Chat',1,1,0)",
            [],
        )
        .unwrap();
        let bad_role = conn.execute(
            "INSERT INTO ai_chat_message(id,session_id,role,content,created_at,revision) VALUES('m1','s1','tool','x',1,0)",
            [],
        );
        assert!(bad_role.is_err());
        let orphan_session = conn.execute(
            "INSERT INTO ai_chat_session(id,project_id,title,created_at,updated_at,revision) VALUES('s2','no-proj','Chat',1,1,0)",
            [],
        );
        assert!(orphan_session.is_err());
    }
    cleanup(&p);
}

#[test]
fn migration_from_v13_adds_container_library_tables_and_keeps_data() {
    let p = tmp("upgrade-v13");
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
            include_str!("../migrations/0008_containers.sql"),
            include_str!("../migrations/0009_research_sources.sql"),
            include_str!("../migrations/0010_build_studio.sql"),
            include_str!("../migrations/0011_container_activity.sql"),
            include_str!("../migrations/0012_research_upgrade.sql"),
            include_str!("../migrations/0013_build_ai_chat.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 13).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p13','V13','/tmp/v13',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c13','p13','document','Doc','documents/doc.md',1,1,0)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(LATEST_SCHEMA_VERSION >= 14);
        assert!(table_exists(&conn, "container_recent"));
        assert!(table_exists(&conn, "container_pin"));
        for index in ["idx_container_recent_opened", "idx_container_pin_pinned"] {
            let n: i64 = conn
                .query_row(
                    "SELECT count(*) FROM sqlite_master WHERE type='index' AND name=?1",
                    [index],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "index {index} must exist");
        }
        let path: String = conn
            .query_row("SELECT relative_path FROM container WHERE id='c13'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(path, "documents/doc.md", "existing containers survive the upgrade");

        // FK enforcement + primary-key upsert behavior.
        let orphan = conn.execute(
            "INSERT INTO container_recent(container_id,last_opened_at,open_count) VALUES('no-container',1,1)",
            [],
        );
        assert!(orphan.is_err(), "recent rows need an existing container");
        let orphan_pin = conn.execute(
            "INSERT INTO container_pin(container_id,pinned_at) VALUES('no-container',1)",
            [],
        );
        assert!(orphan_pin.is_err(), "pin rows need an existing container");
        conn.execute(
            "INSERT INTO container_recent(container_id,last_opened_at,open_count,window_label) VALUES('c13',10,1,'main')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container_pin(container_id,pinned_at) VALUES('c13',10)",
            [],
        )
        .unwrap();
    }
    cleanup(&p);
}

#[test]
fn migration_from_v14_adds_container_search_tables_and_keeps_data() {
    let p = tmp("upgrade-v14");
    {
        let conn = open_encrypted(&p, &KEY).unwrap();
        conn.execute_batch("PRAGMA journal_mode=WAL;").unwrap();
        for sql in [
            include_str!("../migrations/0001_initial.sql"),
            include_str!("../migrations/0002_settings_window.sql"),
            include_str!("../migrations/0003_search_backup.sql"),
            include_str!("../migrations/0004_relocalize.sql"),
            include_str!("../migrations/0005_rules.sql"),
            include_str!("../migrations/0006_saved_views.sql"),
            include_str!("../migrations/0007_recurrence.sql"),
            include_str!("../migrations/0008_containers.sql"),
            include_str!("../migrations/0009_research_sources.sql"),
            include_str!("../migrations/0010_build_studio.sql"),
            include_str!("../migrations/0011_container_activity.sql"),
            include_str!("../migrations/0012_research_upgrade.sql"),
            include_str!("../migrations/0013_build_ai_chat.sql"),
            include_str!("../migrations/0014_container_library.sql"),
        ] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 14).unwrap();
        conn.execute(
            "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('p14','V14','/tmp/v14',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container(id,project_id,kind,title,relative_path,created_at,updated_at,revision) VALUES('c14','p14','document','Doc','documents/doc.md',1,1,0)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container_recent(container_id,last_opened_at,open_count) VALUES('c14',5,2)",
            [],
        )
        .unwrap();
    }
    {
        let conn = open_cache(&p, &KEY).unwrap();
        assert_eq!(user_version(&conn).unwrap(), LATEST_SCHEMA_VERSION);
        assert!(LATEST_SCHEMA_VERSION >= 15);
        assert!(table_exists(&conn, "container_search_meta"));
        assert!(table_exists(&conn, "container_search_fts"));
        let title: String = conn
            .query_row("SELECT title FROM container WHERE id='c14'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(title, "Doc", "existing containers survive the upgrade");
        let opens: i64 = conn
            .query_row(
                "SELECT open_count FROM container_recent WHERE container_id='c14'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(opens, 2, "library rows survive the upgrade");

        // Meta FK enforcement and FTS inserts.
        let orphan = conn.execute(
            "INSERT INTO container_search_meta(container_id,mtime,size_bytes,indexed_at) VALUES('no-container',1,2,3)",
            [],
        );
        assert!(orphan.is_err(), "search meta rows need an existing container");
        conn.execute(
            "INSERT INTO container_search_meta(container_id,mtime,size_bytes,indexed_at) VALUES('c14',10,20,30)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO container_search_fts(container_id,title,body) VALUES('c14','Doc','searchable words')",
            [],
        )
        .unwrap();
        let found: i64 = conn
            .query_row(
                "SELECT count(*) FROM container_search_fts WHERE container_search_fts MATCH '\"searchable\"'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(found, 1);
    }
    cleanup(&p);
}