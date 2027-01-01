//! Pure time-report aggregation tests (Stage A). No I/O — unit testable.

use ngworkbench_lib::core::domain::{Task, TaskStatus, TimeEntry};
use ngworkbench_lib::core::reports::compute_time_report;

const NOW: i64 = 1_700_000_000_000; // 2023-11-14T22:13:20Z (Tuesday)
const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

fn make_task(id: &str, title: &str, estimate_minutes: Option<i64>) -> Task {
    let mut t = Task::new("proj-1", title).unwrap();
    t.id = id.to_string();
    t.estimate_minutes = estimate_minutes;
    t
}

fn make_entry(id: &str, task_id: Option<&str>, start: i64, end: Option<i64>) -> TimeEntry {
    let mut e = TimeEntry::start("proj-1", task_id.map(|s| s.to_string()), "").unwrap();
    e.id = id.to_string();
    e.start_ts = start;
    e.end_ts = end;
    e
}

#[test]
fn empty_inputs_returns_zero_report() {
    let report = compute_time_report(&[], &[], NOW, 0);
    assert!(report.task_rows.is_empty());
    assert!(report.weekly_summaries.is_empty());
    assert_eq!(report.total_actual_minutes, 0);
    assert_eq!(report.total_estimate_minutes, None);
    assert_eq!(report.total_variance_minutes, None);
    assert_eq!(report.unassigned_minutes, 0);
}

#[test]
fn single_task_with_estimate_and_actual() {
    let tasks = vec![make_task("t1", "Write spec", Some(120))];
    let entries = vec![make_entry("e1", Some("t1"), NOW - 2 * HOUR, Some(NOW))];
    let report = compute_time_report(&tasks, &entries, NOW, 0);

    assert_eq!(report.task_rows.len(), 1);
    let row = &report.task_rows[0];
    assert_eq!(row.task_id, "t1");
    assert_eq!(row.estimate_minutes, Some(120));
    assert_eq!(row.actual_minutes, 120);
    assert_eq!(row.variance_minutes, Some(0));
    assert_eq!(row.entry_count, 1);
    assert_eq!(report.total_actual_minutes, 120);
    assert_eq!(report.total_estimate_minutes, Some(120));
    assert_eq!(report.total_variance_minutes, Some(0));
}

#[test]
fn over_estimate_shows_positive_variance() {
    let tasks = vec![make_task("t1", "Task", Some(60))];
    let entries = vec![make_entry("e1", Some("t1"), NOW - 2 * HOUR, Some(NOW))];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].variance_minutes, Some(60)); // 120 actual - 60 estimate
    assert_eq!(report.total_variance_minutes, Some(60));
}

#[test]
fn under_estimate_shows_negative_variance() {
    let tasks = vec![make_task("t1", "Task", Some(180))];
    let entries = vec![make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW))];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].variance_minutes, Some(-120)); // 60 actual - 180 estimate
}

#[test]
fn no_estimate_gives_none_variance() {
    let tasks = vec![make_task("t1", "Task", None)];
    let entries = vec![make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW))];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].variance_minutes, None);
    assert_eq!(report.total_estimate_minutes, None);
    assert_eq!(report.total_variance_minutes, None);
}

#[test]
fn multiple_entries_per_task_aggregate() {
    let tasks = vec![make_task("t1", "Task", Some(120))];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - 3 * HOUR, Some(NOW - 2 * HOUR)),
        make_entry("e2", Some("t1"), NOW - HOUR, Some(NOW)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].actual_minutes, 120);
    assert_eq!(report.task_rows[0].entry_count, 2);
}

#[test]
fn running_entry_uses_now() {
    let tasks = vec![make_task("t1", "Task", Some(60))];
    let entries = vec![make_entry("e1", Some("t1"), NOW - HOUR, None)]; // still running
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].actual_minutes, 60);
}

#[test]
fn unassigned_entries_tracked_separately() {
    let tasks = vec![make_task("t1", "Task", Some(60))];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW)),
        make_entry("e2", None, NOW - 2 * HOUR, Some(NOW - HOUR)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].actual_minutes, 60);
    assert_eq!(report.unassigned_minutes, 60);
    assert_eq!(report.total_actual_minutes, 60); // only task-assigned counts in total
}

#[test]
fn entries_for_tasks_outside_the_list_count_as_unassigned() {
    let tasks = vec![make_task("t1", "In project", Some(60))];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW)),
        make_entry("e2", Some("other-project-task"), NOW - 2 * HOUR, Some(NOW - HOUR)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows.len(), 1);
    assert_eq!(report.task_rows[0].actual_minutes, 60);
    assert_eq!(report.task_rows[0].entry_count, 1);
    assert_eq!(report.unassigned_minutes, 60);
    assert_eq!(report.total_actual_minutes, 60);
    // Weekly time covers every entry, so nothing is lost from the report.
    assert_eq!(report.weekly_summaries.len(), 1);
    assert_eq!(report.weekly_summaries[0].total_minutes, 120);
    assert_eq!(report.weekly_summaries[0].entry_count, 2);
}

#[test]
fn short_entries_aggregate_before_minute_conversion() {
    let tasks = vec![make_task("t1", "Task", Some(10))];
    // Ten running entries of 50 seconds each = 500 s = 8.33 min → 8 min.
    let entries: Vec<TimeEntry> = (0..10)
        .map(|i| make_entry(&format!("e{i}"), Some("t1"), NOW - 50_000, None))
        .collect();
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].actual_minutes, 8);
    assert_eq!(report.task_rows[0].entry_count, 10);
    assert_eq!(report.task_rows[0].variance_minutes, Some(-2));
    assert_eq!(report.total_actual_minutes, 8);
    assert_eq!(report.weekly_summaries[0].total_minutes, 8);
}

#[test]
fn tasks_sorted_by_actual_descending() {
    let tasks = vec![
        make_task("t1", "Less time", Some(60)),
        make_task("t2", "More time", Some(60)),
    ];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW)),
        make_entry("e2", Some("t2"), NOW - 3 * HOUR, Some(NOW)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.task_rows[0].task_id, "t2");
    assert_eq!(report.task_rows[1].task_id, "t1");
}

#[test]
fn task_with_no_entries_shows_zero_actual() {
    let tasks = vec![make_task("t1", "No time logged", Some(120))];
    let report = compute_time_report(&tasks, &[], NOW, 0);
    assert_eq!(report.task_rows[0].actual_minutes, 0);
    assert_eq!(report.task_rows[0].variance_minutes, Some(-120));
    assert_eq!(report.task_rows[0].entry_count, 0);
}

#[test]
fn weekly_summary_groups_by_iso_week() {
    // NOW = 2023-11-14 (Tuesday, ISO week 46)
    // Entry 1: same week (Monday Nov 13)
    // Entry 2: previous week (Nov 6, week 45)
    let tasks = vec![make_task("t1", "Task", None)];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - DAY, Some(NOW - DAY + HOUR)), // Nov 13
        make_entry("e2", Some("t1"), NOW - 8 * DAY, Some(NOW - 8 * DAY + HOUR)), // Nov 6
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.weekly_summaries.len(), 2);
    // Sorted chronologically: week 45 first, then 46
    assert_eq!(report.weekly_summaries[0].week, 45);
    assert_eq!(report.weekly_summaries[1].week, 46);
    assert_eq!(report.weekly_summaries[0].total_minutes, 60);
    assert_eq!(report.weekly_summaries[1].total_minutes, 60);
}

#[test]
fn weekly_summary_counts_entries() {
    let tasks = vec![make_task("t1", "Task", None)];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW)),
        make_entry("e2", Some("t1"), NOW - 2 * HOUR, Some(NOW - HOUR)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    assert_eq!(report.weekly_summaries.len(), 1);
    assert_eq!(report.weekly_summaries[0].entry_count, 2);
    assert_eq!(report.weekly_summaries[0].total_minutes, 120);
}

#[test]
fn mixed_estimates_total_only_counts_estimated_tasks() {
    let tasks = vec![
        make_task("t1", "Estimated", Some(60)),
        make_task("t2", "No estimate", None),
    ];
    let entries = vec![
        make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW)),
        make_entry("e2", Some("t2"), NOW - HOUR, Some(NOW)),
    ];
    let report = compute_time_report(&tasks, &entries, NOW, 0);
    // Estimate covers estimated tasks only; actual covers every task, so the
    // total variance (actual - estimate) includes the unestimated task's time.
    assert_eq!(report.total_estimate_minutes, Some(60));
    assert_eq!(report.total_actual_minutes, 120);
    assert_eq!(report.total_variance_minutes, Some(60));
}

#[test]
fn done_task_still_shows_actuals() {
    let mut t = make_task("t1", "Done task", Some(60));
    t.status = TaskStatus::Done;
    let entries = vec![make_entry("e1", Some("t1"), NOW - HOUR, Some(NOW))];
    let report = compute_time_report(&[t], &entries, NOW, 0);
    assert_eq!(report.task_rows[0].status, TaskStatus::Done);
    assert_eq!(report.task_rows[0].actual_minutes, 60);
}

#[test]
fn iso_week_year_boundary() {
    // 2024-12-30 is Monday of ISO week 1 of 2025
    // Unix ms for 2024-12-30T00:00:00Z = 1735516800000
    let dec30: i64 = 1_735_516_800_000;
    let tasks = vec![make_task("t1", "Task", None)];
    let entries = vec![make_entry("e1", Some("t1"), dec30, Some(dec30 + HOUR))];
    let report = compute_time_report(&tasks, &entries, dec30 + HOUR, 0);
    assert_eq!(report.weekly_summaries.len(), 1);
    assert_eq!(report.weekly_summaries[0].year, 2025);
    assert_eq!(report.weekly_summaries[0].week, 1);
}

#[test]
fn local_offset_controls_iso_week_bucketing() {
    let tasks = vec![make_task("t1", "Task", None)];

    // 2024-12-29T20:00:00Z is Sunday 12:00 in UTC−8 (2024-W52), Monday 05:00
    // in UTC+9 (2025-W01), and still Sunday in UTC (2024-W52).
    let sunday_evening_utc: i64 = 1_735_502_400_000;
    let entries = vec![make_entry(
        "e1",
        Some("t1"),
        sunday_evening_utc,
        Some(sunday_evening_utc + HOUR),
    )];
    let now = sunday_evening_utc + HOUR;

    let pacific = compute_time_report(&tasks, &entries, now, -480);
    assert_eq!(pacific.weekly_summaries.len(), 1);
    assert_eq!(
        (pacific.weekly_summaries[0].year, pacific.weekly_summaries[0].week),
        (2024, 52)
    );

    let tokyo = compute_time_report(&tasks, &entries, now, 540);
    assert_eq!(tokyo.weekly_summaries.len(), 1);
    assert_eq!(
        (tokyo.weekly_summaries[0].year, tokyo.weekly_summaries[0].week),
        (2025, 1)
    );

    let utc = compute_time_report(&tasks, &entries, now, 0);
    assert_eq!(
        (utc.weekly_summaries[0].year, utc.weekly_summaries[0].week),
        (2024, 52)
    );

    // The real boundary case: Sunday 20:00 in UTC−8 is already Monday 04:00
    // UTC, so the same instant is 2024-W52 locally and 2025-W01 in UTC.
    let monday_utc: i64 = 1_735_531_200_000; // 2024-12-30T04:00:00Z
    let entries = vec![make_entry(
        "e1",
        Some("t1"),
        monday_utc,
        Some(monday_utc + HOUR),
    )];
    let now = monday_utc + HOUR;

    let pacific = compute_time_report(&tasks, &entries, now, -480);
    assert_eq!(
        (pacific.weekly_summaries[0].year, pacific.weekly_summaries[0].week),
        (2024, 52)
    );

    let utc = compute_time_report(&tasks, &entries, now, 0);
    assert_eq!(
        (utc.weekly_summaries[0].year, utc.weekly_summaries[0].week),
        (2025, 1)
    );
}
