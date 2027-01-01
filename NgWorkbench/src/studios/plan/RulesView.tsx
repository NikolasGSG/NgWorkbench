import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  GateCheck,
  Priority,
  RuleActionInput,
  RuleActionKind,
  RuleApprovalMode,
  RulePreview,
  RuleProposal,
  RuleRun,
  RuleRunReport,
  RuleTriggerKind,
  RuleWithActions,
  Task,
  TaskStatus,
} from '../../core-api/types';
import {
  ACTION_KIND_LABELS,
  ACTION_KIND_OPTIONS,
  APPROVAL_LABELS,
  GATE_CHECK_LABELS,
  GATE_CHECK_OPTIONS,
  MAX_DUE_IN_DAYS,
  MAX_ESTIMATE_MINUTES,
  MAX_RULE_ACTIONS,
  TRIGGER_LABELS,
  TRIGGER_OPTIONS,
  allowsApprovalChoice,
  allowsConditionStatus,
  defaultActionValue,
  describeAction,
  describePreviewChange,
  describeRule,
  draftFromForm,
  isStatusScoped,
  outcomeLabel,
  shapeFromDraft,
  validateDraft,
} from './rules-format';
import type { RuleDraftAction, RuleFormState, RuleShape } from './rules-format';
import {
  TASK_PRIORITY_LABELS,
  TASK_PRIORITY_OPTIONS,
  TASK_STATUS_LABELS,
  TASK_STATUS_OPTIONS,
} from './task-labels';

interface RulesViewProps {
  projectId: string | null;
}

const DEFAULT_ACTION: RuleDraftAction = { kind: 'set_priority', value: 'low' };

const STATUS_OPTION_NODES = TASK_STATUS_OPTIONS.map((s) => (
  <option key={s} value={s}>
    {TASK_STATUS_LABELS[s]}
  </option>
));
const PRIORITY_OPTION_NODES = TASK_PRIORITY_OPTIONS.map((p) => (
  <option key={p} value={p}>
    {TASK_PRIORITY_LABELS[p]}
  </option>
));
const ACTION_KIND_OPTION_NODES = ACTION_KIND_OPTIONS.map((k) => (
  <option key={k} value={k}>
    {ACTION_KIND_LABELS[k]}
  </option>
));

/// Rules & automation for the active project (Stage A, FULL-APP-PLAN §2.1).
/// Creates action rules and status gates with a live plain-language preview,
/// pauses/resumes/deletes them, previews and applies rules to their current
/// matches, approves or rejects pending proposals, and shows the recent
/// automation run history.
export function RulesView({ projectId }: RulesViewProps) {
  const [rules, setRules] = useState<RuleWithActions[]>([]);
  const [proposals, setProposals] = useState<RuleProposal[]>([]);
  const [runs, setRuns] = useState<RuleRun[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Create form state.
  const [name, setName] = useState('');
  const [triggerKind, setTriggerKind] = useState<RuleTriggerKind>('status_changed');
  const [fromStatus, setFromStatus] = useState<TaskStatus | ''>('');
  const [toStatus, setToStatus] = useState<TaskStatus | ''>('done');
  const [conditionPriority, setConditionPriority] = useState<Priority | ''>('');
  const [conditionStatus, setConditionStatus] = useState<TaskStatus | ''>('');
  const [gateCheck, setGateCheck] = useState<GateCheck>('estimate_set');
  const [approvalMode, setApprovalMode] = useState<RuleApprovalMode>('automatic');
  const [draftActions, setDraftActions] = useState<RuleDraftAction[]>([DEFAULT_ACTION]);

  // Preview + delete confirmation state.
  const [preview, setPreview] = useState<RulePreview | null>(null);
  const [previewRuleId, setPreviewRuleId] = useState<string | null>(null);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    // Stale previews and errors are dropped whenever the data is refetched
    // (project switch, another view's change, own mutation).
    setError(null);
    setPreview(null);
    setPreviewRuleId(null);
    if (projectId === null) {
      setRules([]);
      setProposals([]);
      setRuns([]);
      setTasks([]);
      return;
    }
    setLoading(true);
    try {
      const [loadedRules, loadedProposals, loadedRuns, loadedTasks] = await Promise.all([
        command<RuleWithActions[]>('list_rules', { projectId }),
        command<RuleProposal[]>('list_pending_rule_proposals', { projectId }),
        command<RuleRun[]>('list_rule_runs', { projectId, limit: 20 }),
        command<Task[]>('list_tasks', { projectId }),
      ]);
      setRules(loadedRules);
      setProposals(loadedProposals);
      setRuns(loadedRuns);
      setTasks(loadedTasks);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    setConfirmDeleteId(null);
    setNotice(null);
    void refresh();
  }, [refresh]);

  // Other windows and other Plan views can change tasks or rules; refetch when
  // the core broadcasts a mutation (no-op outside Tauri).
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void onEvent<null>(WORKSPACE_CHANGED_EVENT, () => {
      void refresh();
    })
      .then((off) => {
        if (cancelled) off();
        else unlisten = off;
      })
      .catch(() => {
        // Outside Tauri there is no event bus; the view still works on mount.
      });
    return () => {
      cancelled = true;
      if (unlisten !== null) unlisten();
    };
  }, [refresh]);

  const form: RuleFormState = {
    name,
    triggerKind,
    fromStatus,
    toStatus,
    conditionPriority,
    conditionStatus,
    gateCheck,
    approvalMode,
    actions: draftActions,
  };
  const draft = draftFromForm(form);
  const draftProblem = validateDraft(draft);
  const draftShape: RuleShape = shapeFromDraft(draft);
  const isGate = triggerKind === 'status_gate';

  const changeTrigger = (kind: RuleTriggerKind) => {
    setTriggerKind(kind);
    // A gate always needs a target status; the gateway select has no "any" option.
    if (kind === 'status_gate' && toStatus === '') setToStatus('done');
  };

  const updateActionKind = (index: number, kind: RuleActionKind) => {
    setDraftActions((prev) =>
      prev.map((a, i) => (i === index ? { kind, value: defaultActionValue(kind) } : a)),
    );
  };
  const updateActionValue = (index: number, value: string) => {
    setDraftActions((prev) => prev.map((a, i) => (i === index ? { ...a, value } : a)));
  };
  const addAction = () => {
    const nextKind = ACTION_KIND_OPTIONS.find((k) => !draftActions.some((a) => a.kind === k));
    if (nextKind === undefined) return;
    setDraftActions((prev) => [
      ...prev,
      { kind: nextKind, value: defaultActionValue(nextKind) },
    ]);
  };
  const removeAction = (index: number) => {
    setDraftActions((prev) => (prev.length <= 1 ? prev : prev.filter((_, i) => i !== index)));
  };

  const createRule = async () => {
    if (projectId === null) return;
    const current = draftFromForm(form);
    const problem = validateDraft(current);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setError(null);
    setNotice(null);
    try {
      const actions: RuleActionInput[] = current.actions.map((a) => ({
        kind: a.kind,
        value: a.value.trim(),
      }));
      await command<RuleWithActions>('create_rule', {
        projectId,
        name: current.name,
        triggerKind: current.triggerKind,
        triggerFromStatus: current.triggerFromStatus,
        triggerToStatus: current.triggerToStatus,
        conditionPriority: current.conditionPriority,
        conditionStatus: current.conditionStatus,
        gateCheck: current.gateCheck,
        approvalMode: current.approvalMode,
        actions,
      });
      setName('');
      setDraftActions([DEFAULT_ACTION]);
      setNotice('Rule created.');
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const toggleEnabled = useCallback(
    async (rec: RuleWithActions) => {
      setError(null);
      setNotice(null);
      try {
        await command<RuleWithActions>('set_rule_enabled', {
          id: rec.rule.id,
          enabled: !rec.rule.enabled,
        });
        setConfirmDeleteId(null);
        await refresh();
      } catch (err: unknown) {
        setError(errorMessage(err));
      }
    },
    [refresh],
  );

  const deleteRule = useCallback(
    async (rec: RuleWithActions) => {
      setError(null);
      setNotice(null);
      try {
        await command<void>('delete_rule', { id: rec.rule.id });
        setConfirmDeleteId(null);
        setNotice(`Deleted rule “${rec.rule.name}”.`);
        await refresh();
      } catch (err: unknown) {
        setError(errorMessage(err));
      }
    },
    [refresh],
  );

  const showPreview = useCallback(async (rec: RuleWithActions) => {
    setError(null);
    setNotice(null);
    try {
      const result = await command<RulePreview>('preview_rule', { ruleId: rec.rule.id });
      setPreview(result);
      setPreviewRuleId(rec.rule.id);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  const applyPreview = useCallback(async () => {
    if (previewRuleId === null) return;
    const rule = rules.find((r) => r.rule.id === previewRuleId);
    setError(null);
    setNotice(null);
    try {
      const report = await command<RuleRunReport>('run_rule', { ruleId: previewRuleId });
      const matched = `${report.matched} matching task${report.matched === 1 ? '' : 's'}`;
      setNotice(
        `Applied “${rule?.rule.name ?? 'rule'}” to ${report.changed} of ${matched}.`,
      );
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [previewRuleId, rules, refresh]);

  const resolveProposal = useCallback(
    async (proposal: RuleProposal, approve: boolean) => {
      setError(null);
      setNotice(null);
      try {
        await command<RuleProposal>(
          approve ? 'approve_rule_proposal' : 'reject_rule_proposal',
          { id: proposal.id },
        );
        await refresh();
      } catch (err: unknown) {
        setError(errorMessage(err));
      }
    },
    [refresh],
  );

  const ruleName = (ruleId: string) =>
    rules.find((r) => r.rule.id === ruleId)?.rule.name ?? 'Deleted rule';
  const taskTitle = (taskId: string | null) =>
    taskId === null ? '—' : (tasks.find((t) => t.id === taskId)?.title ?? 'Unknown task');

  if (projectId === null) {
    return (
      <section className="rules-view">
        <h3 className="rules-view__title">Rules &amp; automation</h3>
        <p className="rules-view__hint">Select a project to define automation rules.</p>
      </section>
    );
  }

  const changers =
    preview === null
      ? 0
      : preview.items.filter((item) => item.changes.some((c) => !c.noop)).length;

  return (
    <section className="rules-view">
      <header className="rules-view__header">
        <h3 className="rules-view__title">Rules &amp; automation</h3>
        <p className="rules-view__hint">
          Rules react to task events, gates refuse a status move until a requirement holds,
          and on-demand rules run only when you ask. Status-change rules cannot set status;
          conflicting automatic actions on one field are skipped; manual rules wait for your
          approval.
        </p>
      </header>
      {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      {notice !== null ? <p role="status" className="rules-view__notice">{notice}</p> : null}

      <form
        className="rules-view__create"
        onSubmit={(e) => {
          e.preventDefault();
          void createRule();
        }}
      >
        <h4 className="rules-view__section-title">New rule</h4>
        <div className="rules-view__grid">
          <label className="rules-view__field">
            <span>Name</span>
            <input
              value={name}
              autoComplete="off"
              onChange={(e) => setName(e.target.value)}
              placeholder="e.g. Done tasks drop priority"
            />
          </label>
          <label className="rules-view__field">
            <span>Trigger</span>
            <select
              value={triggerKind}
              onChange={(e) => changeTrigger(e.target.value as RuleTriggerKind)}
            >
              {TRIGGER_OPTIONS.map((t) => (
                <option key={t} value={t}>
                  {TRIGGER_LABELS[t]}
                </option>
              ))}
            </select>
          </label>
          {isStatusScoped(triggerKind) ? (
            <>
              <label className="rules-view__field">
                <span>{isGate ? 'Only from status' : 'From status'}</span>
                <select
                  value={fromStatus}
                  onChange={(e) => setFromStatus(e.target.value as TaskStatus | '')}
                >
                  <option value="">Any status</option>
                  {STATUS_OPTION_NODES}
                </select>
              </label>
              <label className="rules-view__field">
                <span>{isGate ? 'Entering status' : 'To status'}</span>
                <select
                  value={toStatus}
                  onChange={(e) => setToStatus(e.target.value as TaskStatus | '')}
                >
                  {isGate ? null : <option value="">Any status</option>}
                  {STATUS_OPTION_NODES}
                </select>
              </label>
            </>
          ) : null}
          {isGate ? (
            <label className="rules-view__field">
              <span>Gate requires</span>
              <select
                value={gateCheck}
                onChange={(e) => setGateCheck(e.target.value as GateCheck)}
              >
                {GATE_CHECK_OPTIONS.map((g) => (
                  <option key={g} value={g}>
                    {GATE_CHECK_LABELS[g]}
                  </option>
                ))}
              </select>
            </label>
          ) : null}
          {allowsConditionStatus(triggerKind) ? (
            <label className="rules-view__field">
              <span>Only if status is</span>
              <select
                value={conditionStatus}
                onChange={(e) => setConditionStatus(e.target.value as TaskStatus | '')}
              >
                <option value="">Any status</option>
                {STATUS_OPTION_NODES}
              </select>
            </label>
          ) : null}
          {triggerKind !== 'task_created' ? (
            <label className="rules-view__field">
              <span>Only if priority is</span>
              <select
                value={conditionPriority}
                onChange={(e) => setConditionPriority(e.target.value as Priority | '')}
              >
                <option value="">Any priority</option>
                {PRIORITY_OPTION_NODES}
              </select>
            </label>
          ) : null}
          {allowsApprovalChoice(triggerKind) ? (
            <label className="rules-view__field">
              <span>Approval</span>
              <select
                value={approvalMode}
                onChange={(e) => setApprovalMode(e.target.value as RuleApprovalMode)}
              >
                <option value="automatic">{APPROVAL_LABELS.automatic}</option>
                <option value="manual">{APPROVAL_LABELS.manual}</option>
              </select>
            </label>
          ) : null}
        </div>

        {isGate ? (
          <p className="rules-view__gate-note">
            Gate rules do not change tasks. Moving a matching task into the guarded status
            is refused until the requirement holds, and each blocked attempt is logged.
          </p>
        ) : (
          <fieldset className="rules-view__actions">
            <legend>
              Actions (at most {MAX_RULE_ACTIONS}; one per field)
            </legend>
            {draftActions.map((action, idx) => (
              <div key={idx} className="rules-view__action-row">
                <select
                  value={action.kind}
                  aria-label={`Action ${idx + 1} kind`}
                  onChange={(e) => updateActionKind(idx, e.target.value as RuleActionKind)}
                >
                  {ACTION_KIND_OPTION_NODES}
                </select>
                {action.kind === 'set_status' ? (
                  <select
                    value={action.value}
                    aria-label={`Action ${idx + 1} value`}
                    onChange={(e) => updateActionValue(idx, e.target.value)}
                  >
                    {STATUS_OPTION_NODES}
                  </select>
                ) : action.kind === 'set_priority' ? (
                  <select
                    value={action.value}
                    aria-label={`Action ${idx + 1} value`}
                    onChange={(e) => updateActionValue(idx, e.target.value)}
                  >
                    {PRIORITY_OPTION_NODES}
                  </select>
                ) : (
                  <input
                    type="number"
                    min={0}
                    max={action.kind === 'set_estimate' ? MAX_ESTIMATE_MINUTES : MAX_DUE_IN_DAYS}
                    value={action.value}
                    aria-label={
                      action.kind === 'set_estimate'
                        ? `Action ${idx + 1} minutes`
                        : `Action ${idx + 1} days from now`
                    }
                    onChange={(e) => updateActionValue(idx, e.target.value)}
                  />
                )}
                <button
                  type="button"
                  onClick={() => removeAction(idx)}
                  disabled={draftActions.length <= 1}
                  aria-label={`Remove action ${idx + 1}`}
                >
                  Remove
                </button>
              </div>
            ))}
            <div>
              <button
                type="button"
                onClick={addAction}
                disabled={draftActions.length >= MAX_RULE_ACTIONS}
              >
                Add action
              </button>
            </div>
          </fieldset>
        )}

        <p className="rules-view__preview">{describeRule(draftShape, draft.actions)}</p>
        {draftProblem !== null ? <p className="rules-view__problem">{draftProblem}</p> : null}
        <div className="rules-view__create-actions">
          <button
            type="submit"
            className="rules-view__primary"
            disabled={draftProblem !== null}
          >
            Create rule
          </button>
        </div>
      </form>

      <section className="rules-view__section">
        <h4 className="rules-view__section-title">Pending approvals</h4>
        {proposals.length === 0 ? (
          <p className="rules-view__empty">No actions are waiting for approval.</p>
        ) : (
          <ul className="rules-view__proposals">
            {proposals.map((p) => (
              <li key={p.id} className="rules-view__proposal">
                <div className="rules-view__proposal__text">
                  <span className="rules-view__proposal__action">
                    {describeAction(p.action_kind, p.value)}
                  </span>
                  <span className="rules-view__proposal__meta">
                    {ruleName(p.rule_id)} · task “{taskTitle(p.task_id)}”
                  </span>
                </div>
                <div className="rules-view__proposal__buttons">
                  <button
                    type="button"
                    className="rules-view__approve"
                    onClick={() => void resolveProposal(p, true)}
                  >
                    Approve
                  </button>
                  <button
                    type="button"
                    onClick={() => void resolveProposal(p, false)}
                  >
                    Reject
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section className="rules-view__section">
        <h4 className="rules-view__section-title">Rules ({rules.length})</h4>
        {rules.length === 0 ? (
          <p className="rules-view__empty">No rules yet. Create one above.</p>
        ) : (
          <ul className="rules-view__list">
            {rules.map((rec) => {
              const r = rec.rule;
              const isGateRule = r.trigger_kind === 'status_gate';
              const isManual = r.trigger_kind === 'manual';
              const modeLabel = isGateRule
                ? 'Gate'
                : isManual
                  ? 'On demand'
                  : r.approval_mode === 'manual'
                    ? 'Needs approval'
                    : 'Automatic';
              return (
                <li
                  key={r.id}
                  className={`rules-view__rule ${r.enabled ? '' : 'rules-view__rule--paused'}`}
                >
                  <div className="rules-view__rule__head">
                    <span className="rules-view__rule__name">{r.name}</span>
                    <span className="rules-view__badge">{modeLabel}</span>
                    {!r.enabled ? (
                      <span className="rules-view__badge rules-view__badge--paused">Paused</span>
                    ) : null}
                    <div className="rules-view__rule__buttons">
                      <button type="button" onClick={() => void toggleEnabled(rec)}>
                        {r.enabled ? 'Pause' : 'Enable'}
                      </button>
                      {!isGateRule && r.enabled ? (
                        <button type="button" onClick={() => void showPreview(rec)}>
                          Preview
                        </button>
                      ) : null}
                      {confirmDeleteId === r.id ? (
                        <>
                          <button
                            type="button"
                            className="rules-view__danger"
                            onClick={() => void deleteRule(rec)}
                          >
                            Confirm delete
                          </button>
                          <button
                            type="button"
                            onClick={() => setConfirmDeleteId(null)}
                          >
                            Cancel
                          </button>
                        </>
                      ) : (
                        <button
                          type="button"
                          onClick={() => setConfirmDeleteId(r.id)}
                        >
                          Delete
                        </button>
                      )}
                    </div>
                  </div>
                  <p className="rules-view__rule__description">
                    {describeRule(r, rec.actions)}
                  </p>
                  {rec.actions.length > 0 ? (
                    <ul className="rules-view__rule__actions">
                      {rec.actions.map((a) => (
                        <li key={a.id} className="rules-view__chip">
                          {describeAction(a.kind, a.value)}
                        </li>
                      ))}
                    </ul>
                  ) : null}
                  {preview !== null && previewRuleId === r.id ? (
                    <div className="rules-view__rule-preview">
                      <p className="rules-view__rule-preview__summary">
                        {preview.items.length === 0
                          ? 'No current tasks match this rule.'
                          : `${preview.items.length} matching task${
                              preview.items.length === 1 ? '' : 's'
                            }; ${changers} would change.`}
                      </p>
                      {r.trigger_kind !== 'manual' ? (
                        <p className="rules-view__rule-preview__hint">
                          This rule normally fires on its trigger. Applying here runs it on
                          the tasks it matches right now.
                        </p>
                      ) : null}
                      {preview.items.length > 0 ? (
                        <ul className="rules-view__rule-preview__items">
                          {preview.items.map((item) => (
                            <li key={item.task_id} className="rules-view__rule-preview__item">
                              <span className="rules-view__rule-preview__task">
                                {item.task_title}
                              </span>
                              <span className="rules-view__rule-preview__changes">
                                {item.changes.map(describePreviewChange).join('; ')}
                              </span>
                            </li>
                          ))}
                        </ul>
                      ) : null}
                      <div className="rules-view__rule-preview__buttons">
                        <button
                          type="button"
                          className="rules-view__approve"
                          onClick={() => void applyPreview()}
                          disabled={changers === 0}
                        >
                          Apply to {changers} task{changers === 1 ? '' : 's'}
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setPreview(null);
                            setPreviewRuleId(null);
                          }}
                        >
                          Close preview
                        </button>
                      </div>
                    </div>
                  ) : null}
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <section className="rules-view__section">
        <h4 className="rules-view__section-title">Recent activity</h4>
        {runs.length === 0 ? (
          <p className="rules-view__empty">No automation activity yet.</p>
        ) : (
          <ul className="rules-view__runs">
            {runs.map((run) => (
              <li key={run.id} className="rules-view__run">
                <span
                  className={`rules-view__run__outcome rules-view__run__outcome--${run.outcome}`}
                >
                  {outcomeLabel(run.outcome)}
                </span>
                <span className="rules-view__run__text">
                  {ruleName(run.rule_id)}
                  {run.task_id !== null ? ` · ${taskTitle(run.task_id)}` : ''} — {run.message}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>
      {loading ? <p className="rules-view__loading">Loading…</p> : null}
    </section>
  );
}
