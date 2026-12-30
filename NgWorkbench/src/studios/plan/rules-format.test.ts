import { describe, it, expect } from 'vitest';
import type { RulePreviewChange } from '../../core-api/types';
import {
  ACTION_KIND_OPTIONS,
  GATE_CHECK_OPTIONS,
  MAX_DUE_IN_DAYS,
  MAX_ESTIMATE_MINUTES,
  MAX_RULE_ACTIONS,
  TRIGGER_OPTIONS,
  allowsApprovalChoice,
  allowsConditionStatus,
  defaultActionValue,
  describeAction,
  describeGate,
  describePreviewChange,
  describeRule,
  describeTrigger,
  draftFromForm,
  effectiveApprovalMode,
  formatActionValue,
  formatCurrentValue,
  isStatusScoped,
  isValidActionValue,
  outcomeLabel,
  shapeFromDraft,
  validateDraft,
} from './rules-format';
import type { RuleDraft, RuleFormState, RuleShape } from './rules-format';

function draft(overrides: Partial<RuleDraft> = {}): RuleDraft {
  return {
    name: 'My rule',
    triggerKind: 'status_changed',
    triggerFromStatus: null,
    triggerToStatus: 'done',
    conditionPriority: null,
    conditionStatus: null,
    gateCheck: null,
    approvalMode: 'automatic',
    actions: [{ kind: 'set_priority', value: 'low' }],
    ...overrides,
  };
}

function gateDraft(overrides: Partial<RuleDraft> = {}): RuleDraft {
  return draft({
    triggerKind: 'status_gate',
    triggerFromStatus: null,
    triggerToStatus: 'done',
    gateCheck: 'estimate_set',
    actions: [],
    ...overrides,
  });
}

function form(overrides: Partial<RuleFormState> = {}): RuleFormState {
  return {
    name: 'My rule',
    triggerKind: 'status_changed',
    fromStatus: '',
    toStatus: 'done',
    conditionPriority: '',
    conditionStatus: '',
    gateCheck: 'estimate_set',
    approvalMode: 'automatic',
    actions: [{ kind: 'set_priority', value: 'low' }],
    ...overrides,
  };
}

function shape(overrides: Partial<RuleShape> = {}): RuleShape {
  return {
    trigger_kind: 'status_changed',
    trigger_from_status: null,
    trigger_to_status: 'done',
    condition_priority: null,
    condition_status: null,
    gate_check: null,
    approval_mode: 'automatic',
    ...overrides,
  };
}

describe('form normalization', () => {
  it('exposes gate and trigger helpers', () => {
    expect(TRIGGER_OPTIONS).toContain('status_gate');
    expect(GATE_CHECK_OPTIONS).toEqual(['estimate_set', 'dependencies_done']);
    expect(isStatusScoped('status_changed')).toBe(true);
    expect(isStatusScoped('status_gate')).toBe(true);
    expect(isStatusScoped('task_created')).toBe(false);
    expect(isStatusScoped('manual')).toBe(false);
    expect(allowsConditionStatus('manual')).toBe(true);
    expect(allowsConditionStatus('status_changed')).toBe(false);
    expect(allowsApprovalChoice('task_created')).toBe(true);
    expect(allowsApprovalChoice('status_changed')).toBe(true);
    expect(allowsApprovalChoice('status_gate')).toBe(false);
    expect(allowsApprovalChoice('manual')).toBe(false);
  });

  it('drops fields that do not apply to the chosen trigger', () => {
    const created = draftFromForm(
      form({
        triggerKind: 'task_created',
        fromStatus: 'todo',
        toStatus: 'done',
        conditionPriority: 'high',
        conditionStatus: 'todo',
        gateCheck: 'estimate_set',
      }),
    );
    expect(created).toEqual({
      name: 'My rule',
      triggerKind: 'task_created',
      triggerFromStatus: null,
      triggerToStatus: null,
      conditionPriority: null,
      conditionStatus: null,
      gateCheck: null,
      approvalMode: 'automatic',
      actions: [{ kind: 'set_priority', value: 'low' }],
    });

    const changed = draftFromForm(
      form({
        triggerKind: 'status_changed',
        fromStatus: 'in_progress',
        toStatus: 'done',
        conditionPriority: 'high',
        conditionStatus: 'todo',
        gateCheck: 'estimate_set',
      }),
    );
    expect(changed.triggerFromStatus).toBe('in_progress');
    expect(changed.triggerToStatus).toBe('done');
    expect(changed.conditionPriority).toBe('high');
    expect(changed.conditionStatus).toBeNull();
    expect(changed.gateCheck).toBeNull();

    const manual = draftFromForm(
      form({
        triggerKind: 'manual',
        fromStatus: 'todo',
        toStatus: 'done',
        conditionStatus: 'todo',
        approvalMode: 'automatic',
      }),
    );
    expect(manual.triggerFromStatus).toBeNull();
    expect(manual.triggerToStatus).toBeNull();
    expect(manual.conditionStatus).toBe('todo');
    expect(manual.approvalMode).toBe('manual');

    const gate = draftFromForm(
      form({
        triggerKind: 'status_gate',
        fromStatus: 'in_progress',
        toStatus: 'done',
        conditionPriority: 'high',
        conditionStatus: 'todo',
        gateCheck: 'dependencies_done',
        approvalMode: 'manual',
      }),
    );
    expect(gate).toEqual({
      name: 'My rule',
      triggerKind: 'status_gate',
      triggerFromStatus: 'in_progress',
      triggerToStatus: 'done',
      conditionPriority: 'high',
      conditionStatus: null,
      gateCheck: 'dependencies_done',
      approvalMode: 'automatic',
      actions: [],
    });
  });

  it('shapes a draft for the plain-language preview', () => {
    const d = gateDraft({ triggerFromStatus: 'in_progress', conditionPriority: 'high' });
    expect(shapeFromDraft(d)).toEqual({
      trigger_kind: 'status_gate',
      trigger_from_status: 'in_progress',
      trigger_to_status: 'done',
      condition_priority: 'high',
      condition_status: null,
      gate_check: 'estimate_set',
      approval_mode: 'automatic',
    });
  });
});

describe('rule draft validation', () => {
  it('accepts a complete automatic status-change rule', () => {
    expect(validateDraft(draft())).toBeNull();
  });

  it('requires a name', () => {
    expect(validateDraft(draft({ name: '   ' }))).toBe('Rule name is required.');
  });

  it('requires at least one condition for on-demand rules', () => {
    const missing = draft({ triggerKind: 'manual', approvalMode: 'manual' });
    expect(validateDraft(missing)).toContain('at least one condition');
    expect(
      validateDraft(
        draft({ triggerKind: 'manual', approvalMode: 'manual', conditionPriority: 'low' }),
      ),
    ).toBeNull();
    expect(
      validateDraft(draft({ triggerKind: 'manual', approvalMode: 'manual', conditionStatus: 'todo' })),
    ).toBeNull();
  });

  it('requires between 1 and MAX_RULE_ACTIONS actions', () => {
    expect(validateDraft(draft({ actions: [] }))).toBe('Add at least one action.');
    const tooMany = Array.from({ length: MAX_RULE_ACTIONS + 1 }, () => ({
      kind: 'set_priority' as const,
      value: 'low',
    }));
    expect(validateDraft(draft({ actions: tooMany }))).toContain(`at most ${MAX_RULE_ACTIONS}`);
  });

  it('rejects duplicate and conflicting action kinds', () => {
    expect(
      validateDraft(
        draft({
          actions: [
            { kind: 'set_priority', value: 'high' },
            { kind: 'set_priority', value: 'high' },
          ],
        }),
      ),
    ).toContain('Duplicate action');
    expect(
      validateDraft(
        draft({
          actions: [
            { kind: 'set_priority', value: 'high' },
            { kind: 'set_priority', value: 'low' },
          ],
        }),
      ),
    ).toContain('Conflicting actions');
  });

  it('blocks set_status on status-change rules (loop safeguard)', () => {
    const problem = validateDraft(
      draft({ actions: [{ kind: 'set_status', value: 'in_progress' }] }),
    );
    expect(problem).toContain('cannot set status');
    expect(
      validateDraft(
        draft({
          triggerKind: 'task_created',
          triggerToStatus: null,
          actions: [{ kind: 'set_status', value: 'in_progress' }],
        }),
      ),
    ).toBeNull();
  });

  it('rejects from status equal to to status on status-change rules', () => {
    expect(validateDraft(draft({ triggerFromStatus: 'done', triggerToStatus: 'done' }))).toBe(
      'From status and to status must differ.',
    );
    expect(validateDraft(draft({ triggerFromStatus: 'in_progress', triggerToStatus: 'done' }))).toBeNull();
    expect(validateDraft(draft({ triggerFromStatus: 'done', triggerToStatus: null }))).toBeNull();
  });

  it('validates gates: target status, differing from status, and a requirement', () => {
    expect(validateDraft(gateDraft())).toBeNull();
    expect(validateDraft(gateDraft({ triggerFromStatus: 'in_progress' }))).toBeNull();
    expect(validateDraft(gateDraft({ gateCheck: 'dependencies_done' }))).toBeNull();
    expect(validateDraft(gateDraft({ triggerToStatus: null }))).toBe(
      'A gate needs a target status to guard.',
    );
    expect(validateDraft(gateDraft({ triggerFromStatus: 'done' }))).toBe(
      'From status and to status must differ.',
    );
    expect(validateDraft(gateDraft({ gateCheck: null }))).toBe('Choose what the gate requires.');
    // Gates do not need actions (draftFromForm clears them).
    expect(validateDraft(draftFromForm(form({ triggerKind: 'status_gate' })))).toBeNull();
  });

  it('rejects invalid action values', () => {
    expect(
      validateDraft(draft({ actions: [{ kind: 'set_due_in_days', value: '3651' }] })),
    ).toContain('Enter a valid value');
    expect(
      validateDraft(draft({ actions: [{ kind: 'set_estimate', value: '-5' }] })),
    ).toContain('Enter a valid value');
  });
});

describe('action value rules', () => {
  it('checks typed values and bounds', () => {
    expect(isValidActionValue('set_status', 'in_progress')).toBe(true);
    expect(isValidActionValue('set_status', 'blocked')).toBe(false);
    expect(isValidActionValue('set_priority', 'urgent')).toBe(true);
    expect(isValidActionValue('set_priority', 'mega')).toBe(false);

    expect(isValidActionValue('set_due_in_days', '0')).toBe(true);
    expect(isValidActionValue('set_due_in_days', String(MAX_DUE_IN_DAYS))).toBe(true);
    expect(isValidActionValue('set_due_in_days', String(MAX_DUE_IN_DAYS + 1))).toBe(false);
    expect(isValidActionValue('set_due_in_days', '-1')).toBe(false);
    expect(isValidActionValue('set_due_in_days', '3.5')).toBe(false);
    expect(isValidActionValue('set_due_in_days', '')).toBe(false);

    expect(isValidActionValue('set_estimate', '0')).toBe(true);
    expect(isValidActionValue('set_estimate', String(MAX_ESTIMATE_MINUTES))).toBe(true);
    expect(isValidActionValue('set_estimate', String(MAX_ESTIMATE_MINUTES + 1))).toBe(false);
  });

  it('provides a valid default value for every action kind', () => {
    for (const kind of ACTION_KIND_OPTIONS) {
      expect(isValidActionValue(kind, defaultActionValue(kind))).toBe(true);
    }
  });

  it('forces manual approval for on-demand rules and automatic for gates', () => {
    expect(effectiveApprovalMode('manual', 'automatic')).toBe('manual');
    expect(effectiveApprovalMode('status_changed', 'automatic')).toBe('automatic');
    expect(effectiveApprovalMode('task_created', 'manual')).toBe('manual');
    expect(effectiveApprovalMode('status_gate', 'manual')).toBe('automatic');
    expect(effectiveApprovalMode('status_gate', 'automatic')).toBe('automatic');
  });
});

describe('rule formatting', () => {
  it('formats proposed and current values', () => {
    expect(formatActionValue('set_status', 'done')).toBe('Done');
    expect(formatActionValue('set_priority', 'high')).toBe('High');
    expect(formatActionValue('set_estimate', '45')).toBe('45 min');
    expect(formatActionValue('set_due_in_days', '1')).toBe('in 1 day');
    expect(formatActionValue('set_due_in_days', '3')).toBe('in 3 days');

    expect(formatCurrentValue('set_priority', '')).toBe('not set');
    expect(formatCurrentValue('set_status', 'todo')).toBe('To do');
    expect(formatCurrentValue('set_estimate', '30')).toBe('30 min');
    expect(formatCurrentValue('set_due_in_days', '')).toBe('not set');
    expect(formatCurrentValue('set_status', 'mystery')).toBe('mystery');
  });

  it('describes triggers', () => {
    expect(describeTrigger(shape({ trigger_kind: 'task_created', trigger_to_status: null }))).toBe(
      'When a task is created',
    );
    expect(describeTrigger(shape({ trigger_kind: 'manual', trigger_to_status: null }))).toBe(
      'When you run it on demand',
    );
    expect(describeTrigger(shape())).toBe('When a task moves to Done');
    expect(describeTrigger(shape({ trigger_from_status: 'in_progress' }))).toBe(
      'When a task moves from In progress to Done',
    );
    expect(describeTrigger(shape({ trigger_from_status: 'todo', trigger_to_status: null }))).toBe(
      'When a task leaves To do',
    );
    expect(describeTrigger(shape({ trigger_to_status: null }))).toBe('When a task status changes');
  });

  it('describes gate triggers and requirements', () => {
    expect(describeTrigger(shape({ trigger_kind: 'status_gate' }))).toBe(
      'Before a task moves to Done',
    );
    expect(describeTrigger(shape({ trigger_kind: 'status_gate', trigger_from_status: 'in_progress' }))).toBe(
      'Before a task moves from In progress to Done',
    );
    expect(describeTrigger(shape({ trigger_kind: 'status_gate', trigger_to_status: null }))).toBe(
      'Before a task enters a status',
    );
    expect(describeGate('estimate_set')).toBe('block unless an estimate is set');
    expect(describeGate('dependencies_done')).toBe(
      'block unless all blocking dependencies are done or cancelled',
    );
  });

  it('describes actions', () => {
    expect(describeAction('set_status', 'in_progress')).toBe('set status to In progress');
    expect(describeAction('set_priority', 'low')).toBe('set priority to Low');
    expect(describeAction('set_estimate', '30')).toBe('set estimate to 30 min');
    expect(describeAction('set_due_in_days', '2')).toBe('set due date to in 2 days');
  });

  it('describes full rules including conditions and approval', () => {
    expect(describeRule(shape(), [{ kind: 'set_priority', value: 'low' }])).toBe(
      'When a task moves to Done → set priority to Low',
    );
    expect(
      describeRule(
        shape({ condition_priority: 'high', condition_status: 'todo' }),
        [{ kind: 'set_priority', value: 'low' }],
      ),
    ).toBe(
      'When a task moves to Done (only if status is To do and priority is High) → set priority to Low',
    );
    expect(
      describeRule(
        shape({
          trigger_kind: 'task_created',
          trigger_to_status: null,
          approval_mode: 'manual',
        }),
        [{ kind: 'set_priority', value: 'high' }],
      ),
    ).toBe('When a task is created → set priority to High — asks for approval first');
    expect(
      describeRule(
        shape({
          trigger_kind: 'manual',
          trigger_to_status: null,
          condition_status: 'todo',
          approval_mode: 'manual',
        }),
        [
          { kind: 'set_status', value: 'in_progress' },
          { kind: 'set_due_in_days', value: '3' },
        ],
      ),
    ).toBe(
      'When you run it on demand (only if status is To do) → set status to In progress, set due date to in 3 days',
    );
    expect(describeRule(shape(), [])).toContain('no actions');
  });

  it('describes gate rules as blocking sentences', () => {
    expect(describeRule(shape({ trigger_kind: 'status_gate', gate_check: 'estimate_set' }), [])).toBe(
      'Before a task moves to Done → block unless an estimate is set',
    );
    expect(
      describeRule(
        shape({
          trigger_kind: 'status_gate',
          trigger_from_status: 'in_progress',
          condition_priority: 'high',
          gate_check: 'dependencies_done',
        }),
        [],
      ),
    ).toBe(
      'Before a task moves from In progress to Done (only if priority is High) → block unless all blocking dependencies are done or cancelled',
    );
    expect(describeRule(shape({ trigger_kind: 'status_gate', gate_check: null }), [])).toBe(
      'Before a task moves to Done → blocks the move',
    );
  });

  it('describes preview changes with before and after values', () => {
    const change = (
      kind: RulePreviewChange['kind'],
      value: string,
      current_value: string,
      noop: boolean,
    ): RulePreviewChange => ({ kind, value, current_value, noop });

    expect(describePreviewChange(change('set_priority', 'high', 'medium', false))).toBe(
      'priority: Medium → High',
    );
    expect(describePreviewChange(change('set_priority', 'high', 'high', true))).toBe(
      'priority: High (already satisfied)',
    );
    expect(describePreviewChange(change('set_due_in_days', '3', '', false))).toBe(
      'due date: not set → in 3 days',
    );
    expect(describePreviewChange(change('set_estimate', '45', '', false))).toBe(
      'estimate: not set → 45 min',
    );
  });

  it('labels run outcomes and falls back for unknown ones', () => {
    expect(outcomeLabel('applied')).toBe('Applied');
    expect(outcomeLabel('proposed')).toBe('Needs approval');
    expect(outcomeLabel('conflict')).toBe('Conflict skipped');
    expect(outcomeLabel('blocked')).toBe('Blocked by gate');
    expect(outcomeLabel('approved')).toBe('Approved');
    expect(outcomeLabel('rejected')).toBe('Rejected');
    expect(outcomeLabel('custom')).toBe('custom');
  });
});
