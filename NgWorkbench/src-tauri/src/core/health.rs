//! Pure project health rules (Stage A, FULL-APP-PLAN §2.1: project health
//! rules — late/stalled/blocked/inactive). No I/O — unit testable.
//!
//! Rules (thresholds in days, both 1..=365):
//! - `late`: at least one open task (todo/in_progress) has `due_date < now`.
//! - `blocked`: at least one open task has an active dependency whose blocking
//!   task is not Done or Cancelled. Deleted dependencies, deleted/missing
//!   blocking tasks are ignored.
//! - `stalled`: open tasks exist and the newest task/time activity (task
//!   `created_at`/`updated_at`, time entry start/end) is older than
//!   `stalled_days`.
//! - `inactive`: open tasks exist and the newest activity of any kind (adds
//!   decision `created_at`/`updated_at`) is older than `inactive_days`.
//!
//! Derived status, worst first: `blocked`, `late`, `inactive`, `stalled`;
//! `complete` when the project has at least one task and no open tasks;
//! `on_track` otherwise. `flags` lists every rule that fired.

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::core::domain::{Decision, Task, TaskDependency, TaskStatus, TimeEntry};
use crate::error::{AppError, AppResult, ErrorKind};

/// Milliseconds in one civil day.
pub const MS_PER_DAY: i64 = 86_400_000;
/// Default age (days) after which open work counts as stalled.
pub const DEFAULT_STALLED_DAYS: i64 = 7;
/// Default age (days) after which a project counts as inactive.
pub const DEFAULT_INACTIVE_DAYS: i64 = 14;
/// Smallest accepted threshold in days.
pub const MIN_THRESHOLD_DAYS: i64 = 1;
/// Largest accepted threshold in days.
pub const MAX_THRESHOLD_DAYS: i64 = 365;

/// A health rule that fired for a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthFlag {
    Late,
    Blocked,
    Stalled,
    Inactive,
}

/// Overall project health derived from the flags and task counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    OnTrack,
    Complete,
    Stalled,
    Inactive,
    Late,
    Blocked,
}

/// Day thresholds for the `stalled` and `inactive` rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthThresholds {
    pub stalled_days: i64,
    pub inactive_days: i64,
}

impl Default for HealthThresholds {
    fn default() -> Self {
        Self {
            stalled_days: DEFAULT_STALLED_DAYS,
            inactive_days: DEFAULT_INACTIVE_DAYS,
        }
    }
}

impl HealthThresholds {
    /// Build thresholds after checking both values are whole days in 1..=365.
    pub fn new(stalled_days: i64, inactive_days: i64) -> AppResult<Self> {
        let value = Self {
            stalled_days,
            inactive_days,
        };
        value.validate()?;
        Ok(value)
    }
    pub fn validate(&self) -> AppResult<()> {
        for (name, days) in [
            ("stalled_days", self.stalled_days),
            ("inactive_days", self.inactive_days),
        ] {
            if !(MIN_THRESHOLD_DAYS..=MAX_THRESHOLD_DAYS).contains(&days) {
                return Err(AppError::new(
                    ErrorKind::Validation,
                    format!(
                        "{name} must be between {MIN_THRESHOLD_DAYS} and {MAX_THRESHOLD_DAYS}"
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Health evaluation for one project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectHealth {
    pub project_id: String,
    pub status: HealthStatus,
    pub flags: Vec<HealthFlag>,
    pub open_tasks: i64,
    pub done_tasks: i64,
    pub cancelled_tasks: i64,
    pub overdue_tasks: i64,
    pub blocked_tasks: i64,
    pub last_activity_ms: Option<i64>,
    pub days_since_activity: Option<i64>,
    pub stalled_days: i64,
    pub inactive_days: i64,
}

fn is_closed(status: TaskStatus) -> bool {
    matches!(status, TaskStatus::Done | TaskStatus::Cancelled)
}

/// Evaluate the health rules for one project from its records.
///
/// `tasks` are the project's live tasks, `deps` the active dependencies of
/// those tasks, `entries` the project's time entries, and `decisions` the
/// project's decisions. `now_ms` is the clock used for overdue checks and
/// activity age.
pub fn evaluate_project_health(
    project_id: &str,
    tasks: &[Task],
    deps: &[TaskDependency],
    entries: &[TimeEntry],
    decisions: &[Decision],
    now_ms: i64,
    thresholds: &HealthThresholds,
) -> ProjectHealth {
    let total = tasks.len() as i64;
    let open_tasks = tasks.iter().filter(|t| !is_closed(t.status)).count() as i64;
    let done_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Done)
        .count() as i64;
    let cancelled_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Cancelled)
        .count() as i64;

    // Overdue and blocked open tasks. A blocking task must be one of this
    // project's live tasks; anything else (deleted or missing) is ignored.
    let by_id: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let mut overdue_tasks = 0i64;
    let mut blocked_ids: HashSet<&str> = HashSet::new();
    for task in tasks {
        if is_closed(task.status) {
            continue;
        }
        if let Some(due) = task.due_date {
            if due < now_ms {
                overdue_tasks += 1;
            }
        }
        let has_open_dependency = deps.iter().any(|dep| {
            dep.deleted_at.is_none()
                && dep.task_id == task.id
                && by_id
                    .get(dep.depends_on_task_id.as_str())
                    .is_some_and(|blocker| !is_closed(blocker.status))
        });
        if has_open_dependency {
            blocked_ids.insert(task.id.as_str());
        }
    }
    let blocked_tasks = blocked_ids.len() as i64;

    // Newest task/time activity, and newest activity of any kind.
    let mut task_activity: Option<i64> = None;
    let bump = |slot: &mut Option<i64>, value: i64| {
        *slot = Some(slot.map_or(value, |current| current.max(value)));
    };
    for task in tasks {
        bump(&mut task_activity, task.created_at);
        bump(&mut task_activity, task.updated_at);
    }
    for entry in entries {
        bump(&mut task_activity, entry.start_ts);
        if let Some(end) = entry.end_ts {
            bump(&mut task_activity, end);
        }
    }
    let mut all_activity = task_activity;
    for decision in decisions {
        bump(&mut all_activity, decision.created_at);
        bump(&mut all_activity, decision.updated_at);
    }

    let mut flags = Vec::new();
    if overdue_tasks > 0 {
        flags.push(HealthFlag::Late);
    }
    if blocked_tasks > 0 {
        flags.push(HealthFlag::Blocked);
    }
    if open_tasks > 0 {
        if let Some(last) = task_activity {
            if now_ms - last > thresholds.stalled_days * MS_PER_DAY {
                flags.push(HealthFlag::Stalled);
            }
        }
        if let Some(last) = all_activity {
            if now_ms - last > thresholds.inactive_days * MS_PER_DAY {
                flags.push(HealthFlag::Inactive);
            }
        }
    }

    let status = if open_tasks == 0 && total > 0 {
        HealthStatus::Complete
    } else if blocked_tasks > 0 {
        HealthStatus::Blocked
    } else if overdue_tasks > 0 {
        HealthStatus::Late
    } else if flags.contains(&HealthFlag::Inactive) {
        HealthStatus::Inactive
    } else if flags.contains(&HealthFlag::Stalled) {
        HealthStatus::Stalled
    } else {
        HealthStatus::OnTrack
    };

    let days_since_activity = all_activity.map(|ms| (now_ms - ms).max(0) / MS_PER_DAY);

    ProjectHealth {
        project_id: project_id.to_string(),
        status,
        flags,
        open_tasks,
        done_tasks,
        cancelled_tasks,
        overdue_tasks,
        blocked_tasks,
        last_activity_ms: all_activity,
        days_since_activity,
        stalled_days: thresholds.stalled_days,
        inactive_days: thresholds.inactive_days,
    }
}
