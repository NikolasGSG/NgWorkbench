//! Time-tracking service tests against a real SQLCipher DB (Stage A):
//! timer creation with project-scope validation and project time reports.

use std::path::PathBuf;

use ngworkbench_lib::core::domain::{Project, Task, TimeEntry};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::reporting;
use ngworkbench_lib::core::reports::MAX_TZ_OFFSET_MINUTES;
use ngworkbench_lib::core::repositories::{
    create_project, create_task, create_time_entry, list_time_entries, soft_delete_project,
};
use ngworkbench_lib::error::ErrorKind;

const KEY: [u8; 32] = [7u8; 32];
const HOUR: i64 = 60 * 60 * 1000;
const MINUTE: i64 = 60 * 1000;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-reporting-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

fn stopped_entry(project_id: &str, task_id: Option<&str>, start: i64, end: i64) -> TimeEntry {
    let mut e = TimeEntry::start(project_id, task_id.map(|s| s.to_string()), "seed").unwrap();
    e.start_ts = start;
    e.end_ts = Some(end);
    e
}

#[test]
fn create_time_entry_rejects_a_task_from_another_project_and_writes_nothing() {
    let p = tmp("cross-project");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj1 = Project::new("One", "/tmp/one").unwrap();
    let proj2 = Project::new("Two", "/tmp/two").unwrap();
    create_project(&conn, &proj1).unwrap();
    create_project(&conn, &proj2).unwrap();
    let other_task = Task::new(&proj2.id, "Other project task").unwrap();
    create_task(&conn, &other_task).unwrap();

    let err =
        reporting::create_time_entry(&conn, &proj1.id, Some(other_task.id.clone()), "wrong")
            .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(list_time_entries(&conn, &proj1.id).unwrap().is_empty());
    assert!(list_time_entries(&conn, &proj2.id).unwrap().is_empty());

    let own_task = Task::new(&proj1.id, "Own task").unwrap();
    create_task(&conn, &own_task).unwrap();
    let created =
        reporting::create_time_entry(&conn, &proj1.id, Some(own_task.id.clone()), "  drafting  ")
            .unwrap();
    assert_eq!(created.project_id, proj1.id);
    assert_eq!(created.task_id.as_deref(), Some(own_task.id.as_str()));
    assert_eq!(created.comment, "drafting");
    assert!(created.end_ts.is_none());
    assert_eq!(list_time_entries(&conn, &proj1.id).unwrap().len(), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn create_time_entry_rejects_unknown_task_project_and_deleted_project() {
    let p = tmp("create-errors");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();

    let err = reporting::create_time_entry(&conn, "no-such-project", None, "").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = reporting::create_time_entry(&conn, &proj.id, Some("no-such-task".into()), "")
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert!(list_time_entries(&conn, &proj.id).unwrap().is_empty());

    // A task without a project and an unassigned timer are both accepted.
    let unassigned = reporting::create_time_entry(&conn, &proj.id, None, "admin").unwrap();
    assert!(unassigned.task_id.is_none());
    assert_eq!(list_time_entries(&conn, &proj.id).unwrap().len(), 1);

    soft_delete_project(&conn, &proj.id).unwrap();
    let err = reporting::create_time_entry(&conn, &proj.id, None, "after delete").unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    assert_eq!(list_time_entries(&conn, &proj.id).unwrap().len(), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn get_time_report_builds_rows_totals_and_local_weeks_from_stored_data() {
    let p = tmp("report");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let mut estimated = Task::new(&proj.id, "Estimated").unwrap();
    estimated.estimate_minutes = Some(60);
    create_task(&conn, &estimated).unwrap();
    let unestimated = Task::new(&proj.id, "Unestimated").unwrap();
    create_task(&conn, &unestimated).unwrap();

    // A task from another project: entries can only exist for it here if data
    // was written outside the service (legacy or imported rows).
    let other_proj = Project::new("Other", "/tmp/other").unwrap();
    create_project(&conn, &other_proj).unwrap();
    let other_task = Task::new(&other_proj.id, "Elsewhere").unwrap();
    create_task(&conn, &other_task).unwrap();

    // 2024-12-29T20:00:00Z is Sunday 12:00 in UTC-8 (ISO week 2024-W52).
    let sunday: i64 = 1_735_502_400_000;
    let entries = vec![
        stopped_entry(&proj.id, Some(&estimated.id), sunday - HOUR, sunday),
        stopped_entry(&proj.id, Some(&unestimated.id), sunday, sunday + 30 * MINUTE),
        stopped_entry(&proj.id, None, sunday, sunday + 20 * MINUTE),
        stopped_entry(&proj.id, Some(&other_task.id), sunday, sunday + 45 * MINUTE),
    ];
    for entry in &entries {
        create_time_entry(&conn, entry).unwrap();
    }

    let report = reporting::get_time_report(&conn, &proj.id, -480, sunday + HOUR).unwrap();

    assert_eq!(report.task_rows.len(), 2);
    // Sorted by actual minutes descending.
    assert_eq!(report.task_rows[0].task_id, estimated.id);
    assert_eq!(report.task_rows[0].actual_minutes, 60);
    assert_eq!(report.task_rows[0].estimate_minutes, Some(60));
    assert_eq!(report.task_rows[0].variance_minutes, Some(0));
    assert_eq!(report.task_rows[0].entry_count, 1);
    assert_eq!(report.task_rows[1].task_id, unestimated.id);
    assert_eq!(report.task_rows[1].actual_minutes, 30);
    assert_eq!(report.task_rows[1].variance_minutes, None);

    assert_eq!(report.total_estimate_minutes, Some(60));
    assert_eq!(report.total_actual_minutes, 90);
    assert_eq!(report.total_variance_minutes, Some(30));
    // Unassigned timer (20) plus the entry pointing at another project's task (45).
    assert_eq!(report.unassigned_minutes, 65);

    assert_eq!(report.weekly_summaries.len(), 1);
    let week = &report.weekly_summaries[0];
    assert_eq!((week.year, week.week), (2024, 52));
    assert_eq!(week.total_minutes, 155);
    assert_eq!(week.entry_count, 4);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn get_time_report_counts_a_running_timer_up_to_now() {
    let p = tmp("running");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let running = reporting::create_time_entry(&conn, &proj.id, None, "running").unwrap();
    assert!(running.end_ts.is_none());

    let later = running.start_ts + 25 * MINUTE;
    let report = reporting::get_time_report(&conn, &proj.id, 0, later).unwrap();
    assert!(report.task_rows.is_empty());
    assert_eq!(report.unassigned_minutes, 25);
    assert_eq!(report.total_actual_minutes, 0);
    assert_eq!(report.weekly_summaries.len(), 1);
    assert_eq!(report.weekly_summaries[0].total_minutes, 25);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn get_time_report_rejects_invalid_offset_and_unavailable_projects() {
    let p = tmp("report-errors");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();

    let too_far_east = MAX_TZ_OFFSET_MINUTES + 1;
    let err = reporting::get_time_report(&conn, &proj.id, too_far_east, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = reporting::get_time_report(&conn, &proj.id, -too_far_east, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // Both ends of the accepted range work.
    assert!(reporting::get_time_report(&conn, &proj.id, MAX_TZ_OFFSET_MINUTES, 0).is_ok());
    assert!(reporting::get_time_report(&conn, &proj.id, -MAX_TZ_OFFSET_MINUTES, 0).is_ok());

    let err = reporting::get_time_report(&conn, "no-such-project", 0, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);

    soft_delete_project(&conn, &proj.id).unwrap();
    let err = reporting::get_time_report(&conn, &proj.id, 0, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn log_time_entry_creates_a_stopped_entry_that_reaches_the_report() {
    let p = tmp("manual-entry");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    let task = Task::new(&proj.id, "Manual work").unwrap();
    create_task(&conn, &task).unwrap();

    let start = 1_735_516_800_000 + 9 * HOUR; // 2024-12-30T09:00:00Z
    let end = start + 90 * MINUTE;
    let now = end + MINUTE;
    let entry = reporting::log_time_entry(
        &conn,
        &proj.id,
        Some(task.id.clone()),
        start,
        end,
        "  writing docs  ",
        now,
    )
    .unwrap();
    assert_eq!(entry.start_ts, start);
    assert_eq!(entry.end_ts, Some(end));
    assert_eq!(entry.comment, "writing docs");
    assert_eq!(entry.project_id, proj.id);
    assert_eq!(entry.created_at, now);
    assert_eq!(entry.updated_at, now);
    assert_eq!(entry.revision, 0);
    assert_eq!(list_time_entries(&conn, &proj.id).unwrap().len(), 1);

    let report = reporting::get_time_report(&conn, &proj.id, 0, now).unwrap();
    assert_eq!(report.task_rows[0].actual_minutes, 90);
    assert_eq!(report.task_rows[0].entry_count, 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

#[test]
fn log_time_entry_validates_times_and_scope() {
    let p = tmp("manual-errors");
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    let other = Project::new("Other", "/tmp/o").unwrap();
    create_project(&conn, &proj).unwrap();
    create_project(&conn, &other).unwrap();
    let own_task = Task::new(&proj.id, "Own").unwrap();
    create_task(&conn, &own_task).unwrap();
    let other_task = Task::new(&other.id, "Elsewhere").unwrap();
    create_task(&conn, &other_task).unwrap();

    let now = 1_700_000_000_000;
    let end = now - MINUTE;
    let start = end - HOUR;

    // End must be after start.
    for (s, e) in [(end, end), (end, start)] {
        let err = reporting::log_time_entry(&conn, &proj.id, None, s, e, "", now).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation);
    }
    // Cannot end in the future.
    let err = reporting::log_time_entry(&conn, &proj.id, None, now - HOUR, now + MINUTE, "", now)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // At most 24 hours.
    let err = reporting::log_time_entry(
        &conn,
        &proj.id,
        None,
        now - 25 * HOUR - MINUTE,
        now - HOUR,
        "",
        now,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    // Project and task scope.
    let err = reporting::log_time_entry(&conn, "no-such-project", None, start, end, "", now)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = reporting::log_time_entry(
        &conn,
        &proj.id,
        Some("no-such-task".into()),
        start,
        end,
        "",
        now,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    let err = reporting::log_time_entry(
        &conn,
        &proj.id,
        Some(other_task.id.clone()),
        start,
        end,
        "",
        now,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(list_time_entries(&conn, &proj.id).unwrap().is_empty());

    // Exactly 24 hours is allowed, and ending at "now" is allowed.
    let entry = reporting::log_time_entry(
        &conn,
        &proj.id,
        Some(own_task.id.clone()),
        now - 24 * HOUR,
        now,
        "",
        now,
    )
    .unwrap();
    assert_eq!(entry.end_ts, Some(now));
    assert_eq!(entry.task_id.as_deref(), Some(own_task.id.as_str()));
    assert_eq!(list_time_entries(&conn, &proj.id).unwrap().len(), 1);
    drop(conn);
    let _ = std::fs::remove_file(&p);
}
