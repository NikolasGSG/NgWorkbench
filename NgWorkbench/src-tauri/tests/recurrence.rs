//! Pure recurring-task rule tests (Stage A). No I/O — unit testable.

use ngworkbench_lib::core::civil::{days_from_civil, MS_PER_DAY};
use ngworkbench_lib::core::domain::{Priority, RecurrenceFreq, Task, TaskStatus};
use ngworkbench_lib::core::recurrence::{next_due_date, shift_period, spawn_occurrence};
use ngworkbench_lib::error::ErrorKind;

const HOUR: i64 = 3_600_000;

/// UTC timestamp for a civil date and hour.
fn at(year: i32, month: u32, day: u32, hour: u32) -> i64 {
    days_from_civil(year, month, day) * MS_PER_DAY + i64::from(hour) * HOUR
}

fn recurring(freq: RecurrenceFreq, interval: i64, due: Option<i64>) -> Task {
    let mut t = Task::new("proj-1", "Recurring task").unwrap();
    t.recurrence_freq = Some(freq);
    t.recurrence_interval = interval;
    t.due_date = due;
    t
}

#[test]
fn daily_interval_shifts_due_date_by_whole_days() {
    let due = at(2025, 3, 10, 9);
    let now = at(2025, 3, 10, 8);
    let daily = recurring(RecurrenceFreq::Daily, 1, Some(due));
    assert_eq!(next_due_date(&daily, now), Some(at(2025, 3, 11, 9)));

    let every_three = recurring(RecurrenceFreq::Daily, 3, Some(due));
    assert_eq!(next_due_date(&every_three, now), Some(at(2025, 3, 13, 9)));
}

#[test]
fn weekly_interval_shifts_by_whole_weeks() {
    let due = at(2025, 3, 10, 9); // Monday
    let now = at(2025, 3, 10, 8);
    let weekly = recurring(RecurrenceFreq::Weekly, 1, Some(due));
    assert_eq!(next_due_date(&weekly, now), Some(at(2025, 3, 17, 9)));

    let biweekly = recurring(RecurrenceFreq::Weekly, 2, Some(due));
    assert_eq!(next_due_date(&biweekly, now), Some(at(2025, 3, 24, 9)));
}

#[test]
fn monthly_clamps_to_the_last_day_of_the_target_month() {
    // 2024 is a leap year: 31 Jan + 1 month → 29 Feb.
    let jan31_leap = at(2024, 1, 31, 9);
    let task = recurring(RecurrenceFreq::Monthly, 1, Some(jan31_leap));
    assert_eq!(
        next_due_date(&task, at(2024, 1, 31, 8)),
        Some(at(2024, 2, 29, 9))
    );

    // 2025 is not a leap year: 31 Jan + 1 month → 28 Feb.
    let jan31 = at(2025, 1, 31, 9);
    let task = recurring(RecurrenceFreq::Monthly, 1, Some(jan31));
    assert_eq!(
        next_due_date(&task, at(2025, 1, 31, 8)),
        Some(at(2025, 2, 28, 9))
    );

    // 31 Mar + 1 month → 30 Apr.
    let mar31 = at(2025, 3, 31, 9);
    let task = recurring(RecurrenceFreq::Monthly, 1, Some(mar31));
    assert_eq!(
        next_due_date(&task, at(2025, 3, 31, 8)),
        Some(at(2025, 4, 30, 9))
    );
}

#[test]
fn monthly_interval_crosses_the_year_boundary_and_keeps_time_of_day() {
    let nov30 = at(2024, 11, 30, 15);
    let task = recurring(RecurrenceFreq::Monthly, 3, Some(nov30));
    assert_eq!(
        next_due_date(&task, at(2024, 11, 30, 14)),
        Some(at(2025, 2, 28, 15))
    );

    let dec15 = at(2025, 12, 15, 23);
    let task = recurring(RecurrenceFreq::Monthly, 1, Some(dec15));
    assert_eq!(
        next_due_date(&task, at(2025, 12, 15, 22)),
        Some(at(2026, 1, 15, 23))
    );
}

#[test]
fn overdue_daily_advances_to_the_first_occurrence_after_now() {
    // Due 1 Mar 09:00, completed 10 Mar 12:00: 10 Mar 09:00 has passed, so the
    // next occurrence is 11 Mar 09:00.
    let task = recurring(RecurrenceFreq::Daily, 1, Some(at(2025, 3, 1, 9)));
    let now = at(2025, 3, 10, 12);
    assert_eq!(next_due_date(&task, now), Some(at(2025, 3, 11, 9)));

    // An occurrence exactly at "now" is not in the future: advance once more.
    let task = recurring(RecurrenceFreq::Daily, 2, Some(at(2025, 3, 8, 12)));
    assert_eq!(next_due_date(&task, now), Some(at(2025, 3, 12, 12)));
}

#[test]
fn overdue_monthly_advances_across_months() {
    // Due 31 Jan 2025, completed 1 Apr 2025: 28 Feb, 28 Mar have passed;
    // the next occurrence is 28 Apr 2025 09:00.
    let task = recurring(RecurrenceFreq::Monthly, 1, Some(at(2025, 1, 31, 9)));
    let now = at(2025, 4, 1, 0);
    assert_eq!(next_due_date(&task, now), Some(at(2025, 4, 28, 9)));
}

#[test]
fn no_due_date_uses_now_plus_one_period() {
    let now = at(2025, 5, 5, 10);
    let daily = recurring(RecurrenceFreq::Daily, 1, None);
    assert_eq!(next_due_date(&daily, now), Some(at(2025, 5, 6, 10)));

    let biweekly = recurring(RecurrenceFreq::Weekly, 2, None);
    assert_eq!(next_due_date(&biweekly, now), Some(at(2025, 5, 19, 10)));

    let monthly = recurring(RecurrenceFreq::Monthly, 1, None);
    let jan31 = at(2025, 1, 31, 10);
    assert_eq!(next_due_date(&monthly, jan31), Some(at(2025, 2, 28, 10)));
}

#[test]
fn until_is_inclusive_and_stops_later_occurrences() {
    let due = at(2025, 3, 10, 9);
    let now = at(2025, 3, 10, 8);
    let mut task = recurring(RecurrenceFreq::Daily, 1, Some(due));
    let next = at(2025, 3, 11, 9);

    task.recurrence_until = Some(next - 1);
    assert_eq!(next_due_date(&task, now), None);

    task.recurrence_until = Some(next);
    assert_eq!(next_due_date(&task, now), Some(next));
}

#[test]
fn tasks_without_a_rule_never_spawn() {
    let mut task = Task::new("proj-1", "Plain task").unwrap();
    task.due_date = Some(at(2025, 3, 10, 9));
    assert_eq!(next_due_date(&task, at(2025, 3, 10, 8)), None);
    assert!(spawn_occurrence(&task, at(2025, 3, 10, 8)).is_none());
}

#[test]
fn spawn_occurrence_copies_fields_and_resets_status() {
    let due = at(2025, 3, 10, 9);
    let mut task = recurring(RecurrenceFreq::Weekly, 2, Some(due));
    task.title = "Weekly review".to_string();
    task.status = TaskStatus::Done;
    task.priority = Priority::High;
    task.estimate_minutes = Some(45);
    task.parent_task_id = Some("parent-1".to_string());
    task.start_date = Some(at(2025, 3, 8, 9));
    task.recurrence_until = Some(at(2025, 12, 31, 0));
    task.position = 2048;
    task.revision = 3;

    let now = at(2025, 3, 10, 10);
    let next = spawn_occurrence(&task, now).unwrap();
    assert_ne!(next.id, task.id);
    assert_eq!(next.project_id, task.project_id);
    assert_eq!(next.title, "Weekly review");
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.priority, Priority::High);
    assert_eq!(next.estimate_minutes, Some(45));
    assert_eq!(next.parent_task_id.as_deref(), Some("parent-1"));
    assert_eq!(next.recurrence_freq, Some(RecurrenceFreq::Weekly));
    assert_eq!(next.recurrence_interval, 2);
    assert_eq!(next.recurrence_until, task.recurrence_until);
    assert_eq!(next.due_date, Some(at(2025, 3, 24, 9)));
    // Start date shifts by the same 14 days as the due date.
    assert_eq!(next.start_date, Some(at(2025, 3, 22, 9)));
    assert_eq!(next.position, 0);
    assert_eq!(next.created_at, now);
    assert_eq!(next.updated_at, now);
    assert_eq!(next.revision, 0);
    assert!(next.deleted_at.is_none());
}

#[test]
fn spawn_occurrence_without_due_date_clears_start_date() {
    let mut task = recurring(RecurrenceFreq::Daily, 1, None);
    task.start_date = Some(at(2025, 3, 1, 9));
    let now = at(2025, 3, 10, 12);
    let next = spawn_occurrence(&task, now).unwrap();
    assert_eq!(next.due_date, Some(at(2025, 3, 11, 12)));
    assert_eq!(next.start_date, None);
}

#[test]
fn shift_period_treats_non_positive_interval_as_one() {
    let due = at(2025, 3, 10, 9);
    assert_eq!(
        shift_period(due, RecurrenceFreq::Daily, 0),
        at(2025, 3, 11, 9)
    );
    assert_eq!(
        shift_period(due, RecurrenceFreq::Weekly, -5),
        at(2025, 3, 17, 9)
    );
}

#[test]
fn validation_rejects_bad_recurrence_fields() {
    let mut zero_interval = recurring(RecurrenceFreq::Daily, 0, None);
    assert_eq!(zero_interval.validate().unwrap_err().kind, ErrorKind::Validation);
    zero_interval.recurrence_interval = 1;
    assert!(zero_interval.validate().is_ok());

    let mut too_long = recurring(RecurrenceFreq::Daily, 366, None);
    assert_eq!(too_long.validate().unwrap_err().kind, ErrorKind::Validation);
    too_long.recurrence_interval = 1;

    let mut interval_without_freq = Task::new("proj-1", "Plain").unwrap();
    interval_without_freq.recurrence_interval = 2;
    assert_eq!(
        interval_without_freq.validate().unwrap_err().kind,
        ErrorKind::Validation
    );
    interval_without_freq.recurrence_interval = 1;

    let mut until_without_freq = Task::new("proj-1", "Plain").unwrap();
    until_without_freq.recurrence_until = Some(at(2025, 12, 31, 0));
    assert_eq!(
        until_without_freq.validate().unwrap_err().kind,
        ErrorKind::Validation
    );

    let mut with_freq = recurring(RecurrenceFreq::Monthly, 12, None);
    with_freq.recurrence_until = Some(at(2026, 12, 31, 0));
    assert!(with_freq.validate().is_ok());
}

#[test]
fn recurrence_freq_parses_and_formats() {
    for (freq, text) in [
        (RecurrenceFreq::Daily, "daily"),
        (RecurrenceFreq::Weekly, "weekly"),
        (RecurrenceFreq::Monthly, "monthly"),
    ] {
        assert_eq!(freq.as_str(), text);
        assert_eq!(RecurrenceFreq::parse(text).unwrap(), freq);
    }
    let err = RecurrenceFreq::parse("yearly").unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}
