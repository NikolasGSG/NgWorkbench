//! Plan studio rules/automation service (Stage A): DB-backed contracts for
//! rule persistence, activation conflicts, the atomic task flows that fire
//! rules, status gates, manual approvals, preview/run-now and run history.

use std::path::PathBuf;

use ngworkbench_lib::core::automation;
use ngworkbench_lib::core::domain::{
    now_ms, Milestone, Phase, Priority, Project, TaskDependency, TaskStatus,
};
use ngworkbench_lib::core::persistence::open_cache;
use ngworkbench_lib::core::repositories::{
    create_milestone, create_phase, create_project, create_task_dependency, get_task, list_tasks,
    next_position, set_task_status as raw_set_task_status,
};
use ngworkbench_lib::core::rules::{
    ApprovalMode, GateCheck, MatchContext, ProposalStatus, Rule, RuleAction, RuleActionKind,
    RuleRun, RuleTrigger, MS_PER_DAY,
};
use ngworkbench_lib::error::ErrorKind;
use rusqlite::Connection;

const KEY: [u8; 32] = [7u8; 32];

fn tmp(name: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("ngw-auto-{}-{}.db", name, std::process::id()));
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

fn rule_action(rule: &Rule, kind: RuleActionKind, value: &str) -> RuleAction {
    RuleAction::new(&rule.id, kind, value, 0).unwrap()
}

fn gate(project_id: &str, name: &str, to: TaskStatus, check: GateCheck) -> Rule {
    let mut r = Rule::new(
        project_id,
        name,
        RuleTrigger::StatusGate,
        ApprovalMode::Automatic,
    )
    .unwrap();
    r.trigger_to_status = Some(to);
    r.gate_check = Some(check);
    r
}

fn find_run<'a>(runs: &'a [RuleRun], rule_id: &str, outcome: &str) -> &'a RuleRun {
    runs.iter()
        .find(|x| x.rule_id == rule_id && x.outcome == outcome)
        .unwrap_or_else(|| panic!("missing run {outcome} for rule {rule_id}"))
}

#[test]
fn next_position_orders_milestone_phase_and_rule() {
    let (p, conn, proj) = setup("pos");
    let mut m1 = Milestone::new(&proj.id, "M1").unwrap();
    m1.position = next_position(&conn, "milestone").unwrap();
    create_milestone(&conn, &m1).unwrap();
    let mut m2 = Milestone::new(&proj.id, "M2").unwrap();
    m2.position = next_position(&conn, "milestone").unwrap();
    assert_eq!(m1.position, 0);
    assert_eq!(m2.position, 1024);

    let mut ph1 = Phase::new(&proj.id, "Discovery").unwrap();
    ph1.position = next_position(&conn, "phase").unwrap();
    create_phase(&conn, &ph1).unwrap();
    assert_eq!(next_position(&conn, "phase").unwrap(), 1024);

    let r = Rule::new(&proj.id, "R", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "high")])
        .unwrap();
    assert_eq!(next_position(&conn, "rule").unwrap(), 1024);

    assert_eq!(
        next_position(&conn, "bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    close(p, conn);
}

#[test]
fn create_rule_with_actions_and_list() {
    let (p, conn, proj) = setup("rule-create");

    let mut r = Rule::new(
        &proj.id,
        "Done tasks drop priority",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    r.trigger_from_status = Some(TaskStatus::InProgress);
    r.trigger_to_status = Some(TaskStatus::Done);
    let actions = vec![
        rule_action(&r, RuleActionKind::SetPriority, "low"),
        rule_action(&r, RuleActionKind::SetEstimate, "30"),
    ];
    let stored = automation::create_rule(&conn, &r, &actions).unwrap();
    assert_eq!(stored.rule.id, r.id);
    assert_eq!(stored.actions.len(), 2);
    assert_eq!(stored.actions[0].position, 0);
    assert_eq!(stored.actions[1].position, 1);

    let listed = automation::list_rules(&conn, &proj.id).unwrap();
    assert_eq!(listed.len(), 1);
    let rec = &listed[0];
    assert_eq!(rec.rule.name, "Done tasks drop priority");
    assert_eq!(rec.rule.trigger_kind, RuleTrigger::StatusChanged);
    assert_eq!(rec.rule.trigger_from_status, Some(TaskStatus::InProgress));
    assert_eq!(rec.rule.trigger_to_status, Some(TaskStatus::Done));
    assert_eq!(rec.rule.approval_mode, ApprovalMode::Automatic);
    assert_eq!(rec.rule.gate_check, None);
    assert!(rec.rule.enabled);
    let kinds: Vec<RuleActionKind> = rec.actions.iter().map(|a| a.kind).collect();
    assert_eq!(
        kinds,
        vec![RuleActionKind::SetPriority, RuleActionKind::SetEstimate]
    );
    assert_eq!(automation::get_rule(&conn, &r.id).unwrap().unwrap(), *rec);
    close(p, conn);
}

#[test]
fn create_rule_rejects_safeguard_violations_without_writing() {
    let (p, conn, proj) = setup("rule-invalid");

    let loop_rule = Rule::new(
        &proj.id,
        "Loop",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    let err = automation::create_rule(
        &conn,
        &loop_rule,
        &[rule_action(&loop_rule, RuleActionKind::SetStatus, "done")],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    let dup = Rule::new(&proj.id, "Dup", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    let err = automation::create_rule(
        &conn,
        &dup,
        &[
            rule_action(&dup, RuleActionKind::SetPriority, "high"),
            rule_action(&dup, RuleActionKind::SetPriority, "low"),
        ],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    // Gate rules take no actions and must be automatic.
    let bad_gate = gate(&proj.id, "Bad gate", TaskStatus::Done, GateCheck::EstimateSet);
    let err = automation::create_rule(
        &conn,
        &bad_gate,
        &[rule_action(&bad_gate, RuleActionKind::SetPriority, "high")],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let mut manual_gate = gate(&proj.id, "Manual gate", TaskStatus::Done, GateCheck::EstimateSet);
    manual_gate.approval_mode = ApprovalMode::Manual;
    assert_eq!(
        automation::create_rule(&conn, &manual_gate, &[]).unwrap_err().kind,
        ErrorKind::Validation
    );
    let mut no_target = gate(&proj.id, "No target", TaskStatus::Done, GateCheck::EstimateSet);
    no_target.trigger_to_status = None;
    assert_eq!(
        automation::create_rule(&conn, &no_target, &[]).unwrap_err().kind,
        ErrorKind::Validation
    );

    // task_created rules reject conditions (new tasks are always Todo/Medium).
    let mut shaped = Rule::new(&proj.id, "Shaped", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    shaped.condition_priority = Some(Priority::High);
    assert_eq!(
        automation::create_rule(&conn, &shaped, &[rule_action(&shaped, RuleActionKind::SetPriority, "high")])
            .unwrap_err()
            .kind,
        ErrorKind::Validation
    );

    assert!(automation::list_rules(&conn, &proj.id).unwrap().is_empty());
    assert!(automation::get_rule(&conn, &loop_rule.id).unwrap().is_none());

    let orphan = Rule::new(
        "no-such-project",
        "Orphan",
        RuleTrigger::TaskCreated,
        ApprovalMode::Automatic,
    )
    .unwrap();
    assert!(automation::create_rule(
        &conn,
        &orphan,
        &[rule_action(&orphan, RuleActionKind::SetPriority, "high")]
    )
    .is_err());
    close(p, conn);
}

#[test]
fn create_rule_rejects_activation_conflict_without_writing() {
    let (p, conn, proj) = setup("rule-activation");
    let mut raise = Rule::new(
        &proj.id,
        "Raise",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    raise.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(
        &conn,
        &raise,
        &[
            rule_action(&raise, RuleActionKind::SetPriority, "high"),
            rule_action(&raise, RuleActionKind::SetDueInDays, "2"),
        ],
    )
    .unwrap();

    // Same scope, different priority: refused, nothing written.
    let mut lower = Rule::new(
        &proj.id,
        "Lower",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    lower.trigger_to_status = Some(TaskStatus::Done);
    let err = automation::create_rule(
        &conn,
        &lower,
        &[rule_action(&lower, RuleActionKind::SetPriority, "low")],
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("Raise"), "{}", err.message);
    assert!(err.message.contains("priority"), "{}", err.message);
    assert!(err.message.contains("high"), "{}", err.message);
    assert!(err.message.contains("low"), "{}", err.message);
    assert!(automation::get_rule(&conn, &lower.id).unwrap().is_none());
    assert_eq!(automation::list_rules(&conn, &proj.id).unwrap().len(), 1);

    // Manual-approval rules only queue proposals: allowed.
    let mut ask = Rule::new(
        &proj.id,
        "Ask",
        RuleTrigger::StatusChanged,
        ApprovalMode::Manual,
    )
    .unwrap();
    ask.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &ask, &[rule_action(&ask, RuleActionKind::SetPriority, "low")])
        .unwrap();

    // Different from filter: different scope, allowed.
    let mut scoped = Rule::new(
        &proj.id,
        "From review",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    scoped.trigger_from_status = Some(TaskStatus::InProgress);
    scoped.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &scoped, &[rule_action(&scoped, RuleActionKind::SetPriority, "low")])
        .unwrap();

    // Same scope and same priority value as an enabled rule: allowed.
    let mut agree = Rule::new(
        &proj.id,
        "Agree",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    agree.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &agree, &[rule_action(&agree, RuleActionKind::SetPriority, "high")])
        .unwrap();

    // Pausing the conflicting rule lifts the activation conflict (once the
    // agreeing rule is gone too).
    automation::soft_delete_rule(&conn, &agree.id).unwrap();
    automation::set_rule_enabled(&conn, &raise.id, false).unwrap();
    automation::create_rule(&conn, &lower, &[rule_action(&lower, RuleActionKind::SetPriority, "low")])
        .unwrap();

    close(p, conn);
}

#[test]
fn create_task_fires_task_created_rules_in_one_transaction() {
    let (p, conn, proj) = setup("auto-create");
    let r = Rule::new(
        &proj.id,
        "New tasks are urgent",
        RuleTrigger::TaskCreated,
        ApprovalMode::Automatic,
    )
    .unwrap();
    automation::create_rule(
        &conn,
        &r,
        &[
            rule_action(&r, RuleActionKind::SetPriority, "urgent"),
            rule_action(&r, RuleActionKind::SetDueInDays, "3"),
            rule_action(&r, RuleActionKind::SetEstimate, "45"),
        ],
    )
    .unwrap();

    let before = now_ms();
    let task = automation::create_task(&conn, &proj.id, "New task", None, None).unwrap();
    assert_eq!(task.title, "New task");
    assert_eq!(task.priority, Priority::Urgent);
    assert_eq!(task.estimate_minutes, Some(45));
    assert_eq!(task.status, TaskStatus::Todo, "no status action was defined");
    let due = task.due_date.expect("due date set by rule");
    assert!(due >= before + 3 * MS_PER_DAY, "due date should be about 3 days from now");
    assert!(due <= now_ms() + 3 * MS_PER_DAY);
    assert_eq!(task.revision, 1, "one pass writes the task once");
    assert_eq!(get_task(&conn, &task.id).unwrap().unwrap(), task);
    assert_eq!(list_tasks(&conn, &proj.id).unwrap().len(), 1);
    let runs = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].rule_id, r.id);
    assert_eq!(runs[0].task_id.as_deref(), Some(task.id.as_str()));
    assert_eq!(runs[0].trigger_kind, RuleTrigger::TaskCreated);
    assert_eq!(runs[0].outcome, "applied");
    assert_eq!(
        runs[0].message,
        "priority → urgent; due date → in 3 days; estimate → 45 min"
    );

    // An explicit estimate input is overwritten by the rule, like any field.
    let second = automation::create_task(&conn, &proj.id, "Second", None, Some(15)).unwrap();
    assert_eq!(second.estimate_minutes, Some(45));

    // Paused rules do not run on create.
    automation::set_rule_enabled(&conn, &r.id, false).unwrap();
    let third = automation::create_task(&conn, &proj.id, "Third", None, None).unwrap();
    assert_eq!(third.priority, Priority::Medium);
    assert_eq!(third.status, TaskStatus::Todo);
    assert_eq!(third.revision, 0);
    assert_eq!(third.due_date, None);
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().len(), 2);

    // Validation failures write nothing.
    assert_eq!(
        automation::create_task(&conn, &proj.id, "   ", None, None).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        automation::create_task(&conn, "no-such-project", "X", None, None).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        automation::create_task(&conn, &proj.id, "Orphan", Some("no-such-task".to_string()), None)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    let child = automation::create_task(&conn, &proj.id, "Child", Some(third.id.clone()), None).unwrap();
    assert_eq!(child.parent_task_id.as_deref(), Some(third.id.as_str()));
    let tasks = list_tasks(&conn, &proj.id).unwrap();
    assert_eq!(tasks.len(), 4, "only the four valid tasks were inserted");
    close(p, conn);
}

#[test]
fn manual_approval_task_created_rule_queues_proposal_instead_of_changing_task() {
    let (p, conn, proj) = setup("auto-create-proposal");
    let r = Rule::new(
        &proj.id,
        "Review new tasks",
        RuleTrigger::TaskCreated,
        ApprovalMode::Manual,
    )
    .unwrap();
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "low")])
        .unwrap();

    let t = automation::create_task(&conn, &proj.id, "New", None, None).unwrap();
    assert_eq!(t.priority, Priority::Medium);
    assert_eq!(t.revision, 0, "no task write for a proposal");
    let pending = automation::list_pending_rule_proposals(&conn, &proj.id).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].task_id, t.id);
    assert_eq!(pending[0].rule_id, r.id);
    let runs = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].outcome, "proposed");
    assert_eq!(runs[0].message, "awaiting approval: priority → low");
    close(p, conn);
}

#[test]
fn set_task_status_fires_status_change_rules_atomically() {
    let (p, conn, proj) = setup("auto-status");
    let mut r = Rule::new(
        &proj.id,
        "Done tasks drop priority",
        RuleTrigger::StatusChanged,
        ApprovalMode::Automatic,
    )
    .unwrap();
    r.trigger_from_status = Some(TaskStatus::InProgress);
    r.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "low")])
        .unwrap();

    let t = automation::create_task(&conn, &proj.id, "Ship", None, None).unwrap();
    let in_progress = automation::set_task_status(&conn, &t.id, TaskStatus::InProgress).unwrap();
    assert_eq!(in_progress.status, TaskStatus::InProgress);
    assert_eq!(
        in_progress.priority,
        Priority::Medium,
        "rule only fires for in_progress → done"
    );
    assert!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().is_empty());

    // The returned task already includes the rule's side effect: the status
    // write and automation commit together.
    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.priority, Priority::Low);
    assert_eq!(get_task(&conn, &t.id).unwrap().unwrap(), done);
    let runs = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].rule_id, r.id);
    assert_eq!(runs[0].trigger_kind, RuleTrigger::StatusChanged);
    assert_eq!(runs[0].outcome, "applied");
    assert_eq!(runs[0].message, "priority → low");

    // Setting the same status again is a no-op: no write, no run.
    let rev = done.revision;
    let again = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(again.revision, rev);
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().len(), 1);

    assert_eq!(
        automation::set_task_status(&conn, "no-such-task", TaskStatus::Done)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    close(p, conn);
}

#[test]
fn manual_approval_rule_proposes_dedupes_and_approve_applies() {
    let (p, conn, proj) = setup("auto-approve");
    let mut r = Rule::new(
        &proj.id,
        "Confirm low priority",
        RuleTrigger::StatusChanged,
        ApprovalMode::Manual,
    )
    .unwrap();
    r.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "low")])
        .unwrap();

    let t = automation::create_task(&conn, &proj.id, "T", None, None).unwrap();
    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(
        done.priority,
        Priority::Medium,
        "manual approval must not change the task yet"
    );

    let pending = automation::list_pending_rule_proposals(&conn, &proj.id).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].project_id, proj.id);
    assert_eq!(pending[0].rule_id, r.id);
    assert_eq!(pending[0].task_id, t.id);
    assert_eq!(pending[0].action_kind, RuleActionKind::SetPriority);
    assert_eq!(pending[0].value, "low");
    assert_eq!(pending[0].status, ProposalStatus::Pending);

    // Same event again while the proposal is pending: deduplicated, no new run row.
    let ctx = MatchContext::StatusChanged {
        from: TaskStatus::Todo,
        to: TaskStatus::Done,
    };
    automation::apply_event_rules(&conn, &done, &ctx).unwrap();
    assert_eq!(automation::list_pending_rule_proposals(&conn, &proj.id).unwrap().len(), 1);
    let runs = automation::list_rule_runs(&conn, &proj.id, 20).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].outcome, "proposed");
    assert_eq!(runs[0].message, "awaiting approval: priority → low");

    let approved = automation::approve_rule_proposal(&conn, &pending[0].id).unwrap();
    assert_eq!(approved.status, ProposalStatus::Approved);
    assert!(approved.resolved_at.is_some());
    assert_eq!(approved.revision, 1);
    assert_eq!(get_task(&conn, &t.id).unwrap().unwrap().priority, Priority::Low);
    assert!(automation::list_pending_rule_proposals(&conn, &proj.id).unwrap().is_empty());
    let runs = automation::list_rule_runs(&conn, &proj.id, 20).unwrap();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].outcome, "approved");
    assert_eq!(runs[0].trigger_kind, RuleTrigger::StatusChanged);
    assert_eq!(runs[0].message, "priority → low");

    assert_eq!(
        automation::approve_rule_proposal(&conn, &pending[0].id).unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        automation::reject_rule_proposal(&conn, &pending[0].id).unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        automation::approve_rule_proposal(&conn, "no-such-proposal").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        automation::reject_rule_proposal(&conn, "no-such-proposal").unwrap_err().kind,
        ErrorKind::NotFound
    );
    close(p, conn);
}

#[test]
fn reject_keeps_task_pause_rejects_pending_and_noop_approval_is_logged() {
    let (p, conn, proj) = setup("auto-reject");
    let mut r = Rule::new(
        &proj.id,
        "Confirm low priority",
        RuleTrigger::StatusChanged,
        ApprovalMode::Manual,
    )
    .unwrap();
    r.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "low")])
        .unwrap();

    let t = automation::create_task(&conn, &proj.id, "T", None, None).unwrap();
    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    let first = automation::list_pending_rule_proposals(&conn, &proj.id)
        .unwrap()
        .remove(0);

    let rejected = automation::reject_rule_proposal(&conn, &first.id).unwrap();
    assert_eq!(rejected.status, ProposalStatus::Rejected);
    assert_eq!(get_task(&conn, &t.id).unwrap().unwrap().priority, Priority::Medium);
    let runs = automation::list_rule_runs(&conn, &proj.id, 20).unwrap();
    assert_eq!(runs[0].outcome, "rejected");
    assert_eq!(runs[0].message, "rejected priority → low");

    // A new event queues a fresh proposal; pausing the rule rejects it.
    let ctx = MatchContext::StatusChanged {
        from: TaskStatus::Todo,
        to: TaskStatus::Done,
    };
    automation::apply_event_rules(&conn, &done, &ctx).unwrap();
    let pending = automation::list_pending_rule_proposals(&conn, &proj.id).unwrap();
    assert_eq!(pending.len(), 1);
    assert_ne!(pending[0].id, first.id);
    automation::set_rule_enabled(&conn, &r.id, false).unwrap();
    assert!(automation::list_pending_rule_proposals(&conn, &proj.id).unwrap().is_empty());
    let stored = automation::get_rule_proposal(&conn, &pending[0].id).unwrap().unwrap();
    assert_eq!(stored.status, ProposalStatus::Rejected);
    assert_eq!(
        automation::approve_rule_proposal(&conn, &pending[0].id).unwrap_err().kind,
        ErrorKind::Conflict
    );

    // Enable again, fire, and approve once the task already has the value:
    // approved without a task write, logged as already satisfied.
    automation::set_rule_enabled(&conn, &r.id, true).unwrap();
    automation::apply_event_rules(&conn, &done, &ctx).unwrap();
    let again = automation::list_pending_rule_proposals(&conn, &proj.id)
        .unwrap()
        .remove(0);
    conn.execute("UPDATE task SET priority='low' WHERE id=?1", [&t.id])
        .unwrap();
    let rev = get_task(&conn, &t.id).unwrap().unwrap().revision;
    let approved = automation::approve_rule_proposal(&conn, &again.id).unwrap();
    assert_eq!(approved.status, ProposalStatus::Approved);
    assert_eq!(
        get_task(&conn, &t.id).unwrap().unwrap().revision,
        rev,
        "no task write when the action is already satisfied"
    );
    let runs = automation::list_rule_runs(&conn, &proj.id, 1).unwrap();
    assert_eq!(runs[0].outcome, "approved");
    assert_eq!(runs[0].message, "priority → low (already satisfied)");
    close(p, conn);
}

#[test]
fn deleting_a_rule_hides_it_and_rejects_pending_proposals() {
    let (p, conn, proj) = setup("auto-delete");
    let mut r = Rule::new(&proj.id, "Confirm", RuleTrigger::StatusChanged, ApprovalMode::Manual)
        .unwrap();
    r.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "low")])
        .unwrap();
    let t = automation::create_task(&conn, &proj.id, "T", None, None).unwrap();
    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    let ctx = MatchContext::StatusChanged {
        from: TaskStatus::Todo,
        to: TaskStatus::Done,
    };
    automation::apply_event_rules(&conn, &done, &ctx).unwrap();
    let pending = automation::list_pending_rule_proposals(&conn, &proj.id)
        .unwrap()
        .remove(0);

    automation::soft_delete_rule(&conn, &r.id).unwrap();
    assert!(automation::list_rules(&conn, &proj.id).unwrap().is_empty());
    assert!(automation::get_rule(&conn, &r.id).unwrap().is_none());
    assert!(automation::list_pending_rule_proposals(&conn, &proj.id).unwrap().is_empty());
    assert_eq!(
        automation::get_rule_proposal(&conn, &pending.id).unwrap().unwrap().status,
        ProposalStatus::Rejected
    );
    assert_eq!(
        automation::soft_delete_rule(&conn, &r.id).unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        automation::set_rule_enabled(&conn, &r.id, true).unwrap_err().kind,
        ErrorKind::NotFound
    );
    // A deleted rule no longer fires.
    automation::apply_event_rules(&conn, &done, &ctx).unwrap();
    assert!(automation::list_pending_rule_proposals(&conn, &proj.id).unwrap().is_empty());
    close(p, conn);
}

#[test]
fn conflicting_automatic_rules_skip_the_contested_field() {
    let (p, conn, proj) = setup("auto-conflict");
    // Raise: any move to Done sets priority high and pushes the due date out.
    let mut raise = Rule::new(&proj.id, "Raise", RuleTrigger::StatusChanged, ApprovalMode::Automatic)
        .unwrap();
    raise.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(
        &conn,
        &raise,
        &[
            rule_action(&raise, RuleActionKind::SetPriority, "high"),
            rule_action(&raise, RuleActionKind::SetDueInDays, "2"),
        ],
    )
    .unwrap();
    // Lower: only InProgress → Done sets priority low. Different scope, so
    // creation is allowed; the disagreement is caught at event time.
    let mut lower = Rule::new(&proj.id, "Lower", RuleTrigger::StatusChanged, ApprovalMode::Automatic)
        .unwrap();
    lower.trigger_from_status = Some(TaskStatus::InProgress);
    lower.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &lower, &[rule_action(&lower, RuleActionKind::SetPriority, "low")])
        .unwrap();
    // Estimate: task-created rule, non-overlapping event.
    let estimate = Rule::new(&proj.id, "Estimate", RuleTrigger::TaskCreated, ApprovalMode::Automatic)
        .unwrap();
    automation::create_rule(&conn, &estimate, &[rule_action(&estimate, RuleActionKind::SetEstimate, "20")])
        .unwrap();

    let t = automation::create_task(&conn, &proj.id, "T", None, None).unwrap();
    assert_eq!(t.estimate_minutes, Some(20));
    assert_eq!(t.priority, Priority::Medium);

    let in_progress = automation::set_task_status(&conn, &t.id, TaskStatus::InProgress).unwrap();
    assert_eq!(in_progress.priority, Priority::Medium);
    assert_eq!(in_progress.due_date, None);

    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(
        done.priority,
        Priority::Medium,
        "conflicting priority must be skipped, not guessed"
    );
    assert!(done.due_date.is_some(), "the uncontested field still applies");
    assert_eq!(done.estimate_minutes, Some(20));

    let runs = automation::list_rule_runs(&conn, &proj.id, 20).unwrap();
    assert_eq!(
        find_run(&runs, &raise.id, "applied").message,
        "due date → in 2 days"
    );
    let raise_conflict = find_run(&runs, &raise.id, "conflict");
    assert!(raise_conflict.message.contains("priority → high skipped"));
    assert!(raise_conflict.message.contains("Lower → low"));
    let lower_conflict = find_run(&runs, &lower.id, "conflict");
    assert!(lower_conflict.message.contains("priority → low skipped"));
    assert!(lower_conflict.message.contains("Raise → high"));
    assert!(runs
        .iter()
        .all(|x| !(x.rule_id == lower.id && x.outcome == "applied")));
    assert_eq!(
        find_run(&runs, &estimate.id, "applied").message,
        "estimate → 20 min"
    );
    close(p, conn);
}

#[test]
fn pausing_a_rule_stops_events_until_resumed() {
    let (p, conn, proj) = setup("auto-pause");
    let r = Rule::new(&proj.id, "Raise", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "high")]).unwrap();

    let paused = automation::set_rule_enabled(&conn, &r.id, false).unwrap();
    assert!(!paused.rule.enabled);
    let t = automation::create_task(&conn, &proj.id, "T", None, None).unwrap();
    assert_eq!(t.priority, Priority::Medium);
    assert!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().is_empty());

    // Resuming does not apply retroactively; run-now covers existing tasks.
    automation::set_rule_enabled(&conn, &r.id, true).unwrap();
    let report = automation::run_rule(&conn, &r.id).unwrap();
    assert_eq!(report.matched, 1);
    assert_eq!(report.changed, 1);
    assert_eq!(get_task(&conn, &t.id).unwrap().unwrap().priority, Priority::High);
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().len(), 1);
    assert_eq!(
        automation::set_rule_enabled(&conn, "no-such-rule", true).unwrap_err().kind,
        ErrorKind::NotFound
    );
    close(p, conn);
}

#[test]
fn estimate_gate_blocks_done_until_an_estimate_exists() {
    let (p, conn, proj) = setup("gate-estimate");
    let g = gate(&proj.id, "Estimate before done", TaskStatus::Done, GateCheck::EstimateSet);
    automation::create_rule(&conn, &g, &[]).unwrap();

    let t = automation::create_task(&conn, &proj.id, "Ship", None, None).unwrap();
    let err = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(err.message, "Gate “Estimate before done”: the task has no estimate");
    let after = get_task(&conn, &t.id).unwrap().unwrap();
    assert_eq!(after.status, TaskStatus::Todo, "blocked transition must not write the task");
    assert_eq!(after.revision, t.revision);
    let runs = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].rule_id, g.id);
    assert_eq!(runs[0].task_id.as_deref(), Some(t.id.as_str()));
    assert_eq!(runs[0].trigger_kind, RuleTrigger::StatusGate);
    assert_eq!(runs[0].outcome, "blocked");
    assert_eq!(runs[0].message, err.message);

    // Other target statuses are not guarded.
    let in_progress = automation::set_task_status(&conn, &t.id, TaskStatus::InProgress).unwrap();
    assert_eq!(in_progress.status, TaskStatus::InProgress);

    // A zero estimate is not an estimate.
    conn.execute("UPDATE task SET estimate_minutes=0 WHERE id=?1", [&t.id])
        .unwrap();
    let err = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("no estimate"));
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 10).unwrap().len(), 2);

    // With an estimate the move succeeds and logs no blocked run.
    conn.execute("UPDATE task SET estimate_minutes=30 WHERE id=?1", [&t.id])
        .unwrap();
    let done = automation::set_task_status(&conn, &t.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);
    let runs = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(runs.len(), 2, "only the two blocked attempts were logged");
    assert!(runs
        .iter()
        .all(|x| x.outcome == "blocked" && x.trigger_kind == RuleTrigger::StatusGate));

    // A paused gate no longer blocks.
    let t2 = automation::create_task(&conn, &proj.id, "Second", None, None).unwrap();
    automation::set_rule_enabled(&conn, &g.id, false).unwrap();
    let done2 = automation::set_task_status(&conn, &t2.id, TaskStatus::Done).unwrap();
    assert_eq!(done2.status, TaskStatus::Done);

    assert_eq!(
        automation::set_task_status(&conn, "no-such-task", TaskStatus::Done)
            .unwrap_err()
            .kind,
        ErrorKind::NotFound
    );
    close(p, conn);
}

#[test]
fn dependency_gate_blocks_until_blocking_dependencies_are_done_or_cancelled() {
    let (p, conn, proj) = setup("gate-deps");
    let g = gate(&proj.id, "Deps before done", TaskStatus::Done, GateCheck::DependenciesDone);
    automation::create_rule(&conn, &g, &[]).unwrap();

    let a = automation::create_task(&conn, &proj.id, "Ship", None, None).unwrap();
    let b = automation::create_task(&conn, &proj.id, "Design", None, None).unwrap();
    create_task_dependency(&conn, &TaskDependency::new(&a.id, &b.id).unwrap()).unwrap();

    let err = automation::set_task_status(&conn, &a.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert_eq!(
        err.message,
        "Gate “Deps before done”: unfinished dependencies remain: Design"
    );
    assert_eq!(get_task(&conn, &a.id).unwrap().unwrap().status, TaskStatus::Todo);

    // A dependency in progress still blocks...
    automation::set_task_status(&conn, &b.id, TaskStatus::InProgress).unwrap();
    let err = automation::set_task_status(&conn, &a.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("Design"));

    // ...until it is done.
    automation::set_task_status(&conn, &b.id, TaskStatus::Done).unwrap();
    let done = automation::set_task_status(&conn, &a.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);

    // Cancelled dependencies also count as closed; several open ones are listed.
    let c = automation::create_task(&conn, &proj.id, "Write docs", None, None).unwrap();
    let e = automation::create_task(&conn, &proj.id, "Review", None, None).unwrap();
    let f = automation::create_task(&conn, &proj.id, "Publish", None, None).unwrap();
    create_task_dependency(&conn, &TaskDependency::new(&f.id, &c.id).unwrap()).unwrap();
    create_task_dependency(&conn, &TaskDependency::new(&f.id, &e.id).unwrap()).unwrap();
    let err = automation::set_task_status(&conn, &f.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(
        err.message
            .starts_with("Gate “Deps before done”: unfinished dependencies remain: "),
        "{}",
        err.message
    );
    assert!(err.message.contains("Write docs"), "{}", err.message);
    assert!(err.message.contains("Review"), "{}", err.message);

    automation::set_task_status(&conn, &e.id, TaskStatus::Cancelled).unwrap();
    let err = automation::set_task_status(&conn, &f.id, TaskStatus::Done).unwrap_err();
    assert!(err.message.contains("Write docs"), "{}", err.message);
    assert!(!err.message.contains("Review"), "{}", err.message);

    automation::set_task_status(&conn, &c.id, TaskStatus::Done).unwrap();
    let done_f = automation::set_task_status(&conn, &f.id, TaskStatus::Done).unwrap();
    assert_eq!(done_f.status, TaskStatus::Done);
    close(p, conn);
}

#[test]
fn gate_respects_from_and_priority_scope() {
    let (p, conn, proj) = setup("gate-scope");
    let mut g = gate(
        &proj.id,
        "High priority needs estimate",
        TaskStatus::Done,
        GateCheck::EstimateSet,
    );
    g.trigger_from_status = Some(TaskStatus::InProgress);
    g.condition_priority = Some(Priority::High);
    automation::create_rule(&conn, &g, &[]).unwrap();

    // from filter: Todo → Done skips the gate entirely.
    let high = automation::create_task(&conn, &proj.id, "High", None, None).unwrap();
    conn.execute("UPDATE task SET priority='high' WHERE id=?1", [&high.id])
        .unwrap();
    let high_todo_done = automation::set_task_status(&conn, &high.id, TaskStatus::Done).unwrap();
    assert_eq!(high_todo_done.status, TaskStatus::Done);

    // High priority, InProgress → Done, no estimate: blocked.
    let other = automation::create_task(&conn, &proj.id, "Other", None, None).unwrap();
    conn.execute("UPDATE task SET priority='high' WHERE id=?1", [&other.id])
        .unwrap();
    automation::set_task_status(&conn, &other.id, TaskStatus::InProgress).unwrap();
    let err = automation::set_task_status(&conn, &other.id, TaskStatus::Done).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("Gate “High priority needs estimate”"));

    // Low priority is outside the gate scope.
    let low = automation::create_task(&conn, &proj.id, "Low", None, None).unwrap();
    conn.execute("UPDATE task SET priority='low' WHERE id=?1", [&low.id])
        .unwrap();
    automation::set_task_status(&conn, &low.id, TaskStatus::InProgress).unwrap();
    let done = automation::set_task_status(&conn, &low.id, TaskStatus::Done).unwrap();
    assert_eq!(done.status, TaskStatus::Done);

    // The blocked task still cannot move until it gets an estimate.
    conn.execute("UPDATE task SET estimate_minutes=15 WHERE id=?1", [&other.id])
        .unwrap();
    let done_other = automation::set_task_status(&conn, &other.id, TaskStatus::Done).unwrap();
    assert_eq!(done_other.status, TaskStatus::Done);
    close(p, conn);
}

#[test]
fn preview_and_run_now_work_for_action_rules_and_reject_gates() {
    let (p, conn, proj) = setup("auto-preview");
    // Three tasks exist before the rules, so no event ever applied them.
    let a = automation::create_task(&conn, &proj.id, "A", None, None).unwrap();
    let b = automation::create_task(&conn, &proj.id, "B", None, None).unwrap();
    let c = automation::create_task(&conn, &proj.id, "C", None, None).unwrap();
    raw_set_task_status(&conn, &c.id, TaskStatus::Done).unwrap();

    let created = Rule::new(&proj.id, "Raise all", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    automation::create_rule(&conn, &created, &[rule_action(&created, RuleActionKind::SetPriority, "high")])
        .unwrap();
    let mut to_done = Rule::new(&proj.id, "Done due soon", RuleTrigger::StatusChanged, ApprovalMode::Automatic)
        .unwrap();
    to_done.trigger_to_status = Some(TaskStatus::Done);
    automation::create_rule(&conn, &to_done, &[rule_action(&to_done, RuleActionKind::SetDueInDays, "1")])
        .unwrap();
    let g = gate(&proj.id, "Gate", TaskStatus::Cancelled, GateCheck::EstimateSet);
    automation::create_rule(&conn, &g, &[]).unwrap();

    // Task-created rule: preview matches every task; nothing is written.
    let preview = automation::preview_rule(&conn, &created.id).unwrap();
    assert_eq!(preview.rule_id, created.id);
    let titles: Vec<&str> = preview.items.iter().map(|i| i.task_title.as_str()).collect();
    assert_eq!(titles, vec!["A", "B", "C"]);
    assert!(preview
        .items
        .iter()
        .all(|i| i.changes.len() == 1 && !i.changes[0].noop && i.changes[0].current_value == "medium"));
    assert_eq!(get_task(&conn, &a.id).unwrap().unwrap().priority, Priority::Medium);

    // Apply to current matches (explicit user approval).
    let report = automation::run_rule(&conn, &created.id).unwrap();
    assert_eq!(report.rule_id, created.id);
    assert_eq!(report.matched, 3);
    assert_eq!(report.changed, 3);
    for id in [&a.id, &b.id, &c.id] {
        assert_eq!(get_task(&conn, id).unwrap().unwrap().priority, Priority::High);
    }
    let runs = automation::list_rule_runs(&conn, &proj.id, 20).unwrap();
    assert_eq!(runs.len(), 3);
    assert!(runs.iter().all(|x| x.rule_id == created.id
        && x.trigger_kind == RuleTrigger::TaskCreated
        && x.outcome == "applied"
        && x.message == "priority → high"));
    // Second run: everything already satisfied, nothing written or logged.
    let again = automation::run_rule(&conn, &created.id).unwrap();
    assert_eq!(again.matched, 3);
    assert_eq!(again.changed, 0);
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 20).unwrap().len(), 3);
    assert!(automation::preview_rule(&conn, &created.id)
        .unwrap()
        .items
        .iter()
        .all(|i| i.changes.iter().all(|ch| ch.noop)));

    // Status-change rule: run-now matches only tasks currently in Done.
    let preview = automation::preview_rule(&conn, &to_done.id).unwrap();
    let titles: Vec<&str> = preview.items.iter().map(|i| i.task_title.as_str()).collect();
    assert_eq!(titles, vec!["C"]);
    let report = automation::run_rule(&conn, &to_done.id).unwrap();
    assert_eq!(report.matched, 1);
    assert_eq!(report.changed, 1);
    assert!(get_task(&conn, &c.id).unwrap().unwrap().due_date.is_some());
    assert_eq!(get_task(&conn, &a.id).unwrap().unwrap().due_date, None);
    let latest = automation::list_rule_runs(&conn, &proj.id, 1).unwrap();
    assert_eq!(latest[0].rule_id, to_done.id);
    assert_eq!(latest[0].task_id.as_deref(), Some(c.id.as_str()));
    assert_eq!(latest[0].trigger_kind, RuleTrigger::StatusChanged);
    assert_eq!(latest[0].outcome, "applied");
    assert_eq!(latest[0].message, "due date → in 1 day");

    // Gates cannot be previewed or run.
    assert_eq!(
        automation::preview_rule(&conn, &g.id).unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(
        automation::run_rule(&conn, &g.id).unwrap_err().kind,
        ErrorKind::Validation
    );

    // Paused rules cannot be previewed or run.
    automation::set_rule_enabled(&conn, &created.id, false).unwrap();
    assert_eq!(
        automation::preview_rule(&conn, &created.id).unwrap_err().kind,
        ErrorKind::Conflict
    );
    assert_eq!(
        automation::run_rule(&conn, &created.id).unwrap_err().kind,
        ErrorKind::Conflict
    );

    // Unknown ids are NotFound.
    assert_eq!(
        automation::preview_rule(&conn, "no-such-rule").unwrap_err().kind,
        ErrorKind::NotFound
    );
    assert_eq!(
        automation::run_rule(&conn, "no-such-rule").unwrap_err().kind,
        ErrorKind::NotFound
    );
    close(p, conn);
}

#[test]
fn list_rule_runs_returns_newest_first_and_clamps_limit() {
    let (p, conn, proj) = setup("auto-runs");
    let r = Rule::new(&proj.id, "Raise", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap();
    automation::create_rule(&conn, &r, &[rule_action(&r, RuleActionKind::SetPriority, "high")]).unwrap();
    let mut ids = Vec::new();
    for title in ["One", "Two", "Three"] {
        let t = automation::create_task(&conn, &proj.id, title, None, None).unwrap();
        assert_eq!(t.priority, Priority::High);
        ids.push(t.id);
    }
    let all = automation::list_rule_runs(&conn, &proj.id, 10).unwrap();
    assert_eq!(all.len(), 3);
    let newest_first: Vec<&str> = all.iter().filter_map(|x| x.task_id.as_deref()).collect();
    assert_eq!(
        newest_first,
        vec![ids[2].as_str(), ids[1].as_str(), ids[0].as_str()]
    );
    assert_eq!(automation::list_rule_runs(&conn, &proj.id, 2).unwrap().len(), 2);
    assert_eq!(
        automation::list_rule_runs(&conn, &proj.id, 0).unwrap().len(),
        1,
        "limit is clamped to at least 1"
    );
    let other = Project::new("Other", "/tmp/other").unwrap();
    create_project(&conn, &other).unwrap();
    assert!(automation::list_rule_runs(&conn, &other.id, 10).unwrap().is_empty());
    close(p, conn);
}
