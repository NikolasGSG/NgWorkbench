//! Phase 3 artifact graph (D-016): typed edges, backlinks, soft-delete
//! filtering, broken-target detection.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::ArtifactLink;
use ngworkbench_lib::core::graph::{backlinks, broken_links, insert_link, outgoing};
use ngworkbench_lib::core::persistence::open_cache;

const KEY: [u8; 32] = [6u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-graph-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

fn seed_note(conn: &rusqlite::Connection, id: &str) {
    conn.execute(
        "INSERT INTO project(id,name,root_path,created_at,updated_at,revision) VALUES('proj','P','/tmp/p',1,1,0)",
        [],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO note(id,project_id,title,relative_path,created_at,updated_at,revision) VALUES(?1,'proj','N','n.md',1,1,0)",
        [id],
    )
    .unwrap();
}

#[test]
fn insert_outgoing_and_backlinks() {
    let p = tmp("edges");
    let conn = open_cache(&p, &KEY).unwrap();
    let link = ArtifactLink::new("t1", "task", "n1", "note", "references").unwrap();
    insert_link(&conn, &link).unwrap();

    let out = outgoing(&conn, "t1", "task").unwrap();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].target_id, "n1");

    let back = backlinks(&conn, "n1", "note").unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].source_id, "t1");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn soft_deleted_links_are_excluded() {
    let p = tmp("softdel");
    let conn = open_cache(&p, &KEY).unwrap();
    let link = ArtifactLink::new("t1", "task", "n1", "note", "references").unwrap();
    insert_link(&conn, &link).unwrap();
    conn.execute(
        "UPDATE artifact_link SET deleted_at=123 WHERE id=?1",
        [&link.id],
    )
    .unwrap();
    assert!(outgoing(&conn, "t1", "task").unwrap().is_empty());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn broken_target_detected_and_valid_target_not_broken() {
    let p = tmp("broken");
    let conn = open_cache(&p, &KEY).unwrap();
    seed_note(&conn, "n1");

    let broken = ArtifactLink::new("t1", "task", "missing", "note", "references").unwrap();
    let valid = ArtifactLink::new("t1", "task", "n1", "note", "references").unwrap();
    insert_link(&conn, &broken).unwrap();
    insert_link(&conn, &valid).unwrap();

    let b = broken_links(&conn).unwrap();
    assert_eq!(b.len(), 1);
    assert_eq!(b[0].target_id, "missing");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}