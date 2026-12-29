//! Phase 3 repositories: CRUD, soft-delete filtering, and outbox enqueue in the
//! same transaction as the local mutation (D-018).

use std::path::PathBuf;

use ngworkbench_lib::core::domain::{Note, Project, Task};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    create_note, create_project, create_task, get_note, get_project, get_task,
    list_projects, list_tasks, soft_delete_project,
};
use ngworkbench_lib::core::sync::pending_count;
use ngworkbench_lib::error::ErrorKind;

const KEY: [u8; 32] = [7u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-repo-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

#[test]
fn create_and_get_project_enqueues_outbox_atomically() {
    let p = tmp("create");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("Demo", "/tmp/demo").unwrap();
    create_project(&conn, &proj).unwrap();

    let got = get_project(&conn, &proj.id).unwrap().unwrap();
    assert_eq!(got.name, "Demo");
    assert_eq!(pending_count(&conn).unwrap(), 1, "mutation must enqueue one op");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn invalid_project_is_rejected_with_no_row_or_outbox() {
    let p = tmp("invalid");
    let conn = open_cache(&p, &KEY).unwrap();
    let bad = Project::new("", "/tmp/x");
    assert!(bad.is_err());
    // Even a structurally-built invalid entity must fail validation at create.
    let mut forged = Project::new("Ok", "/tmp/ok").unwrap();
    forged.name = "  ".to_string();
    let err = create_project(&conn, &forged).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(pending_count(&conn).unwrap(), 0);
    assert!(get_project(&conn, &forged.id).unwrap().is_none());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_projects_excludes_soft_deleted_and_delete_enqueues() {
    let p = tmp("softdel");
    let conn = open_cache(&p, &KEY).unwrap();
    let a = Project::new("A", "/tmp/a").unwrap();
    let b = Project::new("B", "/tmp/b").unwrap();
    create_project(&conn, &a).unwrap();
    create_project(&conn, &b).unwrap();
    assert_eq!(list_projects(&conn).unwrap().len(), 2);

    soft_delete_project(&conn, &a.id).unwrap();
    let listed = list_projects(&conn).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, b.id);
    // soft-deleted row still present with deleted_at set
    let deleted = get_project(&conn, &a.id).unwrap().unwrap();
    assert!(deleted.deleted_at.is_some());
    // create x2 + delete x1 = 3 outbox ops
    assert_eq!(pending_count(&conn).unwrap(), 3);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn create_task_and_list_by_project() {
    let p = tmp("task");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let t = Task::new(&proj.id, "Write spec").unwrap();
    create_task(&conn, &t).unwrap();
    let got = get_task(&conn, &t.id).unwrap().unwrap();
    assert_eq!(got.title, "Write spec");
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn create_note_and_get() {
    let p = tmp("note");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let n = Note::new(&proj.id, "Idea", "notes/idea.md").unwrap();
    create_note(&conn, &n).unwrap();
    let got = get_note(&conn, &n.id).unwrap().unwrap();
    assert_eq!(got.relative_path, "notes/idea.md");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}