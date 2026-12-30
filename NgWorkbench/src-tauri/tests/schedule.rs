//! Pure critical-path scheduling tests (Stage A). No I/O — unit testable.

use ngworkbench_lib::core::domain::{Task, TaskDependency, TaskStatus};
use ngworkbench_lib::core::schedule::{compute_critical_path, preview_schedule_impact};
use ngworkbench_lib::error::ErrorKind;

const START: i64 = 1_700_000_000_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

fn make_task(id: &str, title: &str, estimate_minutes: Option<i64>) -> Task {
    let mut t = Task::new("proj-1", title).unwrap();
    t.id = id.to_string();
    t.estimate_minutes = estimate_minutes;
    t
}

fn make_dep(task_id: &str, depends_on: &str) -> TaskDependency {
    let mut d = TaskDependency::new(task_id, depends_on).unwrap();
    d.id = format!("dep-{}-{}", task_id, depends_on);
    d
}

#[test]
fn empty_tasks_returns_empty_result() {
    let result = compute_critical_path(&[], &[], START).unwrap();
    assert!(result.tasks.is_empty());
    assert!(result.critical_path_ids.is_empty());
    assert_eq!(result.total_duration_ms, 0);
    assert!(!result.has_cycle);
}

#[test]
fn single_task_no_deps_is_critical() {
    let tasks = vec![make_task("t1", "Task 1", Some(60))]; // 1 hour
    let result = compute_critical_path(&tasks, &[], START).unwrap();
    assert_eq!(result.tasks.len(), 1);
    assert!(result.tasks[0].is_critical);
    assert_eq!(result.tasks[0].duration_ms, 60 * 60 * 1000);
    assert_eq!(result.tasks[0].earliest_start, START);
    assert_eq!(result.tasks[0].float_ms, 0);
    assert_eq!(result.critical_path_ids, vec!["t1"]);
    assert_eq!(result.total_duration_ms, 60 * 60 * 1000);
}

#[test]
fn linear_chain_all_critical() {
    // t1 -> t2 -> t3 (each 1 day)
    let tasks = vec![
        make_task("t1", "First", Some(24 * 60)),
        make_task("t2", "Second", Some(24 * 60)),
        make_task("t3", "Third", Some(24 * 60)),
    ];
    let deps = vec![make_dep("t2", "t1"), make_dep("t3", "t2")];
    let result = compute_critical_path(&tasks, &deps, START).unwrap();

    assert!(!result.has_cycle);
    assert_eq!(result.total_duration_ms, 3 * DAY);
    assert_eq!(result.critical_path_ids.len(), 3);
    for st in &result.tasks {
        assert!(st.is_critical);
        assert_eq!(st.float_ms, 0);
    }
    // Check ordering: t1 starts at START, t2 at START+DAY, t3 at START+2*DAY
    let t1 = result.tasks.iter().find(|t| t.task_id == "t1").unwrap();
    let t2 = result.tasks.iter().find(|t| t.task_id == "t2").unwrap();
    let t3 = result.tasks.iter().find(|t| t.task_id == "t3").unwrap();
    assert_eq!(t1.earliest_start, START);
    assert_eq!(t2.earliest_start, START + DAY);
    assert_eq!(t3.earliest_start, START + 2 * DAY);
}

#[test]
fn parallel_paths_identifies_longest() {
    // t1 (1 day) -> t3 (1 day)
    // t2 (3 days) -> t3
    // Critical path: t2 -> t3 (4 days total)
    let tasks = vec![
        make_task("t1", "Short", Some(24 * 60)),
        make_task("t2", "Long", Some(3 * 24 * 60)),
        make_task("t3", "Final", Some(24 * 60)),
    ];
    let deps = vec![make_dep("t3", "t1"), make_dep("t3", "t2")];
    let result = compute_critical_path(&tasks, &deps, START).unwrap();

    assert_eq!(result.total_duration_ms, 4 * DAY);
    // t2 and t3 are critical; t1 has float
    let t1 = result.tasks.iter().find(|t| t.task_id == "t1").unwrap();
    let t2 = result.tasks.iter().find(|t| t.task_id == "t2").unwrap();
    let t3 = result.tasks.iter().find(|t| t.task_id == "t3").unwrap();
    assert!(!t1.is_critical);
    assert_eq!(t1.float_ms, 2 * DAY); // can start 2 days later without delaying project
    assert!(t2.is_critical);
    assert!(t3.is_critical);
    assert_eq!(result.critical_path_ids.len(), 2);
}

#[test]
fn done_tasks_have_zero_duration() {
    let mut t1 = make_task("t1", "Done task", Some(24 * 60));
    t1.status = TaskStatus::Done;
    let t2 = make_task("t2", "Active", Some(24 * 60));
    let deps = vec![make_dep("t2", "t1")];
    let result = compute_critical_path(&[t1, t2], &deps, START).unwrap();

    let st1 = result.tasks.iter().find(|t| t.task_id == "t1").unwrap();
    let st2 = result.tasks.iter().find(|t| t.task_id == "t2").unwrap();
    assert_eq!(st1.duration_ms, 0);
    assert_eq!(st2.duration_ms, DAY);
    assert_eq!(result.total_duration_ms, DAY);
    // t1 is not critical (zero duration), t2 is
    assert!(!st1.is_critical);
    assert!(st2.is_critical);
}

#[test]
fn cancelled_tasks_have_zero_duration() {
    let mut t1 = make_task("t1", "Cancelled", Some(24 * 60));
    t1.status = TaskStatus::Cancelled;
    let t2 = make_task("t2", "Active", Some(24 * 60));
    let deps = vec![make_dep("t2", "t1")];
    let result = compute_critical_path(&[t1, t2], &deps, START).unwrap();

    let st1 = result.tasks.iter().find(|t| t.task_id == "t1").unwrap();
    assert_eq!(st1.duration_ms, 0);
    assert_eq!(result.total_duration_ms, DAY);
}

#[test]
fn cycle_detection_returns_has_cycle() {
    // t1 -> t2 -> t1 (cycle)
    let tasks = vec![
        make_task("t1", "A", Some(60)),
        make_task("t2", "B", Some(60)),
    ];
    let deps = vec![make_dep("t2", "t1"), make_dep("t1", "t2")];
    let result = compute_critical_path(&tasks, &deps, START).unwrap();
    assert!(result.has_cycle);
    assert!(result.tasks.is_empty());
    assert!(result.critical_path_ids.is_empty());
}

#[test]
fn no_estimate_uses_default_duration() {
    let tasks = vec![make_task("t1", "No estimate", None)];
    let result = compute_critical_path(&tasks, &[], START).unwrap();
    assert_eq!(result.tasks[0].duration_ms, DAY);
}

#[test]
fn disconnected_tasks_all_critical_independently() {
    // Two independent tasks, each is its own critical path
    let tasks = vec![
        make_task("t1", "Independent A", Some(24 * 60)),
        make_task("t2", "Independent B", Some(24 * 60)),
    ];
    let result = compute_critical_path(&tasks, &[], START).unwrap();
    assert_eq!(result.total_duration_ms, DAY);
    // Both have zero float since they define the project end
    for st in &result.tasks {
        assert_eq!(st.float_ms, 0);
    }
}

#[test]
fn diamond_dependency_graph() {
    //     t1 (1d)
    //    /  \
    //  t2(2d) t3(1d)
    //    \  /
    //     t4 (1d)
    // Critical: t1 -> t2 -> t4 = 4 days
    let tasks = vec![
        make_task("t1", "Start", Some(24 * 60)),
        make_task("t2", "Left", Some(2 * 24 * 60)),
        make_task("t3", "Right", Some(24 * 60)),
        make_task("t4", "End", Some(24 * 60)),
    ];
    let deps = vec![
        make_dep("t2", "t1"),
        make_dep("t3", "t1"),
        make_dep("t4", "t2"),
        make_dep("t4", "t3"),
    ];
    let result = compute_critical_path(&tasks, &deps, START).unwrap();
    assert_eq!(result.total_duration_ms, 4 * DAY);
    let t3 = result.tasks.iter().find(|t| t.task_id == "t3").unwrap();
    assert!(!t3.is_critical);
    assert_eq!(t3.float_ms, DAY);
    assert_eq!(result.critical_path_ids.len(), 3); // t1, t2, t4
}

// ---------- Schedule impact preview ----------

#[test]
fn impact_no_downstream_returns_empty() {
    let tasks = vec![make_task("t1", "Source", Some(60))];
    let result = preview_schedule_impact(&tasks, &[], "t1", START + DAY).unwrap();
    assert!(result.impacted_tasks.is_empty());
    assert_eq!(result.source_task_id, "t1");
}

#[test]
fn impact_unknown_task_returns_not_found() {
    let tasks = vec![make_task("t1", "Source", Some(60))];
    let err = preview_schedule_impact(&tasks, &[], "no-such", START).unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
}

#[test]
fn impact_linear_chain_shifts_all_downstream() {
    let mut t1 = make_task("t1", "Source", Some(24 * 60));
    t1.due_date = Some(START + DAY);
    let mut t2 = make_task("t2", "Middle", Some(24 * 60));
    t2.due_date = Some(START + 2 * DAY);
    let mut t3 = make_task("t3", "End", Some(24 * 60));
    t3.due_date = Some(START + 3 * DAY);
    let deps = vec![make_dep("t2", "t1"), make_dep("t3", "t2")];

    // Shift t1 due date by +2 days
    let new_due = START + 3 * DAY;
    let result = preview_schedule_impact(&[t1, t2, t3], &deps, "t1", new_due).unwrap();

    assert_eq!(result.shift_ms, 2 * DAY);
    assert_eq!(result.impacted_tasks.len(), 2);
    // t2 at depth 1, t3 at depth 2
    let imp2 = result.impacted_tasks.iter().find(|t| t.task_id == "t2").unwrap();
    let imp3 = result.impacted_tasks.iter().find(|t| t.task_id == "t3").unwrap();
    assert_eq!(imp2.depth, 1);
    assert_eq!(imp3.depth, 2);
    assert_eq!(imp2.shift_ms, 2 * DAY);
    assert_eq!(imp2.shifted_due_date, Some(START + 4 * DAY));
    assert_eq!(imp3.shifted_due_date, Some(START + 5 * DAY));
}

#[test]
fn impact_no_original_due_date_shift_is_zero() {
    let t1 = make_task("t1", "Source", Some(60)); // no due_date
    let mut t2 = make_task("t2", "Downstream", Some(60));
    t2.due_date = Some(START + DAY);
    let deps = vec![make_dep("t2", "t1")];

    let result = preview_schedule_impact(&[t1, t2], &deps, "t1", START + 2 * DAY).unwrap();
    assert_eq!(result.shift_ms, 0);
    assert_eq!(result.impacted_tasks.len(), 1);
    assert_eq!(result.impacted_tasks[0].shifted_due_date, Some(START + DAY));
}

#[test]
fn impact_diamond_graph_finds_all_paths() {
    let mut t1 = make_task("t1", "Start", Some(24 * 60));
    t1.due_date = Some(START + DAY);
    let t2 = make_task("t2", "Left", Some(24 * 60));
    let t3 = make_task("t3", "Right", Some(24 * 60));
    let t4 = make_task("t4", "End", Some(24 * 60));
    let deps = vec![
        make_dep("t2", "t1"),
        make_dep("t3", "t1"),
        make_dep("t4", "t2"),
        make_dep("t4", "t3"),
    ];

    let result = preview_schedule_impact(&[t1, t2, t3, t4], &deps, "t1", START + 2 * DAY).unwrap();
    assert_eq!(result.shift_ms, DAY);
    assert_eq!(result.impacted_tasks.len(), 3); // t2, t3, t4
    // t4 should appear only once despite two paths
    let t4_count = result.impacted_tasks.iter().filter(|t| t.task_id == "t4").count();
    assert_eq!(t4_count, 1);
}

#[test]
fn impact_negative_shift_moves_dates_earlier() {
    let mut t1 = make_task("t1", "Source", Some(24 * 60));
    t1.due_date = Some(START + 3 * DAY);
    let mut t2 = make_task("t2", "Downstream", Some(24 * 60));
    t2.due_date = Some(START + 4 * DAY);
    let deps = vec![make_dep("t2", "t1")];

    // Move t1 due date earlier by 1 day
    let result = preview_schedule_impact(&[t1, t2], &deps, "t1", START + 2 * DAY).unwrap();
    assert_eq!(result.shift_ms, -DAY);
    assert_eq!(result.impacted_tasks[0].shifted_due_date, Some(START + 3 * DAY));
}