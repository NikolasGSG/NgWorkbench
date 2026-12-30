//! Phase 3 pure domain contracts (D-030): UUIDv7 ids, unix-ms UTC timestamps,
//! entity validation, soft-delete fields. No I/O — unit-testable.

use ngworkbench_lib::core::domain::{
    new_id, now_ms, ArtifactLink, Milestone, Note, Phase, Project, Task, TaskDependency,
    TaskStatus,
};
use ngworkbench_lib::error::ErrorKind;

#[test]
fn new_id_is_uuidv7_text() {
    let a = new_id();
    let b = new_id();
    assert_eq!(a.len(), 36);
    assert_eq!(a.chars().nth(14), Some('7'), "version nibble must be 7");
    assert_ne!(a, b);
}

#[test]
fn now_ms_is_positive_unix_millis() {
    let t = now_ms();
    assert!(t > 1_700_000_000_000, "expected a recent unix-ms timestamp, got {t}");
}

#[test]
fn project_new_rejects_empty_name() {
    let err = Project::new("   ", "/tmp/root").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn project_new_valid_has_id_timestamps_and_revision() {
    let p = Project::new("Demo", "/tmp/demo").unwrap();
    assert_eq!(p.name, "Demo");
    assert_eq!(p.root_path, "/tmp/demo");
    assert!(!p.id.is_empty());
    assert!(p.created_at > 0);
    assert_eq!(p.revision, 0);
    assert_eq!(p.deleted_at, None);
    assert!(p.validate().is_ok());
}

#[test]
fn task_new_rejects_empty_title() {
    let err = Task::new("proj-1", "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn task_validate_rejects_negative_estimate() {
    let mut t = Task::new("proj-1", "Write spec").unwrap();
    t.estimate_minutes = Some(-5);
    let err = t.validate().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn task_status_parse_roundtrips() {
    for s in [TaskStatus::Todo, TaskStatus::InProgress, TaskStatus::Done, TaskStatus::Cancelled] {
        assert_eq!(TaskStatus::parse(s.as_str()).unwrap(), s);
    }
    assert!(TaskStatus::parse("bogus").is_err());
}

#[test]
fn note_new_rejects_absolute_path() {
    let err = Note::new("proj-1", "Title", "/abs/path.md").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn note_new_rejects_traversal() {
    let err = Note::new("proj-1", "Title", "../escape.md").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn note_new_valid_relative_path() {
    let n = Note::new("proj-1", "Title", "notes/idea.md").unwrap();
    assert_eq!(n.relative_path, "notes/idea.md");
    assert!(n.validate().is_ok());
}

#[test]
fn artifact_link_new_rejects_empty_relation() {
    let err = ArtifactLink::new("a", "task", "b", "note", "  ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn artifact_link_new_valid() {
    let l = ArtifactLink::new("a", "task", "b", "note", "references").unwrap();
    assert_eq!(l.source_id, "a");
    assert_eq!(l.target_type, "note");
    assert_eq!(l.relation, "references");
    assert!(l.validate().is_ok());
}

#[test]
fn milestone_new_rejects_empty_name() {
    let err = Milestone::new("proj-1", "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn milestone_new_valid() {
    let m = Milestone::new("proj-1", "Ship v1").unwrap();
    assert_eq!(m.name, "Ship v1");
    assert_eq!(m.project_id, "proj-1");
    assert_eq!(m.phase_id, None);
    assert_eq!(m.due_date, None);
    assert_eq!(m.position, 0);
    assert_eq!(m.revision, 0);
    assert_eq!(m.deleted_at, None);
    assert!(m.validate().is_ok());
}

#[test]
fn milestone_new_with_phase_and_due_date() {
    let m = Milestone::new("proj-1", "Ship v1").unwrap();
    let m = Milestone {
        phase_id: Some("phase-1".to_string()),
        due_date: Some(1_700_000_000_000),
        ..m
    };
    assert_eq!(m.phase_id, Some("phase-1".to_string()));
    assert_eq!(m.due_date, Some(1_700_000_000_000));
    assert!(m.validate().is_ok());
}

#[test]
fn phase_new_rejects_empty_name() {
    let err = Phase::new("proj-1", "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn phase_new_valid() {
    let p = Phase::new("proj-1", "Discovery").unwrap();
    assert_eq!(p.name, "Discovery");
    assert_eq!(p.project_id, "proj-1");
    assert_eq!(p.position, 0);
    assert_eq!(p.revision, 0);
    assert_eq!(p.deleted_at, None);
    assert!(p.validate().is_ok());
}

#[test]
fn task_dependency_new_rejects_empty_ids() {
    let err = TaskDependency::new("   ", "task-b").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = TaskDependency::new("task-a", "   ").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn task_dependency_new_rejects_self_dependency() {
    let err = TaskDependency::new("task-a", "task-a").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn task_dependency_new_valid() {
    let d = TaskDependency::new("task-a", "task-b").unwrap();
    assert_eq!(d.task_id, "task-a");
    assert_eq!(d.depends_on_task_id, "task-b");
    assert_eq!(d.kind, "finish_to_start");
    assert_eq!(d.revision, 0);
    assert_eq!(d.deleted_at, None);
    assert!(d.validate().is_ok());
}

// ---------- SavedView (Stage A) ----------

#[test]
fn saved_view_new_rejects_empty_name() {
    let err = ngworkbench_lib::core::domain::SavedView::new("proj-1", "   ", "{}").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn saved_view_new_rejects_empty_project_id() {
    let err = ngworkbench_lib::core::domain::SavedView::new("   ", "My View", "{}").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn saved_view_new_rejects_invalid_json() {
    let err = ngworkbench_lib::core::domain::SavedView::new("proj-1", "My View", "not json").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn saved_view_new_valid() {
    let v = ngworkbench_lib::core::domain::SavedView::new("proj-1", "My View", r#"{"status":"todo"}"#).unwrap();
    assert_eq!(v.name, "My View");
    assert_eq!(v.project_id, "proj-1");
    assert_eq!(v.filter_json, r#"{"status":"todo"}"#);
    assert_eq!(v.position, 0);
    assert_eq!(v.revision, 0);
    assert_eq!(v.deleted_at, None);
    assert!(v.validate().is_ok());
}

#[test]
fn saved_view_validate_rejects_invalid_json() {
    let mut v = ngworkbench_lib::core::domain::SavedView::new("proj-1", "My View", "{}").unwrap();
    v.filter_json = "broken".to_string();
    let err = v.validate().unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}