//! Plan studio rules/automation engine (Stage A, FULL-APP-PLAN §2.1).
//! Pure domain types, validation, safeguards, gates, matching and planning.
//! No Tauri, no I/O: `automation` loads rules and persists the plans computed
//! here.
//!
//! Model:
//! - Action rules have a trigger (`task_created`, `status_changed`, or
//!   `manual`), an approval mode, and one to four actions (`set_status`,
//!   `set_priority`, `set_estimate`, `set_due_in_days`).
//!   - `automatic` rules apply when their trigger fires.
//!   - `manual`-approval rules queue pending proposals; the user approves or
//!     rejects each one.
//!   - `manual`-trigger rules never fire on events: the user previews them
//!     against current tasks and applies them explicitly.
//!   - Any action rule can be previewed (dry run) and applied to its current
//!     matches on explicit user request ([`run_now_matches`]).
//! - Gate rules (`status_gate`) guard a status transition: moving a task to
//!   the gate's target status is refused until the requirement holds —
//!   `estimate_set` (a positive estimate exists) or `dependencies_done`
//!   (every blocking dependency is done or cancelled). Gates take an optional
//!   `from` filter and priority condition, and have no actions.
//!
//! Safeguards:
//! - Excessive actions: at most [`MAX_RULE_ACTIONS`] actions per rule, one per
//!   task field; manual rules need at least one condition so they cannot touch
//!   every task in the project by accident.
//! - Conflicts: actions on the same field with different values are rejected
//!   at rule creation (`Conflict`); an automatic rule whose scope matches an
//!   enabled automatic rule but disagrees on a field value is rejected at
//!   creation ([`find_activation_conflict`]); at event time a field enabled
//!   automatic rules disagree on is skipped and reported in
//!   [`EventPlan::conflicts`].
//! - Loops: a `status_changed` rule cannot set status (`Conflict`), and the
//!   engine never re-evaluates rules against its own writes, so one event is
//!   at most one pass.
//! - Impossible shapes are rejected: task-created rules take no from/to or
//!   condition filters, status-change rules take no condition status filter,
//!   and from must differ from to.
//!
//! `set_due_in_days` values are resolved against the time the action is
//! applied (event time, or approval time for a proposal).

use serde::{Deserialize, Serialize};

use crate::core::domain::{new_id, now_ms, Priority, Task, TaskStatus};
use crate::error::{AppError, AppResult, ErrorKind};

/// At most this many actions per rule (one per task field).
pub const MAX_RULE_ACTIONS: usize = 4;
/// Largest accepted `set_due_in_days` value (10 years).
pub const MAX_DUE_IN_DAYS: i64 = 3650;
/// Largest accepted `set_estimate` value in minutes.
pub const MAX_ESTIMATE_MINUTES: i64 = 100_000;
pub const MS_PER_DAY: i64 = 86_400_000;

/// Run-history outcomes written to `rule_run.outcome`.
pub const OUTCOME_APPLIED: &str = "applied";
pub const OUTCOME_PROPOSED: &str = "proposed";
pub const OUTCOME_CONFLICT: &str = "conflict";
pub const OUTCOME_BLOCKED: &str = "blocked";
pub const OUTCOME_APPROVED: &str = "approved";
pub const OUTCOME_REJECTED: &str = "rejected";

fn require_non_empty(field: &str, value: &str) -> AppResult<()> {
    if value.trim().is_empty() {
        Err(AppError::new(
            ErrorKind::Validation,
            format!("{field} must not be empty"),
        ))
    } else {
        Ok(())
    }
}

fn validation(message: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Validation, message)
}

fn conflict(message: impl Into<String>) -> AppError {
    AppError::new(ErrorKind::Conflict, message)
}

fn parse_unsigned(value: &str, field: &str, max: i64) -> AppResult<i64> {
    let trimmed = value.trim();
    let parsed: i64 = trimmed
        .parse()
        .map_err(|_| validation(format!("{field} must be a whole number")))?;
    if !(0..=max).contains(&parsed) {
        return Err(validation(format!("{field} must be between 0 and {max}")));
    }
    Ok(parsed)
}

// ---------- Enums ----------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleTrigger {
    TaskCreated,
    StatusChanged,
    StatusGate,
    Manual,
}

impl RuleTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleTrigger::TaskCreated => "task_created",
            RuleTrigger::StatusChanged => "status_changed",
            RuleTrigger::StatusGate => "status_gate",
            RuleTrigger::Manual => "manual",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "task_created" => Ok(RuleTrigger::TaskCreated),
            "status_changed" => Ok(RuleTrigger::StatusChanged),
            "status_gate" => Ok(RuleTrigger::StatusGate),
            "manual" => Ok(RuleTrigger::Manual),
            _ => Err(validation(format!("unknown rule trigger: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalMode {
    Automatic,
    Manual,
}

impl ApprovalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ApprovalMode::Automatic => "automatic",
            ApprovalMode::Manual => "manual",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "automatic" => Ok(ApprovalMode::Automatic),
            "manual" => Ok(ApprovalMode::Manual),
            _ => Err(validation(format!("unknown approval mode: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateCheck {
    EstimateSet,
    DependenciesDone,
}

impl GateCheck {
    pub fn as_str(self) -> &'static str {
        match self {
            GateCheck::EstimateSet => "estimate_set",
            GateCheck::DependenciesDone => "dependencies_done",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "estimate_set" => Ok(GateCheck::EstimateSet),
            "dependencies_done" => Ok(GateCheck::DependenciesDone),
            _ => Err(validation(format!("unknown gate check: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleActionKind {
    SetStatus,
    SetPriority,
    SetEstimate,
    SetDueInDays,
}

impl RuleActionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RuleActionKind::SetStatus => "set_status",
            RuleActionKind::SetPriority => "set_priority",
            RuleActionKind::SetEstimate => "set_estimate",
            RuleActionKind::SetDueInDays => "set_due_in_days",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "set_status" => Ok(RuleActionKind::SetStatus),
            "set_priority" => Ok(RuleActionKind::SetPriority),
            "set_estimate" => Ok(RuleActionKind::SetEstimate),
            "set_due_in_days" => Ok(RuleActionKind::SetDueInDays),
            _ => Err(validation(format!("unknown rule action kind: {s}"))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Rejected,
}

impl ProposalStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ProposalStatus::Pending => "pending",
            ProposalStatus::Approved => "approved",
            ProposalStatus::Rejected => "rejected",
        }
    }
    pub fn parse(s: &str) -> AppResult<Self> {
        match s {
            "pending" => Ok(ProposalStatus::Pending),
            "approved" => Ok(ProposalStatus::Approved),
            "rejected" => Ok(ProposalStatus::Rejected),
            _ => Err(validation(format!("unknown proposal status: {s}"))),
        }
    }
}

// ---------- Entities ----------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleAction {
    pub id: String,
    pub rule_id: String,
    pub kind: RuleActionKind,
    pub value: String,
    pub position: i64,
    pub created_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl RuleAction {
    pub fn new(rule_id: &str, kind: RuleActionKind, value: &str, position: i64) -> AppResult<Self> {
        require_non_empty("rule_action rule_id", rule_id)?;
        let value = normalize_action_value(kind, value)?;
        Ok(Self {
            id: new_id(),
            rule_id: rule_id.to_string(),
            kind,
            value,
            position,
            created_at: now_ms(),
            deleted_at: None,
            revision: 0,
        })
    }
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("rule_action rule_id", &self.rule_id)?;
        validate_action_value(self.kind, &self.value)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub trigger_kind: RuleTrigger,
    pub trigger_from_status: Option<TaskStatus>,
    pub trigger_to_status: Option<TaskStatus>,
    pub condition_priority: Option<Priority>,
    pub condition_status: Option<TaskStatus>,
    pub gate_check: Option<GateCheck>,
    pub approval_mode: ApprovalMode,
    pub enabled: bool,
    pub position: i64,
    pub created_at: i64,
    pub updated_at: i64,
    pub deleted_at: Option<i64>,
    pub revision: i64,
}

impl Rule {
    pub fn new(
        project_id: &str,
        name: &str,
        trigger_kind: RuleTrigger,
        approval_mode: ApprovalMode,
    ) -> AppResult<Self> {
        require_non_empty("rule project_id", project_id)?;
        require_non_empty("rule name", name)?;
        let now = now_ms();
        Ok(Self {
            id: new_id(),
            project_id: project_id.to_string(),
            name: name.trim().to_string(),
            trigger_kind,
            trigger_from_status: None,
            trigger_to_status: None,
            condition_priority: None,
            condition_status: None,
            gate_check: None,
            approval_mode,
            enabled: true,
            position: 0,
            created_at: now,
            updated_at: now,
            deleted_at: None,
            revision: 0,
        })
    }

    /// Shape validation. Cross-action, loop and conflict safeguards live in
    /// [`validate_rule`] and [`find_activation_conflict`].
    pub fn validate(&self) -> AppResult<()> {
        require_non_empty("rule project_id", &self.project_id)?;
        require_non_empty("rule name", &self.name)?;
        match self.trigger_kind {
            RuleTrigger::TaskCreated => {
                if self.trigger_from_status.is_some() || self.trigger_to_status.is_some() {
                    return Err(validation(
                        "only status-change and gate rules can filter by from/to status",
                    ));
                }
                if self.condition_priority.is_some()
                    || self.condition_status.is_some()
                    || self.gate_check.is_some()
                {
                    return Err(validation(
                        "task-created rules cannot use conditions or gate checks (new tasks start as Todo with Medium priority)",
                    ));
                }
            }
            RuleTrigger::StatusChanged => {
                if self.gate_check.is_some() {
                    return Err(validation("only gate rules can set a gate check"));
                }
                if self.condition_status.is_some() {
                    return Err(validation(
                        "status-change rules filter status with from/to, not a condition",
                    ));
                }
                if self.trigger_from_status.is_some()
                    && self.trigger_from_status == self.trigger_to_status
                {
                    return Err(validation("from status and to status must differ"));
                }
            }
            RuleTrigger::Manual => {
                if self.trigger_from_status.is_some() || self.trigger_to_status.is_some() {
                    return Err(validation(
                        "only status-change and gate rules can filter by from/to status",
                    ));
                }
                if self.gate_check.is_some() {
                    return Err(validation("only gate rules can set a gate check"));
                }
                if self.approval_mode != ApprovalMode::Manual {
                    return Err(validation("manual rules require manual approval mode"));
                }
                if self.condition_priority.is_none() && self.condition_status.is_none() {
                    return Err(validation(
                        "manual rules need at least one condition (status or priority) so they cannot change every task at once",
                    ));
                }
            }
            RuleTrigger::StatusGate => {
                if self.approval_mode != ApprovalMode::Automatic {
                    return Err(validation(
                        "gate rules apply immediately (automatic approval mode)",
                    ));
                }
                if self.trigger_to_status.is_none() {
                    return Err(validation("a gate needs a target status to guard"));
                }
                if self.trigger_from_status.is_some()
                    && self.trigger_from_status == self.trigger_to_status
                {
                    return Err(validation("from status and to status must differ"));
                }
                if self.condition_status.is_some() {
                    return Err(validation(
                        "gate rules filter the current status with from, not a condition",
                    ));
                }
                if self.gate_check.is_none() {
                    return Err(validation(
                        "a gate needs a requirement (estimate_set or dependencies_done)",
                    ));
                }
            }
        }
        Ok(())
    }
}

/// A rule together with its ordered actions (the shape returned over IPC).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleWithActions {
    pub rule: Rule,
    pub actions: Vec<RuleAction>,
}

/// Wire input for `create_rule`; strings are parsed into typed enums so bad
/// input surfaces as a typed `Validation` error.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RuleActionInput {
    pub kind: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleProposal {
    pub id: String,
    pub project_id: String,
    pub rule_id: String,
    pub task_id: String,
    pub action_kind: RuleActionKind,
    pub value: String,
    pub status: ProposalStatus,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleRun {
    pub id: String,
    pub project_id: String,
    pub rule_id: String,
    pub task_id: Option<String>,
    pub trigger_kind: RuleTrigger,
    pub outcome: String,
    pub message: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionPreview {
    pub kind: RuleActionKind,
    pub value: String,
    pub current_value: String,
    pub noop: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulePreviewItem {
    pub task_id: String,
    pub task_title: String,
    pub changes: Vec<ActionPreview>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulePreview {
    pub rule_id: String,
    pub items: Vec<RulePreviewItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManualRunReport {
    pub rule_id: String,
    pub matched: usize,
    pub changed: usize,
}

// ---------- Validation + safeguards ----------

pub fn validate_action_value(kind: RuleActionKind, value: &str) -> AppResult<()> {
    match kind {
        RuleActionKind::SetStatus => {
            TaskStatus::parse(value)?;
            Ok(())
        }
        RuleActionKind::SetPriority => {
            Priority::parse(value)?;
            Ok(())
        }
        RuleActionKind::SetEstimate => {
            parse_unsigned(value, "estimate_minutes", MAX_ESTIMATE_MINUTES)?;
            Ok(())
        }
        RuleActionKind::SetDueInDays => {
            parse_unsigned(value, "due_in_days", MAX_DUE_IN_DAYS)?;
            Ok(())
        }
    }
}

/// Canonical stored form of an action value: enum strings stay as-is, numeric
/// values are trimmed and written without leading zeros (" 003 " → "3").
pub fn normalize_action_value(kind: RuleActionKind, value: &str) -> AppResult<String> {
    let value = value.trim();
    validate_action_value(kind, value)?;
    Ok(match kind {
        RuleActionKind::SetStatus | RuleActionKind::SetPriority => value.to_string(),
        RuleActionKind::SetEstimate => {
            parse_unsigned(value, "estimate_minutes", MAX_ESTIMATE_MINUTES)?.to_string()
        }
        RuleActionKind::SetDueInDays => {
            parse_unsigned(value, "due_in_days", MAX_DUE_IN_DAYS)?.to_string()
        }
    })
}

/// Full rule validation including safeguards. Called by the service before
/// any row is written.
pub fn validate_rule(rule: &Rule, actions: &[RuleAction]) -> AppResult<()> {
    rule.validate()?;
    if rule.trigger_kind == RuleTrigger::StatusGate {
        if !actions.is_empty() {
            return Err(validation("gate rules do not have actions"));
        }
        return Ok(());
    }
    if actions.is_empty() {
        return Err(validation("a rule needs at least one action"));
    }
    if actions.len() > MAX_RULE_ACTIONS {
        return Err(validation(format!(
            "a rule can have at most {MAX_RULE_ACTIONS} actions"
        )));
    }
    for action in actions {
        action.validate()?;
        if action.rule_id != rule.id {
            return Err(validation("action does not belong to rule"));
        }
    }
    for (i, a) in actions.iter().enumerate() {
        for b in &actions[i + 1..] {
            if a.kind == b.kind {
                if a.value == b.value {
                    return Err(validation(format!(
                        "duplicate action: {} is already set to {}",
                        a.kind.as_str(),
                        a.value
                    )));
                }
                return Err(conflict(format!(
                    "conflicting actions: {} is set to both {} and {}",
                    a.kind.as_str(),
                    a.value,
                    b.value
                )));
            }
        }
    }
    if rule.trigger_kind == RuleTrigger::StatusChanged
        && actions.iter().any(|a| a.kind == RuleActionKind::SetStatus)
    {
        return Err(conflict(
            "loop safeguard: a status-change rule cannot set status",
        ));
    }
    Ok(())
}

/// Activation-time conflict detection: an enabled automatic action rule that
/// has exactly the same scope as another enabled automatic rule, but sets a
/// field to a different value, would conflict on every matching event. Return
/// a message naming the other rule so creation can be refused up front.
pub fn find_activation_conflict(
    rule: &Rule,
    actions: &[RuleAction],
    existing: &[RuleWithActions],
) -> Option<String> {
    if !rule.enabled
        || rule.approval_mode != ApprovalMode::Automatic
        || !matches!(rule.trigger_kind, RuleTrigger::TaskCreated | RuleTrigger::StatusChanged)
    {
        return None;
    }
    for other in existing {
        let o = &other.rule;
        if !o.enabled
            || o.deleted_at.is_some()
            || o.approval_mode != ApprovalMode::Automatic
            || o.trigger_kind != rule.trigger_kind
        {
            continue;
        }
        if o.trigger_from_status != rule.trigger_from_status
            || o.trigger_to_status != rule.trigger_to_status
            || o.condition_priority != rule.condition_priority
            || o.condition_status != rule.condition_status
        {
            continue;
        }
        for action in actions {
            if let Some(theirs) = other.actions.iter().find(|b| b.kind == action.kind) {
                if theirs.value != action.value {
                    return Some(format!(
                        "conflicts with rule “{}”: {} is {} there and {} here",
                        o.name,
                        action.kind.as_str(),
                        theirs.value,
                        action.value
                    ));
                }
            }
        }
    }
    None
}

// ---------- Matching ----------

/// What just happened to the task (or that the user is running a manual rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchContext {
    TaskCreated,
    StatusChanged { from: TaskStatus, to: TaskStatus },
    ManualRun,
}

/// True when `rule` (enabled, not deleted) selects `task` under `context`.
/// Gate rules never match events; they are evaluated by [`gate_block`].
pub fn rule_matches(rule: &Rule, task: &Task, context: &MatchContext) -> bool {
    if !rule.enabled || rule.deleted_at.is_some() {
        return false;
    }
    match (rule.trigger_kind, context) {
        (RuleTrigger::TaskCreated, MatchContext::TaskCreated) => {}
        (RuleTrigger::StatusChanged, MatchContext::StatusChanged { from, to }) => {
            if task.status != *to {
                return false;
            }
            if let Some(f) = rule.trigger_from_status {
                if f != *from {
                    return false;
                }
            }
            if let Some(t) = rule.trigger_to_status {
                if t != *to {
                    return false;
                }
            }
        }
        (RuleTrigger::Manual, MatchContext::ManualRun) => {}
        _ => return false,
    }
    if let Some(p) = rule.condition_priority {
        if task.priority != p {
            return false;
        }
    }
    if let Some(s) = rule.condition_status {
        if task.status != s {
            return false;
        }
    }
    true
}

/// Matching for preview / run-now against the tasks that exist right now:
/// - `manual` and `task_created` rules match tasks that satisfy the rule's
///   conditions (task-created rules have none, so every task matches).
/// - `status_changed` rules match tasks currently in the target status; with
///   only a `from` filter they match tasks that have left that status; with
///   no filters they match every task.
/// - Gate rules never match (they have no actions).
pub fn run_now_matches(rule: &Rule, task: &Task) -> bool {
    if !rule.enabled || rule.deleted_at.is_some() {
        return false;
    }
    match rule.trigger_kind {
        RuleTrigger::TaskCreated | RuleTrigger::Manual => {}
        RuleTrigger::StatusChanged => {
            if let Some(to) = rule.trigger_to_status {
                if task.status != to {
                    return false;
                }
            } else if let Some(from) = rule.trigger_from_status {
                if task.status == from {
                    return false;
                }
            }
        }
        RuleTrigger::StatusGate => return false,
    }
    if let Some(p) = rule.condition_priority {
        if task.priority != p {
            return false;
        }
    }
    if let Some(s) = rule.condition_status {
        if task.status != s {
            return false;
        }
    }
    true
}

// ---------- Gates ----------

/// A gate that blocks a requested transition, with the message to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateBlock {
    pub rule_id: String,
    pub rule_name: String,
    pub message: String,
}

/// True when a gate rule guards the requested transition for this task,
/// regardless of whether its requirement is met.
pub fn gate_applies(rule: &Rule, task: &Task, target: TaskStatus) -> bool {
    if !rule.enabled || rule.deleted_at.is_some() || rule.trigger_kind != RuleTrigger::StatusGate
    {
        return false;
    }
    if rule.trigger_to_status != Some(target) {
        return false;
    }
    if let Some(from) = rule.trigger_from_status {
        if task.status != from {
            return false;
        }
    }
    if let Some(p) = rule.condition_priority {
        if task.priority != p {
            return false;
        }
    }
    if let Some(s) = rule.condition_status {
        if task.status != s {
            return false;
        }
    }
    true
}

/// Returns the reason a gate blocks the requested transition, or `None` when
/// the gate does not apply or its requirement is satisfied.
/// `open_dependency_titles` are the titles of unfinished blocking dependencies
/// of the task (only read by `dependencies_done` gates).
pub fn gate_block(
    rule: &Rule,
    task: &Task,
    target: TaskStatus,
    open_dependency_titles: &[String],
) -> Option<String> {
    if !gate_applies(rule, task, target) {
        return None;
    }
    let check = rule.gate_check?;
    match check {
        GateCheck::EstimateSet => {
            let has_estimate = task.estimate_minutes.unwrap_or(0) > 0;
            if has_estimate {
                None
            } else {
                Some("the task has no estimate".to_string())
            }
        }
        GateCheck::DependenciesDone => {
            if open_dependency_titles.is_empty() {
                None
            } else {
                Some(format!(
                    "unfinished dependencies remain: {}",
                    open_dependency_titles.join(", ")
                ))
            }
        }
    }
}

/// First blocking gate among `rules`, in list order.
pub fn first_gate_block(
    rules: &[RuleWithActions],
    task: &Task,
    target: TaskStatus,
    open_dependency_titles: &[String],
) -> Option<GateBlock> {
    for rec in rules {
        if let Some(reason) = gate_block(&rec.rule, task, target, open_dependency_titles) {
            return Some(GateBlock {
                rule_id: rec.rule.id.clone(),
                rule_name: rec.rule.name.clone(),
                message: format!("Gate “{}”: {}", rec.rule.name, reason),
            });
        }
    }
    None
}

// ---------- Action semantics ----------

/// An action reduced to its kind and canonical value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAction {
    pub kind: RuleActionKind,
    pub value: String,
}

impl PlannedAction {
    pub fn from_action(action: &RuleAction) -> Self {
        Self {
            kind: action.kind,
            value: action.value.clone(),
        }
    }
}

/// Resolved task fields for a set of planned changes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TaskChangeSet {
    pub status: Option<TaskStatus>,
    pub priority: Option<Priority>,
    pub estimate_minutes: Option<i64>,
    pub due_date: Option<i64>,
}

impl TaskChangeSet {
    pub fn is_empty(&self) -> bool {
        self.status.is_none()
            && self.priority.is_none()
            && self.estimate_minutes.is_none()
            && self.due_date.is_none()
    }
}

/// Target due date for a `set_due_in_days` value, relative to `now`.
pub fn due_target_ms(value: &str, now: i64) -> AppResult<i64> {
    let days = parse_unsigned(value, "due_in_days", MAX_DUE_IN_DAYS)?;
    Ok(now + days * MS_PER_DAY)
}

/// True when applying `action` would leave the task unchanged.
pub fn is_noop(task: &Task, action: &PlannedAction, now: i64) -> AppResult<bool> {
    Ok(match action.kind {
        RuleActionKind::SetStatus => TaskStatus::parse(&action.value)? == task.status,
        RuleActionKind::SetPriority => Priority::parse(&action.value)? == task.priority,
        RuleActionKind::SetEstimate => {
            let minutes = parse_unsigned(&action.value, "estimate_minutes", MAX_ESTIMATE_MINUTES)?;
            task.estimate_minutes == Some(minutes)
        }
        RuleActionKind::SetDueInDays => task.due_date == Some(due_target_ms(&action.value, now)?),
    })
}

/// Actions from `actions` that would actually change `task`.
pub fn effective_actions(
    task: &Task,
    actions: &[RuleAction],
    now: i64,
) -> AppResult<Vec<PlannedAction>> {
    let mut out = Vec::new();
    for action in actions {
        let planned = PlannedAction::from_action(action);
        if !is_noop(task, &planned, now)? {
            out.push(planned);
        }
    }
    Ok(out)
}

/// Resolves planned changes (at most one per field) into concrete task fields.
/// Defensive: conflicting values for the same field return `Conflict`.
pub fn change_set(changes: &[PlannedAction], now: i64) -> AppResult<TaskChangeSet> {
    let mut set = TaskChangeSet::default();
    for change in changes {
        match change.kind {
            RuleActionKind::SetStatus => {
                let value = TaskStatus::parse(&change.value)?;
                if set.status.is_some() && set.status != Some(value) {
                    return Err(conflict("conflicting values for status"));
                }
                set.status = Some(value);
            }
            RuleActionKind::SetPriority => {
                let value = Priority::parse(&change.value)?;
                if set.priority.is_some() && set.priority != Some(value) {
                    return Err(conflict("conflicting values for priority"));
                }
                set.priority = Some(value);
            }
            RuleActionKind::SetEstimate => {
                let value = parse_unsigned(&change.value, "estimate_minutes", MAX_ESTIMATE_MINUTES)?;
                if set.estimate_minutes.is_some() && set.estimate_minutes != Some(value) {
                    return Err(conflict("conflicting values for estimate"));
                }
                set.estimate_minutes = Some(value);
            }
            RuleActionKind::SetDueInDays => {
                let value = due_target_ms(&change.value, now)?;
                if set.due_date.is_some() && set.due_date != Some(value) {
                    return Err(conflict("conflicting values for due date"));
                }
                set.due_date = Some(value);
            }
        }
    }
    Ok(set)
}

/// Current value of the field `kind` targets, as a canonical string (empty
/// when unset, e.g. no due date or no estimate).
pub fn current_value(task: &Task, kind: RuleActionKind) -> String {
    match kind {
        RuleActionKind::SetStatus => task.status.as_str().to_string(),
        RuleActionKind::SetPriority => task.priority.as_str().to_string(),
        RuleActionKind::SetEstimate => task
            .estimate_minutes
            .map(|m| m.to_string())
            .unwrap_or_default(),
        RuleActionKind::SetDueInDays => task
            .due_date
            .map(|d| d.to_string())
            .unwrap_or_default(),
    }
}

/// Dry-run preview of a rule's actions against one task (no writes).
pub fn preview_changes(
    task: &Task,
    actions: &[RuleAction],
    now: i64,
) -> AppResult<Vec<ActionPreview>> {
    let mut out = Vec::new();
    for action in actions {
        let planned = PlannedAction::from_action(action);
        out.push(ActionPreview {
            kind: action.kind,
            value: action.value.clone(),
            current_value: current_value(task, action.kind),
            noop: is_noop(task, &planned, now)?,
        });
    }
    Ok(out)
}

// ---------- Event planning ----------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldConflict {
    pub kind: RuleActionKind,
    /// `(rule_id, value)` pairs that disagree.
    pub values: Vec<(String, String)>,
}

/// What one matched rule contributes to an event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleOutcome {
    pub rule_id: String,
    pub applied: Vec<PlannedAction>,
    pub conflicted: Vec<PlannedAction>,
    pub proposed: Vec<PlannedAction>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EventPlan {
    /// Non-conflicting changes to write to the task (one per field).
    pub changes: Vec<PlannedAction>,
    /// One entry per matched rule that has at least one effect.
    pub outcomes: Vec<RuleOutcome>,
    /// Fields where enabled automatic rules proposed different values; those
    /// fields are skipped.
    pub conflicts: Vec<FieldConflict>,
}

struct Candidate {
    rule_index: usize,
    approval: ApprovalMode,
    actions: Vec<PlannedAction>,
}

/// Plans the effect of an event on `task` for the project's rules.
///
/// - No-op actions are dropped; a rule with only no-ops does not fire.
/// - `manual`-approval rules queue proposals instead of changing the task.
/// - For `automatic` rules, a field two rules disagree on is skipped and
///   listed in [`EventPlan::conflicts`]; other fields still apply.
/// - Manual-trigger and gate rules never match events.
pub fn plan_event(
    rules: &[(Rule, Vec<RuleAction>)],
    task: &Task,
    context: &MatchContext,
    now: i64,
) -> AppResult<EventPlan> {
    if *context == MatchContext::ManualRun {
        return Err(validation(
            "manual runs use effective_actions, not event planning",
        ));
    }
    let mut candidates: Vec<Candidate> = Vec::new();
    for (idx, (rule, actions)) in rules.iter().enumerate() {
        if !rule_matches(rule, task, context) {
            continue;
        }
        let effective = effective_actions(task, actions, now)?;
        if effective.is_empty() {
            continue;
        }
        candidates.push(Candidate {
            rule_index: idx,
            approval: rule.approval_mode,
            actions: effective,
        });
    }

    // Values proposed per field by automatic rules.
    let mut values_by_kind: Vec<(RuleActionKind, Vec<String>)> = Vec::new();
    for candidate in candidates
        .iter()
        .filter(|c| c.approval == ApprovalMode::Automatic)
    {
        for action in &candidate.actions {
            match values_by_kind.iter_mut().find(|(kind, _)| *kind == action.kind) {
                Some((_, values)) => {
                    if !values.contains(&action.value) {
                        values.push(action.value.clone());
                    }
                }
                None => values_by_kind.push((action.kind, vec![action.value.clone()])),
            }
        }
    }

    let conflicts: Vec<FieldConflict> = values_by_kind
        .iter()
        .filter(|(_, values)| values.len() > 1)
        .map(|(kind, _)| {
            let mut values = Vec::new();
            for candidate in candidates
                .iter()
                .filter(|c| c.approval == ApprovalMode::Automatic)
            {
                for action in candidate.actions.iter().filter(|a| a.kind == *kind) {
                    values.push((
                        rules[candidate.rule_index].0.id.clone(),
                        action.value.clone(),
                    ));
                }
            }
            FieldConflict {
                kind: *kind,
                values,
            }
        })
        .collect();

    let mut changes: Vec<PlannedAction> = Vec::new();
    let mut outcomes: Vec<RuleOutcome> = Vec::new();
    for candidate in &candidates {
        let rule = &rules[candidate.rule_index].0;
        if candidate.approval == ApprovalMode::Manual {
            outcomes.push(RuleOutcome {
                rule_id: rule.id.clone(),
                applied: Vec::new(),
                conflicted: Vec::new(),
                proposed: candidate.actions.clone(),
            });
            continue;
        }
        let mut applied = Vec::new();
        let mut conflicted = Vec::new();
        for action in &candidate.actions {
            if conflicts.iter().any(|f| f.kind == action.kind) {
                conflicted.push(action.clone());
            } else {
                applied.push(action.clone());
                if !changes.iter().any(|c| c.kind == action.kind) {
                    changes.push(action.clone());
                }
            }
        }
        outcomes.push(RuleOutcome {
            rule_id: rule.id.clone(),
            applied,
            conflicted,
            proposed: Vec::new(),
        });
    }
    Ok(EventPlan {
        changes,
        outcomes,
        conflicts,
    })
}

/// Plans a run-now pass (preview/apply) over the project's current tasks, in
/// input order. Returns `(matched, plans)` where `matched` counts every task
/// selected by [`run_now_matches`] and `plans` holds only tasks where at least
/// one action would change something.
pub fn plan_run_now(
    rule: &Rule,
    actions: &[RuleAction],
    tasks: &[Task],
    now: i64,
) -> AppResult<(usize, Vec<(String, Vec<PlannedAction>)>)> {
    let mut matched = 0usize;
    let mut plans = Vec::new();
    for task in tasks {
        if !run_now_matches(rule, task) {
            continue;
        }
        matched += 1;
        let effective = effective_actions(task, actions, now)?;
        if !effective.is_empty() {
            plans.push((task.id.clone(), effective));
        }
    }
    Ok((matched, plans))
}

// ---------- Run-message formatting ----------

/// Short canonical description of one action, used in run-history messages.
pub fn format_action(kind: RuleActionKind, value: &str) -> String {
    match kind {
        RuleActionKind::SetStatus => format!("status → {value}"),
        RuleActionKind::SetPriority => format!("priority → {value}"),
        RuleActionKind::SetEstimate => format!("estimate → {value} min"),
        RuleActionKind::SetDueInDays => {
            if value.trim() == "1" {
                "due date → in 1 day".to_string()
            } else {
                format!("due date → in {} days", value.trim())
            }
        }
    }
}

pub fn describe_actions(actions: &[PlannedAction]) -> String {
    actions
        .iter()
        .map(|a| format_action(a.kind, &a.value))
        .collect::<Vec<_>>()
        .join("; ")
}
