import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  BuildRepo,
  CommitLink,
  CommitSuggestion,
  GitCommit,
  MatchRule,
  Task,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { MATCH_RULE_LABELS, normalizeCommitHashInput, shortId } from './build-format';

interface CommitsViewProps {
  projectId: string;
}

/// Commit-to-task links (Stage D): recent commits from the linked repo,
/// suggestions under an explicit user-chosen matching rule (each must be
/// confirmed), manual linking, and the link list. Suggestions never link
/// anything by themselves.
export function CommitsView({ projectId }: CommitsViewProps) {
  const { openArtifact } = useWorkspace();
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [repoId, setRepoId] = useState('');
  const [commits, setCommits] = useState<GitCommit[]>([]);
  const [links, setLinks] = useState<CommitLink[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const [rule, setRule] = useState<MatchRule>('task_id_in_subject');
  const [suggestions, setSuggestions] = useState<CommitSuggestion[]>([]);
  const [suggesting, setSuggesting] = useState(false);

  const [manualHash, setManualHash] = useState('');
  const [manualTaskId, setManualTaskId] = useState('');
  const [manualError, setManualError] = useState<string | null>(null);
  const [linking, setLinking] = useState(false);

  const [confirmUnlinkId, setConfirmUnlinkId] = useState<string | null>(null);

  const loadRepoData = useCallback(
    async (id: string) => {
      if (id === '') {
        setCommits([]);
        setLinks([]);
        setSuggestions([]);
        return;
      }
      const [status, loadedLinks] = await Promise.all([
        command<{ commits: GitCommit[] }>('get_git_status', { repoId: id }),
        command<CommitLink[]>('list_commit_links', { repoId: id }),
      ]);
      setCommits(status.commits);
      setLinks(loadedLinks);
      setSuggestions([]);
    },
    [],
  );

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedRepos, loadedTasks] = await Promise.all([
        command<BuildRepo[]>('list_build_repos', { projectId }),
        command<Task[]>('list_tasks', { projectId }),
      ]);
      setRepos(loadedRepos);
      setTasks(loadedTasks.filter((t) => t.deleted_at === null));
      const effectiveRepoId =
        repoId !== '' && loadedRepos.some((r) => r.id === repoId) ? repoId : (loadedRepos[0]?.id ?? '');
      setRepoId(effectiveRepoId);
      await loadRepoData(effectiveRepoId);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId, repoId, loadRepoData]);

  useEffect(() => {
    void refresh();
    // repoId is resolved inside refresh from current state; run on mount/project change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectId]);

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

  const onRepoChange = async (id: string) => {
    setRepoId(id);
    setError(null);
    setManualHash('');
    try {
      await loadRepoData(id);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onSuggest = async () => {
    if (repoId === '') return;
    setSuggesting(true);
    setError(null);
    try {
      setSuggestions(await command<CommitSuggestion[]>('suggest_commit_links', { repoId, rule }));
    } catch (err: unknown) {
      setError(errorMessage(err));
      setSuggestions([]);
    } finally {
      setSuggesting(false);
    }
  };

  const doLink = async (hash: string, taskId: string, subject: string, matchedBy: MatchRule) => {
    setLinking(true);
    setError(null);
    setManualError(null);
    try {
      await command<CommitLink>('link_commit_to_task', {
        repoId,
        commitHash: hash,
        taskId,
        subject,
        matchedBy,
      });
      setSuggestions((prev) => prev.filter((s) => !(s.commit_hash === hash && s.task_id === taskId)));
      setNotice('Commit linked to task.');
      await loadRepoData(repoId);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLinking(false);
    }
  };

  const onManualLink = async (e: React.FormEvent) => {
    e.preventDefault();
    setManualError(null);
    const normalized = normalizeCommitHashInput(manualHash);
    if (!normalized) {
      setManualError('Enter a commit hash of 7–40 hexadecimal characters (pick one from the recent commits list).');
      return;
    }
    if (manualTaskId === '') {
      setManualError('Choose a task to link to.');
      return;
    }
    const commit = commits.find((c) => c.hash.toLowerCase() === normalized);
    await doLink(normalized, manualTaskId, commit?.subject ?? '', 'manual');
  };

  const onUnlink = async (linkId: string) => {
    setError(null);
    try {
      await command<void>('unlink_commit', { linkId });
      setConfirmUnlinkId(null);
      await loadRepoData(repoId);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Commit links</h2>
        <span className="build-view__hint">
          Connect commits to this project's tasks. Matching rules only suggest — every link is confirmed by you.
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

      <label className="build-view__field">
        Repository
        <select className="build-view__select" value={repoId} onChange={(e) => void onRepoChange(e.target.value)}>
          {repos.length === 0 ? <option value="">No repositories linked</option> : null}
          {repos.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
      </label>

      {repos.length === 0 ? (
        <p className="build-view__empty">Link a repository in the Repositories tab first — commits come from there.</p>
      ) : (
        <>
          <div className="build-view__panel">
            <h3 className="build-view__panel-title">Suggest links</h3>
            <div className="build-view__radio-row" role="radiogroup" aria-label="Matching rule">
              {(Object.entries(MATCH_RULE_LABELS) as Array<[MatchRule, string]>).map(([value, label]) => (
                <label key={value}>
                  <input type="radio" name="match-rule" checked={rule === value} onChange={() => setRule(value)} /> {label}
                </label>
              ))}
            </div>
            <p className="build-view__note">
              Task-id tip: put <span className="build-view__mono">#&lt;last 8 of the task id&gt;</span> in the commit
              subject (for example <span className="build-view__mono">#9f31ab02</span>) and the rule will find it.
              The last 8 are used because task ids start with a creation timestamp that nearby tasks share.
            </p>
            <div className="build-view__row">
              <button type="button" className="build-view__btn" onClick={() => void onSuggest()} disabled={suggesting || repoId === ''}>
                {suggesting ? 'Checking…' : 'Find suggestions'}
              </button>
            </div>
            {suggestions.length === 0 ? (
              <p className="build-view__empty">No suggestions. Try another rule, or link manually below.</p>
            ) : (
              <div>
                {suggestions.map((s) => (
                  <div key={`${s.commit_hash}:${s.task_id}`} className="build-view__link-row">
                    <span className="build-view__mono">{shortId(s.commit_hash)}</span>
                    <span>{s.subject}</span>
                    <span className="build-view__path">
                      → {s.task_title} ({MATCH_RULE_LABELS[s.matched_by] ?? s.matched_by})
                    </span>
                    <button
                      type="button"
                      className="build-view__btn"
                      disabled={linking}
                      onClick={() => void doLink(s.commit_hash, s.task_id, s.subject, s.matched_by)}
                    >
                      Link
                    </button>
                  </div>
                ))}
              </div>
            )}
          </div>

          <form className="build-view__form" onSubmit={(e) => void onManualLink(e)}>
            <h3 className="build-view__panel-title">Link manually</h3>
            <label className="build-view__field">
              Commit
              <select className="build-view__select" value={manualHash} onChange={(e) => setManualHash(e.target.value)} required>
                <option value="">Choose a recent commit…</option>
                {commits.map((c) => (
                  <option key={c.hash} value={c.hash}>
                    {c.short_hash} — {c.subject}
                  </option>
                ))}
              </select>
            </label>
            <label className="build-view__field">
              Task
              <select className="build-view__select" value={manualTaskId} onChange={(e) => setManualTaskId(e.target.value)} required>
                <option value="">Choose a task…</option>
                {tasks.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.title} ({t.status})
                  </option>
                ))}
              </select>
            </label>
            {manualError !== null ? (
              <p role="alert" className="error-text">
                {manualError}
              </p>
            ) : null}
            <div className="build-view__row">
              <button type="submit" className="build-view__btn" disabled={linking}>
                {linking ? 'Linking…' : 'Link commit to task'}
              </button>
            </div>
          </form>

          <div className="build-view__panel">
            <h3 className="build-view__panel-title">Linked commits</h3>
            {loading && links.length === 0 ? <p className="build-view__empty">Loading…</p> : null}
            {!loading && links.length === 0 ? <p className="build-view__empty">No commits linked yet.</p> : null}
            {links.map((link) => (
              <div key={link.id} className="build-view__link-row">
                <span className="build-view__mono">{shortId(link.commit_hash)}</span>
                <span>{link.subject || '(no subject recorded)'}</span>
                <span className="build-view__path">
                  →{' '}
                  {link.task_title ? (
                    <button
                      type="button"
                      className="build-view__btn"
                      onClick={() => void openArtifact({ entity_type: 'task', entity_id: link.task_id })}
                    >
                      {link.task_title}
                    </button>
                  ) : (
                    'task no longer exists'
                  )}{' '}
                  ({MATCH_RULE_LABELS[link.matched_by] ?? link.matched_by})
                </span>
                {confirmUnlinkId === link.id ? (
                  <>
                    <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onUnlink(link.id)}>
                      Confirm unlink
                    </button>
                    <button type="button" className="build-view__btn" onClick={() => setConfirmUnlinkId(null)}>
                      Cancel
                    </button>
                  </>
                ) : (
                  <button type="button" className="build-view__btn" onClick={() => setConfirmUnlinkId(link.id)}>
                    Unlink
                  </button>
                )}
              </div>
            ))}
          </div>
        </>
      )}
    </section>
  );
}
