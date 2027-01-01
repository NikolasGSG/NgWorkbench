//! Time-tracking service (Stage A): starts timers and logs manual time
//! entries with project-scope validation, and builds project time reports.
//! Commands call these; they call repositories and the pure `reports` module.

use rusqlite::Connection;

use crate::core::domain::{Project, TimeEntry};
use crate::core::reports::{compute_time_report, TimeReport, MAX_TZ_OFFSET_MINUTES};
use crate::core::repositories;
use crate::error::{AppError, AppResult, ErrorKind};

/// Longest accepted manual time entry (24 hours), in milliseconds.
pub const MAX_MANUAL_ENTRY_MS: i64 = 24 * 60 * 60 * 1000;

fn require_project(conn: &Connection, id: &str) -> AppResult<Project> {
    repositories::get_project(conn, id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))
}

/// The optional task must exist, must not be deleted, and must belong to the
/// same project; a task from another project is rejected with `Validation`.
fn require_project_task(
    conn: &Connection,
    project_id: &str,
    task_id: Option<&str>,
) -> AppResult<()> {
    let Some(tid) = task_id else {
        return Ok(());
    };
    let task = repositories::get_task(conn, tid)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    if task.project_id != project_id {
        return Err(AppError::new(
            ErrorKind::Validation,
            "task does not belong to this project",
        ));
    }
    Ok(())
}

/// Start a timer for `project_id`, optionally on one of its tasks.
///
/// The task must exist, must not be deleted, and must belong to the same
/// project; a task from another project is rejected with `Validation` and no
/// entry is written.
pub fn create_time_entry(
    conn: &Connection,
    project_id: &str,
    task_id: Option<String>,
    comment: &str,
) -> AppResult<TimeEntry> {
    require_project(conn, project_id)?;
    require_project_task(conn, project_id, task_id.as_deref())?;
    let entry = TimeEntry::start(project_id, task_id, comment)?;
    repositories::create_time_entry(conn, &entry)?;
    Ok(entry)
}

/// Log a completed time entry without a timer (manual entry, Stage A).
///
/// `end_ts` must be after `start_ts`, no later than the clock `now_ms`, and at
/// most 24 hours after `start_ts`. Project and task scope follow the same
/// rules as timers. The stored entry keeps `created_at`/`updated_at` = `now_ms`.
pub fn log_time_entry(
    conn: &Connection,
    project_id: &str,
    task_id: Option<String>,
    start_ts: i64,
    end_ts: i64,
    comment: &str,
    now_ms: i64,
) -> AppResult<TimeEntry> {
    require_project(conn, project_id)?;
    require_project_task(conn, project_id, task_id.as_deref())?;
    if end_ts <= start_ts {
        return Err(AppError::new(
            ErrorKind::Validation,
            "end time must be after start time",
        ));
    }
    if end_ts > now_ms {
        return Err(AppError::new(
            ErrorKind::Validation,
            "a manual time entry cannot end in the future",
        ));
    }
    if end_ts - start_ts > MAX_MANUAL_ENTRY_MS {
        return Err(AppError::new(
            ErrorKind::Validation,
            "a manual time entry must be 24 hours or less",
        ));
    }
    let mut entry = TimeEntry::start(project_id, task_id, comment)?;
    entry.start_ts = start_ts;
    entry.end_ts = Some(end_ts);
    entry.created_at = now_ms;
    entry.updated_at = now_ms;
    entry.validate()?;
    repositories::create_time_entry(conn, &entry)?;
    Ok(entry)
}

/// Build the project's time report. `tz_offset_minutes` is the local UTC
/// offset in minutes east of UTC and must be within ±14 hours; weekly
/// summaries are bucketed by local ISO week. `now_ms` is the clock used for
/// running timers (the command passes the system clock; tests pin it).
pub fn get_time_report(
    conn: &Connection,
    project_id: &str,
    tz_offset_minutes: i64,
    now_ms: i64,
) -> AppResult<TimeReport> {
    if !(-MAX_TZ_OFFSET_MINUTES..=MAX_TZ_OFFSET_MINUTES).contains(&tz_offset_minutes) {
        return Err(AppError::new(
            ErrorKind::Validation,
            format!(
                "tz_offset_minutes must be between -{MAX_TZ_OFFSET_MINUTES} and {MAX_TZ_OFFSET_MINUTES}"
            ),
        ));
    }
    require_project(conn, project_id)?;
    let tasks = repositories::list_tasks(conn, project_id)?;
    let entries = repositories::list_time_entries(conn, project_id)?;
    Ok(compute_time_report(
        &tasks,
        &entries,
        now_ms,
        tz_offset_minutes,
    ))
}
