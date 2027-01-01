//! Portfolio health service (Stage A): loads every live project with its
//! tasks, dependencies, time entries and decisions, and evaluates the pure
//! health rules from `health`.

use rusqlite::Connection;

use crate::core::health::{evaluate_project_health, HealthThresholds, ProjectHealth};
use crate::core::repositories;
use crate::error::AppResult;

/// Health for every live (not soft-deleted) project, in project list order.
/// `now_ms` is the clock used for overdue checks and activity age (the
/// command passes the system clock; tests pin it).
pub fn portfolio_health(
    conn: &Connection,
    thresholds: &HealthThresholds,
    now_ms: i64,
) -> AppResult<Vec<ProjectHealth>> {
    thresholds.validate()?;
    let projects = repositories::list_projects(conn)?;
    let mut out = Vec::with_capacity(projects.len());
    for project in &projects {
        let tasks = repositories::list_tasks(conn, &project.id)?;
        let deps = repositories::list_project_dependencies(conn, &project.id)?;
        let entries = repositories::list_time_entries(conn, &project.id)?;
        let decisions = repositories::list_decisions(conn, &project.id)?;
        out.push(evaluate_project_health(
            &project.id,
            &tasks,
            &deps,
            &entries,
            &decisions,
            now_ms,
            thresholds,
        ));
    }
    Ok(out)
}
