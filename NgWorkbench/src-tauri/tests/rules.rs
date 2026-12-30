//! Plan studio rules/automation engine (Stage A): pure domain contracts —
//! validation, safeguards, activation conflicts, matching, gates, event
//! planning, run-now planning, previews, and run-message formatting. No DB.

use ngworkbench_lib::core::domain::{Priority, Task, TaskStatus};
use ngworkbench_lib::core::rules::{
    change_set, current_value, describe_actions, due_target_ms, effective_actions,
    find_activation_conflict, first_gate_block, format_action, gate_applies, gate_block, is_noop,
    plan_event, plan_run_now, preview_changes, rule_matches, run_now_matches,
    validate_action_value, validate_rule, ActionPreview, ApprovalMode, FieldConflict, GateCheck,
    MatchContext, PlannedAction, ProposalStatus, Rule, RuleAction, RuleActionKind, RuleTrigger,
    RuleWithActions, MAX_DUE_IN_DAYS, MAX_ESTIMATE_MINUTES, MAX_RULE_ACTIONS, MS_PER_DAY,
    OUTCOME_APPLIED, OUTCOME_APPROVED, OUTCOME_BLOCKED, OUTCOME_CONFLICT, OUTCOME_PROPOSED,
    OUTCOME_REJECTED,
};
use ngworkbench_lib::error::ErrorKind;

fn task(status: TaskStatus, priority: Priority) -> Task {
    let mut t = Task::new("proj-1", "Task").unwrap();
    t.status = status;
    t.priority = priority;
    t
}

fn rule_with(trigger: RuleTrigger, approval: ApprovalMode) -> Rule {
    Rule::new("proj-1", "Test rule", trigger, approval).unwrap()
}

fn actions_for(rule: &Rule, specs: &[(RuleActionKind, &str)]) -> Vec<RuleAction> {
    specs
        .iter()
        .enumerate()
        .map(|(i, (kind, value))| RuleAction::new(&rule.id, *kind, value, i as i64).unwrap())
        .collect()
}

fn planned(kind: RuleActionKind, value: &str) -> PlannedAction {
    PlannedAction {
        kind,
        value: value.to_string(),
    }
}

fn gate_rule(name: &str, to: TaskStatus, check: GateCheck) -> Rule {
    let mut r = Rule::new("proj-1", name, RuleTrigger::StatusGate, ApprovalMode::Automatic).unwrap();
    r.trigger_to_status = Some(to);
    r.gate_check = Some(check);
    r
}

fn rec(rule: Rule, actions: Vec<RuleAction>) -> RuleWithActions {
    RuleWithActions { rule, actions }
}

fn titles(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

#[test]
fn enums_parse_roundtrip_and_reject_unknown() {
    for trigger in [
        RuleTrigger::TaskCreated,
        RuleTrigger::StatusChanged,
        RuleTrigger::StatusGate,
        RuleTrigger::Manual,
    ] {
        assert_eq!(RuleTrigger::parse(trigger.as_str()).unwrap(), trigger);
    }
    assert_eq!(
        RuleTrigger::parse("bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    for mode in [ApprovalMode::Automatic, ApprovalMode::Manual] {
        assert_eq!(ApprovalMode::parse(mode.as_str()).unwrap(), mode);
    }
    assert_eq!(
        ApprovalMode::parse("bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    for check in [GateCheck::EstimateSet, GateCheck::DependenciesDone] {
        assert_eq!(GateCheck::parse(check.as_str()).unwrap(), check);
    }
    assert_eq!(
        GateCheck::parse("bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    for kind in [
        RuleActionKind::SetStatus,
        RuleActionKind::SetPriority,
        RuleActionKind::SetEstimate,
        RuleActionKind::SetDueInDays,
    ] {
        assert_eq!(RuleActionKind::parse(kind.as_str()).unwrap(), kind);
    }
    assert_eq!(
        RuleActionKind::parse("bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    for status in [
        ProposalStatus::Pending,
        ProposalStatus::Approved,
        ProposalStatus::Rejected,
    ] {
        assert_eq!(ProposalStatus::parse(status.as_str()).unwrap(), status);
    }
    assert_eq!(
        ProposalStatus::parse("bogus").unwrap_err().kind,
        ErrorKind::Validation
    );
    assert_eq!(OUTCOME_APPLIED, "applied");
    assert_eq!(OUTCOME_PROPOSED, "proposed");
    assert_eq!(OUTCOME_CONFLICT, "conflict");
    assert_eq!(OUTCOME_BLOCKED, "blocked");
    assert_eq!(OUTCOME_APPROVED, "approved");
    assert_eq!(OUTCOME_REJECTED, "rejected");
}

#[test]
fn rule_new_rejects_empty_name_and_project() {
    let err = Rule::new("proj-1", "   ", RuleTrigger::TaskCreated, ApprovalMode::Automatic)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    let err = Rule::new("", "Name", RuleTrigger::TaskCreated, ApprovalMode::Automatic).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn valid_rule_passes_validation() {
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let actions = actions_for(
        &r,
        &[
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetDueInDays, "3"),
        ],
    );
    assert!(validate_rule(&r, &actions).is_ok());
}

#[test]
fn validate_rule_requires_one_to_max_actions() {
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let err = validate_rule(&r, &[]).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    let four = actions_for(
        &r,
        &[
            (RuleActionKind::SetStatus, "in_progress"),
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetEstimate, "30"),
            (RuleActionKind::SetDueInDays, "2"),
        ],
    );
    assert_eq!(four.len(), MAX_RULE_ACTIONS);
    assert!(validate_rule(&r, &four).is_ok());

    let five = actions_for(
        &r,
        &[
            (RuleActionKind::SetStatus, "in_progress"),
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetEstimate, "30"),
            (RuleActionKind::SetDueInDays, "2"),
            (RuleActionKind::SetStatus, "done"),
        ],
    );
    let err = validate_rule(&r, &five).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("at most"));
}

#[test]
fn validate_rule_rejects_duplicate_and_conflicting_actions() {
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let duplicate = actions_for(
        &r,
        &[
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetPriority, "high"),
        ],
    );
    let err = validate_rule(&r, &duplicate).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("duplicate action"));

    let conflicting = actions_for(
        &r,
        &[
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetPriority, "low"),
        ],
    );
    let err = validate_rule(&r, &conflicting).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("conflicting actions"));
}

#[test]
fn status_change_rule_cannot_set_status_but_task_created_rule_can() {
    let looping = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    let actions = actions_for(&looping, &[(RuleActionKind::SetStatus, "done")]);
    let err = validate_rule(&looping, &actions).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);
    assert!(err.message.contains("loop safeguard"));

    let created = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let actions = actions_for(&created, &[(RuleActionKind::SetStatus, "in_progress")]);
    assert!(validate_rule(&created, &actions).is_ok());

    // Manual-trigger rules run on explicit request, so they may set status.
    let mut manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    manual.condition_status = Some(TaskStatus::Todo);
    let actions = actions_for(&manual, &[(RuleActionKind::SetStatus, "in_progress")]);
    assert!(validate_rule(&manual, &actions).is_ok());
}

#[test]
fn rule_shape_validation_rejects_impossible_filters() {
    // task_created: new tasks start as Todo/Medium, so filters are impossible.
    let base = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let actions = actions_for(&base, &[(RuleActionKind::SetPriority, "high")]);
    for mutate in [
        (|r: &mut Rule| r.trigger_to_status = Some(TaskStatus::Done)) as fn(&mut Rule),
        (|r: &mut Rule| r.trigger_from_status = Some(TaskStatus::Todo)) as fn(&mut Rule),
        (|r: &mut Rule| r.condition_priority = Some(Priority::High)) as fn(&mut Rule),
        (|r: &mut Rule| r.condition_status = Some(TaskStatus::Todo)) as fn(&mut Rule),
        (|r: &mut Rule| r.gate_check = Some(GateCheck::EstimateSet)) as fn(&mut Rule),
    ] {
        let mut r = base.clone();
        mutate(&mut r);
        let err = validate_rule(&r, &actions).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation, "{:?}", r);
    }

    // status_changed: use from/to for status, from must differ from to.
    let mut r = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    let actions = actions_for(&r, &[(RuleActionKind::SetPriority, "high")]);
    r.condition_status = Some(TaskStatus::Done);
    assert_eq!(
        validate_rule(&r, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );
    r.condition_status = None;
    r.trigger_from_status = Some(TaskStatus::Done);
    r.trigger_to_status = Some(TaskStatus::Done);
    let err = validate_rule(&r, &actions).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("differ"));
    r.trigger_to_status = None;
    assert!(validate_rule(&r, &actions).is_ok(), "from-only filter is valid");
    r.condition_priority = Some(Priority::High);
    assert!(
        validate_rule(&r, &actions).is_ok(),
        "priority condition is valid on status-change rules"
    );
    r.gate_check = Some(GateCheck::EstimateSet);
    assert_eq!(
        validate_rule(&r, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );

    // manual: no from/to or gate checks; manual approval and a condition are
    // required (covered in the dedicated test below).
    let mut manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    manual.condition_status = Some(TaskStatus::Todo);
    let actions = actions_for(&manual, &[(RuleActionKind::SetPriority, "high")]);
    manual.trigger_to_status = Some(TaskStatus::Done);
    assert_eq!(
        validate_rule(&manual, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );
    manual.trigger_to_status = None;
    manual.trigger_from_status = Some(TaskStatus::Todo);
    assert_eq!(
        validate_rule(&manual, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );
    manual.trigger_from_status = None;
    manual.gate_check = Some(GateCheck::EstimateSet);
    assert_eq!(
        validate_rule(&manual, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );
}

#[test]
fn manual_rule_requires_manual_approval_and_a_condition() {
    // Wrong approval mode.
    let mut wrong_mode = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Automatic)
        .unwrap();
    wrong_mode.condition_status = Some(TaskStatus::Todo);
    let actions = actions_for(&wrong_mode, &[(RuleActionKind::SetPriority, "high")]);
    assert_eq!(
        validate_rule(&wrong_mode, &actions).unwrap_err().kind,
        ErrorKind::Validation
    );

    // No condition.
    let mut no_condition = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual)
        .unwrap();
    let actions = actions_for(&no_condition, &[(RuleActionKind::SetPriority, "high")]);
    let err = validate_rule(&no_condition, &actions).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("condition"));

    // One condition is enough.
    no_condition.condition_priority = Some(Priority::Low);
    assert!(validate_rule(&no_condition, &actions).is_ok());
}

#[test]
fn gate_rules_validate_shape_and_have_no_actions() {
    let ok = gate_rule("Estimate before done", TaskStatus::Done, GateCheck::EstimateSet);
    assert!(validate_rule(&ok, &[]).is_ok());

    // from filter and priority condition are allowed on gates.
    let mut scoped = ok.clone();
    scoped.trigger_from_status = Some(TaskStatus::InProgress);
    scoped.condition_priority = Some(Priority::High);
    assert!(validate_rule(&scoped, &[]).is_ok());

    // Actions are not allowed on gates.
    let err = validate_rule(
        &ok,
        &actions_for(&ok, &[(RuleActionKind::SetPriority, "high")]),
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("do not have actions"));

    // Manual approval is not allowed on gates.
    let mut manual = ok.clone();
    manual.approval_mode = ApprovalMode::Manual;
    let err = validate_rule(&manual, &[]).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("automatic"));

    // Target status is required.
    let mut no_target = ok.clone();
    no_target.trigger_to_status = None;
    assert_eq!(
        validate_rule(&no_target, &[]).unwrap_err().kind,
        ErrorKind::Validation
    );

    // from == to is rejected.
    let mut same = ok.clone();
    same.trigger_from_status = Some(TaskStatus::Done);
    assert_eq!(
        validate_rule(&same, &[]).unwrap_err().kind,
        ErrorKind::Validation
    );

    // condition_status is rejected (use from instead).
    let mut cond = ok.clone();
    cond.condition_status = Some(TaskStatus::Todo);
    assert_eq!(
        validate_rule(&cond, &[]).unwrap_err().kind,
        ErrorKind::Validation
    );

    // Requirement is required.
    let mut no_check = ok.clone();
    no_check.gate_check = None;
    let err = validate_rule(&no_check, &[]).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
    assert!(err.message.contains("requirement"));
}

#[test]
fn action_values_are_typed_and_bounded() {
    assert!(validate_action_value(RuleActionKind::SetStatus, "done").is_ok());
    assert_eq!(
        validate_action_value(RuleActionKind::SetStatus, "finished")
            .unwrap_err()
            .kind,
        ErrorKind::Validation
    );
    assert!(validate_action_value(RuleActionKind::SetPriority, "urgent").is_ok());
    assert!(validate_action_value(RuleActionKind::SetPriority, "critical").is_err());

    assert!(validate_action_value(RuleActionKind::SetEstimate, "0").is_ok());
    assert!(
        validate_action_value(RuleActionKind::SetEstimate, &MAX_ESTIMATE_MINUTES.to_string())
            .is_ok()
    );
    for bad in ["-1", "100001", "abc", "1.5"] {
        assert_eq!(
            validate_action_value(RuleActionKind::SetEstimate, bad)
                .unwrap_err()
                .kind,
            ErrorKind::Validation
        );
    }

    assert!(validate_action_value(RuleActionKind::SetDueInDays, "0").is_ok());
    assert!(
        validate_action_value(RuleActionKind::SetDueInDays, &MAX_DUE_IN_DAYS.to_string()).is_ok()
    );
    for bad in ["-1", "3651", "x"] {
        assert_eq!(
            validate_action_value(RuleActionKind::SetDueInDays, bad)
                .unwrap_err()
                .kind,
            ErrorKind::Validation
        );
    }

    let err = RuleAction::new("r1", RuleActionKind::SetPriority, "mega", 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);

    // Numeric values are stored in canonical form.
    assert_eq!(
        RuleAction::new("r1", RuleActionKind::SetDueInDays, " 003 ", 0)
            .unwrap()
            .value,
        "3"
    );
    assert_eq!(
        RuleAction::new("r1", RuleActionKind::SetEstimate, "045", 0)
            .unwrap()
            .value,
        "45"
    );
}

#[test]
fn rule_matches_task_created_and_priority_condition() {
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let t = task(TaskStatus::Todo, Priority::Medium);
    assert!(rule_matches(&r, &t, &MatchContext::TaskCreated));
    assert!(!rule_matches(
        &r,
        &t,
        &MatchContext::StatusChanged {
            from: TaskStatus::Todo,
            to: TaskStatus::InProgress,
        }
    ));
    assert!(!rule_matches(&r, &t, &MatchContext::ManualRun));

    let mut paused = r.clone();
    paused.enabled = false;
    assert!(!rule_matches(&paused, &t, &MatchContext::TaskCreated));

    let mut deleted = r.clone();
    deleted.deleted_at = Some(1);
    assert!(!rule_matches(&deleted, &t, &MatchContext::TaskCreated));

    // The matcher applies condition filters generically.
    let mut high_only = r.clone();
    high_only.condition_priority = Some(Priority::High);
    assert!(!rule_matches(&high_only, &t, &MatchContext::TaskCreated));
    assert!(rule_matches(
        &high_only,
        &task(TaskStatus::Todo, Priority::High),
        &MatchContext::TaskCreated
    ));

    let mut done_only = r.clone();
    done_only.condition_status = Some(TaskStatus::Done);
    assert!(!rule_matches(&done_only, &t, &MatchContext::TaskCreated));
    assert!(rule_matches(
        &done_only,
        &task(TaskStatus::Done, Priority::Medium),
        &MatchContext::TaskCreated
    ));
}

#[test]
fn rule_matches_status_changed_filters() {
    let mut r = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    let done = task(TaskStatus::Done, Priority::Medium);
    let in_progress_to_done = MatchContext::StatusChanged {
        from: TaskStatus::InProgress,
        to: TaskStatus::Done,
    };
    // No filters: any status change, but the snapshot must carry the new status.
    assert!(rule_matches(&r, &done, &in_progress_to_done));
    assert!(!rule_matches(
        &r,
        &task(TaskStatus::InProgress, Priority::Medium),
        &in_progress_to_done
    ));

    r.trigger_from_status = Some(TaskStatus::InProgress);
    assert!(rule_matches(&r, &done, &in_progress_to_done));
    assert!(!rule_matches(
        &r,
        &done,
        &MatchContext::StatusChanged {
            from: TaskStatus::Todo,
            to: TaskStatus::Done,
        }
    ));

    r.trigger_from_status = None;
    r.trigger_to_status = Some(TaskStatus::Done);
    assert!(rule_matches(
        &r,
        &done,
        &MatchContext::StatusChanged {
            from: TaskStatus::Todo,
            to: TaskStatus::Done,
        }
    ));
    assert!(!rule_matches(
        &r,
        &done,
        &MatchContext::StatusChanged {
            from: TaskStatus::Done,
            to: TaskStatus::Cancelled,
        }
    ));

    let manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    assert!(!rule_matches(&manual, &done, &in_progress_to_done));
}

#[test]
fn rule_matches_manual_only_in_manual_context() {
    let mut manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    manual.condition_priority = Some(Priority::High);
    let high = task(TaskStatus::Todo, Priority::High);
    assert!(rule_matches(&manual, &high, &MatchContext::ManualRun));
    assert!(!rule_matches(
        &manual,
        &task(TaskStatus::Todo, Priority::Low),
        &MatchContext::ManualRun
    ));
    assert!(!rule_matches(&manual, &high, &MatchContext::TaskCreated));
    assert!(!rule_matches(
        &manual,
        &high,
        &MatchContext::StatusChanged {
            from: TaskStatus::Todo,
            to: TaskStatus::Done,
        }
    ));
}

#[test]
fn gate_rules_never_match_events() {
    let gate = gate_rule("Gate", TaskStatus::Done, GateCheck::EstimateSet);
    let done = task(TaskStatus::Done, Priority::Medium);
    assert!(!rule_matches(&gate, &done, &MatchContext::TaskCreated));
    assert!(!rule_matches(
        &gate,
        &done,
        &MatchContext::StatusChanged {
            from: TaskStatus::InProgress,
            to: TaskStatus::Done,
        }
    ));
    assert!(!rule_matches(&gate, &done, &MatchContext::ManualRun));
}

#[test]
fn run_now_matches_covers_each_trigger() {
    let todo_low = task(TaskStatus::Todo, Priority::Low);
    let todo_high = task(TaskStatus::Todo, Priority::High);
    let done_high = task(TaskStatus::Done, Priority::High);

    // Task-created rules have no conditions and match every task right now.
    let created = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    assert!(run_now_matches(&created, &todo_low));
    assert!(run_now_matches(&created, &done_high));

    // Manual rules match on their conditions.
    let mut manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    manual.condition_status = Some(TaskStatus::Todo);
    manual.condition_priority = Some(Priority::Low);
    assert!(run_now_matches(&manual, &todo_low));
    assert!(!run_now_matches(&manual, &todo_high));
    assert!(!run_now_matches(&manual, &done_high));

    // Status-change rule with a target matches tasks currently in that status.
    let mut to_done = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    to_done.trigger_to_status = Some(TaskStatus::Done);
    assert!(!run_now_matches(&to_done, &todo_low));
    assert!(run_now_matches(&to_done, &done_high));

    // With only a from filter, tasks that have left that status match.
    let mut from_todo = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    from_todo.trigger_from_status = Some(TaskStatus::Todo);
    assert!(!run_now_matches(&from_todo, &todo_low));
    assert!(run_now_matches(&from_todo, &done_high));

    // No status filters: every task matches.
    let any_change = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    assert!(run_now_matches(&any_change, &todo_low));
    assert!(run_now_matches(&any_change, &done_high));

    // Priority condition still applies.
    let mut high_done = to_done.clone();
    high_done.condition_priority = Some(Priority::High);
    assert!(run_now_matches(&high_done, &done_high));
    let mut low_done = to_done.clone();
    low_done.condition_priority = Some(Priority::Low);
    assert!(!run_now_matches(&low_done, &done_high));

    // Gates never match, and paused or deleted rules never match.
    let gate = gate_rule("Gate", TaskStatus::Done, GateCheck::EstimateSet);
    assert!(!run_now_matches(&gate, &todo_low));
    assert!(!run_now_matches(&gate, &done_high));
    let mut paused = created.clone();
    paused.enabled = false;
    assert!(!run_now_matches(&paused, &todo_low));
    let mut deleted = created.clone();
    deleted.deleted_at = Some(1);
    assert!(!run_now_matches(&deleted, &todo_low));
}

#[test]
fn plan_event_applies_automatic_actions_and_skips_noops() {
    let t = task(TaskStatus::Todo, Priority::Medium);
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let actions = actions_for(
        &r,
        &[
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetEstimate, "45"),
            (RuleActionKind::SetDueInDays, "3"),
        ],
    );
    let pairs = vec![(r.clone(), actions)];
    let now = 1_000_000;
    let plan = plan_event(&pairs, &t, &MatchContext::TaskCreated, now).unwrap();
    assert!(plan.conflicts.is_empty());
    assert_eq!(
        plan.changes,
        vec![
            planned(RuleActionKind::SetPriority, "high"),
            planned(RuleActionKind::SetEstimate, "45"),
            planned(RuleActionKind::SetDueInDays, "3"),
        ]
    );
    assert_eq!(plan.outcomes.len(), 1);
    assert_eq!(plan.outcomes[0].rule_id, r.id);
    assert_eq!(plan.outcomes[0].applied.len(), 3);
    assert!(plan.outcomes[0].proposed.is_empty());
    assert!(plan.outcomes[0].conflicted.is_empty());

    // A task already in the target state makes every action a no-op: the rule
    // does not fire and produces no outcome.
    let mut settled = t.clone();
    settled.priority = Priority::High;
    settled.estimate_minutes = Some(45);
    settled.due_date = Some(now + 3 * MS_PER_DAY);
    let plan2 = plan_event(&pairs, &settled, &MatchContext::TaskCreated, now).unwrap();
    assert!(plan2.changes.is_empty());
    assert!(plan2.outcomes.is_empty());
}

#[test]
fn plan_event_queues_proposals_for_manual_approval() {
    let t = task(TaskStatus::Done, Priority::Medium);
    let mut r = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Manual);
    r.trigger_to_status = Some(TaskStatus::Done);
    let actions = actions_for(
        &r,
        &[
            (RuleActionKind::SetPriority, "low"),
            (RuleActionKind::SetEstimate, "15"),
        ],
    );
    let ctx = MatchContext::StatusChanged {
        from: TaskStatus::InProgress,
        to: TaskStatus::Done,
    };
    let plan = plan_event(&[(r.clone(), actions)], &t, &ctx, 0).unwrap();
    assert!(plan.changes.is_empty());
    assert!(plan.conflicts.is_empty());
    assert_eq!(plan.outcomes.len(), 1);
    assert!(plan.outcomes[0].applied.is_empty());
    assert!(plan.outcomes[0].conflicted.is_empty());
    assert_eq!(
        plan.outcomes[0].proposed,
        vec![
            planned(RuleActionKind::SetPriority, "low"),
            planned(RuleActionKind::SetEstimate, "15"),
        ]
    );
}

#[test]
fn plan_event_manual_approval_does_not_conflict_with_automatic_rules() {
    let t = task(TaskStatus::Todo, Priority::Medium);
    let auto = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let ask = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Manual);
    let pairs = vec![
        (
            auto.clone(),
            actions_for(&auto, &[(RuleActionKind::SetPriority, "high")]),
        ),
        (
            ask.clone(),
            actions_for(&ask, &[(RuleActionKind::SetPriority, "low")]),
        ),
    ];
    let plan = plan_event(&pairs, &t, &MatchContext::TaskCreated, 0).unwrap();
    assert!(plan.conflicts.is_empty());
    assert_eq!(plan.changes, vec![planned(RuleActionKind::SetPriority, "high")]);
    assert_eq!(plan.outcomes.len(), 2);
    assert_eq!(
        plan.outcomes[0].applied,
        vec![planned(RuleActionKind::SetPriority, "high")]
    );
    assert!(plan.outcomes[0].proposed.is_empty());
    assert_eq!(
        plan.outcomes[1].proposed,
        vec![planned(RuleActionKind::SetPriority, "low")]
    );
    assert!(plan.outcomes[1].applied.is_empty());
}

#[test]
fn plan_event_detects_conflicts_and_keeps_other_fields() {
    let t = task(TaskStatus::Todo, Priority::Medium);
    let mut raise = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    raise.name = "Raise".to_string();
    let mut lower = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    lower.name = "Lower".to_string();
    let estimate = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);

    let pairs = vec![
        (
            raise.clone(),
            actions_for(
                &raise,
                &[
                    (RuleActionKind::SetPriority, "high"),
                    (RuleActionKind::SetDueInDays, "2"),
                ],
            ),
        ),
        (
            lower.clone(),
            actions_for(&lower, &[(RuleActionKind::SetPriority, "low")]),
        ),
        (
            estimate.clone(),
            actions_for(&estimate, &[(RuleActionKind::SetEstimate, "30")]),
        ),
    ];
    let plan = plan_event(&pairs, &t, &MatchContext::TaskCreated, 0).unwrap();

    // Priority is contested and skipped; due date and estimate still apply.
    assert_eq!(
        plan.conflicts,
        vec![FieldConflict {
            kind: RuleActionKind::SetPriority,
            values: vec![
                (raise.id.clone(), "high".to_string()),
                (lower.id.clone(), "low".to_string()),
            ],
        }]
    );
    assert_eq!(
        plan.changes,
        vec![
            planned(RuleActionKind::SetDueInDays, "2"),
            planned(RuleActionKind::SetEstimate, "30"),
        ]
    );
    assert_eq!(plan.outcomes.len(), 3);
    assert_eq!(
        plan.outcomes[0].applied,
        vec![planned(RuleActionKind::SetDueInDays, "2")]
    );
    assert_eq!(
        plan.outcomes[0].conflicted,
        vec![planned(RuleActionKind::SetPriority, "high")]
    );
    assert!(plan.outcomes[1].applied.is_empty());
    assert_eq!(
        plan.outcomes[1].conflicted,
        vec![planned(RuleActionKind::SetPriority, "low")]
    );
    assert_eq!(
        plan.outcomes[2].applied,
        vec![planned(RuleActionKind::SetEstimate, "30")]
    );
    assert!(plan.outcomes[2].conflicted.is_empty());
}

#[test]
fn plan_event_same_value_from_two_rules_is_one_change() {
    let t = task(TaskStatus::Todo, Priority::Medium);
    let a = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let b = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let pairs = vec![
        (
            a.clone(),
            actions_for(&a, &[(RuleActionKind::SetPriority, "high")]),
        ),
        (
            b.clone(),
            actions_for(&b, &[(RuleActionKind::SetPriority, "high")]),
        ),
    ];
    let plan = plan_event(&pairs, &t, &MatchContext::TaskCreated, 0).unwrap();
    assert!(plan.conflicts.is_empty());
    assert_eq!(plan.changes, vec![planned(RuleActionKind::SetPriority, "high")]);
    assert_eq!(plan.outcomes.len(), 2);
    assert!(plan.outcomes.iter().all(|o| o.applied.len() == 1));
}

#[test]
fn plan_event_ignores_manual_and_gate_rules_and_rejects_manual_context() {
    let mut manual = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    manual.condition_status = Some(TaskStatus::Todo);
    let gate = gate_rule("Gate", TaskStatus::Done, GateCheck::EstimateSet);
    let pairs = vec![
        (
            manual.clone(),
            actions_for(&manual, &[(RuleActionKind::SetPriority, "high")]),
        ),
        (gate.clone(), vec![]),
    ];
    let t = task(TaskStatus::Todo, Priority::Medium);
    let plan = plan_event(&pairs, &t, &MatchContext::TaskCreated, 0).unwrap();
    assert!(plan.changes.is_empty());
    assert!(plan.outcomes.is_empty());

    let done = task(TaskStatus::Done, Priority::Medium);
    let plan = plan_event(
        &pairs,
        &done,
        &MatchContext::StatusChanged {
            from: TaskStatus::InProgress,
            to: TaskStatus::Done,
        },
        0,
    )
    .unwrap();
    assert!(plan.changes.is_empty());
    assert!(plan.outcomes.is_empty());

    let err = plan_event(&pairs, &t, &MatchContext::ManualRun, 0).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn effective_actions_and_preview_changes_flag_noops() {
    let mut t = task(TaskStatus::Todo, Priority::Low);
    t.estimate_minutes = Some(30);
    let r = rule_with(RuleTrigger::Manual, ApprovalMode::Manual);
    let actions = actions_for(
        &r,
        &[
            (RuleActionKind::SetStatus, "todo"),
            (RuleActionKind::SetPriority, "high"),
            (RuleActionKind::SetEstimate, "30"),
            (RuleActionKind::SetDueInDays, "2"),
        ],
    );
    let now = 5000;
    let effective = effective_actions(&t, &actions, now).unwrap();
    assert_eq!(
        effective,
        vec![
            planned(RuleActionKind::SetPriority, "high"),
            planned(RuleActionKind::SetDueInDays, "2"),
        ]
    );

    let preview = preview_changes(&t, &actions, now).unwrap();
    assert_eq!(preview.len(), 4);
    assert_eq!(
        preview[0],
        ActionPreview {
            kind: RuleActionKind::SetStatus,
            value: "todo".to_string(),
            current_value: "todo".to_string(),
            noop: true,
        }
    );
    assert!(!preview[1].noop);
    assert_eq!(preview[1].current_value, "low");
    assert!(preview[2].noop);
    assert_eq!(preview[2].current_value, "30");
    assert!(!preview[3].noop);
    assert_eq!(preview[3].current_value, "");
    assert_eq!(current_value(&t, RuleActionKind::SetDueInDays), "");
    assert_eq!(current_value(&t, RuleActionKind::SetEstimate), "30");
}

#[test]
fn is_noop_compares_due_target_to_now() {
    let mut t = task(TaskStatus::Todo, Priority::Medium);
    let now = 10_000;
    t.due_date = Some(now + 2 * MS_PER_DAY);
    let due = planned(RuleActionKind::SetDueInDays, "2");
    assert!(is_noop(&t, &due, now).unwrap());
    assert!(!is_noop(&t, &due, now + 1).unwrap());
    assert_eq!(due_target_ms("2", now).unwrap(), now + 2 * MS_PER_DAY);
    assert_eq!(due_target_ms("0", now).unwrap(), now);
    assert!(due_target_ms("-1", now).is_err());
}

#[test]
fn change_set_resolves_fields_and_rejects_conflicts() {
    let now = 1_000_000;
    let set = change_set(
        &[
            planned(RuleActionKind::SetStatus, "in_progress"),
            planned(RuleActionKind::SetPriority, "urgent"),
            planned(RuleActionKind::SetEstimate, "90"),
            planned(RuleActionKind::SetDueInDays, "1"),
        ],
        now,
    )
    .unwrap();
    assert_eq!(set.status, Some(TaskStatus::InProgress));
    assert_eq!(set.priority, Some(Priority::Urgent));
    assert_eq!(set.estimate_minutes, Some(90));
    assert_eq!(set.due_date, Some(now + MS_PER_DAY));
    assert!(!set.is_empty());

    assert!(change_set(&[], now).unwrap().is_empty());

    let err = change_set(
        &[
            planned(RuleActionKind::SetPriority, "high"),
            planned(RuleActionKind::SetPriority, "low"),
        ],
        now,
    )
    .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Conflict);

    let err = change_set(&[planned(RuleActionKind::SetStatus, "nope")], now).unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation);
}

#[test]
fn plan_run_now_filters_noops_and_counts_matched() {
    let mut r = Rule::new("proj-1", "Bulk", RuleTrigger::Manual, ApprovalMode::Manual).unwrap();
    r.condition_status = Some(TaskStatus::Todo);
    let actions = actions_for(&r, &[(RuleActionKind::SetPriority, "high")]);

    let mut a = task(TaskStatus::Todo, Priority::Low);
    a.title = "A".to_string();
    let mut b = task(TaskStatus::Todo, Priority::High);
    b.title = "B".to_string();
    let c = task(TaskStatus::Done, Priority::Low);

    let (matched, plans) = plan_run_now(&r, &actions, &[a.clone(), b, c], 0).unwrap();
    assert_eq!(matched, 2);
    assert_eq!(
        plans,
        vec![(a.id.clone(), vec![planned(RuleActionKind::SetPriority, "high")])]
    );

    // Automatic status-change rules run against tasks in the target status.
    let mut done_rule = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    done_rule.trigger_to_status = Some(TaskStatus::Done);
    let due = actions_for(&done_rule, &[(RuleActionKind::SetDueInDays, "1")]);
    let todo = task(TaskStatus::Todo, Priority::Low);
    let done = task(TaskStatus::Done, Priority::Low);
    let (matched, plans) = plan_run_now(&done_rule, &due, &[todo, done.clone()], 0).unwrap();
    assert_eq!(matched, 1);
    assert_eq!(
        plans,
        vec![(
            done.id.clone(),
            vec![planned(RuleActionKind::SetDueInDays, "1")]
        )]
    );
}

#[test]
fn gate_applies_and_blocks_for_estimate_check() {
    let mut t = task(TaskStatus::Todo, Priority::Medium);
    let g = gate_rule("Estimate before done", TaskStatus::Done, GateCheck::EstimateSet);
    assert!(gate_applies(&g, &t, TaskStatus::Done));
    assert!(!gate_applies(&g, &t, TaskStatus::InProgress));
    assert_eq!(
        gate_block(&g, &t, TaskStatus::Done, &[]),
        Some("the task has no estimate".to_string())
    );
    t.estimate_minutes = Some(0);
    assert!(
        gate_block(&g, &t, TaskStatus::Done, &[]).is_some(),
        "a zero estimate is not an estimate"
    );
    t.estimate_minutes = Some(30);
    assert_eq!(gate_block(&g, &t, TaskStatus::Done, &[]), None);

    // from filter limits the gate to tasks currently in that status.
    let mut from_gate = gate_rule("Review gate", TaskStatus::Done, GateCheck::EstimateSet);
    from_gate.trigger_from_status = Some(TaskStatus::InProgress);
    let todo = task(TaskStatus::Todo, Priority::Medium);
    assert!(!gate_applies(&from_gate, &todo, TaskStatus::Done));
    assert_eq!(gate_block(&from_gate, &todo, TaskStatus::Done, &[]), None);
    let in_progress = task(TaskStatus::InProgress, Priority::Medium);
    assert!(gate_applies(&from_gate, &in_progress, TaskStatus::Done));
    assert!(gate_block(&from_gate, &in_progress, TaskStatus::Done, &[]).is_some());

    // priority condition scopes the gate.
    let mut high_only = gate_rule(
        "High priority needs estimate",
        TaskStatus::Done,
        GateCheck::EstimateSet,
    );
    high_only.condition_priority = Some(Priority::High);
    assert!(!gate_applies(
        &high_only,
        &task(TaskStatus::Todo, Priority::Low),
        TaskStatus::Done
    ));
    assert!(gate_applies(
        &high_only,
        &task(TaskStatus::Todo, Priority::High),
        TaskStatus::Done
    ));

    // Paused, deleted and non-gate rules never guard transitions.
    let mut paused = g.clone();
    paused.enabled = false;
    assert!(!gate_applies(&paused, &todo, TaskStatus::Done));
    let mut deleted = g.clone();
    deleted.deleted_at = Some(1);
    assert!(!gate_applies(&deleted, &todo, TaskStatus::Done));
    let action_rule = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    assert!(!gate_applies(&action_rule, &todo, TaskStatus::Done));

    // A gate without a requirement blocks nothing.
    let mut no_check = g.clone();
    no_check.gate_check = None;
    assert_eq!(gate_block(&no_check, &todo, TaskStatus::Done, &[]), None);
}

#[test]
fn gate_blocks_for_unfinished_dependencies() {
    let t = task(TaskStatus::Todo, Priority::Medium);
    let g = gate_rule("Deps before done", TaskStatus::Done, GateCheck::DependenciesDone);
    assert_eq!(gate_block(&g, &t, TaskStatus::Done, &[]), None);
    let open = titles(&["Design", "Build"]);
    let reason = gate_block(&g, &t, TaskStatus::Done, &open).unwrap();
    assert_eq!(reason, "unfinished dependencies remain: Design, Build");
    assert_eq!(gate_block(&g, &t, TaskStatus::InProgress, &open), None);

    // The estimate check ignores the dependency list.
    let est = gate_rule("Estimate", TaskStatus::Done, GateCheck::EstimateSet);
    assert_eq!(
        gate_block(&est, &t, TaskStatus::Done, &open),
        Some("the task has no estimate".to_string())
    );
}

#[test]
fn first_gate_block_returns_first_blocking_gate_in_order() {
    let est = gate_rule("Need estimate", TaskStatus::Done, GateCheck::EstimateSet);
    let deps = gate_rule("Need deps", TaskStatus::Done, GateCheck::DependenciesDone);
    let other = gate_rule("Only cancel", TaskStatus::Cancelled, GateCheck::EstimateSet);
    let rules = vec![
        rec(other.clone(), vec![]),
        rec(est.clone(), vec![]),
        rec(deps.clone(), vec![]),
    ];
    let mut t = task(TaskStatus::Todo, Priority::Medium);
    let open = titles(&["Design"]);

    let block = first_gate_block(&rules, &t, TaskStatus::Done, &open).unwrap();
    assert_eq!(block.rule_id, est.id);
    assert_eq!(block.rule_name, "Need estimate");
    assert_eq!(
        block.message,
        "Gate “Need estimate”: the task has no estimate"
    );

    t.estimate_minutes = Some(10);
    let block = first_gate_block(&rules, &t, TaskStatus::Done, &open).unwrap();
    assert_eq!(block.rule_id, deps.id);
    assert_eq!(
        block.message,
        "Gate “Need deps”: unfinished dependencies remain: Design"
    );

    assert!(first_gate_block(&rules, &t, TaskStatus::Done, &[]).is_none());
    assert!(first_gate_block(&rules, &t, TaskStatus::InProgress, &open).is_none());
}

#[test]
fn find_activation_conflict_detects_same_scope_disagreement() {
    let mut existing_rule = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    existing_rule.name = "Raise".to_string();
    let existing_actions = actions_for(&existing_rule, &[(RuleActionKind::SetPriority, "high")]);
    let existing = vec![rec(existing_rule.clone(), existing_actions)];

    let make = |value: &str| {
        let mut r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
        r.name = "New".to_string();
        let actions = actions_for(&r, &[(RuleActionKind::SetPriority, value)]);
        (r, actions)
    };

    // Same scope, different value: conflicts, naming the other rule and values.
    let (r, actions) = make("low");
    let msg = find_activation_conflict(&r, &actions, &existing).unwrap();
    assert!(msg.contains("Raise"), "{msg}");
    assert!(msg.contains("priority"), "{msg}");
    assert!(msg.contains("high"), "{msg}");
    assert!(msg.contains("low"), "{msg}");

    // Same scope, same value: no conflict (rules agree).
    let (r, actions) = make("high");
    assert!(find_activation_conflict(&r, &actions, &existing).is_none());

    // Different action kinds do not conflict.
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Automatic);
    let actions = actions_for(&r, &[(RuleActionKind::SetEstimate, "30")]);
    assert!(find_activation_conflict(&r, &actions, &existing).is_none());

    // Different trigger: no conflict.
    let mut r = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    r.trigger_to_status = Some(TaskStatus::Done);
    let actions = actions_for(&r, &[(RuleActionKind::SetPriority, "low")]);
    assert!(find_activation_conflict(&r, &actions, &existing).is_none());

    // Manual-approval rules only queue proposals, so they never conflict up front.
    let r = rule_with(RuleTrigger::TaskCreated, ApprovalMode::Manual);
    let actions = actions_for(&r, &[(RuleActionKind::SetPriority, "low")]);
    assert!(find_activation_conflict(&r, &actions, &existing).is_none());

    // New rule disabled, or existing rule paused/deleted: no conflict.
    let (mut r, actions) = make("low");
    r.enabled = false;
    assert!(find_activation_conflict(&r, &actions, &existing).is_none());
    let (r, actions) = make("low");
    let mut paused_existing = existing.clone();
    paused_existing[0].rule.enabled = false;
    assert!(find_activation_conflict(&r, &actions, &paused_existing).is_none());
    let mut deleted_existing = existing.clone();
    deleted_existing[0].rule.deleted_at = Some(1);
    assert!(find_activation_conflict(&r, &actions, &deleted_existing).is_none());

    // Gates are not action rules: no activation conflict check.
    let gate = gate_rule("Gate", TaskStatus::Done, GateCheck::EstimateSet);
    assert!(find_activation_conflict(&gate, &[], &existing).is_none());

    // Status-change rules: identical scope conflicts, different from/to or
    // priority condition does not.
    let mut done_rule = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    done_rule.name = "Done high".to_string();
    done_rule.trigger_to_status = Some(TaskStatus::Done);
    let done_actions = actions_for(&done_rule, &[(RuleActionKind::SetPriority, "high")]);
    let done_existing = vec![rec(done_rule.clone(), done_actions)];

    let mut other = rule_with(RuleTrigger::StatusChanged, ApprovalMode::Automatic);
    other.trigger_to_status = Some(TaskStatus::Done);
    let other_actions = actions_for(&other, &[(RuleActionKind::SetPriority, "low")]);
    assert!(find_activation_conflict(&other, &other_actions, &done_existing).is_some());

    other.condition_priority = Some(Priority::High);
    let other_actions = actions_for(&other, &[(RuleActionKind::SetPriority, "low")]);
    assert!(find_activation_conflict(&other, &other_actions, &done_existing).is_none());

    other.condition_priority = None;
    other.trigger_from_status = Some(TaskStatus::InProgress);
    let other_actions = actions_for(&other, &[(RuleActionKind::SetPriority, "low")]);
    assert!(find_activation_conflict(&other, &other_actions, &done_existing).is_none());
}

#[test]
fn format_action_and_describe_actions_messages() {
    assert_eq!(
        format_action(RuleActionKind::SetStatus, "done"),
        "status → done"
    );
    assert_eq!(
        format_action(RuleActionKind::SetPriority, "high"),
        "priority → high"
    );
    assert_eq!(
        format_action(RuleActionKind::SetEstimate, "45"),
        "estimate → 45 min"
    );
    assert_eq!(
        format_action(RuleActionKind::SetDueInDays, "1"),
        "due date → in 1 day"
    );
    assert_eq!(
        format_action(RuleActionKind::SetDueInDays, "3"),
        "due date → in 3 days"
    );
    assert_eq!(
        describe_actions(&[
            planned(RuleActionKind::SetPriority, "high"),
            planned(RuleActionKind::SetDueInDays, "2"),
        ]),
        "priority → high; due date → in 2 days"
    );
    assert_eq!(describe_actions(&[]), "");
}
