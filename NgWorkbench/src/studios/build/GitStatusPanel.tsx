import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { GitStatus } from '../../core-api/types';
import {
  GIT_CATEGORY_LABELS,
  gitBranchLabel,
  gitFileLabel,
  summarizeGitFiles,
} from './build-format';
import { useRepoWatch } from './useRepoWatch';

interface GitStatusPanelProps {
  repoId: string;
  repoName: string;
  vscodeInstalled: boolean;
  onOpenFile: (repoId: string, relativePath: string) => void;
}

/// Read-only Git panel for one linked repo (Stage D): branch + ahead/behind,
/// changed files by category (each opens in VS Code), and recent commits.
/// All data comes from the fixed-argv read-only `get_git_status` command.
export function GitStatusPanel({ repoId, repoName, vscodeInstalled, onOpenFile }: GitStatusPanelProps) {
  const [status, setStatus] = useState<GitStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      setStatus(await command<GitStatus>('get_git_status', { repoId }));
    } catch (err: unknown) {
      setError(errorMessage(err));
      setStatus(null);
    } finally {
      setLoading(false);
    }
  }, [repoId]);

  useEffect(() => {
    setStatus(null);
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

  useRepoWatch(repoId, (ev) => {
    if (ev.paths.length > 0 || ev.git_changed) {
      void refresh();
    }
  });

  const counts = status ? summarizeGitFiles(status.files) : null;

  return (
    <section className="build-view__panel" aria-label={`Git status for ${repoName}`}>
      <div className="build-view__row">
        <h3 className="build-view__panel-title">Git — {repoName}</h3>
        <button type="button" className="build-view__btn" onClick={() => void refresh()} disabled={loading}>
          {loading ? 'Refreshing…' : 'Refresh'}
        </button>
      </div>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {status === null && error === null ? (
        <p className="build-view__empty">{loading ? 'Reading repository…' : 'No status loaded yet.'}</p>
      ) : null}
      {status !== null ? (
        <>
          <p className="build-view__counts">
            Branch: <strong>{gitBranchLabel(status)}</strong>
            {status.upstream ? ` · upstream ${status.upstream}` : ''}
            {status.head_short ? ` · HEAD ${status.head_short}` : ''}
          </p>
          {counts !== null ? (
            <p className="build-view__counts">
              {counts.total === 0
                ? 'Working tree clean — no changes.'
                : `${counts.total} changed file${counts.total === 1 ? '' : 's'}` +
                  (counts.staged > 0 ? ` · ${counts.staged} staged` : '') +
                  (counts.unstaged > 0 ? ` · ${counts.unstaged} unstaged` : '') +
                  (counts.untracked > 0 ? ` · ${counts.untracked} untracked` : '') +
                  (counts.conflicted > 0 ? ` · ${counts.conflicted} conflicted` : '')}
            </p>
          ) : null}

          <h4 className="build-view__section-title">Changed files</h4>
          {status.files.length === 0 ? (
            <p className="build-view__empty">No changed files.</p>
          ) : (
            <div>
              {status.files.map((f) => (
                <div key={`${f.x}${f.y}:${f.path}`} className="build-view__file-row">
                  <span
                    className={
                      f.category === 'conflicted'
                        ? 'build-view__category build-view__category--conflicted'
                        : 'build-view__category'
                    }
                  >
                    {GIT_CATEGORY_LABELS[f.category] ?? f.category}
                  </span>
                  <span className="build-view__mono">{gitFileLabel(f)}</span>
                  <button
                    type="button"
                    className="build-view__btn"
                    disabled={!vscodeInstalled}
                    title={vscodeInstalled ? 'Open this file in VS Code' : 'VS Code CLI not found'}
                    onClick={() => onOpenFile(repoId, f.path)}
                  >
                    Open in VS Code
                  </button>
                </div>
              ))}
            </div>
          )}

          <h4 className="build-view__section-title">Recent commits</h4>
          {status.commits.length === 0 ? (
            <p className="build-view__empty">No commits yet.</p>
          ) : (
            <div>
              {status.commits.map((c) => (
                <div key={c.hash} className="build-view__commit-row">
                  <span className="build-view__mono">{c.short_hash}</span>
                  <span>{c.subject}</span>
                  <span className="build-view__path">
                    {c.author} · {new Date(c.committed_at).toLocaleDateString()}
                  </span>
                </div>
              ))}
            </div>
          )}
        </>
      ) : null}
    </section>
  );
}
