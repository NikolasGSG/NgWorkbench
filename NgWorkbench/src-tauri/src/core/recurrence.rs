//! Pure recurring-task rules (Stage A). No I/O — unit testable.
//!
//! Rule model: a task may repeat daily, weekly, or monthly every `interval`
//! periods (1..=365), optionally until a last date (`recurrence_until`).
//! When a recurring task is marked Done, the next occurrence is the first
//! scheduled date strictly after "now": the task's due date shifted by whole
//! periods until it lands in the future, or now + one period when the task has
//! no due date. If that date is after `recurrence_until`, no occurrence is
//! created. Day and week shifts add whole 24-hour days (UTC-anchored); month
//! shifts keep the time of day and clamp to the last day of the target month
//! (31 Jan + 1 month → 28/29 Feb).

use crate::core::civil::{civil_from_days, days_from_civil, days_in_month, MS_PER_DAY};
use crate::core::domain::{RecurrenceFreq, Task, TaskStatus};

/// Upper bound on period steps when advancing an overdue occurrence
/// (100 000 daily steps is about 274 years).
const MAX_ADVANCE_STEPS: u32 = 100_000;

/// Shift `date_ms` forward by one recurrence period.
pub fn shift_period(date_ms: i64, freq: RecurrenceFreq, interval: i64) -> i64 {
    let interval = interval.max(1);
    match freq {
        RecurrenceFreq::Daily => date_ms + interval * MS_PER_DAY,
        RecurrenceFreq::Weekly => date_ms + interval * 7 * MS_PER_DAY,
        RecurrenceFreq::Monthly => {
            let days = date_ms.div_euclid(MS_PER_DAY);
            let time_of_day = date_ms.rem_euclid(MS_PER_DAY);
            let (year, month, day) = civil_from_days(days);
            let total = i64::from(year) * 12 + i64::from(month - 1) + interval;
            let new_year = total.div_euclid(12) as i32;
            let new_month = (total.rem_euclid(12) + 1) as u32;
            let new_day = day.min(days_in_month(new_year, new_month));
            days_from_civil(new_year, new_month, new_day) * MS_PER_DAY + time_of_day
        }
    }
}

/// The next occurrence date strictly after `now_ms`, or `None` when the task
/// is not recurring, the next date falls after `recurrence_until`, or the
/// advancement guard is exhausted.
pub fn next_due_date(task: &Task, now_ms: i64) -> Option<i64> {
    let freq = task.recurrence_freq?;
    let interval = task.recurrence_interval.max(1);
    let mut next = shift_period(task.due_date.unwrap_or(now_ms), freq, interval);
    let mut steps = 0u32;
    while next <= now_ms {
        if steps >= MAX_ADVANCE_STEPS {
            return None;
        }
        next = shift_period(next, freq, interval);
        steps += 1;
    }
    if let Some(until) = task.recurrence_until {
        if next > until {
            return None;
        }
    }
    Some(next)
}

/// Build the next occurrence for a completed recurring task: same project,
/// title, priority, estimate, parent and repeat rule; status To do; due date
/// from [`next_due_date`]; start date shifted by the same amount as the due
/// date. Returns `None` when there is no next occurrence. `position` is left
/// at 0 for the caller to assign; created/updated timestamps are `now_ms`.
pub fn spawn_occurrence(task: &Task, now_ms: i64) -> Option<Task> {
    let next_due = next_due_date(task, now_ms)?;
    let mut next = Task::new(&task.project_id, &task.title).ok()?;
    next.parent_task_id = task.parent_task_id.clone();
    next.status = TaskStatus::Todo;
    next.priority = task.priority;
    next.estimate_minutes = task.estimate_minutes;
    next.recurrence_freq = task.recurrence_freq;
    next.recurrence_interval = task.recurrence_interval;
    next.recurrence_until = task.recurrence_until;
    next.due_date = Some(next_due);
    if let Some(due) = task.due_date {
        let delta = next_due - due;
        next.start_date = task.start_date.map(|s| s + delta);
    }
    next.created_at = now_ms;
    next.updated_at = now_ms;
    next.validate().ok()?;
    Some(next)
}
