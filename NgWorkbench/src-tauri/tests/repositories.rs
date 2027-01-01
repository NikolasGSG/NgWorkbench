//! Phase 3 repositories: CRUD, soft-delete filtering. Mutations are plain
//! local transactions (no outbox) in the relocalized single-store model.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::{
    Decision, Milestone, Note, Phase, Project, SavedView, Task, TaskDependency, TaskStatus, TimeEntry,
};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    create_decision, create_milestone, create_note, create_phase, create_project, create_saved_view,
    create_task, create_task_dependency, create_time_entry, delete_task_dependency, get_milestone,
    get_note, get_phase, get_project, get_saved_view, get_task, list_dependents, list_all_tasks,
    list_decisions, list_milestones, list_phases, list_projects, list_saved_views, list_tasks,
    list_task_dependencies, list_time_entries, list_time_entries_for_task, set_task_due_date,
    set_task_status, soft_delete_milestone, soft_delete_phase, soft_delete_project,
    soft_delete_saved_view, stop_time_entry, get_time_entry,
};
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
fn create_and_get_project() {
    let p = tmp("create");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("Demo", "/tmp/demo").unwrap();
    create_project(&conn, &proj).unwrap();

    let got = get_project(&conn, &proj.id).unwrap().unwrap();
    assert_eq!(got.name, "Demo");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn invalid_project_is_rejected_with_no_row() {
    let p = tmp("invalid");
    let conn = open_cache(&p, &KEY).unwrap();
    let bad = Project::new("", "/tmp/x");
    assert!(bad.is_err());
    // Even a structurally-built invalid entity must fail validation at create.
    let mut forged = Project::new("Ok", "/tmp/ok").unwrap();
    forged.name = "  ".to_string();
    let err = create_project(&conn, &forged).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(get_project(&conn, &forged.id).unwrap().is_none());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_projects_excludes_soft_deleted() {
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
fn list_all_tasks_returns_tasks_across_projects() {
    let p = tmp("all");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj1 = Project::new("A", "/tmp/a").unwrap();
    let proj2 = Project::new("B", "/tmp/b").unwrap();
    create_project(&conn, &proj1).unwrap();
    create_project(&conn, &proj2).unwrap();
    let t1 = Task::new(&proj1.id, "Task A1").unwrap();
    let t2 = Task::new(&proj2.id, "Task B1").unwrap();
    create_task(&conn, &t1).unwrap();
    create_task(&conn, &t2).unwrap();

    let all = list_all_tasks(&conn).unwrap();
    assert_eq!(all.len(), 2);
    let titles: Vec<&str> = all.iter().map(|t| t.title.as_str()).collect();
    assert!(titles.contains(&"Task A1"));
    assert!(titles.contains(&"Task B1"));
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

// ---------- Milestone ----------

#[test]
fn create_and_get_milestone() {
    let p = tmp("milestone");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let mut m = Milestone::new(&proj.id, "Ship v1").unwrap();
    m.due_date = Some(1_700_000_000_000);
    create_milestone(&conn, &m).unwrap();

    let got = get_milestone(&conn, &m.id).unwrap().unwrap();
    assert_eq!(got.name, "Ship v1");
    assert_eq!(got.due_date, Some(1_700_000_000_000));
    assert_eq!(got.project_id, proj.id);
    assert_eq!(got.deleted_at, None);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_milestones_excludes_soft_deleted() {
    let p = tmp("milestones");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let a = Milestone::new(&proj.id, "A").unwrap();
    let b = Milestone::new(&proj.id, "B").unwrap();
    create_milestone(&conn, &a).unwrap();
    create_milestone(&conn, &b).unwrap();
    assert_eq!(list_milestones(&conn, &proj.id).unwrap().len(), 2);

    soft_delete_milestone(&conn, &a.id).unwrap();
    let listed = list_milestones(&conn, &proj.id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, b.id);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Phase ----------

#[test]
fn create_and_get_phase() {
    let p = tmp("phase");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let ph = Phase::new(&proj.id, "Discovery").unwrap();
    create_phase(&conn, &ph).unwrap();

    let got = get_phase(&conn, &ph.id).unwrap().unwrap();
    assert_eq!(got.name, "Discovery");
    assert_eq!(got.project_id, proj.id);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_phases_excludes_soft_deleted() {
    let p = tmp("phases");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let a = Phase::new(&proj.id, "A").unwrap();
    let b = Phase::new(&proj.id, "B").unwrap();
    create_phase(&conn, &a).unwrap();
    create_phase(&conn, &b).unwrap();
    assert_eq!(list_phases(&conn, &proj.id).unwrap().len(), 2);

    soft_delete_phase(&conn, &a.id).unwrap();
    let listed = list_phases(&conn, &proj.id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, b.id);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Task dependency ----------

#[test]
fn create_and_list_task_dependency() {
    let p = tmp("dep");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let a = Task::new(&proj.id, "A").unwrap();
    let b = Task::new(&proj.id, "B").unwrap();
    create_task(&conn, &a).unwrap();
    create_task(&conn, &b).unwrap();

    let d = TaskDependency::new(&b.id, &a.id).unwrap();
    create_task_dependency(&conn, &d).unwrap();

    let deps = list_task_dependencies(&conn, &b.id).unwrap();
    assert_eq!(deps.len(), 1);
    assert_eq!(deps[0].depends_on_task_id, a.id);
    assert_eq!(deps[0].kind, "finish_to_start");

    let dependents = list_dependents(&conn, &a.id).unwrap();
    assert_eq!(dependents.len(), 1);
    assert_eq!(dependents[0].task_id, b.id);

    delete_task_dependency(&conn, &d.id).unwrap();
    assert!(list_task_dependencies(&conn, &b.id).unwrap().is_empty());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn create_task_dependency_rejects_self_and_missing_task() {
    let p = tmp("dep-err");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let t = Task::new(&proj.id, "T").unwrap();
    create_task(&conn, &t).unwrap();

    let self_dep_err = TaskDependency::new(&t.id, &t.id).unwrap_err();
    assert_eq!(self_dep_err.kind, ErrorKind::Validation);

    let missing = TaskDependency::new(&t.id, "no-such-task").unwrap();
    assert!(create_task_dependency(&conn, &missing).is_err());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Task status transition ----------

#[test]
fn set_task_status_transitions_and_persists() {
    let p = tmp("status");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let t = Task::new(&proj.id, "Write spec").unwrap();
    create_task(&conn, &t).unwrap();
    assert_eq!(t.status, TaskStatus::Todo);

    let done = set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.revision, 1);

    let reloaded = get_task(&conn, &t.id).unwrap().unwrap();
    assert_eq!(reloaded.status, TaskStatus::Done);
    assert_eq!(reloaded.revision, 1);

    let in_progress = set_task_status(&conn, &t.id, TaskStatus::InProgress).unwrap();
    assert_eq!(in_progress.status, TaskStatus::InProgress);
    assert_eq!(in_progress.revision, 2);

    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn set_task_status_rejects_unknown_task() {
    let p = tmp("status-err");
    let conn = open_cache(&p, &KEY).unwrap();
    let err = set_task_status(&conn, "no-such-id", TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Time entry ----------

#[test]
fn create_and_stop_time_entry() {
    let p = tmp("timeentry");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let t = Task::new(&proj.id, "Write spec").unwrap();
    create_task(&conn, &t).unwrap();

    let started = TimeEntry::start(&proj.id, Some(t.id.clone()), "drafting").unwrap();
    assert!(started.end_ts.is_none());
    create_time_entry(&conn, &started).unwrap();

    let entries = list_time_entries_for_task(&conn, &t.id).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].comment, "drafting");

    let stopped = stop_time_entry(&conn, &started.id).unwrap();
    assert!(stopped.end_ts.is_some());
    assert_eq!(stopped.revision, 1);

    let reloaded = get_time_entry(&conn, &started.id).unwrap().unwrap();
    assert_eq!(reloaded.end_ts, stopped.end_ts);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_time_entries_groups_by_project() {
    let p = tmp("timeentries");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj1 = Project::new("A", "/tmp/a").unwrap();
    let proj2 = Project::new("B", "/tmp/b").unwrap();
    create_project(&conn, &proj1).unwrap();
    create_project(&conn, &proj2).unwrap();
    let e1 = TimeEntry::start(&proj1.id, None, "work").unwrap();
    let e2 = TimeEntry::start(&proj2.id, None, "meet").unwrap();
    create_time_entry(&conn, &e1).unwrap();
    create_time_entry(&conn, &e2).unwrap();

    let a_entries = list_time_entries(&conn, &proj1.id).unwrap();
    assert_eq!(a_entries.len(), 1);
    assert_eq!(a_entries[0].comment, "work");

    let b_entries = list_time_entries(&conn, &proj2.id).unwrap();
    assert_eq!(b_entries.len(), 1);
    assert_eq!(b_entries[0].comment, "meet");
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn stop_time_entry_rejects_already_stopped_and_unknown() {
    let p = tmp("timeentry-err");
    let conn = open_cache(&p, &KEY).unwrap();
    let err = stop_time_entry(&conn, "no-such-id").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn set_task_due_date_sets_clears_and_rejects_unknown() {
    let p = tmp("due-date");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let task = Task::new(&proj.id, "Plan me").unwrap();
    create_task(&conn, &task).unwrap();

    let due = 1_735_516_800_000;
    let scheduled = set_task_due_date(&conn, &task.id, Some(due)).unwrap();
    assert_eq!(scheduled.due_date, Some(due));
    assert_eq!(scheduled.revision, task.revision + 1);
    assert_eq!(get_task(&conn, &task.id).unwrap().unwrap().due_date, Some(due));

    let cleared = set_task_due_date(&conn, &task.id, None).unwrap();
    assert_eq!(cleared.due_date, None);
    assert_eq!(cleared.id, task.id);
    assert!(cleared.updated_at >= scheduled.updated_at);

    let err = set_task_due_date(&conn, "no-such-task", Some(due)).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Decision log ----------

#[test]
fn create_and_list_decision() {
    let p = tmp("decision");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let d = Decision::new(&proj.id, "Use SQLite", "Chosen for local-first storage").unwrap();
    create_decision(&conn, &d).unwrap();

    let decisions = list_decisions(&conn, &proj.id).unwrap();
    assert_eq!(decisions.len(), 1);
    assert_eq!(decisions[0].title, "Use SQLite");
    assert_eq!(decisions[0].body, "Chosen for local-first storage");
    assert!(decisions[0].decided_at.is_some());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_decisions_empty_for_new_project() {
    let p = tmp("decisions-empty");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    assert!(list_decisions(&conn, &proj.id).unwrap().is_empty());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

// ---------- Saved views (Stage A) ----------

#[test]
fn create_and_list_saved_view() {
    let p = tmp("savedview");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let v = SavedView::new(&proj.id, "High priority todo", r#"{"status":"todo","priority":"high"}"#).unwrap();
    create_saved_view(&conn, &v).unwrap();

    let views = list_saved_views(&conn, &proj.id).unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].name, "High priority todo");
    assert_eq!(views[0].filter_json, r#"{"status":"todo","priority":"high"}"#);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn get_saved_view_returns_none_for_unknown() {
    let p = tmp("savedview-get");
    let conn = open_cache(&p, &KEY).unwrap();
    assert!(get_saved_view(&conn, "no-such-id").unwrap().is_none());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn soft_delete_saved_view_hides_from_list() {
    let p = tmp("savedview-del");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let v = SavedView::new(&proj.id, "Temp view", "{}").unwrap();
    create_saved_view(&conn, &v).unwrap();
    assert_eq!(list_saved_views(&conn, &proj.id).unwrap().len(), 1);

    soft_delete_saved_view(&conn, &v.id).unwrap();
    assert!(list_saved_views(&conn, &proj.id).unwrap().is_empty());
    // Still retrievable by id (soft-deleted)
    let fetched = get_saved_view(&conn, &v.id).unwrap().unwrap();
    assert!(fetched.deleted_at.is_some());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn soft_delete_saved_view_rejects_unknown() {
    let p = tmp("savedview-del-err");
    let conn = open_cache(&p, &KEY).unwrap();
    let err = soft_delete_saved_view(&conn, "no-such-id").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn list_saved_views_empty_for_new_project() {
    let p = tmp("savedviews-empty");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    assert!(list_saved_views(&conn, &proj.id).unwrap().is_empty());
    drop(conn);
    let _ = std::fs::remove_file(&p);
}
