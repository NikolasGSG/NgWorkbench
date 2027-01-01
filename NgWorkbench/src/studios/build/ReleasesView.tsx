import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  BuildRelease,
  BuildRepo,
  ReleaseCheck,
  ReleaseStatus,
} from '../../core-api/types';
import {
  RELEASE_STATUS_LABELS,
  releaseChecksSummary,
  validateBuildTitle,
} from './build-format';

interface ReleasesViewProps {
  projectId: string;
}

const RELEASE_STATUSES: ReleaseStatus[] = ['planned', 'released', 'archived'];

function statusBadgeClass(status: ReleaseStatus): string {
  if (status === 'released') return 'build-view__badge build-view__badge--ok';
  if (status === 'archived') return 'build-view__badge build-view__badge--crit';
  return 'build-view__badge build-view__badge--bad';
}

/// Release tracker (Stage D): versions with status, change notes, known
/// issues, and a tick-off checks list. Status and checks save immediately;
/// marking a release Released stamps its date (archiving keeps the date,
/// moving back to Planned clears it).
export function ReleasesView({ projectId }: ReleasesViewProps) {
  const [releases, setReleases] = useState<BuildRelease[]>([]);
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [version, setVersion] = useState('');
  const [notes, setNotes] = useState('');
  const [knownIssues, setKnownIssues] = useState('');
  const [repoId, setRepoId] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);

  const [newCheckByRelease, setNewCheckByRelease] = useState<Record<string, string>>({});
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedReleases, loadedRepos] = await Promise.all([
        command<BuildRelease[]>('list_build_releases', { projectId }),
        command<BuildRepo[]>('list_build_repos', { projectId }),
      ]);
      setReleases(loadedReleases);
      setRepos(loadedRepos);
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

  const repoName = (id: string | null) =>
    id ? (repos.find((r) => r.id === id)?.name ?? 'repository') : null;

  const onCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    setError(null);
    if (version.trim() === '') {
      setFormError('Version must not be empty.');
      return;
    }
    if ([...version.trim()].length > 64) {
      setFormError('Version is too long (max 64 characters).');
      return;
    }
    setCreating(true);
    try {
      await command<BuildRelease>('create_build_release', {
        projectId,
        repoId: repoId === '' ? null : repoId,
        version: version.trim(),
        notes: notes.trim(),
        knownIssues: knownIssues.trim(),
      });
      setVersion('');
      setNotes('');
      setKnownIssues('');
      setRepoId('');
      await refresh();
    } catch (err: unknown) {
      setFormError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const updateRelease = async (release: BuildRelease, status: ReleaseStatus, checks: ReleaseCheck[]) => {
    setError(null);
    try {
      await command<BuildRelease>('update_build_release', {
        releaseId: release.id,
        status,
        checks,
      });
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onAddCheck = (release: BuildRelease) => {
    const label = (newCheckByRelease[release.id] ?? '').trim();
    const titleError = validateBuildTitle(label, 'Check label');
    if (titleError) {
      setError(titleError);
      return;
    }
    if (release.checks.length >= 50) {
      setError('A release can have at most 50 checks.');
      return;
    }
    setNewCheckByRelease((prev) => ({ ...prev, [release.id]: '' }));
    void updateRelease(release, release.status, [...release.checks, { label, done: false }]);
  };

  const onDelete = async (releaseId: string) => {
    setError(null);
    try {
      await command<void>('delete_build_release', { releaseId });
      setConfirmDeleteId(null);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Releases</h2>
        <span className="build-view__hint">
          Versions with changes, known issues, and tick-off release checks. Status and checks save immediately.
        </span>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      <form className="build-view__form" onSubmit={(e) => void onCreate(e)}>
        <label className="build-view__field">
          Version
          <input
            className="build-view__input"
            value={version}
            onChange={(e) => setVersion(e.target.value)}
            placeholder="1.2.0"
            required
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
          Changes in this release
          <textarea className="build-view__textarea" value={notes} onChange={(e) => setNotes(e.target.value)} placeholder="What changed…" />
        </label>
        <label className="build-view__field">
          Known issues
          <textarea
            className="build-view__textarea"
            value={knownIssues}
            onChange={(e) => setKnownIssues(e.target.value)}
            placeholder="Anything users should know…"
          />
        </label>
        {formError !== null ? (
          <p role="alert" className="error-text">
            {formError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creating}>
            {creating ? 'Creating…' : 'Create release'}
          </button>
        </div>
      </form>

      {loading && releases.length === 0 ? <p className="build-view__empty">Loading releases…</p> : null}
      {!loading && releases.length === 0 ? (
        <p className="build-view__empty">No releases tracked yet. Create one above to start its checklist.</p>
      ) : null}

      {releases.map((release) => (
        <section key={release.id} className="build-view__panel" aria-label={`Release ${release.version}`}>
          <div className="build-view__row">
            <h3 className="build-view__panel-title">{release.version}</h3>
            <span className={statusBadgeClass(release.status)}>{RELEASE_STATUS_LABELS[release.status]}</span>
            {release.released_at ? (
              <span className="build-view__path">released {new Date(release.released_at).toLocaleDateString()}</span>
            ) : null}
            {repoName(release.repo_id) ? <span className="build-view__path">{repoName(release.repo_id)}</span> : null}
          </div>

          {release.notes !== '' ? (
            <p className="build-view__note">
              <strong>Changes:</strong> {release.notes}
            </p>
          ) : null}
          {release.known_issues !== '' ? (
            <p className="build-view__note">
              <strong>Known issues:</strong> {release.known_issues}
            </p>
          ) : null}

          <div className="studio__view-toggle" role="group" aria-label={`Status for release ${release.version}`}>
            {RELEASE_STATUSES.map((s) => (
              <button
                key={s}
                type="button"
                className={`studio__view-btn ${release.status === s ? 'studio__view-btn--active' : ''}`}
                onClick={() => void updateRelease(release, s, release.checks)}
                aria-pressed={release.status === s}
              >
                {RELEASE_STATUS_LABELS[s]}
              </button>
            ))}
          </div>

          <h4 className="build-view__section-title">Release checks · {releaseChecksSummary(release.checks)}</h4>
          {release.checks.length === 0 ? (
            <p className="build-view__empty">No checks yet — add the first one below.</p>
          ) : (
            <ul className="build-view__checks">
              {release.checks.map((check, index) => (
                <li key={index}>
                  <label>
                    <input
                      type="checkbox"
                      checked={check.done}
                      onChange={(e) => {
                        const next = release.checks.map((c, i) => (i === index ? { ...c, done: e.target.checked } : c));
                        void updateRelease(release, release.status, next);
                      }}
                    />{' '}
                    {check.label}
                  </label>
                </li>
              ))}
            </ul>
          )}
          <div className="build-view__row">
            <input
              className="build-view__input"
              value={newCheckByRelease[release.id] ?? ''}
              onChange={(e) => setNewCheckByRelease((prev) => ({ ...prev, [release.id]: e.target.value }))}
              placeholder="New check label"
              aria-label={`New check for release ${release.version}`}
            />
            <button type="button" className="build-view__btn" onClick={() => onAddCheck(release)}>
              Add check
            </button>
            {confirmDeleteId === release.id ? (
              <>
                <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDelete(release.id)}>
                  Confirm delete
                </button>
                <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(null)}>
                  Cancel
                </button>
              </>
            ) : (
              <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(release.id)}>
                Delete release
              </button>
            )}
          </div>
        </section>
      ))}
    </section>
  );
}
