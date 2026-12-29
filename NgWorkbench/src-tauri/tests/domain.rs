//! Phase 3 pure domain contracts (D-030): UUIDv7 ids, unix-ms UTC timestamps,
//! entity validation, soft-delete fields. No I/O — unit-testable.

use ngworkbench_lib::core::domain::{
    new_id, now_ms, ArtifactLink, Note, Project, Task, TaskStatus,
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