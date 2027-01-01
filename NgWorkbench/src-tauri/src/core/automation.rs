//! Rules/automation service (Stage A): persistence for rules, proposals and
//! run history, plus the flows that fire rules. Commands stay thin adapters
//! and call into this module.
//!
//! Transaction boundaries:
//! - [`create_task`] and [`set_task_status`] write the task and apply the
//!   rules for that event in ONE transaction, so a task write and its
//!   automation side effects commit or roll back together.
//! - A blocking gate writes only a `blocked` run row (its own transaction) and
//!   leaves the task untouched; the caller gets a typed `Conflict` error.
//! - [`approve_rule_proposal`], [`reject_rule_proposal`] and [`run_rule`] each
//!   commit their task changes, proposal status and run rows together.

use rusqlite::{params, Connection, Row};

use crate::core::domain::{new_id, now_ms, Priority, Task, TaskStatus};
use crate::core::recurrence;
use crate::core::repositories;
use crate::core::rules::{
    self, ApprovalMode, GateBlock, GateCheck, MatchContext, PlannedAction, ProposalStatus, Rule,
    RuleAction, RuleActionKind, RuleProposal, RuleRun, RuleTrigger, RuleWithActions,
    TaskChangeSet,
};
use crate::error::{AppError, AppResult, ErrorKind};

fn text_parse_err(e: AppError) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(e))
}

// ---------- Rule persistence ----------

fn map_rule(row: &Row<'_>) -> rusqlite::Result<Rule> {
    let trigger_from_status = match row.get::<_, Option<String>>("trigger_from_status")? {
        Some(s) => Some(TaskStatus::parse(&s).map_err(text_parse_err)?),
        None => None,
    };
    let trigger_to_status = match row.get::<_, Option<String>>("trigger_to_status")? {
        Some(s) => Some(TaskStatus::parse(&s).map_err(text_parse_err)?),
        None => None,
    };
    let condition_priority = match row.get::<_, Option<String>>("condition_priority")? {
        Some(s) => Some(Priority::parse(&s).map_err(text_parse_err)?),
        None => None,
    };
    let condition_status = match row.get::<_, Option<String>>("condition_status")? {
        Some(s) => Some(TaskStatus::parse(&s).map_err(text_parse_err)?),
        None => None,
    };
    let gate_check = match row.get::<_, Option<String>>("gate_check")? {
        Some(s) => Some(GateCheck::parse(&s).map_err(text_parse_err)?),
        None => None,
    };
    Ok(Rule {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        name: row.get("name")?,
        trigger_kind: RuleTrigger::parse(&row.get::<_, String>("trigger_kind")?)
            .map_err(text_parse_err)?,
        trigger_from_status,
        trigger_to_status,
        condition_priority,
        condition_status,
        gate_check,
        approval_mode: ApprovalMode::parse(&row.get::<_, String>("approval_mode")?)
            .map_err(text_parse_err)?,
        enabled: row.get::<_, i64>("enabled")? != 0,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const RULE_COLS: &str = "id,project_id,name,trigger_kind,trigger_from_status,trigger_to_status,condition_priority,condition_status,gate_check,approval_mode,enabled,position,created_at,updated_at,deleted_at,revision";

fn insert_rule(conn: &Connection, r: &Rule, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO rule({RULE_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16)"
        ),
        params![
            r.id,
            r.project_id,
            r.name,
            r.trigger_kind.as_str(),
            r.trigger_from_status.map(|s| s.as_str()),
            r.trigger_to_status.map(|s| s.as_str()),
            r.condition_priority.map(|p| p.as_str()),
            r.condition_status.map(|s| s.as_str()),
            r.gate_check.map(|g| g.as_str()),
            r.approval_mode.as_str(),
            if r.enabled { 1 } else { 0 },
            r.position,
            r.created_at,
            r.updated_at,
            r.deleted_at,
            r.revision
        ],
    )?;
    Ok(())
}

fn map_rule_action(row: &Row<'_>) -> rusqlite::Result<RuleAction> {
    Ok(RuleAction {
        id: row.get("id")?,
        rule_id: row.get("rule_id")?,
        kind: RuleActionKind::parse(&row.get::<_, String>("kind")?).map_err(text_parse_err)?,
        value: row.get("value")?,
        position: row.get("position")?,
        created_at: row.get("created_at")?,
        deleted_at: row.get("deleted_at")?,
        revision: row.get("revision")?,
    })
}

const RULE_ACTION_COLS: &str = "id,rule_id,kind,value,position,created_at,deleted_at,revision";

fn insert_rule_action(conn: &Connection, a: &RuleAction, replace: bool) -> AppResult<()> {
    let verb = if replace { "INSERT OR REPLACE" } else { "INSERT" };
    conn.execute(
        &format!(
            "{verb} INTO rule_action({RULE_ACTION_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"
        ),
        params![
            a.id,
            a.rule_id,
            a.kind.as_str(),
            a.value,
            a.position,
            a.created_at,
            a.deleted_at,
            a.revision
        ],
    )?;
    Ok(())
}

fn load_rule_row(conn: &Connection, id: &str) -> AppResult<Option<Rule>> {
    let mut stmt = conn.prepare("SELECT * FROM rule WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_rule)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

fn load_rule_actions(conn: &Connection, rule_id: &str) -> AppResult<Vec<RuleAction>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM rule_action WHERE rule_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([rule_id], map_rule_action)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn require_active_rule(conn: &Connection, id: &str) -> AppResult<RuleWithActions> {
    let rule = load_rule_row(conn, id)?
        .filter(|r| r.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "rule not found"))?;
    let actions = load_rule_actions(conn, &rule.id)?;
    Ok(RuleWithActions { rule, actions })
}

/// Creates the rule and its ordered actions in one transaction after full
/// validation (loop/conflict/excessive-action safeguards and activation-time
/// conflict detection against the project's enabled automatic rules).
pub fn create_rule(
    conn: &Connection,
    rule: &Rule,
    actions: &[RuleAction],
) -> AppResult<RuleWithActions> {
    rules::validate_rule(rule, actions)?;
    let existing = list_rules(conn, &rule.project_id)?;
    if let Some(message) = rules::find_activation_conflict(rule, actions, &existing) {
        return Err(AppError::new(ErrorKind::Conflict, message));
    }
    let tx = conn.unchecked_transaction()?;
    insert_rule(&tx, rule, false)?;
    let mut stored = Vec::with_capacity(actions.len());
    for (idx, action) in actions.iter().enumerate() {
        let mut action = action.clone();
        action.position = idx as i64;
        insert_rule_action(&tx, &action, false)?;
        stored.push(action);
    }
    tx.commit()?;
    Ok(RuleWithActions {
        rule: rule.clone(),
        actions: stored,
    })
}

pub fn get_rule(conn: &Connection, id: &str) -> AppResult<Option<RuleWithActions>> {
    let rule = match load_rule_row(conn, id)?.filter(|r| r.deleted_at.is_none()) {
        Some(rule) => rule,
        None => return Ok(None),
    };
    let actions = load_rule_actions(conn, &rule.id)?;
    Ok(Some(RuleWithActions { rule, actions }))
}

pub fn list_rules(conn: &Connection, project_id: &str) -> AppResult<Vec<RuleWithActions>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM rule WHERE project_id=?1 AND deleted_at IS NULL ORDER BY position, created_at",
    )?;
    let rows = stmt.query_map([project_id], map_rule)?;
    let mut loaded = Vec::new();
    for r in rows {
        loaded.push(r?);
    }
    let mut out = Vec::with_capacity(loaded.len());
    for rule in loaded {
        let actions = load_rule_actions(conn, &rule.id)?;
        out.push(RuleWithActions { rule, actions });
    }
    Ok(out)
}

/// Pausing a rule (`enabled = false`) rejects its pending proposals so paused
/// rules never leave approvable suggestions behind.
pub fn set_rule_enabled(
    conn: &Connection,
    id: &str,
    enabled: bool,
) -> AppResult<RuleWithActions> {
    require_active_rule(conn, id)?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE rule SET enabled=?1, updated_at=?2, revision=revision+1 WHERE id=?3",
        params![if enabled { 1 } else { 0 }, now, id],
    )?;
    if !enabled {
        reject_pending_proposals_for_rule(&tx, id, now)?;
    }
    tx.commit()?;
    require_active_rule(conn, id)
}

/// Soft-deletes a rule and rejects its pending proposals in one transaction.
pub fn soft_delete_rule(conn: &Connection, id: &str) -> AppResult<()> {
    require_active_rule(conn, id)?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE rule SET deleted_at=?1, updated_at=?1, revision=revision+1 WHERE id=?2",
        params![now, id],
    )?;
    reject_pending_proposals_for_rule(&tx, id, now)?;
    tx.commit()?;
    Ok(())
}

fn reject_pending_proposals_for_rule(
    conn: &Connection,
    rule_id: &str,
    now: i64,
) -> AppResult<()> {
    conn.execute(
        "UPDATE rule_proposal SET status='rejected', resolved_at=?1, revision=revision+1 WHERE rule_id=?2 AND status='pending'",
        params![now, rule_id],
    )?;
    Ok(())
}

// ---------- Proposals + run history ----------

fn map_rule_proposal(row: &Row<'_>) -> rusqlite::Result<RuleProposal> {
    Ok(RuleProposal {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        rule_id: row.get("rule_id")?,
        task_id: row.get("task_id")?,
        action_kind: RuleActionKind::parse(&row.get::<_, String>("action_kind")?)
            .map_err(text_parse_err)?,
        value: row.get("value")?,
        status: ProposalStatus::parse(&row.get::<_, String>("status")?)
            .map_err(text_parse_err)?,
        created_at: row.get("created_at")?,
        resolved_at: row.get("resolved_at")?,
        revision: row.get("revision")?,
    })
}

const RULE_PROPOSAL_COLS: &str =
    "id,project_id,rule_id,task_id,action_kind,value,status,created_at,resolved_at,revision";

fn insert_rule_proposal(conn: &Connection, p: &RuleProposal) -> AppResult<()> {
    conn.execute(
        &format!(
            "INSERT INTO rule_proposal({RULE_PROPOSAL_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)"
        ),
        params![
            p.id,
            p.project_id,
            p.rule_id,
            p.task_id,
            p.action_kind.as_str(),
            p.value,
            p.status.as_str(),
            p.created_at,
            p.resolved_at,
            p.revision
        ],
    )?;
    Ok(())
}

fn pending_proposal_exists(
    conn: &Connection,
    rule_id: &str,
    task_id: &str,
    kind: RuleActionKind,
    value: &str,
) -> AppResult<bool> {
    let count: i64 = conn.query_row(
        "SELECT count(*) FROM rule_proposal WHERE rule_id=?1 AND task_id=?2 AND action_kind=?3 AND value=?4 AND status='pending'",
        params![rule_id, task_id, kind.as_str(), value],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

pub fn get_rule_proposal(conn: &Connection, id: &str) -> AppResult<Option<RuleProposal>> {
    let mut stmt = conn.prepare("SELECT * FROM rule_proposal WHERE id=?1")?;
    let mut rows = stmt.query_map([id], map_rule_proposal)?;
    match rows.next() {
        Some(r) => Ok(Some(r?)),
        None => Ok(None),
    }
}

pub fn list_pending_rule_proposals(
    conn: &Connection,
    project_id: &str,
) -> AppResult<Vec<RuleProposal>> {
    let mut stmt = conn.prepare(
        "SELECT * FROM rule_proposal WHERE project_id=?1 AND status='pending' ORDER BY created_at, id",
    )?;
    let rows = stmt.query_map([project_id], map_rule_proposal)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

fn map_rule_run(row: &Row<'_>) -> rusqlite::Result<RuleRun> {
    Ok(RuleRun {
        id: row.get("id")?,
        project_id: row.get("project_id")?,
        rule_id: row.get("rule_id")?,
        task_id: row.get("task_id")?,
        trigger_kind: RuleTrigger::parse(&row.get::<_, String>("trigger_kind")?)
            .map_err(text_parse_err)?,
        outcome: row.get("outcome")?,
        message: row.get("message")?,
        created_at: row.get("created_at")?,
    })
}

const RULE_RUN_COLS: &str = "id,project_id,rule_id,task_id,trigger_kind,outcome,message,created_at";

fn insert_rule_run(conn: &Connection, r: &RuleRun) -> AppResult<()> {
    conn.execute(
        &format!("INSERT INTO rule_run({RULE_RUN_COLS}) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)"),
        params![
            r.id,
            r.project_id,
            r.rule_id,
            r.task_id,
            r.trigger_kind.as_str(),
            r.outcome,
            r.message,
            r.created_at
        ],
    )?;
    Ok(())
}

/// Newest-first run history for a project (limit clamped to 1..=200).
pub fn list_rule_runs(conn: &Connection, project_id: &str, limit: i64) -> AppResult<Vec<RuleRun>> {
    let limit = limit.clamp(1, 200);
    let mut stmt = conn.prepare(
        "SELECT * FROM rule_run WHERE project_id=?1 ORDER BY created_at DESC, rowid DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![project_id, limit], map_rule_run)?;
    let mut out = Vec::new();
    for r in rows {
        out.push(r?);
    }
    Ok(out)
}

// ---------- Task flows that fire rules ----------

fn apply_task_change_set(
    conn: &Connection,
    task_id: &str,
    set: &TaskChangeSet,
    now: i64,
) -> AppResult<()> {
    if set.is_empty() {
        return Ok(());
    }
    conn.execute(
        "UPDATE task SET status=COALESCE(?1,status), priority=COALESCE(?2,priority), estimate_minutes=COALESCE(?3,estimate_minutes), due_date=COALESCE(?4,due_date), updated_at=?5, revision=revision+1 WHERE id=?6",
        params![
            set.status.map(|s| s.as_str()),
            set.priority.map(|p| p.as_str()),
            set.estimate_minutes,
            set.due_date,
            now,
            task_id
        ],
    )?;
    Ok(())
}

/// Evaluates and applies enabled rules for one event on `conn` (which may be
/// inside a caller-owned transaction). Automatic rules change the task in one
/// pass; manual-approval rules queue deduplicated pending proposals; fields
/// where automatic rules disagree are skipped and logged. The engine never
/// re-triggers on its own writes.
fn plan_and_apply_event(
    conn: &Connection,
    task: &Task,
    context: &MatchContext,
    now: i64,
) -> AppResult<()> {
    let pairs: Vec<(Rule, Vec<RuleAction>)> = list_rules(conn, &task.project_id)?
        .into_iter()
        .filter(|rec| rec.rule.enabled)
        .map(|rec| (rec.rule, rec.actions))
        .collect();
    if pairs.is_empty() {
        return Ok(());
    }
    let plan = rules::plan_event(&pairs, task, context, now)?;
    if plan.changes.is_empty() && plan.outcomes.is_empty() {
        return Ok(());
    }
    let trigger_kind = match context {
        MatchContext::TaskCreated => RuleTrigger::TaskCreated,
        MatchContext::StatusChanged { .. } => RuleTrigger::StatusChanged,
        MatchContext::ManualRun => RuleTrigger::Manual,
    };
    let rule_name = |rule_id: &str| -> String {
        pairs
            .iter()
            .find(|(rule, _)| rule.id == rule_id)
            .map(|(rule, _)| rule.name.clone())
            .unwrap_or_else(|| "another rule".to_string())
    };
    if !plan.changes.is_empty() {
        let set = rules::change_set(&plan.changes, now)?;
        apply_task_change_set(conn, &task.id, &set, now)?;
    }
    let log_run = |rule_id: &str, outcome: &str, message: String| -> AppResult<()> {
        insert_rule_run(
            conn,
            &RuleRun {
                id: new_id(),
                project_id: task.project_id.clone(),
                rule_id: rule_id.to_string(),
                task_id: Some(task.id.clone()),
                trigger_kind,
                outcome: outcome.to_string(),
                message,
                created_at: now,
            },
        )
    };
    for outcome in &plan.outcomes {
        if !outcome.proposed.is_empty() {
            let mut created = 0usize;
            for action in &outcome.proposed {
                if !pending_proposal_exists(
                    conn,
                    &outcome.rule_id,
                    &task.id,
                    action.kind,
                    &action.value,
                )? {
                    insert_rule_proposal(
                        conn,
                        &RuleProposal {
                            id: new_id(),
                            project_id: task.project_id.clone(),
                            rule_id: outcome.rule_id.clone(),
                            task_id: task.id.clone(),
                            action_kind: action.kind,
                            value: action.value.clone(),
                            status: ProposalStatus::Pending,
                            created_at: now,
                            resolved_at: None,
                            revision: 0,
                        },
                    )?;
                    created += 1;
                }
            }
            if created > 0 {
                log_run(
                    &outcome.rule_id,
                    rules::OUTCOME_PROPOSED,
                    format!("awaiting approval: {}", rules::describe_actions(&outcome.proposed)),
                )?;
            }
        }
        if !outcome.applied.is_empty() {
            log_run(
                &outcome.rule_id,
                rules::OUTCOME_APPLIED,
                rules::describe_actions(&outcome.applied),
            )?;
        }
        if !outcome.conflicted.is_empty() {
            let mut parts = Vec::new();
            for action in &outcome.conflicted {
                let others: Vec<String> = plan
                    .conflicts
                    .iter()
                    .filter(|c| c.kind == action.kind)
                    .flat_map(|c| c.values.iter())
                    .filter(|(rule_id, _)| rule_id != &outcome.rule_id)
                    .map(|(rule_id, value)| format!("{} → {value}", rule_name(rule_id)))
                    .collect();
                parts.push(format!(
                    "{} skipped (conflicts with {})",
                    rules::format_action(action.kind, &action.value),
                    others.join(", ")
                ));
            }
            log_run(&outcome.rule_id, rules::OUTCOME_CONFLICT, parts.join("; "))?;
        }
    }
    Ok(())
}

/// Fires enabled action rules for one task event in its own transaction. The
/// create/status flows below call the same logic inside their transaction.
pub fn apply_event_rules(
    conn: &Connection,
    task: &Task,
    context: &MatchContext,
) -> AppResult<()> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    plan_and_apply_event(&tx, task, context, now)?;
    tx.commit()?;
    Ok(())
}

/// Creates a task and fires enabled `task_created` rules in ONE transaction.
/// Returns the task after automation (priority, due date, estimate or status
/// may have been set by rules).
pub fn create_task(
    conn: &Connection,
    project_id: &str,
    title: &str,
    parent_task_id: Option<String>,
    estimate_minutes: Option<i64>,
) -> AppResult<Task> {
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    let project = repositories::get_project(&tx, project_id)?
        .filter(|p| p.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "project not found"))?;
    if let Some(parent) = &parent_task_id {
        repositories::get_task(&tx, parent)?
            .filter(|t| t.deleted_at.is_none())
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "parent task not found"))?;
    }
    let mut task = Task::new(&project.id, title)?;
    task.parent_task_id = parent_task_id;
    task.estimate_minutes = estimate_minutes;
    task.validate()?;
    task.position = repositories::next_position(&tx, "task")?;
    repositories::insert_task(&tx, &task, false)?;
    plan_and_apply_event(&tx, &task, &MatchContext::TaskCreated, now)?;
    let after = repositories::get_task(&tx, &task.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    // A task_created rule may complete a task; recurring tasks repeat from here too.
    spawn_next_occurrence_on_done(&tx, &task, &after, now)?;
    tx.commit()?;
    Ok(after)
}

fn open_dependency_titles(conn: &Connection, task: &Task) -> AppResult<Vec<String>> {
    let mut titles = Vec::new();
    for dep in repositories::list_task_dependencies(conn, &task.id)? {
        let Some(dep_task) = repositories::get_task(conn, &dep.depends_on_task_id)? else {
            continue;
        };
        if dep_task.deleted_at.is_some() {
            continue;
        }
        if !matches!(dep_task.status, TaskStatus::Done | TaskStatus::Cancelled) {
            titles.push(dep_task.title);
        }
    }
    Ok(titles)
}

fn gate_check(conn: &Connection, task: &Task, target: TaskStatus) -> AppResult<Option<GateBlock>> {
    let gates: Vec<RuleWithActions> = list_rules(conn, &task.project_id)?
        .into_iter()
        .filter(|rec| rec.rule.enabled && rec.rule.trigger_kind == RuleTrigger::StatusGate)
        .collect();
    if gates.is_empty() {
        return Ok(None);
    }
    let needs_dependencies = gates.iter().any(|rec| {
        rec.rule.gate_check == Some(GateCheck::DependenciesDone)
            && rules::gate_applies(&rec.rule, task, target)
    });
    let open_titles = if needs_dependencies {
        open_dependency_titles(conn, task)?
    } else {
        Vec::new()
    };
    Ok(rules::first_gate_block(&gates, task, target, &open_titles))
}

/// The one place that turns "a recurring task landed on Done" into its next
/// occurrence. Every write path that can complete a task calls it inside its
/// own transaction after the writes: direct status changes, automatic rules,
/// Run now, and approved proposals. A transition that starts at Done (for
/// example re-completing a reopened task) spawns nothing, and nothing is
/// spawned while the series already has an open occurrence, so reopening and
/// completing the same task again never duplicates the series. The spawned
/// task does not fire task-created or status-change rules.
fn spawn_next_occurrence_on_done(
    conn: &Connection,
    before: &Task,
    after: &Task,
    now: i64,
) -> AppResult<()> {
    if before.status == TaskStatus::Done || after.status != TaskStatus::Done {
        return Ok(());
    }
    let Some(mut next) = recurrence::spawn_occurrence(after, now) else {
        return Ok(());
    };
    let series_has_open_occurrence = repositories::list_tasks(conn, &after.project_id)?
        .iter()
        .any(|t| {
            t.id != after.id
                && matches!(t.status, TaskStatus::Todo | TaskStatus::InProgress)
                && t.title == after.title
                && t.parent_task_id == after.parent_task_id
                && t.recurrence_freq == after.recurrence_freq
                && t.recurrence_interval == after.recurrence_interval
                && t.recurrence_until == after.recurrence_until
        });
    if series_has_open_occurrence {
        return Ok(());
    }
    next.position = repositories::next_position(conn, "task")?;
    repositories::insert_task(conn, &next, false)?;
    Ok(())
}

/// Changes a task's status. Setting the status it already has is a no-op.
/// Enabled gate rules for the target status are checked next: a blocking gate
/// logs a `blocked` run row and returns `Conflict` without touching the task.
/// Otherwise the status write and the enabled `status_changed` rules run in
/// ONE transaction. When the task ends in Done (requested directly or set by
/// an automatic rule), a recurring task's next occurrence is created in that
/// same transaction through [`spawn_next_occurrence_on_done`]; the spawned
/// task does not fire task-created or status-change rules.
pub fn set_task_status(conn: &Connection, id: &str, target: TaskStatus) -> AppResult<Task> {
    let now = now_ms();
    let before = repositories::get_task(conn, id)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    if before.status == target {
        return Ok(before);
    }
    if let Some(block) = gate_check(conn, &before, target)? {
        let tx = conn.unchecked_transaction()?;
        insert_rule_run(
            &tx,
            &RuleRun {
                id: new_id(),
                project_id: before.project_id.clone(),
                rule_id: block.rule_id.clone(),
                task_id: Some(before.id.clone()),
                trigger_kind: RuleTrigger::StatusGate,
                outcome: rules::OUTCOME_BLOCKED.to_string(),
                message: block.message.clone(),
                created_at: now,
            },
        )?;
        tx.commit()?;
        return Err(AppError::new(ErrorKind::Conflict, block.message));
    }
    let tx = conn.unchecked_transaction()?;
    repositories::write_task_status(&tx, &before.id, target, now)?;
    let updated = repositories::get_task(&tx, &before.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    plan_and_apply_event(
        &tx,
        &updated,
        &MatchContext::StatusChanged {
            from: before.status,
            to: target,
        },
        now,
    )?;
    let after = repositories::get_task(&tx, &before.id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    spawn_next_occurrence_on_done(&tx, &before, &after, now)?;
    tx.commit()?;
    Ok(after)
}

// ---------- Preview / run-now (explicit user approval) ----------

/// Dry run of an action rule against the project's current tasks
/// ([`rules::run_now_matches`]). No writes. Gate rules have nothing to
/// preview and are rejected with `Validation`.
pub fn preview_rule(conn: &Connection, rule_id: &str) -> AppResult<rules::RulePreview> {
    let rec = require_active_rule(conn, rule_id)?;
    if rec.rule.trigger_kind == RuleTrigger::StatusGate {
        return Err(AppError::new(
            ErrorKind::Validation,
            "gate rules block transitions and have no actions to preview",
        ));
    }
    if !rec.rule.enabled {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule is paused; enable it to preview or run",
        ));
    }
    let now = now_ms();
    let tasks = repositories::list_tasks(conn, &rec.rule.project_id)?;
    let mut items = Vec::new();
    for task in &tasks {
        if !rules::run_now_matches(&rec.rule, task) {
            continue;
        }
        items.push(rules::RulePreviewItem {
            task_id: task.id.clone(),
            task_title: task.title.clone(),
            changes: rules::preview_changes(task, &rec.actions, now)?,
        });
    }
    Ok(rules::RulePreview {
        rule_id: rule_id.to_string(),
        items,
    })
}

/// Applies an action rule to every task it currently matches, in one
/// transaction. No-ops are skipped and not logged. This is the explicit
/// approval step after a preview; automatic rules fire on events, this runs
/// them against existing tasks on request.
pub fn run_rule(conn: &Connection, rule_id: &str) -> AppResult<rules::ManualRunReport> {
    let rec = require_active_rule(conn, rule_id)?;
    if rec.rule.trigger_kind == RuleTrigger::StatusGate {
        return Err(AppError::new(
            ErrorKind::Validation,
            "gate rules block transitions and cannot be run on demand",
        ));
    }
    if !rec.rule.enabled {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule is paused; enable it before running",
        ));
    }
    let now = now_ms();
    let tasks = repositories::list_tasks(conn, &rec.rule.project_id)?;
    let (matched, plans) = rules::plan_run_now(&rec.rule, &rec.actions, &tasks, now)?;
    let tx = conn.unchecked_transaction()?;
    for (task_id, changes) in &plans {
        let set = rules::change_set(changes, now)?;
        apply_task_change_set(&tx, task_id, &set, now)?;
        if let Some(before) = tasks.iter().find(|t| t.id == *task_id) {
            let after = repositories::get_task(&tx, task_id)?
                .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
            spawn_next_occurrence_on_done(&tx, before, &after, now)?;
        }
        insert_rule_run(
            &tx,
            &RuleRun {
                id: new_id(),
                project_id: rec.rule.project_id.clone(),
                rule_id: rule_id.to_string(),
                task_id: Some(task_id.clone()),
                trigger_kind: rec.rule.trigger_kind,
                outcome: rules::OUTCOME_APPLIED.to_string(),
                message: rules::describe_actions(changes),
                created_at: now,
            },
        )?;
    }
    tx.commit()?;
    Ok(rules::ManualRunReport {
        rule_id: rule_id.to_string(),
        matched,
        changed: plans.len(),
    })
}

// ---------- Proposal approval ----------

/// Approves a pending proposal: applies its single action to the task (if it
/// would change anything), marks the proposal approved, and logs the run — in
/// one transaction.
pub fn approve_rule_proposal(conn: &Connection, id: &str) -> AppResult<RuleProposal> {
    let proposal = get_rule_proposal(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "rule proposal not found"))?;
    if proposal.status != ProposalStatus::Pending {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule proposal is already resolved",
        ));
    }
    let rec = require_active_rule(conn, &proposal.rule_id)?;
    if !rec.rule.enabled {
        return Err(AppError::new(ErrorKind::Conflict, "rule is paused"));
    }
    let task = repositories::get_task(conn, &proposal.task_id)?
        .filter(|t| t.deleted_at.is_none())
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
    let now = now_ms();
    let planned = PlannedAction {
        kind: proposal.action_kind,
        value: proposal.value.clone(),
    };
    let set = rules::change_set(std::slice::from_ref(&planned), now)?;
    let noop = rules::is_noop(&task, &planned, now)?;
    let tx = conn.unchecked_transaction()?;
    if !noop {
        apply_task_change_set(&tx, &task.id, &set, now)?;
        let after = repositories::get_task(&tx, &task.id)?
            .ok_or_else(|| AppError::new(ErrorKind::NotFound, "task not found"))?;
        spawn_next_occurrence_on_done(&tx, &task, &after, now)?;
    }
    let updated = tx.execute(
        "UPDATE rule_proposal SET status='approved', resolved_at=?1, revision=revision+1 WHERE id=?2 AND status='pending'",
        params![now, id],
    )?;
    if updated == 0 {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule proposal is already resolved",
        ));
    }
    let action_text = rules::format_action(proposal.action_kind, &proposal.value);
    insert_rule_run(
        &tx,
        &RuleRun {
            id: new_id(),
            project_id: proposal.project_id.clone(),
            rule_id: rec.rule.id.clone(),
            task_id: Some(task.id.clone()),
            trigger_kind: rec.rule.trigger_kind,
            outcome: rules::OUTCOME_APPROVED.to_string(),
            message: if noop {
                format!("{action_text} (already satisfied)")
            } else {
                action_text
            },
            created_at: now,
        },
    )?;
    tx.commit()?;
    get_rule_proposal(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "rule proposal not found"))
}

/// Rejects a pending proposal without touching the task.
pub fn reject_rule_proposal(conn: &Connection, id: &str) -> AppResult<RuleProposal> {
    let proposal = get_rule_proposal(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "rule proposal not found"))?;
    if proposal.status != ProposalStatus::Pending {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule proposal is already resolved",
        ));
    }
    let rec = require_active_rule(conn, &proposal.rule_id)?;
    let now = now_ms();
    let tx = conn.unchecked_transaction()?;
    let updated = tx.execute(
        "UPDATE rule_proposal SET status='rejected', resolved_at=?1, revision=revision+1 WHERE id=?2 AND status='pending'",
        params![now, id],
    )?;
    if updated == 0 {
        return Err(AppError::new(
            ErrorKind::Conflict,
            "rule proposal is already resolved",
        ));
    }
    insert_rule_run(
        &tx,
        &RuleRun {
            id: new_id(),
            project_id: proposal.project_id.clone(),
            rule_id: rec.rule.id.clone(),
            task_id: Some(proposal.task_id.clone()),
            trigger_kind: rec.rule.trigger_kind,
            outcome: rules::OUTCOME_REJECTED.to_string(),
            message: format!(
                "rejected {}",
                rules::format_action(proposal.action_kind, &proposal.value)
            ),
            created_at: now,
        },
    )?;
    tx.commit()?;
    get_rule_proposal(conn, id)?
        .ok_or_else(|| AppError::new(ErrorKind::NotFound, "rule proposal not found"))
}
