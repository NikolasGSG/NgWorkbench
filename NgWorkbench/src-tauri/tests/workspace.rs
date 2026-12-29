//! Phase 4 workspace support: window-session persistence/sanitisation,
//! note listing + position gaps, transactional link creation, conflict list.

use std::path::{Path, PathBuf};

use ngworkbench_lib::core::domain::{ArtifactLink, Note, Project, Task};
use ngworkbench_lib::core::graph;
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories;
use ngworkbench_lib::core::sync;
use ngworkbench_lib::core::workspace::{
    find_artifact_window, load_window_session, sanitize_window_state, save_window_session, TabRef,
    WindowState,
};

const KEY: [u8; 32] = [5u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-p4-{}-{}.db", name, std::process::id()));
    cleanup(&p);
    p
}

fn cleanup(p: &Path) {
    let _ = std::fs::remove_file(p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
}

fn tab(entity_type: &str, entity_id: &str) -> TabRef {
    TabRef {
        entity_type: entity_type.to_string(),
        entity_id: entity_id.to_string(),
    }
}

fn state_with_tabs(tabs: Vec<TabRef>) -> WindowState {
    let active = tabs.last().cloned();
    WindowState {
        active_project_id: None,
        active_studio: "plan".to_string(),
        tabs,
        active_tab: active,
        inspector_open: true,
    }
}

#[test]
fn window_session_save_load_roundtrip_and_overwrite() {
    let p = tmp("roundtrip");
    let conn = open_cache(&p, &KEY).unwrap();
    let mut s = state_with_tabs(vec![tab("project", "p1")]);
    s.active_project_id = Some("p1".to_string());
    s.active_studio = "research".to_string();
    s.inspector_open = false;
    save_window_session(&conn, "main", &s).unwrap();
    assert_eq!(load_window_session(&conn, "main").unwrap(), Some(s.clone()));

    s.active_studio = "build".to_string();
    save_window_session(&conn, "main", &s).unwrap();
    let loaded = load_window_session(&conn, "main").unwrap().unwrap();
    assert_eq!(loaded.active_studio, "build");

    assert_eq!(load_window_session(&conn, "no-such-window").unwrap(), None);
    cleanup(&p);
}

#[test]
fn corrupt_stored_session_loads_as_none() {
    let p = tmp("corrupt");
    let conn = open_cache(&p, &KEY).unwrap();
    conn.execute(
        "INSERT INTO window_session(label,active_project_id,state,updated_at)
         VALUES('main',NULL,'{not json',1)",
        [],
    )
    .unwrap();
    assert_eq!(load_window_session(&conn, "main").unwrap(), None);
    cleanup(&p);
}

#[test]
fn sanitize_drops_deleted_missing_and_duplicate_tabs() {
    let p = tmp("sanitize");
    let conn = open_cache(&p, &KEY).unwrap();
    let project = Project::new("Demo", "/tmp/demo").unwrap();
    repositories::create_project(&conn, &project).unwrap();
    let task = Task::new(&project.id, "Write spec").unwrap();
    repositories::create_task(&conn, &task).unwrap();
    let note = Note::new(&project.id, "Spec", "notes/spec.md").unwrap();
    repositories::create_note(&conn, &note).unwrap();
    // Soft-delete the task directly (no soft-delete repo fn for tasks yet).
    conn.execute(
        "UPDATE task SET deleted_at=1 WHERE id=?1",
        [&task.id],
    )
    .unwrap();

    let mut s = state_with_tabs(vec![
        tab("project", &project.id),
        tab("task", &task.id),
        tab("note", &note.id),
        tab("note", &note.id),
        tab("note", "missing-id"),
        tab("bogus_type", "x"),
    ]);
    s.active_tab = Some(tab("note", "missing-id"));
    s.active_project_id = Some("missing-project".to_string());
    let clean = sanitize_window_state(&conn, &s).unwrap();
    assert_eq!(
        clean.tabs,
        vec![tab("project", &project.id), tab("note", &note.id)]
    );
    assert_eq!(clean.active_tab, Some(tab("note", &note.id)));
    assert_eq!(clean.active_project_id, None);
    assert_eq!(clean.active_studio, "plan");
    assert!(clean.inspector_open);
    cleanup(&p);
}

#[test]
fn find_artifact_window_skips_excluded_label() {
    let p = tmp("find");
    let conn = open_cache(&p, &KEY).unwrap();
    save_window_session(
        &conn,
        "main",
        &state_with_tabs(vec![tab("task", "t1")]),
    )
    .unwrap();
    save_window_session(
        &conn,
        "workspace-2",
        &state_with_tabs(vec![tab("task", "t2")]),
    )
    .unwrap();
    assert_eq!(
        find_artifact_window(&conn, "task", "t1", "workspace-2").unwrap(),
        Some("main".to_string())
    );
    assert_eq!(
        find_artifact_window(&conn, "task", "t1", "main").unwrap(),
        None
    );
    assert_eq!(
        find_artifact_window(&conn, "task", "nope", "main").unwrap(),
        None
    );
    cleanup(&p);
}

#[test]
fn list_notes_and_next_position_gap() {
    let p = tmp("lists");
    let conn = open_cache(&p, &KEY).unwrap();
    assert_eq!(repositories::next_position(&conn, "project").unwrap(), 0);
    let project = Project::new("Demo", "/tmp/demo").unwrap();
    repositories::create_project(&conn, &project).unwrap();
    let n1 = Note::new(&project.id, "One", "one.md").unwrap();
    let n2 = Note::new(&project.id, "Two", "two.md").unwrap();
    repositories::create_note(&conn, &n2).unwrap();
    repositories::create_note(&conn, &n1).unwrap();
    let notes = repositories::list_notes(&conn, &project.id).unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(
        repositories::next_position(&conn, "project").unwrap(),
        1024
    );
    cleanup(&p);
}

#[test]
fn create_link_enqueues_outbox_op_in_same_transaction() {
    let p = tmp("link");
    let conn = open_cache(&p, &KEY).unwrap();
    let project = Project::new("Demo", "/tmp/demo").unwrap();
    repositories::create_project(&conn, &project).unwrap();
    let task = Task::new(&project.id, "Write spec").unwrap();
    repositories::create_task(&conn, &task).unwrap();
    let before = sync::pending_count(&conn).unwrap();

    let link = ArtifactLink::new(&task.id, "task", &project.id, "project", "belongs_to").unwrap();
    graph::create_link(&conn, &link).unwrap();
    assert_eq!(sync::pending_count(&conn).unwrap(), before + 1);
    let back = graph::backlinks(&conn, &project.id, "project").unwrap();
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].id, link.id);
    cleanup(&p);
}

#[test]
fn list_conflicts_returns_unresolved_journal_rows() {
    let p = tmp("conflicts");
    let conn = open_cache(&p, &KEY).unwrap();
    assert!(sync::list_conflicts(&conn).unwrap().is_empty());
    let op = sync::Op::new("t1", "task", 0, serde_json::json!({"title": "local"}));
    sync::record_conflict(
        &conn,
        &op,
        3,
        &serde_json::json!({"title": "remote"}),
    )
    .unwrap();
    let conflicts = sync::list_conflicts(&conn).unwrap();
    assert_eq!(conflicts.len(), 1);
    assert_eq!(conflicts[0].entity_id, "t1");
    assert_eq!(conflicts[0].remote_revision, 3);
    assert_eq!(conflicts[0].local_payload["title"], "local");
    assert_eq!(conflicts[0].remote_payload["title"], "remote");
    cleanup(&p);
}
