/// Pure helpers for the Plan studio rules/automation view (Stage A):
/// option lists, form→draft normalization, draft validation mirroring the
/// Rust safeguards, and plain-language rule/action/preview formatting. No IPC,
/// no React.
import type {
  GateCheck,
  Priority,
  RuleActionKind,
  RuleApprovalMode,
  RulePreviewChange,
  RuleTriggerKind,
  TaskStatus,
} from '../../core-api/types';

export const STATUS_OPTIONS: TaskStatus[] = ['todo', 'in_progress', 'done', 'cancelled'];
export const PRIORITY_OPTIONS: Priority[] = ['low', 'medium', 'high', 'urgent'];
export const TRIGGER_OPTIONS: RuleTriggerKind[] = [
  'task_created',
  'status_changed',
  'status_gate',
  'manual',
];
export const ACTION_KIND_OPTIONS: RuleActionKind[] = [
  'set_status',
  'set_priority',
  'set_estimate',
  'set_due_in_days',
];
export const GATE_CHECK_OPTIONS: GateCheck[] = ['estimate_set', 'dependencies_done'];
export const MAX_RULE_ACTIONS = 4;
export const MAX_DUE_IN_DAYS = 3650;
export const MAX_ESTIMATE_MINUTES = 100_000;

export const STATUS_LABELS: Record<TaskStatus, string> = {
  todo: 'To do',
  in_progress: 'In progress',
  done: 'Done',
  cancelled: 'Cancelled',
};

export const PRIORITY_LABELS: Record<Priority, string> = {
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  urgent: 'Urgent',
};

export const TRIGGER_LABELS: Record<RuleTriggerKind, string> = {
  task_created: 'When a task is created',
  status_changed: 'When a task status changes',
  status_gate: 'Before a task enters a status (gate)',
  manual: 'Run on demand',
};

export const APPROVAL_LABELS: Record<RuleApprovalMode, string> = {
  automatic: 'Apply automatically',
  manual: 'Ask for approval first',
};

export const ACTION_KIND_LABELS: Record<RuleActionKind, string> = {
  set_status: 'Set status',
  set_priority: 'Set priority',
  set_estimate: 'Set estimate (minutes)',
  set_due_in_days: 'Set due date (days from now)',
};

export const GATE_CHECK_LABELS: Record<GateCheck, string> = {
  estimate_set: 'An estimate is set',
  dependencies_done: 'All blocking dependencies are done or cancelled',
};

const OUTCOME_LABELS: Record<string, string> = {
  applied: 'Applied',
  proposed: 'Needs approval',
  conflict: 'Conflict skipped',
  blocked: 'Blocked by gate',
  approved: 'Approved',
  rejected: 'Rejected',
};

export interface RuleDraftAction {
  kind: RuleActionKind;
  value: string;
}

/// Raw create-form state before it is normalized into a RuleDraft.
export interface RuleFormState {
  name: string;
  triggerKind: RuleTriggerKind;
  fromStatus: TaskStatus | '';
  toStatus: TaskStatus | '';
  conditionPriority: Priority | '';
  conditionStatus: TaskStatus | '';
  gateCheck: GateCheck | '';
  approvalMode: RuleApprovalMode;
  actions: RuleDraftAction[];
}

export interface RuleDraft {
  name: string;
  triggerKind: RuleTriggerKind;
  triggerFromStatus: TaskStatus | null;
  triggerToStatus: TaskStatus | null;
  conditionPriority: Priority | null;
  conditionStatus: TaskStatus | null;
  gateCheck: GateCheck | null;
  approvalMode: RuleApprovalMode;
  actions: RuleDraftAction[];
}

/// The subset of a stored rule or draft needed to describe it in plain
/// language.
export interface RuleShape {
  trigger_kind: RuleTriggerKind;
  trigger_from_status: TaskStatus | null;
  trigger_to_status: TaskStatus | null;
  condition_priority: Priority | null;
  condition_status: TaskStatus | null;
  gate_check: GateCheck | null;
  approval_mode: RuleApprovalMode;
}

/// Only status-change and gate rules filter by from/to status.
export function isStatusScoped(trigger: RuleTriggerKind): boolean {
  return trigger === 'status_changed' || trigger === 'status_gate';
}

/// Only on-demand (manual) rules filter tasks by a condition status.
export function allowsConditionStatus(trigger: RuleTriggerKind): boolean {
  return trigger === 'manual';
}

/// Only status-change and task-created rules offer an approval choice:
/// on-demand rules always ask for approval, gates apply immediately.
export function allowsApprovalChoice(trigger: RuleTriggerKind): boolean {
  return trigger === 'task_created' || trigger === 'status_changed';
}

/// On-demand rules always run only after explicit approval and gates always
/// apply immediately; the selectors are hidden for them and this keeps the
/// stored mode consistent.
export function effectiveApprovalMode(
  trigger: RuleTriggerKind,
  approval: RuleApprovalMode,
): RuleApprovalMode {
  if (trigger === 'manual') return 'manual';
  if (trigger === 'status_gate') return 'automatic';
  return approval;
}

/// Normalizes raw form state for the chosen trigger: fields that do not apply
/// to that trigger are dropped, so the draft matches the shapes the backend
/// accepts (mirrors the Rust rule-shape validation).
export function draftFromForm(form: RuleFormState): RuleDraft {
  const kind = form.triggerKind;
  return {
    name: form.name,
    triggerKind: kind,
    triggerFromStatus: isStatusScoped(kind) && form.fromStatus !== '' ? form.fromStatus : null,
    triggerToStatus: isStatusScoped(kind) && form.toStatus !== '' ? form.toStatus : null,
    conditionPriority:
      kind === 'task_created' || form.conditionPriority === '' ? null : form.conditionPriority,
    conditionStatus:
      allowsConditionStatus(kind) && form.conditionStatus !== '' ? form.conditionStatus : null,
    gateCheck: kind === 'status_gate' && form.gateCheck !== '' ? form.gateCheck : null,
    approvalMode: effectiveApprovalMode(kind, form.approvalMode),
    actions: kind === 'status_gate' ? [] : form.actions,
  };
}

/// Shape of a draft for the live plain-language preview.
export function shapeFromDraft(draft: RuleDraft): RuleShape {
  return {
    trigger_kind: draft.triggerKind,
    trigger_from_status: draft.triggerFromStatus,
    trigger_to_status: draft.triggerToStatus,
    condition_priority: draft.conditionPriority,
    condition_status: draft.conditionStatus,
    gate_check: draft.gateCheck,
    approval_mode: draft.approvalMode,
  };
}

/// Default value for a freshly chosen action kind in the create form.
export function defaultActionValue(kind: RuleActionKind): string {
  switch (kind) {
    case 'set_status':
      return 'in_progress';
    case 'set_priority':
      return 'high';
    case 'set_estimate':
      return '30';
    case 'set_due_in_days':
      return '3';
  }
}

/// Client-side mirror of the Rust action-value validation.
export function isValidActionValue(kind: RuleActionKind, value: string): boolean {
  const v = value.trim();
  if (kind === 'set_status') return (STATUS_OPTIONS as string[]).includes(v);
  if (kind === 'set_priority') return (PRIORITY_OPTIONS as string[]).includes(v);
  if (!/^\d+$/.test(v)) return false;
  const n = Number(v);
  if (kind === 'set_estimate') return n >= 0 && n <= MAX_ESTIMATE_MINUTES;
  return n >= 0 && n <= MAX_DUE_IN_DAYS;
}

/// Mirrors the Rust safeguards so the create button can stay disabled until
/// the draft is valid. Returns a message for the first problem, or null.
export function validateDraft(draft: RuleDraft): string | null {
  if (draft.name.trim() === '') return 'Rule name is required.';
  if (draft.triggerKind === 'status_gate') {
    if (draft.triggerToStatus === null) return 'A gate needs a target status to guard.';
    if (draft.triggerFromStatus !== null && draft.triggerFromStatus === draft.triggerToStatus) {
      return 'From status and to status must differ.';
    }
    if (draft.gateCheck === null) return 'Choose what the gate requires.';
    return null;
  }
  if (
    draft.triggerKind === 'status_changed' &&
    draft.triggerFromStatus !== null &&
    draft.triggerFromStatus === draft.triggerToStatus
  ) {
    return 'From status and to status must differ.';
  }
  if (draft.triggerKind === 'manual') {
    if (draft.conditionPriority === null && draft.conditionStatus === null) {
      return 'On-demand rules need at least one condition (status or priority).';
    }
  }
  if (draft.actions.length === 0) return 'Add at least one action.';
  if (draft.actions.length > MAX_RULE_ACTIONS) {
    return `A rule can have at most ${MAX_RULE_ACTIONS} actions.`;
  }
  const seen = new Map<RuleActionKind, string>();
  for (const action of draft.actions) {
    const value = action.value.trim();
    if (!isValidActionValue(action.kind, value)) {
      return `Enter a valid value for "${ACTION_KIND_LABELS[action.kind]}".`;
    }
    const previous = seen.get(action.kind);
    if (previous !== undefined) {
      return previous === value
        ? `Duplicate action: ${ACTION_KIND_LABELS[action.kind]} is listed twice.`
        : `Conflicting actions: ${ACTION_KIND_LABELS[action.kind]} has two different values.`;
    }
    seen.set(action.kind, value);
  }
  if (draft.triggerKind === 'status_changed' && seen.has('set_status')) {
    return 'A status-change rule cannot set status (it could loop).';
  }
  return null;
}

/// The proposed value of an action, formatted for display.
export function formatActionValue(kind: RuleActionKind, value: string): string {
  switch (kind) {
    case 'set_status':
      return STATUS_LABELS[value as TaskStatus] ?? value;
    case 'set_priority':
      return PRIORITY_LABELS[value as Priority] ?? value;
    case 'set_estimate':
      return `${value} min`;
    case 'set_due_in_days':
      return value === '1' ? 'in 1 day' : `in ${value} days`;
  }
}

/// A task's current field value (canonical wire value) formatted for display.
export function formatCurrentValue(kind: RuleActionKind, currentValue: string): string {
  if (currentValue === '') return 'not set';
  switch (kind) {
    case 'set_status':
      return STATUS_LABELS[currentValue as TaskStatus] ?? currentValue;
    case 'set_priority':
      return PRIORITY_LABELS[currentValue as Priority] ?? currentValue;
    case 'set_estimate':
      return `${currentValue} min`;
    case 'set_due_in_days': {
      const ms = Number(currentValue);
      if (!Number.isFinite(ms)) return currentValue;
      return new Date(ms).toLocaleDateString(undefined, {
        month: 'short',
        day: 'numeric',
        year: 'numeric',
      });
    }
  }
}

export function describeTrigger(rule: RuleShape): string {
  if (rule.trigger_kind === 'task_created') return 'When a task is created';
  if (rule.trigger_kind === 'manual') return 'When you run it on demand';
  const from =
    rule.trigger_from_status !== null ? STATUS_LABELS[rule.trigger_from_status] : null;
  const to = rule.trigger_to_status !== null ? STATUS_LABELS[rule.trigger_to_status] : null;
  if (rule.trigger_kind === 'status_gate') {
    if (from !== null && to !== null) return `Before a task moves from ${from} to ${to}`;
    if (to !== null) return `Before a task moves to ${to}`;
    return 'Before a task enters a status';
  }
  if (from !== null && to !== null) return `When a task moves from ${from} to ${to}`;
  if (to !== null) return `When a task moves to ${to}`;
  if (from !== null) return `When a task leaves ${from}`;
  return 'When a task status changes';
}

export function describeConditions(rule: RuleShape): string {
  const parts: string[] = [];
  if (rule.condition_status !== null) parts.push(`status is ${STATUS_LABELS[rule.condition_status]}`);
  if (rule.condition_priority !== null) {
    parts.push(`priority is ${PRIORITY_LABELS[rule.condition_priority]}`);
  }
  return parts.join(' and ');
}

export function describeAction(kind: RuleActionKind, value: string): string {
  switch (kind) {
    case 'set_status':
      return `set status to ${formatActionValue(kind, value)}`;
    case 'set_priority':
      return `set priority to ${formatActionValue(kind, value)}`;
    case 'set_estimate':
      return `set estimate to ${formatActionValue(kind, value)}`;
    case 'set_due_in_days':
      return `set due date to ${formatActionValue(kind, value)}`;
  }
}

/// What a gate rule requires before the guarded transition is allowed.
export function describeGate(check: GateCheck): string {
  switch (check) {
    case 'estimate_set':
      return 'block unless an estimate is set';
    case 'dependencies_done':
      return 'block unless all blocking dependencies are done or cancelled';
  }
}

/// The plain-language rule preview shown in the create form and rule list.
export function describeRule(
  rule: RuleShape,
  actions: Array<{ kind: RuleActionKind; value: string }>,
): string {
  let text = describeTrigger(rule);
  const conditions = describeConditions(rule);
  if (conditions !== '') text += ` (only if ${conditions})`;
  if (rule.trigger_kind === 'status_gate') {
    return `${text} → ${rule.gate_check === null ? 'blocks the move' : describeGate(rule.gate_check)}`;
  }
  const acts = actions.map((a) => describeAction(a.kind, a.value)).join(', ');
  text += ` → ${acts === '' ? 'no actions' : acts}`;
  if (rule.trigger_kind !== 'manual' && rule.approval_mode === 'manual') {
    text += ' — asks for approval first';
  }
  return text;
}

/// One dry-run change, e.g. "priority: Medium → High" or "status: Done (already satisfied)".
export function describePreviewChange(change: RulePreviewChange): string {
  const labels: Record<RuleActionKind, string> = {
    set_status: 'status',
    set_priority: 'priority',
    set_estimate: 'estimate',
    set_due_in_days: 'due date',
  };
  const label = labels[change.kind];
  const current = formatCurrentValue(change.kind, change.current_value);
  if (change.noop) return `${label}: ${current} (already satisfied)`;
  return `${label}: ${current} → ${formatActionValue(change.kind, change.value)}`;
}

export function outcomeLabel(outcome: string): string {
  return OUTCOME_LABELS[outcome] ?? outcome;
}
