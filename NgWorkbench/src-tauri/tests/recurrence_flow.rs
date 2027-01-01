//! Recurring-task flow tests against a real SQLCipher DB (Stage A):
//! completing a recurring task spawns the next occurrence inside the same
//! transaction; gates, rules, until dates and repeat-rule writes are covered.

use std::path::PathBuf;

use ngworkbench_lib::core::automation;
use ngworkbench_lib::core::domain::{
    now_ms, Priority, Project, RecurrenceFreq, Task, TaskDependency, TaskStatus,
};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    create_project, create_task, create_task_dependency, get_task, list_tasks,
    set_task_due_date, set_task_recurrence,
};
use ngworkbench_lib::core::rules::{
    ApprovalMode, GateCheck, Rule, RuleAction, RuleActionKind, RuleTrigger,
};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [7u8; 32];
const DAY: i64 = 86_400_000;

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-rec-{}-{}.db", name, std::process::id()));
    let _ = std::fs::remove_file(&p);
    let _ = std::fs::remove_file(p.with_extension("db-wal"));
    let _ = std::fs::remove_file(p.with_extension("db-shm"));
    p
}

fn setup(name: &str) -> (PathBuf, Connection, Project) {
    let p = tmp(name);
    let conn = open_cache(&p, &KEY).unwrap();
    let proj = Project::new("P", "/tmp/p").unwrap();
    create_project(&conn, &proj).unwrap();
    (p, conn, proj)
}

fn close(p: PathBuf, conn: Connection) {
    drop(conn);
    let _ = std::fs::remove_file(&p);
}

fn recurring_task(project_id: &str, title: &str, due: Option<i64>) -> Task {
    let mut t = Task::new(project_id, title).unwrap();
    t.recurrence_freq = Some(RecurrenceFreq::Daily);
    t.due_date = due;
    t
}

#[test]
fn completing_a_recurring_task_spawns_the_next_occurrence() {
    let (p, conn, proj) = setup("spawn");
    let due = now_ms() + 2 * DAY;
    let task = recurring_task(&proj.id, "Daily standup", Some(due));
    create_task(&conn, &task).unwrap();

    let done = automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);

    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 2);
    let next = tasks.iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.title, "Daily standup");
    assert_eq!(next.project_id, proj.id);
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.due_date, Some(due + DAY));
    assert_eq!(next.recurrence_freq, Some(RecurrenceFreq::Daily));
    assert_eq!(next.recurrence_interval, 1);
    assert_eq!(next.recurrence_until, None);
    assert!(next.position > task.position, "spawned task gets the next position");
    close(p, conn);
}

#[test]
fn completing_twice_does_not_spawn_again() {
    let (p, conn, proj) = setup("done-noop");
    let task = recurring_task(&proj.id, "Daily", Some(now_ms() + DAY));
    create_task(&conn, &task).unwrap();

    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 2);
    close(p, conn);
}

#[test]
fn cancelling_a_recurring_task_does_not_spawn() {
    let (p, conn, proj) = setup("cancel");
    let task = recurring_task(&proj.id, "Daily", Some(now_ms() + DAY));
    create_task(&conn, &task).unwrap();

    let cancelled = automation::set_task_status(&conn, &task.id, TaskStatus::Cancelled).unwrap();
    assert_eq!(cancelled.status, TaskStatus::Cancelled);
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 1);
    close(p, conn);
}

#[test]
fn until_blocks_the_occurrence_after_the_last_date() {
    let (p, conn, proj) = setup("until");
    let due = now_ms() + 2 * DAY;
    // Next occurrence would be due + DAY, one millisecond after "until".
    let mut blocked = recurring_task(&proj.id, "Blocked by until", Some(due));
    blocked.recurrence_until = Some(due + DAY - 1);
    create_task(&conn, &blocked).unwrap();
    automation::set_task_status(&conn, &blocked.id, TaskStatus::Done).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 1);

    // "until" equal to the next occurrence is inclusive.
    let due2 = now_ms() + 5 * DAY;
    let mut allowed = recurring_task(&proj.id, "Allowed on until", Some(due2));
    allowed.recurrence_until = Some(due2 + DAY);
    create_task(&conn, &allowed).unwrap();
    automation::set_task_status(&conn, &allowed.id, TaskStatus::Done).unwrap();
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 3);
    let spawned = tasks
        .iter()
        .find(|t| t.title == "Allowed on until" && t.status == TaskStatus::Todo)
        .expect("next occurrence created when it lands on the until date");
    assert_eq!(spawned.due_date, Some(due2 + DAY));
    assert_eq!(spawned.recurrence_until, Some(due2 + DAY));
    close(p, conn);
}

#[test]
fn spawned_tasks_do_not_fire_task_created_rules() {
    let (p, conn, proj) = setup("no-rules");
    let mut rule = Rule::new(
        &proj.id,
        "New tasks become high priority",
        RuleTrigger::TaskCreated,
        ApprovalMode::Automatic,
    )
    .unwrap();
    rule.position = 0;
    let action = RuleAction::new(&rule.id, RuleActionKind::SetPriority, "high", 0).unwrap();
    automation::create_rule(&conn, &rule, &[action]).unwrap();

    let mut task = recurring_task(&proj.id, "Low priority repeat", Some(now_ms() + DAY));
    task.priority = Priority::Low;
    create_task(&conn, &task).unwrap();
    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();

    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 2);
    let next = tasks.iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(
        next.priority,
        Priority::Low,
        "task-created rules must not fire for a system-spawned occurrence"
    );
    close(p, conn);
}

#[test]
fn a_blocking_gate_prevents_completion_and_the_spawn() {
    let (p, conn, proj) = setup("gate");
    let a = recurring_task(&proj.id, "Dependent repeat", Some(now_ms() + DAY));
    create_task(&conn, &a).unwrap();
    let b = Task::new(&proj.id, "Open dependency").unwrap();
    create_task(&conn, &b).unwrap();
    let dep = TaskDependency::new(&a.id, &b.id).unwrap();
    create_task_dependency(&conn, &dep).unwrap();

    let mut gate = Rule::new(
        &proj.id,
        "Dependencies must be done",
        RuleTrigger::StatusGate,
        ApprovalMode::Automatic,
    )
    .unwrap();
    gate.trigger_to_status = Some(TaskStatus::Done);
    gate.gate_check = Some(GateCheck::DependenciesDone);
    automation::create_rule(&conn, &gate, &[]).unwrap();

    let err = automation::set_task_status(&conn, &a.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(get_task(&conn, &a.id).unwrap().unwrap().status, TaskStatus::Todo);
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 2, "no spawn while blocked");

    // Once the dependency is done, the move succeeds and the occurrence exists.
    automation::set_task_status(&conn, &b.id, TaskStatus::Done).unwrap();
    automation::set_task_status(&conn, &a.id, TaskStatus::Done).unwrap();
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().any(|t| t.title == "Dependent repeat" && t.status == TaskStatus::Todo));
    close(p, conn);
}

#[test]
fn set_task_recurrence_writes_clears_and_validates() {
    let (p, conn, proj) = setup("set-rule");
    let task = Task::new(&proj.id, "Plain task").unwrap();
    create_task(&conn, &task).unwrap();
    let until = now_ms() + 30 * DAY;

    let updated = set_task_recurrence(&conn, &task.id, Some(RecurrenceFreq::Weekly), 2, Some(until))
        .unwrap();
    assert_eq!(updated.recurrence_freq, Some(RecurrenceFreq::Weekly));
    assert_eq!(updated.recurrence_interval, 2);
    assert_eq!(updated.recurrence_until, Some(until));
    assert_eq!(updated.revision, task.revision + 1);
    let reloaded = get_task(&conn, &task.id).unwrap().unwrap();
    assert_eq!(reloaded.recurrence_freq, Some(RecurrenceFreq::Weekly));
    assert_eq!(reloaded.recurrence_interval, 2);
    assert_eq!(reloaded.recurrence_until, Some(until));

    // Invalid writes are rejected and leave the stored rule untouched.
    let err = set_task_recurrence(&conn, &task.id, Some(RecurrenceFreq::Daily), 0, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = set_task_recurrence(&conn, &task.id, None, 2, None).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert_eq!(
        get_task(&conn, &task.id).unwrap().unwrap().recurrence_freq,
        Some(RecurrenceFreq::Weekly)
    );

    // Clearing the rule resets the interval and end date.
    let cleared = set_task_recurrence(&conn, &task.id, None, 1, None).unwrap();
    assert_eq!(cleared.recurrence_freq, None);
    assert_eq!(cleared.recurrence_interval, 1);
    assert_eq!(cleared.recurrence_until, None);

    let err = set_task_recurrence(&conn, "no-such-task", Some(RecurrenceFreq::Daily), 1, None)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::NotFound);
    close(p, conn);
}

#[test]
fn clearing_the_rule_stops_future_occurrences() {
    let (p, conn, proj) = setup("clear-stops");
    let task = recurring_task(&proj.id, "Was repeating", Some(now_ms() + DAY));
    create_task(&conn, &task).unwrap();
    set_task_recurrence(&conn, &task.id, None, 1, None).unwrap();

    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 1);
    close(p, conn);
}

#[test]
fn reopen_and_complete_again_does_not_duplicate_the_series() {
    let (p, conn, proj) = setup("reopen");
    let due = now_ms() + DAY;
    let task = recurring_task(&proj.id, "Daily", Some(due));
    create_task(&conn, &task).unwrap();
    let open_count = |conn: &Connection| -> usize {
        list_tasks(conn, &proj.id)
            .unwrap()
            .into_iter()
            .filter(|t| matches!(t.status, TaskStatus::Todo | TaskStatus::InProgress))
            .count()
    };

    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 2);
    assert_eq!(open_count(&conn), 1);

    // Reopen the completed occurrence: the series is unchanged.
    automation::set_task_status(&conn, &task.id, TaskStatus::Todo).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 2, "reopening spawns nothing");

    // Complete it again while its successor is still open: no duplicate series.
    automation::set_task_status(&conn, &task.id, TaskStatus::Done).unwrap();
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 2, "no second open occurrence");
    assert_eq!(open_count(&conn), 1);

    // Completing the open successor continues the series exactly once.
    let successor = list_tasks(&conn, &proj.id)
        .unwrap()
        .into_iter()
        .filter(|t| matches!(t.status, TaskStatus::Todo | TaskStatus::InProgress))
        .next()
        .unwrap();
    automation::set_task_status(&conn, &successor.id, TaskStatus::Done).unwrap();
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 3);
    let next = tasks
        .iter()
        .find(|t| t.id != task.id && t.id != successor.id)
        .unwrap();
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.due_date, Some(successor.due_date.unwrap() + DAY));
    close(p, conn);
}

#[test]
fn a_rule_run_now_that_completes_a_recurring_task_spawns_the_next_occurrence() {
    let (p, conn, proj) = setup("rule-run-now");
    let due = now_ms() + 2 * DAY;
    // Manual rules always use manual approval, need a condition, and run-now is
    // the explicit approval step. This rule closes every task still in To do.
    let mut rule = Rule::new(
        &proj.id,
        "Close finished dailies",
        RuleTrigger::Manual,
        ApprovalMode::Manual,
    )
    .unwrap();
    rule.condition_status = Some(TaskStatus::Todo);
    let action = RuleAction::new(&rule.id, RuleActionKind::SetStatus, "done", 0).unwrap();
    automation::create_rule(&conn, &rule, &[action]).unwrap();

    let task = recurring_task(&proj.id, "Daily ops", Some(due));
    create_task(&conn, &task).unwrap();
    let report = automation::run_rule(&conn, &rule.id).unwrap();
    assert_eq!(report.matched, 1);
    assert_eq!(report.changed, 1);
    assert_eq!(
        get_task(&conn, &task.id).unwrap().unwrap().status,
        TaskStatus::Done
    );

    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 2, "a rule-completed recurring task must repeat");
    let next = tasks.iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.title, "Daily ops");
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.due_date, Some(due + DAY));

    // Running the rule again closes the newly spawned To do occurrence and
    // advances the series by exactly one more occurrence (no duplicates).
    let again = automation::run_rule(&conn, &rule.id).unwrap();
    assert_eq!(again.matched, 1);
    assert_eq!(again.changed, 1);
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 3);
    let open: Vec<&Task> = tasks.iter().filter(|t| t.status == TaskStatus::Todo).collect();
    assert_eq!(open.len(), 1, "one open occurrence per series");
    assert_eq!(open[0].due_date, Some(due + 2 * DAY));
    close(p, conn);
}

#[test]
fn approving_a_proposal_that_completes_a_recurring_task_spawns_the_next_occurrence() {
    let (p, conn, proj) = setup("rule-proposal");
    // A manual-approval task-created rule proposes status → done for new tasks.
    let rule = Rule::new(
        &proj.id,
        "Confirm completion",
        RuleTrigger::TaskCreated,
        ApprovalMode::Manual,
    )
    .unwrap();
    let action = RuleAction::new(&rule.id, RuleActionKind::SetStatus, "done", 0).unwrap();
    automation::create_rule(&conn, &rule, &[action]).unwrap();

    let task = automation::create_task(&conn, &proj.id, "Weekly review", None, None).unwrap();
    assert_eq!(task.status, TaskStatus::Todo);
    let pending = automation::list_pending_rule_proposals(&conn, &proj.id).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].action_kind, RuleActionKind::SetStatus);

    // Turn the task into a recurring task while the proposal is still pending.
    let due = now_ms() + 2 * DAY;
    set_task_recurrence(&conn, &task.id, Some(RecurrenceFreq::Daily), 1, None).unwrap();
    set_task_due_date(&conn, &task.id, Some(due)).unwrap();
    assert_eq!(
        list_tasks(&conn, &proj.id).unwrap().len(),
        1,
        "a pending proposal spawns nothing"
    );

    automation::approve_rule_proposal(&conn, &pending[0].id).unwrap();
    assert_eq!(
        get_task(&conn, &task.id).unwrap().unwrap().status,
        TaskStatus::Done
    );
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 2, "an approved completion must repeat");
    let next = tasks.iter().find(|t| t.id != task.id).unwrap();
    assert_eq!(next.title, "Weekly review");
    assert_eq!(next.status, TaskStatus::Todo);
    assert_eq!(next.due_date, Some(due + DAY));
    close(p, conn);
}
