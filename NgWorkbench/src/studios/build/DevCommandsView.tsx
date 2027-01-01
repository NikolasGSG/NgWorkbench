import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  BuildRepo,
  DevCommand,
  DevCommandRun,
  DevRunSnapshot,
  VsCodeOpenResult,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import {
  formatArgv,
  formatDurationMs,
  parseDevCommandPreview,
  validateBuildTitle,
} from './build-format';
import { setPendingFileContext } from './code-context';
import {
  parseDiagnostics,
  setRepoDiagnostics,
  type DiagnosticItem,
} from './code-diagnostics';
import { buildFileTabId } from './code-tree';

interface DevCommandsViewProps {
  projectId: string;
}

/// Stored dev commands (Stage D): created per repository, previewed as exact
/// argv, and run only after a consent panel shows the argv, working
/// directory, and timeout. Execution is argv-only (no shell), capped, and
/// recorded in run history. The Rust parser is authoritative; the preview
/// tokenizer mirrors it.
export function DevCommandsView({ projectId }: DevCommandsViewProps) {
  const { openArtifact } = useWorkspace();
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [commands, setCommands] = useState<DevCommand[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [name, setName] = useState('');
  const [commandText, setCommandText] = useState('');
  const [repoId, setRepoId] = useState('');
  const [workingDir, setWorkingDir] = useState('');
  const [timeoutText, setTimeoutText] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const [pendingRun, setPendingRun] = useState<DevCommand | null>(null);
  const [activeRun, setActiveRun] = useState<{ command: DevCommand; snapshot: DevRunSnapshot } | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [historyForId, setHistoryForId] = useState<string | null>(null);
  const [history, setHistory] = useState<DevCommandRun[]>([]);
  const pollTimerRef = useRef<number | null>(null);

  const runningId = activeRun?.snapshot.running ? activeRun.command.id : null;

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedRepos, loadedCommands] = await Promise.all([
        command<BuildRepo[]>('list_build_repos', { projectId }),
        command<DevCommand[]>('list_dev_commands', { projectId }),
      ]);
      setRepos(loadedRepos);
      setCommands(loadedCommands);
      setRepoId((prev) => (prev !== '' && loadedRepos.some((r) => r.id === prev) ? prev : (loadedRepos[0]?.id ?? '')));
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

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

  const preview = useMemo(() => parseDevCommandPreview(commandText), [commandText]);

  const repoName = (id: string) => repos.find((r) => r.id === id)?.name ?? 'repository';

  const onCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    setError(null);
    const titleError = validateBuildTitle(name, 'Command name');
    if (titleError) {
      setFormError(titleError);
      return;
    }
    if (repoId === '') {
      setFormError('Link a repository first (Repositories tab), then store commands for it.');
      return;
    }
    if (!preview.ok) {
      setFormError(preview.error);
      return;
    }
    let timeoutSeconds: number | null = null;
    const trimmedTimeout = timeoutText.trim();
    if (trimmedTimeout !== '') {
      const parsed = Number(trimmedTimeout);
      if (!Number.isInteger(parsed) || parsed < 1 || parsed > 600) {
        setFormError('Timeout must be a whole number of seconds between 1 and 600.');
        return;
      }
      timeoutSeconds = parsed;
    }
    setCreating(true);
    try {
      await command<DevCommand>('create_dev_command', {
        projectId,
        repoId,
        name: name.trim(),
        command: commandText.trim(),
        workingDir: workingDir.trim(),
        timeoutSeconds,
      });
      setName('');
      setCommandText('');
      setWorkingDir('');
      setTimeoutText('');
      setNotice('Dev command stored.');
      await refresh();
    } catch (err: unknown) {
      setFormError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const loadHistory = useCallback(async (commandId: string) => {
    try {
      setHistory(await command<DevCommandRun[]>('list_dev_command_runs', { commandId, limit: null }));
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  // Poll every 250 ms while an async dev-command job is running (BN-8, N5).
  useEffect(() => {
    if (pollTimerRef.current !== null) {
      window.clearInterval(pollTimerRef.current);
      pollTimerRef.current = null;
    }
    if (!activeRun || !activeRun.snapshot.running) return;
    const { command: target, snapshot } = activeRun;
    let cancelled = false;
    pollTimerRef.current = window.setInterval(() => {
      void command<DevRunSnapshot>('get_dev_run', { jobId: snapshot.job_id })
        .then((next) => {
          if (cancelled) return;
          setActiveRun({ command: target, snapshot: next });
          const diags = parseDiagnostics(next.output, target.working_dir);
          setRepoDiagnostics(target.repo_id, target.name, diags);
          if (!next.running) {
            if (pollTimerRef.current !== null) {
              window.clearInterval(pollTimerRef.current);
              pollTimerRef.current = null;
            }
            if (historyForId === target.id) void loadHistory(target.id);
          }
        })
        .catch((err: unknown) => {
          if (cancelled) return;
          setError(errorMessage(err));
          if (pollTimerRef.current !== null) {
            window.clearInterval(pollTimerRef.current);
            pollTimerRef.current = null;
          }
        });
    }, 250);
    return () => {
      cancelled = true;
      if (pollTimerRef.current !== null) {
        window.clearInterval(pollTimerRef.current);
        pollTimerRef.current = null;
      }
    };
  }, [activeRun?.snapshot.job_id, activeRun?.snapshot.running, historyForId, loadHistory]);

  const confirmRun = async (target: DevCommand) => {
    setPendingRun(null);
    setError(null);
    setCancelling(false);
    try {
      const snapshot = await command<DevRunSnapshot>('start_dev_run', { commandId: target.id });
      setActiveRun({ command: target, snapshot });
      const diags = parseDiagnostics(snapshot.output, target.working_dir);
      setRepoDiagnostics(target.repo_id, target.name, diags);
      if (!snapshot.running && historyForId === target.id) {
        await loadHistory(target.id);
      }
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onCancelActiveRun = async () => {
    if (!activeRun || !activeRun.snapshot.running) return;
    setCancelling(true);
    setError(null);
    try {
      const next = await command<DevRunSnapshot>('cancel_dev_run', { jobId: activeRun.snapshot.job_id });
      setActiveRun({ command: activeRun.command, snapshot: next });
      const diags = parseDiagnostics(next.output, activeRun.command.working_dir);
      setRepoDiagnostics(activeRun.command.repo_id, activeRun.command.name, diags);
      if (historyForId === activeRun.command.id) await loadHistory(activeRun.command.id);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setCancelling(false);
    }
  };

  const activeDiagnostics = useMemo<DiagnosticItem[]>(
    () => (activeRun ? parseDiagnostics(activeRun.snapshot.output, activeRun.command.working_dir) : []),
    [activeRun],
  );

  const openDiagnosticInEditor = (targetRepoId: string, diag: DiagnosticItem) => {
    setPendingFileContext({
      kind: 'diagnostic',
      id: '',
      label: `${diag.severity}: ${diag.message}`,
      path: diag.path,
      line: diag.line,
    });
    void openArtifact({ entity_type: 'build_file', entity_id: buildFileTabId(targetRepoId, diag.path) });
  };

  const openDiagnosticInVsCode = async (targetRepoId: string, diag: DiagnosticItem) => {
    setError(null);
    try {
      await command<VsCodeOpenResult>('open_in_vscode', {
        repoId: targetRepoId,
        relativePath: diag.path,
        line: diag.line,
        taskId: null,
      });
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const toggleHistory = (id: string) => {
    if (historyForId === id) {
      setHistoryForId(null);
      setHistory([]);
    } else {
      setHistoryForId(id);
      void loadHistory(id);
    }
  };

  const onDelete = async (id: string) => {
    setError(null);
    try {
      await command<void>('delete_dev_command', { commandId: id });
      setConfirmDeleteId(null);
      if (historyForId === id) {
        setHistoryForId(null);
        setHistory([]);
      }
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Dev commands</h2>
        <span className="build-view__hint">
          Stored build/test/run commands. Every run asks for consent first and executes without a shell.
        </span>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="build-view__notice">
          {notice}
        </p>
      ) : null}

      <form className="build-view__form" onSubmit={(e) => void onCreate(e)}>
        <label className="build-view__field">
          Name
          <input className="build-view__input" value={name} onChange={(e) => setName(e.target.value)} placeholder="Run tests" required />
        </label>
        <label className="build-view__field">
          Repository
          <select className="build-view__select" value={repoId} onChange={(e) => setRepoId(e.target.value)} required>
            {repos.length === 0 ? <option value="">No repositories linked</option> : null}
            {repos.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name}
              </option>
            ))}
          </select>
        </label>
        <label className="build-view__field">
          Command
          <input
            className="build-view__input build-view__mono"
            value={commandText}
            onChange={(e) => setCommandText(e.target.value)}
            placeholder="cargo test --lib"
            required
          />
        </label>
        {commandText.trim() !== '' ? (
          preview.ok ? (
            <p className="build-view__note">
              Runs as: <span className="build-view__mono">{formatArgv(preview.argv)}</span>
            </p>
          ) : (
            <p role="alert" className="error-text">
              {preview.error}
            </p>
          )
        ) : null}
        <label className="build-view__field">
          Working folder inside the repository (optional)
          <input
            className="build-view__input"
            value={workingDir}
            onChange={(e) => setWorkingDir(e.target.value)}
            placeholder="crates/core"
          />
        </label>
        <label className="build-view__field">
          Timeout in seconds (optional, default 120)
          <input
            className="build-view__input"
            value={timeoutText}
            onChange={(e) => setTimeoutText(e.target.value)}
            inputMode="numeric"
            placeholder="120"
          />
        </label>
        {formError !== null ? (
          <p role="alert" className="error-text">
            {formError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creating}>
            {creating ? 'Storing…' : 'Store command'}
          </button>
          <span className="build-view__hint">Shell operators (;, |, &amp;&amp;, &gt;) are refused; quote them as data if needed.</span>
        </div>
      </form>

      {pendingRun !== null ? (
        <section className="build-view__panel" role="dialog" aria-modal="true" aria-label="Confirm dev command run">
          <h3 className="build-view__panel-title">Run “{pendingRun.name}”?</h3>
          <p className="build-view__note">
            Exact command: <span className="build-view__mono">{pendingRun.command}</span>
          </p>
          <p className="build-view__note">
            Working directory: <span className="build-view__mono">{repoName(pendingRun.repo_id)}{pendingRun.working_dir ? `/${pendingRun.working_dir}` : ''}</span>
            {' · '}Timeout: {pendingRun.timeout_seconds}s
          </p>
          <p className="build-view__note">Output is captured with limits and the run is recorded in history.</p>
          <div className="build-view__row">
            <button type="button" className="build-view__btn" onClick={() => void confirmRun(pendingRun)} disabled={runningId !== null}>
              Run command
            </button>
            <button type="button" className="build-view__btn" onClick={() => setPendingRun(null)} disabled={runningId !== null}>
              Cancel
            </button>
          </div>
        </section>
      ) : null}

      {activeRun !== null ? (
        <section className="build-view__panel" aria-label={`Output of ${activeRun.command.name}`}>
          <div className="build-view__row">
            <h3 className="build-view__panel-title">
              {activeRun.command.name}:{' '}
              {activeRun.snapshot.running
                ? 'running…'
                : activeRun.snapshot.cancelled
                  ? 'cancelled'
                  : activeRun.snapshot.timed_out
                    ? 'timed out'
                    : activeRun.snapshot.exit_code === null
                      ? 'could not start'
                      : `exit ${activeRun.snapshot.exit_code}`}{' '}
              · {formatDurationMs(activeRun.snapshot.duration_ms)}
            </h3>
            {activeRun.snapshot.running ? (
              <button
                type="button"
                className="build-view__btn build-view__btn--danger"
                onClick={() => void onCancelActiveRun()}
                disabled={cancelling}
              >
                {cancelling ? 'Cancelling…' : 'Cancel run'}
              </button>
            ) : (
              <>
                <button
                  type="button"
                  className="build-view__btn"
                  onClick={() => setPendingRun(activeRun.command)}
                >
                  Re-run…
                </button>
                <button type="button" className="build-view__btn" onClick={() => setActiveRun(null)}>
                  Clear
                </button>
              </>
            )}
          </div>
          {activeRun.snapshot.truncated ? <p className="build-view__note">Output truncated (size limit reached).</p> : null}
          <pre className="build-view__output">
            {activeRun.snapshot.output || (activeRun.snapshot.running ? '(waiting for output…)' : '(no output)')}
          </pre>
          {activeDiagnostics.length > 0 ? (
            <div className="code-problems">
              <h4 className="build-view__section-title">
                Parsed diagnostics ({activeDiagnostics.length}) — heuristic scan, not an LSP
              </h4>
              <div className="code-problems__list">
                {activeDiagnostics.map((d, i) => (
                  <div key={`${d.path}:${d.line}:${i}`} className="build-view__link-row">
                    <span
                      className={`build-view__badge ${d.severity === 'error' ? 'build-view__badge--bad' : ''}`}
                    >
                      {d.severity}
                    </span>
                    <button
                      type="button"
                      className="build-view__btn"
                      onClick={() => openDiagnosticInEditor(activeRun.command.repo_id, d)}
                    >
                      {d.path}:{d.line}
                      {d.col !== null ? `:${d.col}` : ''}
                    </button>
                    <span>{d.message}</span>
                    <button
                      type="button"
                      className="build-view__btn"
                      onClick={() => void openDiagnosticInVsCode(activeRun.command.repo_id, d)}
                    >
                      VS Code
                    </button>
                  </div>
                ))}
              </div>
            </div>
          ) : null}
        </section>
      ) : null}

      {loading && commands.length === 0 ? <p className="build-view__empty">Loading dev commands…</p> : null}
      {!loading && commands.length === 0 ? (
        <p className="build-view__empty">No dev commands stored yet. Add one above — for example a test command for a linked repo.</p>
      ) : null}

      <ul className="build-view__list">
        {commands.map((c) => (
          <li key={c.id}>
            <div className="build-view__repo-row">
              <div className="build-view__repo-main">
                <span className="build-view__repo-name">{c.name}</span>
                <span className="build-view__mono">{c.command}</span>
                <span className="build-view__path">
                  {repoName(c.repo_id)}
                  {c.working_dir ? `/${c.working_dir}` : ''} · timeout {c.timeout_seconds}s
                </span>
              </div>
              <div className="build-view__row">
                <button
                  type="button"
                  className="build-view__btn"
                  disabled={runningId !== null}
                  onClick={() => setPendingRun(c)}
                >
                  Run…
                </button>
                <button type="button" className="build-view__btn" onClick={() => toggleHistory(c.id)} aria-expanded={historyForId === c.id}>
                  {historyForId === c.id ? 'Hide history' : 'History'}
                </button>
                {confirmDeleteId === c.id ? (
                  <>
                    <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDelete(c.id)}>
                      Confirm delete
                    </button>
                    <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(null)}>
                      Cancel
                    </button>
                  </>
                ) : (
                  <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(c.id)}>
                    Delete
                  </button>
                )}
              </div>
            </div>
            {runningId === c.id ? <p className="build-view__note">Running…</p> : null}
            {historyForId === c.id ? (
              <div className="build-view__panel">
                <h4 className="build-view__section-title">Run history</h4>
                {history.length === 0 ? (
                  <p className="build-view__empty">No runs recorded yet.</p>
                ) : (
                  history.map((run) => (
                    <div key={run.id} className="build-view__link-row">
                      <span>{new Date(run.started_at).toLocaleString()}</span>
                      <span className="build-view__badge">
                        {run.timed_out ? 'Timed out' : run.exit_code === null ? 'Could not start' : `Exit ${run.exit_code}`}
                      </span>
                      <span className="build-view__path">{formatDurationMs(run.finished_at - run.started_at)}</span>
                      {run.truncated ? <span className="build-view__path">output truncated</span> : null}
                    </div>
                  ))
                )}
              </div>
            ) : null}
          </li>
        ))}
      </ul>
    </section>
  );
}
