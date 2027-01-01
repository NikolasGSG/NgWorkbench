//! Pure time-report aggregation (Stage A). No I/O — unit testable.
//! Computes per-task estimates vs actuals, variance, and weekly breakdowns
//! from time entries and task estimates.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::core::civil::{civil_from_days, day_of_year, MS_PER_DAY};
use crate::core::domain::{Task, TaskStatus, TimeEntry};

/// Accepted range for the local UTC offset: ±14 hours, in minutes east of UTC.
pub const MAX_TZ_OFFSET_MINUTES: i64 = 14 * 60;

const MS_PER_MINUTE: i64 = 60_000;

/// Per-task estimate vs actual row.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TaskTimeRow {
    pub task_id: String,
    pub title: String,
    pub status: TaskStatus,
    pub estimate_minutes: Option<i64>,
    pub actual_minutes: i64,
    pub variance_minutes: Option<i64>,
    pub entry_count: usize,
}

/// Weekly time summary (ISO week: year + week number).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeeklySummary {
    pub year: i32,
    pub week: u32,
    pub total_minutes: i64,
    pub entry_count: usize,
}

/// Full time report for a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeReport {
    pub task_rows: Vec<TaskTimeRow>,
    pub weekly_summaries: Vec<WeeklySummary>,
    pub total_estimate_minutes: Option<i64>,
    pub total_actual_minutes: i64,
    pub total_variance_minutes: Option<i64>,
    pub unassigned_minutes: i64,
}

/// Duration of a time entry in milliseconds (a running entry counts up to
/// `now_ms`; a negative span counts as zero).
fn entry_duration_ms(entry: &TimeEntry, now_ms: i64) -> i64 {
    let end = entry.end_ts.unwrap_or(now_ms);
    (end - entry.start_ts).max(0)
}

/// ISO week (year, week) of a unix-ms timestamp in the local calendar given by
/// `tz_offset_minutes` (minutes east of UTC). Uses the ISO 8601 definition:
/// week 1 contains the first Thursday of the year, and the ISO year is the
/// year of that Thursday.
fn iso_week(timestamp_ms: i64, tz_offset_minutes: i64) -> (i32, u32) {
    let local_ms = timestamp_ms + tz_offset_minutes * MS_PER_MINUTE;
    let days_since_epoch = local_ms.div_euclid(MS_PER_DAY);
    // Day of week: 0=Monday .. 6=Sunday (1970-01-01 was a Thursday).
    let dow = (days_since_epoch.rem_euclid(7) + 3) % 7;
    // The Thursday of the same week determines the ISO year.
    let thursday = days_since_epoch + (3 - dow);
    let (year, month, day) = civil_from_days(thursday);
    // ISO week = which 7-day block starting Jan 1 holds the Thursday, shifted
    // by the weekday of Jan 1. With the Thursday's day-of-year this is
    // floor((doy - 1) / 7) + 1 because week 1 always holds Jan 4.
    let week = (day_of_year(year, month, day) - 1) / 7 + 1;
    (year, week)
}

/// Compute the full time report for a project's tasks and time entries.
///
/// `tz_offset_minutes` is the local UTC offset in minutes east of UTC (UTC−8
/// is `-480`); weekly summaries use the ISO week of each entry's local start
/// day under that offset.
///
/// An entry whose `task_id` is `None`, or not among `tasks`, is unassigned:
/// it appears in weekly summaries but not in task rows or the actual total.
/// Durations are summed in milliseconds and converted to whole minutes
/// (rounded down) once per task row, once per week, and once for the
/// unassigned bucket. `total_actual_minutes` is the sum of the task rows.
pub fn compute_time_report(
    tasks: &[Task],
    entries: &[TimeEntry],
    now_ms: i64,
    tz_offset_minutes: i64,
) -> TimeReport {
    let task_ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let mut actual_ms_by_task: HashMap<&str, i64> = HashMap::new();
    let mut count_by_task: HashMap<&str, usize> = HashMap::new();
    let mut unassigned_ms: i64 = 0;
    let mut weekly_map: HashMap<(i32, u32), (i64, usize)> = HashMap::new();

    for entry in entries {
        let ms = entry_duration_ms(entry, now_ms);
        match entry.task_id.as_deref() {
            Some(task_id) if task_ids.contains(task_id) => {
                *actual_ms_by_task.entry(task_id).or_insert(0) += ms;
                *count_by_task.entry(task_id).or_insert(0) += 1;
            }
            _ => unassigned_ms += ms,
        }
        let (year, week) = iso_week(entry.start_ts, tz_offset_minutes);
        let bucket = weekly_map.entry((year, week)).or_insert((0, 0));
        bucket.0 += ms;
        bucket.1 += 1;
    }

    // Build per-task rows
    let mut task_rows: Vec<TaskTimeRow> = Vec::with_capacity(tasks.len());
    let mut total_estimate: Option<i64> = None;
    let mut total_actual: i64 = 0;

    for task in tasks {
        let actual =
            actual_ms_by_task.get(task.id.as_str()).copied().unwrap_or(0) / MS_PER_MINUTE;
        let count = count_by_task.get(task.id.as_str()).copied().unwrap_or(0);
        let variance = task.estimate_minutes.map(|est| actual - est);

        if let Some(est) = task.estimate_minutes {
            total_estimate = Some(total_estimate.unwrap_or(0) + est);
        }
        total_actual += actual;

        task_rows.push(TaskTimeRow {
            task_id: task.id.clone(),
            title: task.title.clone(),
            status: task.status,
            estimate_minutes: task.estimate_minutes,
            actual_minutes: actual,
            variance_minutes: variance,
            entry_count: count,
        });
    }

    // Sort by actual minutes descending (most time spent first)
    task_rows.sort_by(|a, b| b.actual_minutes.cmp(&a.actual_minutes).then(a.title.cmp(&b.title)));

    // Weekly summaries (chronological)
    let mut weekly_summaries: Vec<WeeklySummary> = weekly_map
        .into_iter()
        .map(|((year, week), (ms, entry_count))| WeeklySummary {
            year,
            week,
            total_minutes: ms / MS_PER_MINUTE,
            entry_count,
        })
        .collect();
    weekly_summaries.sort_by(|a, b| a.year.cmp(&b.year).then(a.week.cmp(&b.week)));

    let total_variance = total_estimate.map(|est| total_actual - est);

    TimeReport {
        task_rows,
        weekly_summaries,
        total_estimate_minutes: total_estimate,
        total_actual_minutes: total_actual,
        total_variance_minutes: total_variance,
        unassigned_minutes: unassigned_ms / MS_PER_MINUTE,
    }
}
