//! Pure project health rule tests (Stage A). No I/O — unit testable.

use ngworkbench_lib::core::domain::{Decision, Task, TaskDependency, TaskStatus, TimeEntry};
use ngworkbench_lib::core::health::{
    evaluate_project_health, HealthFlag, HealthStatus, HealthThresholds, ProjectHealth,
    DEFAULT_INACTIVE_DAYS, DEFAULT_STALLED_DAYS, MAX_THRESHOLD_DAYS, MIN_THRESHOLD_DAYS,
};
use ngworkbench_lib::error::ErrorKind;

const NOW: i64 = 1_700_000_000_000;
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// A task with recent activity (one hour before NOW).
fn task(id: &str, status: TaskStatus) -> Task {
    let mut t = Task::new("p1", &format!("Task {id}")).unwrap();
    t.id = id.to_string();
    t.status = status;
    t.created_at = NOW - HOUR;
    t.updated_at = NOW - HOUR;
    t
}

/// Pin both timestamps of a task (created_at and updated_at) to `at`.
fn aged(mut t: Task, at: i64) -> Task {
    t.created_at = at;
    t.updated_at = at;
    t
}

fn dep(task_id: &str, depends_on: &str) -> TaskDependency {
    let mut d = TaskDependency::new(task_id, depends_on).unwrap();
    d.created_at = NOW - HOUR;
    d
}

fn entry(start: i64, end: Option<i64>) -> TimeEntry {
    let mut e = TimeEntry::start("p1", None, "").unwrap();
    e.start_ts = start;
    e.end_ts = end;
    e.created_at = start;
    e.updated_at = start;
    e
}

fn decision(created: i64) -> Decision {
    let mut d = Decision::new("p1", "Chose SQLite", "").unwrap();
    d.created_at = created;
    d.updated_at = created;
    d
}

fn eval(
    tasks: &[Task],
    deps: &[TaskDependency],
    entries: &[TimeEntry],
    decisions: &[Decision],
) -> ProjectHealth {
    evaluate_project_health(
        "p1",
        tasks,
        deps,
        entries,
        decisions,
        NOW,
        &HealthThresholds::default(),
    )
}

#[test]
fn empty_project_is_on_track() {
    let h = eval(&[], &[], &[], &[]);
    assert_eq!(h.project_id, "p1");
    assert_eq!(h.status, HealthStatus::OnTrack);
    assert!(h.flags.is_empty());
    assert_eq!(h.open_tasks, 0);
    assert_eq!(h.done_tasks, 0);
    assert_eq!(h.cancelled_tasks, 0);
    assert_eq!(h.overdue_tasks, 0);
    assert_eq!(h.blocked_tasks, 0);
    assert_eq!(h.last_activity_ms, None);
    assert_eq!(h.days_since_activity, None);
    assert_eq!(h.stalled_days, DEFAULT_STALLED_DAYS);
    assert_eq!(h.inactive_days, DEFAULT_INACTIVE_DAYS);
    assert_eq!((DEFAULT_STALLED_DAYS, DEFAULT_INACTIVE_DAYS), (7, 14));
}

#[test]
fn late_only_counts_open_tasks_past_due() {
    let mut due_soon = task("future", TaskStatus::InProgress);
    due_soon.due_date = Some(NOW); // exactly now is NOT past due
    let mut overdue = task("late", TaskStatus::Todo);
    overdue.due_date = Some(NOW - MINUTE);
    let mut done_overdue = task("done", TaskStatus::Done);
    done_overdue.due_date = Some(NOW - 5 * DAY);
    let mut cancelled_overdue = task("cancelled", TaskStatus::Cancelled);
    cancelled_overdue.due_date = Some(NOW - DAY);

    let h = eval(
        &[due_soon, overdue, done_overdue, cancelled_overdue],
        &[],
        &[],
        &[],
    );
    assert_eq!(h.flags, vec![HealthFlag::Late]);
    assert_eq!(h.status, HealthStatus::Late);
    assert_eq!(h.overdue_tasks, 1);
    assert_eq!(h.open_tasks, 2);
    assert_eq!(h.done_tasks, 1);
    assert_eq!(h.cancelled_tasks, 1);
}

#[test]
fn blocked_when_an_open_task_depends_on_an_unfinished_task() {
    let tasks = [
        task("a", TaskStatus::Todo),
        task("b", TaskStatus::InProgress),
        task("c", TaskStatus::Todo),
        task("d", TaskStatus::Done),
        task("e", TaskStatus::Done),
    ];
    let deps = [
        dep("a", "b"), // a is blocked by open b
        dep("c", "d"), // d is done, so c is not blocked
        dep("e", "b"), // closed tasks are not counted as blocked
    ];
    let h = eval(&tasks, &deps, &[], &[]);
    assert_eq!(h.flags, vec![HealthFlag::Blocked]);
    assert_eq!(h.status, HealthStatus::Blocked);
    assert_eq!(h.blocked_tasks, 1);
    assert_eq!(h.open_tasks, 3);
    assert_eq!(h.overdue_tasks, 0);
}

#[test]
fn deleted_or_missing_dependencies_do_not_block() {
    let tasks = [task("a", TaskStatus::Todo), task("b", TaskStatus::Todo)];
    let mut deleted = dep("a", "b");
    deleted.deleted_at = Some(NOW - HOUR);
    let missing = dep("a", "ghost");
    let h = eval(&tasks, &[deleted, missing], &[], &[]);
    assert!(h.flags.is_empty());
    assert_eq!(h.status, HealthStatus::OnTrack);
    assert_eq!(h.blocked_tasks, 0);
}

#[test]
fn status_priority_is_blocked_over_late_and_stalled() {
    let mut a = aged(task("a", TaskStatus::Todo), NOW - 10 * DAY);
    a.due_date = Some(NOW - DAY);
    let b = aged(task("b", TaskStatus::Todo), NOW - 10 * DAY);
    let h = eval(&[a, b], &[dep("a", "b")], &[], &[]);
    assert_eq!(
        h.flags,
        vec![HealthFlag::Late, HealthFlag::Blocked, HealthFlag::Stalled]
    );
    assert_eq!(h.status, HealthStatus::Blocked);
    assert_eq!(h.overdue_tasks, 1);
    assert_eq!(h.blocked_tasks, 1);
    assert_eq!(h.days_since_activity, Some(10));
}

#[test]
fn stalled_when_task_activity_is_older_than_the_threshold() {
    let tasks = [aged(task("a", TaskStatus::Todo), NOW - 8 * DAY)];
    let h = eval(&tasks, &[], &[], &[]);
    assert_eq!(h.flags, vec![HealthFlag::Stalled]);
    assert_eq!(h.status, HealthStatus::Stalled);
    assert_eq!(h.last_activity_ms, Some(NOW - 8 * DAY));
    assert_eq!(h.days_since_activity, Some(8));
}

#[test]
fn recently_updated_task_prevents_stalled() {
    // Created long ago but updated three days ago: task activity is recent.
    let mut t = aged(task("a", TaskStatus::Todo), NOW - 20 * DAY);
    t.updated_at = NOW - 3 * DAY;
    let h = eval(&[t], &[], &[], &[]);
    assert!(h.flags.is_empty());
    assert_eq!(h.status, HealthStatus::OnTrack);
    assert_eq!(h.last_activity_ms, Some(NOW - 3 * DAY));
}

#[test]
fn stalled_threshold_is_strict() {
    // Exactly 7 days old with the default 7-day threshold: not stalled yet.
    let boundary = eval(&[aged(task("a", TaskStatus::Todo), NOW - 7 * DAY)], &[], &[], &[]);
    assert!(boundary.flags.is_empty());
    assert_eq!(boundary.status, HealthStatus::OnTrack);
    // One millisecond older: stalled.
    let over = eval(
        &[aged(task("b", TaskStatus::Todo), NOW - 7 * DAY - 1)],
        &[],
        &[],
        &[],
    );
    assert_eq!(over.flags, vec![HealthFlag::Stalled]);
    assert_eq!(over.status, HealthStatus::Stalled);
}

#[test]
fn inactive_needs_all_activity_older_than_the_threshold() {
    // Old tasks, recent decision: stalled but not inactive.
    let recent_decision = eval(
        &[aged(task("a", TaskStatus::Todo), NOW - 15 * DAY)],
        &[],
        &[],
        &[decision(NOW - 2 * DAY)],
    );
    assert_eq!(recent_decision.flags, vec![HealthFlag::Stalled]);
    assert_eq!(recent_decision.status, HealthStatus::Stalled);
    assert_eq!(recent_decision.last_activity_ms, Some(NOW - 2 * DAY));
    assert_eq!(recent_decision.days_since_activity, Some(2));

    // Old tasks and old decision: stalled and inactive, status inactive.
    let old_decision = eval(
        &[aged(task("a", TaskStatus::Todo), NOW - 15 * DAY)],
        &[],
        &[],
        &[decision(NOW - 15 * DAY)],
    );
    assert_eq!(
        old_decision.flags,
        vec![HealthFlag::Stalled, HealthFlag::Inactive]
    );
    assert_eq!(old_decision.status, HealthStatus::Inactive);
    assert_eq!(old_decision.last_activity_ms, Some(NOW - 15 * DAY));
    assert_eq!(old_decision.days_since_activity, Some(15));
}

#[test]
fn time_entry_activity_keeps_a_project_fresh() {
    // Stopped entry: the end timestamp is the newest activity.
    let stopped = eval(
        &[aged(task("a", TaskStatus::Todo), NOW - 20 * DAY)],
        &[],
        &[entry(NOW - 3 * DAY, Some(NOW - 2 * DAY))],
        &[],
    );
    assert!(stopped.flags.is_empty());
    assert_eq!(stopped.status, HealthStatus::OnTrack);
    assert_eq!(stopped.last_activity_ms, Some(NOW - 2 * DAY));
    assert_eq!(stopped.days_since_activity, Some(2));

    // Running entry: the start timestamp counts as activity.
    let running = eval(
        &[aged(task("a", TaskStatus::Todo), NOW - 20 * DAY)],
        &[],
        &[entry(NOW - 2 * DAY, None)],
        &[],
    );
    assert!(running.flags.is_empty());
    assert_eq!(running.last_activity_ms, Some(NOW - 2 * DAY));

    // An entry that predates the task edit does not hide the newer task edit.
    let mut edited = aged(task("a", TaskStatus::Todo), NOW - 20 * DAY);
    edited.updated_at = NOW - HOUR;
    let with_old_entry = eval(
        &[edited],
        &[],
        &[entry(NOW - 6 * DAY, Some(NOW - 5 * DAY))],
        &[],
    );
    assert!(with_old_entry.flags.is_empty());
    assert_eq!(with_old_entry.last_activity_ms, Some(NOW - HOUR));
}

#[test]
fn complete_when_every_task_is_closed_even_if_old() {
    let tasks = [
        aged(task("done", TaskStatus::Done), NOW - 30 * DAY),
        aged(task("cancelled", TaskStatus::Cancelled), NOW - 30 * DAY),
    ];
    let h = eval(&tasks, &[], &[], &[]);
    assert_eq!(h.status, HealthStatus::Complete);
    assert!(h.flags.is_empty());
    assert_eq!(h.open_tasks, 0);
    assert_eq!(h.done_tasks, 1);
    assert_eq!(h.cancelled_tasks, 1);
    assert_eq!(h.days_since_activity, Some(30));

    // A closed task blocked by an open task never happens (no open tasks),
    // and a closed task referencing a closed task is not blocked.
    let closed_dep = eval(
        &[task("done", TaskStatus::Done), task("other", TaskStatus::Done)],
        &[dep("done", "other")],
        &[],
        &[],
    );
    assert!(closed_dep.flags.is_empty());
    assert_eq!(closed_dep.blocked_tasks, 0);
    assert_eq!(closed_dep.status, HealthStatus::Complete);
}

#[test]
fn thresholds_can_flag_inactive_without_stalled() {
    // Stalled threshold 30 days, inactive threshold 5 days: 10-day-old
    // activity is not stalled but is inactive.
    let t = aged(task("a", TaskStatus::Todo), NOW - 10 * DAY);
    let thresholds = HealthThresholds::new(30, 5).unwrap();
    let h = evaluate_project_health("p1", &[t], &[], &[], &[], NOW, &thresholds);
    assert_eq!(h.flags, vec![HealthFlag::Inactive]);
    assert_eq!(h.status, HealthStatus::Inactive);
    assert_eq!(h.stalled_days, 30);
    assert_eq!(h.inactive_days, 5);
}

#[test]
fn future_activity_is_not_flagged() {
    let mut t = task("a", TaskStatus::Todo);
    t.created_at = NOW + 5 * DAY;
    t.updated_at = NOW + 5 * DAY;
    let h = eval(&[t], &[], &[], &[]);
    assert!(h.flags.is_empty());
    assert_eq!(h.status, HealthStatus::OnTrack);
    assert_eq!(h.days_since_activity, Some(0));
}

#[test]
fn days_since_activity_floors_partial_days() {
    let h = eval(
        &[aged(task("a", TaskStatus::Todo), NOW - 36 * HOUR)],
        &[],
        &[],
        &[],
    );
    // 36 hours is day 1 and still well below the default 7-day stall threshold.
    assert!(h.flags.is_empty());
    assert_eq!(h.status, HealthStatus::OnTrack);
    assert_eq!(h.days_since_activity, Some(1));
    assert_eq!(h.last_activity_ms, Some(NOW - 36 * HOUR));

    // 90 minutes ago is still day 0 and not stalled.
    let fresh = eval(&[task("a", TaskStatus::Todo)], &[], &[], &[]);
    assert_eq!(fresh.days_since_activity, Some(0));
    let mut recent = task("b", TaskStatus::Todo);
    recent.created_at = NOW - 90 * MINUTE;
    recent.updated_at = NOW - 90 * MINUTE;
    let ninety = eval(&[recent], &[], &[], &[]);
    assert!(ninety.flags.is_empty());
    assert_eq!(ninety.days_since_activity, Some(0));
}

#[test]
fn thresholds_must_be_whole_days_in_range() {
    assert_eq!(HealthThresholds::default(), HealthThresholds::new(7, 14).unwrap());
    assert_eq!((MIN_THRESHOLD_DAYS, MAX_THRESHOLD_DAYS), (1, 365));
    assert!(HealthThresholds::new(1, 365).is_ok());
    assert!(HealthThresholds::new(365, 1).is_ok());
    for (stalled, inactive) in [(0, 14), (7, 0), (366, 14), (7, 366), (-1, 14), (7, -1)] {
        let err = HealthThresholds::new(stalled, inactive).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation);
    }
}
