import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { Project, ProjectHealth } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import {
  DEFAULT_INACTIVE_DAYS,
  DEFAULT_STALLED_DAYS,
  HEALTH_STATUS_LABELS,
  MAX_THRESHOLD_DAYS,
  MIN_THRESHOLD_DAYS,
  describeHealthReasons,
  healthTone,
  orderedHealthFlags,
  parseThresholdInput,
  validateThresholds,
} from './health-format';

function lastActivityLabel(h: ProjectHealth): string {
  if (h.days_since_activity === null) return '—';
  if (h.days_since_activity === 0) return 'Today';
  const days = h.days_since_activity;
  return `${days} ${days === 1 ? 'day' : 'days'} ago`;
}

/// Portfolio-wide project health (Stage A, FULL-APP-PLAN §2.1). Evaluates
/// every live project with the late, blocked, stalled, and inactive rules from
/// the core, shows the derived status with reasons and counts, and lets the
/// user change the stalled/inactive day thresholds.
export function HealthView() {
  const { openArtifact } = useWorkspace();
  const [projects, setProjects] = useState<Project[]>([]);
  const [health, setHealth] = useState<ProjectHealth[] | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [thresholds, setThresholds] = useState({
    stalledDays: DEFAULT_STALLED_DAYS,
    inactiveDays: DEFAULT_INACTIVE_DAYS,
  });
  const [stalledInput, setStalledInput] = useState(String(DEFAULT_STALLED_DAYS));
  const [inactiveInput, setInactiveInput] = useState(String(DEFAULT_INACTIVE_DAYS));

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedProjects, loadedHealth] = await Promise.all([
        command<Project[]>('list_projects'),
        command<ProjectHealth[]>('get_portfolio_health', {
          stalledDays: thresholds.stalledDays,
          inactiveDays: thresholds.inactiveDays,
        }),
      ]);
      setProjects(loadedProjects);
      setHealth(loadedHealth);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [thresholds]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Tasks, time entries, decisions, and projects change from other views and
  // windows; refetch when the core broadcasts a mutation (no-op outside Tauri).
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

  const applyThresholds = () => {
    const invalid = validateThresholds(stalledInput, inactiveInput);
    if (invalid !== null) {
      setError(invalid);
      return;
    }
    const stalledDays = parseThresholdInput(stalledInput);
    const inactiveDays = parseThresholdInput(inactiveInput);
    if (stalledDays === null || inactiveDays === null) return;
    if (
      stalledDays === thresholds.stalledDays &&
      inactiveDays === thresholds.inactiveDays
    ) {
      setError(null);
      void refresh();
      return;
    }
    setThresholds({ stalledDays, inactiveDays });
  };

  const projectName = (projectId: string): string =>
    projects.find((p) => p.id === projectId)?.name ?? 'Unknown project';

  return (
    <section className="health-view">
      <header className="health-view__header">
        <h3 className="health-view__title">Project health</h3>
        {loading ? <span className="health-view__loading">Refreshing…</span> : null}
      </header>

      <p className="health-view__legend">
        Every live project is checked against four rules. <strong>Late</strong>: an
        open task is past its due date. <strong>Blocked</strong>: an open task
        depends on a task that is not done or cancelled. <strong>Stalled</strong>:
        no task or time activity for longer than the stalled threshold.{' '}
        <strong>Inactive</strong>: no activity at all (tasks, time, decisions) for
        longer than the inactive threshold. A project with no open tasks is{' '}
        <strong>Complete</strong> once it has tasks, otherwise <strong>On track</strong>.
        Status shows the worst rule: blocked, late, inactive, stalled.
      </p>

      <div className="health-view__thresholds">
        <label className="health-view__field">
          Stalled after (days)
          <input
            className="health-view__input"
            type="number"
            min={MIN_THRESHOLD_DAYS}
            max={MAX_THRESHOLD_DAYS}
            step={1}
            value={stalledInput}
            onChange={(e) => setStalledInput(e.target.value)}
          />
        </label>
        <label className="health-view__field">
          Inactive after (days)
          <input
            className="health-view__input"
            type="number"
            min={MIN_THRESHOLD_DAYS}
            max={MAX_THRESHOLD_DAYS}
            step={1}
            value={inactiveInput}
            onChange={(e) => setInactiveInput(e.target.value)}
          />
        </label>
        <button
          type="button"
          className="health-view__btn"
          onClick={applyThresholds}
          disabled={loading}
        >
          Recalculate
        </button>
        <span className="health-view__thresholds-hint">
          Whole days, {MIN_THRESHOLD_DAYS}–{MAX_THRESHOLD_DAYS}.
        </span>
      </div>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      {health === null ? (
        loading ? (
          <p className="health-view__hint">Calculating project health…</p>
        ) : null
      ) : health.length === 0 ? (
        <p className="health-view__hint">No projects yet.</p>
      ) : (
        <table className="health-view__table">
          <thead>
            <tr>
              <th scope="col">Project</th>
              <th scope="col">Status</th>
              <th scope="col">Why</th>
              <th scope="col" className="health-view__num">
                Open
              </th>
              <th scope="col" className="health-view__num">
                Overdue
              </th>
              <th scope="col" className="health-view__num">
                Blocked
              </th>
              <th scope="col">Last activity</th>
            </tr>
          </thead>
          <tbody>
            {health.map((h) => {
              const tone = healthTone(h.status);
              const flags = orderedHealthFlags(h);
              return (
                <tr key={h.project_id}>
                  <td>
                    <button
                      type="button"
                      className="health-view__project-link"
                      onClick={() =>
                        void openArtifact({ entity_type: 'project', entity_id: h.project_id })
                      }
                    >
                      {projectName(h.project_id)}
                    </button>
                  </td>
                  <td>
                    <span
                      className={`health-view__badge health-view__badge--${tone}`}
                      title={flags.length > 0 ? `Rules fired: ${flags.join(', ')}` : undefined}
                    >
                      {HEALTH_STATUS_LABELS[h.status]}
                    </span>
                  </td>
                  <td className="health-view__reasons">
                    {describeHealthReasons(h).join('; ')}
                  </td>
                  <td className="health-view__num">{h.open_tasks}</td>
                  <td className="health-view__num">{h.overdue_tasks}</td>
                  <td className="health-view__num">{h.blocked_tasks}</td>
                  <td>{lastActivityLabel(h)}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}

      <p className="health-view__note">
        Health is portfolio-wide and uses your local clock. Counts cover open
        tasks (todo and in progress); dependencies on deleted or missing tasks
        are ignored. This view is read-only: change tasks, due dates, decisions,
        and time entries in their own views.
      </p>
    </section>
  );
}
