import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  BuildIssue,
  BuildRepo,
  IssueStatus,
  Severity,
  Task,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import {
  ISSUE_STATUS_LABELS,
  ISSUE_STATUSES,
  SEVERITY_LABELS,
  validateBuildTitle,
} from './build-format';

interface IssuesViewProps {
  projectId: string;
}

type StatusFilter = IssueStatus | 'all';

function severityBadgeClass(severity: Severity): string {
  if (severity === 'critical') return 'build-view__badge build-view__badge--crit';
  if (severity === 'high') return 'build-view__badge build-view__badge--bad';
  return 'build-view__badge';
}

/// Issue/bug tracker (Stage D): reproduction steps, severity, environment,
/// and optional repository/task links, with a status filter and inline
/// status changes.
export function IssuesView({ projectId }: IssuesViewProps) {
  const { openArtifact } = useWorkspace();
  const [issues, setIssues] = useState<BuildIssue[]>([]);
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [filter, setFilter] = useState<StatusFilter>('all');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [title, setTitle] = useState('');
  const [body, setBody] = useState('');
  const [severity, setSeverity] = useState<Severity>('medium');
  const [environment, setEnvironment] = useState('');
  const [repoId, setRepoId] = useState('');
  const [taskId, setTaskId] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedIssues, loadedRepos, loadedTasks] = await Promise.all([
        command<BuildIssue[]>('list_build_issues', {
          projectId,
          status: filter === 'all' ? null : filter,
        }),
        command<BuildRepo[]>('list_build_repos', { projectId }),
        command<Task[]>('list_tasks', { projectId }),
      ]);
      setIssues(loadedIssues);
      setRepos(loadedRepos);
      setTasks(loadedTasks.filter((t) => t.deleted_at === null));
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId, filter]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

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
      .catch(() => undefined);
    return () => {
      cancelled = true;
      if (unlisten !== null) unlisten();
    };
  }, [refresh]);

  const repoName = (id: string | null) =>
    id ? (repos.find((r) => r.id === id)?.name ?? 'repository') : null;

  const onCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    setError(null);
    const titleError = validateBuildTitle(title, 'Issue title');
    if (titleError) {
      setFormError(titleError);
      return;
    }
    setCreating(true);
    try {
      await command<BuildIssue>('create_build_issue', {
        projectId,
        repoId: repoId === '' ? null : repoId,
        taskId: taskId === '' ? null : taskId,
        title: title.trim(),
        body: body.trim(),
        severity,
        environment: environment.trim(),
      });
      setTitle('');
      setBody('');
      setEnvironment('');
      setSeverity('medium');
      setRepoId('');
      setTaskId('');
      await refresh();
    } catch (err: unknown) {
      setFormError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const onStatusChange = async (issueId: string, status: IssueStatus) => {
    setError(null);
    try {
      await command<BuildIssue>('set_build_issue_status', { issueId, status });
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onDelete = async (issueId: string) => {
    setError(null);
    try {
      await command<void>('delete_build_issue', { issueId });
      setConfirmDeleteId(null);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Issues</h2>
        <span className="build-view__hint">Bugs and problems with reproduction steps, severity, and environment.</span>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      <div className="studio__view-toggle" role="group" aria-label="Filter issues by status">
        <button
          type="button"
          className={`studio__view-btn ${filter === 'all' ? 'studio__view-btn--active' : ''}`}
          onClick={() => setFilter('all')}
          aria-pressed={filter === 'all'}
        >
          All
        </button>
        {ISSUE_STATUSES.map((s) => (
          <button
            key={s}
            type="button"
            className={`studio__view-btn ${filter === s ? 'studio__view-btn--active' : ''}`}
            onClick={() => setFilter(s)}
            aria-pressed={filter === s}
          >
            {ISSUE_STATUS_LABELS[s]}
          </button>
        ))}
      </div>

      <form className="build-view__form" onSubmit={(e) => void onCreate(e)}>
        <label className="build-view__field">
          Title
          <input
            className="build-view__input"
            value={title}
            onChange={(e) => setTitle(e.target.value)}
            placeholder="Login fails on Safari"
            required
          />
        </label>
        <label className="build-view__field">
          Reproduction steps and details
          <textarea
            className="build-view__textarea"
            value={body}
            onChange={(e) => setBody(e.target.value)}
            placeholder={"1. Open …\n2. …\nExpected: …\nActual: …"}
          />
        </label>
        <label className="build-view__field">
          Severity
          <select className="build-view__select" value={severity} onChange={(e) => setSeverity(e.target.value as Severity)}>
            {Object.entries(SEVERITY_LABELS).map(([value, label]) => (
              <option key={value} value={value}>
                {label}
              </option>
            ))}
          </select>
        </label>
        <label className="build-view__field">
          Environment
          <input
            className="build-view__input"
            value={environment}
            onChange={(e) => setEnvironment(e.target.value)}
            placeholder="macOS 13.7.8, app version, browser…"
          />
        </label>
        <label className="build-view__field">
          Repository (optional)
          <select className="build-view__select" value={repoId} onChange={(e) => setRepoId(e.target.value)}>
            <option value="">No repository</option>
            {repos.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>
        <label className="build-view__field">
          Linked task (optional)
          <select className="build-view__select" value={taskId} onChange={(e) => setTaskId(e.target.value)}>
            <option value="">No task</option>
            {tasks.map((t) => (
              <option key={t.id} value={t.id}>
                {t.title} ({t.status})
              </option>
            ))}
          </select>
        </label>
        {formError !== null ? (
          <p role="alert" className="error-text">
            {formError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creating}>
            {creating ? 'Creating…' : 'Create issue'}
          </button>
        </div>
      </form>

      {loading && issues.length === 0 ? <p className="build-view__empty">Loading issues…</p> : null}
      {!loading && issues.length === 0 ? (
        <p className="build-view__empty">
          {filter === 'all' ? 'No issues recorded yet.' : `No issues with status “${ISSUE_STATUS_LABELS[filter]}”.`}
        </p>
      ) : null}

      <ul className="build-view__list">
        {issues.map((issue) => (
          <li key={issue.id} className="build-view__repo-row">
            <div className="build-view__repo-main">
              <span className="build-view__repo-name">{issue.title}</span>
              {issue.body !== '' ? <span className="build-view__note">{issue.body}</span> : null}
              <span className="build-view__path">
                {[
                  repoName(issue.repo_id),
                  issue.environment !== '' ? issue.environment : null,
                  `created ${new Date(issue.created_at).toLocaleDateString()}`,
                ]
                  .filter(Boolean)
                  .join(' · ')}
              </span>
            </div>
            <div className="build-view__row">
              <span className={severityBadgeClass(issue.severity)}>
                {SEVERITY_LABELS[issue.severity] ?? issue.severity}
              </span>
              <span className={issue.status === 'resolved' ? 'build-view__badge build-view__badge--ok' : 'build-view__badge'}>
                {ISSUE_STATUS_LABELS[issue.status] ?? issue.status}
              </span>
              {issue.task_id ? (
                issue.task_title ? (
                  <button
                    type="button"
                    className="build-view__btn"
                    onClick={() => void openArtifact({ entity_type: 'task', entity_id: issue.task_id as string })}
                  >
                    Open task: {issue.task_title}
                  </button>
                ) : (
                  <span className="build-view__note">Linked task no longer exists</span>
                )
              ) : null}
              <label className="build-view__note">
                Status{' '}
                <select
                  className="build-view__select"
                  value={issue.status}
                  aria-label={`Status for ${issue.title}`}
                  onChange={(e) => void onStatusChange(issue.id, e.target.value as IssueStatus)}
                >
                  {ISSUE_STATUSES.map((s) => (
                    <option key={s} value={s}>
                      {ISSUE_STATUS_LABELS[s]}
                    </option>
                  ))}
                </select>
              </label>
              {confirmDeleteId === issue.id ? (
                <>
                  <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDelete(issue.id)}>
                    Confirm delete
                  </button>
                  <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(null)}>
                    Cancel
                  </button>
                </>
              ) : (
                <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(issue.id)}>
                  Delete
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}
