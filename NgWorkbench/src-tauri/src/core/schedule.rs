//! Pure critical-path scheduling analysis (Stage A). No I/O — unit testable.
//! Computes earliest/latest start/finish, float/slack, and the critical path
//! through a task dependency graph. Also provides schedule impact preview
//! for downstream tasks when a task's due date shifts.

use std::collections::{HashMap, HashSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::core::domain::{Task, TaskDependency, TaskStatus};
use crate::error::{AppError, AppResult, ErrorKind};

/// Default task duration in milliseconds when no estimate is set (1 day).
const DEFAULT_DURATION_MS: i64 = 24 * 60 * 60 * 1000;

/// A task with computed scheduling fields for critical path analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduledTask {
    pub task_id: String,
    pub title: String,
    pub status: TaskStatus,
    pub duration_ms: i64,
    pub earliest_start: i64,
    pub earliest_finish: i64,
    pub latest_start: i64,
    pub latest_finish: i64,
    pub float_ms: i64,
    pub is_critical: bool,
}

/// Result of critical path analysis for a project.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CriticalPathResult {
    pub tasks: Vec<ScheduledTask>,
    pub critical_path_ids: Vec<String>,
    pub total_duration_ms: i64,
    pub has_cycle: bool,
}

/// A downstream task affected by a schedule shift.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImpactedTask {
    pub task_id: String,
    pub title: String,
    pub original_due_date: Option<i64>,
    pub shifted_due_date: Option<i64>,
    pub shift_ms: i64,
    pub depth: usize,
}

/// Result of schedule impact preview.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScheduleImpactResult {
    pub source_task_id: String,
    pub shift_ms: i64,
    pub impacted_tasks: Vec<ImpactedTask>,
}

/// Build adjacency lists from tasks and dependencies.
/// Returns (successors, predecessors) maps: task_id -> list of task_ids.
fn build_graph(
    tasks: &[Task],
    deps: &[TaskDependency],
) -> (HashMap<String, Vec<String>>, HashMap<String, Vec<String>>) {
    let task_ids: HashSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let mut successors: HashMap<String, Vec<String>> = HashMap::new();
    let mut predecessors: HashMap<String, Vec<String>> = HashMap::new();

    for task in tasks {
        successors.entry(task.id.clone()).or_default();
        predecessors.entry(task.id.clone()).or_default();
    }

    for dep in deps {
        // Only include dependencies where both tasks exist and are not deleted
        if !task_ids.contains(dep.task_id.as_str())
            || !task_ids.contains(dep.depends_on_task_id.as_str())
        {
            continue;
        }
        // dep.task_id depends on dep.depends_on_task_id
        // so depends_on_task_id -> task_id is the forward edge
        successors
            .entry(dep.depends_on_task_id.clone())
            .or_default()
            .push(dep.task_id.clone());
        predecessors
            .entry(dep.task_id.clone())
            .or_default()
            .push(dep.depends_on_task_id.clone());
    }

    (successors, predecessors)
}

/// Topological sort using Kahn's algorithm. Returns None if a cycle exists.
fn topological_sort(
    task_ids: &[String],
    successors: &HashMap<String, Vec<String>>,
    predecessors: &HashMap<String, Vec<String>>,
) -> Option<Vec<String>> {
    let mut in_degree: HashMap<String, usize> = HashMap::new();
    for id in task_ids {
        in_degree.insert(id.clone(), predecessors.get(id).map(|p| p.len()).unwrap_or(0));
    }

    let mut queue: VecDeque<String> = task_ids
        .iter()
        .filter(|id| in_degree.get(*id).copied().unwrap_or(0) == 0)
        .cloned()
        .collect();

    let mut order = Vec::new();
    while let Some(id) = queue.pop_front() {
        order.push(id.clone());
        if let Some(succs) = successors.get(&id) {
            for succ in succs {
                if let Some(deg) = in_degree.get_mut(succ) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        queue.push_back(succ.clone());
                    }
                }
            }
        }
    }

    if order.len() == task_ids.len() {
        Some(order)
    } else {
        None // cycle detected
    }
}

/// Get task duration in ms from estimate_minutes, or default.
fn task_duration(task: &Task) -> i64 {
    task.estimate_minutes
        .map(|m| m * 60 * 1000)
        .unwrap_or(DEFAULT_DURATION_MS)
}

/// Compute critical path for a set of tasks and their dependencies.
/// Tasks that are Done or Cancelled are treated as having zero remaining duration.
pub fn compute_critical_path(
    tasks: &[Task],
    deps: &[TaskDependency],
    project_start_ms: i64,
) -> AppResult<CriticalPathResult> {
    if tasks.is_empty() {
        return Ok(CriticalPathResult {
            tasks: Vec::new(),
            critical_path_ids: Vec::new(),
            total_duration_ms: 0,
            has_cycle: false,
        });
    }

    let task_map: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();
    let task_ids: Vec<String> = tasks.iter().map(|t| t.id.clone()).collect();
    let (successors, predecessors) = build_graph(tasks, deps);

    let order = match topological_sort(&task_ids, &successors, &predecessors) {
        Some(o) => o,
        None => {
            return Ok(CriticalPathResult {
                tasks: Vec::new(),
                critical_path_ids: Vec::new(),
                total_duration_ms: 0,
                has_cycle: true,
            });
        }
    };

    // Forward pass: compute earliest start/finish
    let mut earliest_start: HashMap<String, i64> = HashMap::new();
    let mut earliest_finish: HashMap<String, i64> = HashMap::new();

    for id in &order {
        let task = task_map.get(id.as_str()).unwrap();
        let duration = if task.status == TaskStatus::Done || task.status == TaskStatus::Cancelled {
            0
        } else {
            task_duration(task)
        };

        let es = predecessors
            .get(id)
            .map(|preds| {
                preds
                    .iter()
                    .map(|p| earliest_finish.get(p).copied().unwrap_or(project_start_ms))
                    .max()
                    .unwrap_or(project_start_ms)
            })
            .unwrap_or(project_start_ms);

        earliest_start.insert(id.clone(), es);
        earliest_finish.insert(id.clone(), es + duration);
    }

    // Project end = max earliest finish
    let project_end = earliest_finish.values().copied().max().unwrap_or(project_start_ms);

    // Backward pass: compute latest start/finish
    let mut latest_finish: HashMap<String, i64> = HashMap::new();
    let mut latest_start: HashMap<String, i64> = HashMap::new();

    for id in order.iter().rev() {
        let task = task_map.get(id.as_str()).unwrap();
        let duration = if task.status == TaskStatus::Done || task.status == TaskStatus::Cancelled {
            0
        } else {
            task_duration(task)
        };

        let lf = successors
            .get(id)
            .map(|succs| {
                succs
                    .iter()
                    .map(|s| latest_start.get(s).copied().unwrap_or(project_end))
                    .min()
                    .unwrap_or(project_end)
            })
            .unwrap_or(project_end);

        latest_finish.insert(id.clone(), lf);
        latest_start.insert(id.clone(), lf - duration);
    }

    // Build scheduled tasks with float
    let mut scheduled: Vec<ScheduledTask> = Vec::new();
    let mut critical_ids: Vec<String> = Vec::new();

    for id in &order {
        let task = task_map.get(id.as_str()).unwrap();
        let duration = if task.status == TaskStatus::Done || task.status == TaskStatus::Cancelled {
            0
        } else {
            task_duration(task)
        };
        let es = earliest_start.get(id).copied().unwrap_or(project_start_ms);
        let ef = earliest_finish.get(id).copied().unwrap_or(project_start_ms);
        let ls = latest_start.get(id).copied().unwrap_or(project_start_ms);
        let lf = latest_finish.get(id).copied().unwrap_or(project_end);
        let float = ls - es;
        let is_critical = float == 0 && duration > 0;

        if is_critical {
            critical_ids.push(id.clone());
        }

        scheduled.push(ScheduledTask {
            task_id: id.clone(),
            title: task.title.clone(),
            status: task.status,
            duration_ms: duration,
            earliest_start: es,
            earliest_finish: ef,
            latest_start: ls,
            latest_finish: lf,
            float_ms: float,
            is_critical,
        });
    }

    Ok(CriticalPathResult {
        tasks: scheduled,
        critical_path_ids: critical_ids,
        total_duration_ms: project_end - project_start_ms,
        has_cycle: false,
    })
}

/// Preview the schedule impact of shifting a task's due date.
/// Finds all downstream tasks (transitive dependents) and computes how their
/// due dates would shift if the source task's due date changes.
pub fn preview_schedule_impact(
    tasks: &[Task],
    deps: &[TaskDependency],
    source_task_id: &str,
    new_due_date_ms: i64,
) -> AppResult<ScheduleImpactResult> {
    let task_map: HashMap<&str, &Task> = tasks.iter().map(|t| (t.id.as_str(), t)).collect();

    if !task_map.contains_key(source_task_id) {
        return Err(AppError::new(ErrorKind::NotFound, "source task not found"));
    }

    let source_task = task_map.get(source_task_id).unwrap();
    let original_due = source_task.due_date;

    // Compute shift: if no original due date, use earliest finish from critical path
    // For simplicity, shift is new_due - original_due (or 0 if no original)
    let shift_ms = match original_due {
        Some(orig) => new_due_date_ms - orig,
        None => 0, // no baseline to compare; downstream still listed with shift 0
    };

    let (successors, _) = build_graph(tasks, deps);

    // BFS to find all downstream tasks with depth
    let mut visited: HashSet<String> = HashSet::new();
    let mut queue: VecDeque<(String, usize)> = VecDeque::new();
    let mut impacted: Vec<ImpactedTask> = Vec::new();

    // Start from direct successors of source
    if let Some(succs) = successors.get(source_task_id) {
        for succ in succs {
            queue.push_back((succ.clone(), 1));
        }
    }
    visited.insert(source_task_id.to_string());

    while let Some((id, depth)) = queue.pop_front() {
        if visited.contains(&id) {
            continue;
        }
        visited.insert(id.clone());

        if let Some(task) = task_map.get(id.as_str()) {
            let shifted_due = task.due_date.map(|d| d + shift_ms);
            impacted.push(ImpactedTask {
                task_id: id.clone(),
                title: task.title.clone(),
                original_due_date: task.due_date,
                shifted_due_date: shifted_due,
                shift_ms,
                depth,
            });

            if let Some(succs) = successors.get(&id) {
                for succ in succs {
                    if !visited.contains(succ) {
                        queue.push_back((succ.clone(), depth + 1));
                    }
                }
            }
        }
    }

    // Sort by depth then title for stable output
    impacted.sort_by(|a, b| a.depth.cmp(&b.depth).then(a.title.cmp(&b.title)));

    Ok(ScheduleImpactResult {
        source_task_id: source_task_id.to_string(),
        shift_ms,
        impacted_tasks: impacted,
    })
}