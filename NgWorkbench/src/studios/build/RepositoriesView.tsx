import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { BuildRepo, VsCodeOpenResult, VsCodeStatus } from '../../core-api/types';
import { GitStatusPanel } from './GitStatusPanel';
import { validateBuildTitle } from './build-format';

interface RepositoriesViewProps {
  projectId: string;
}

/// Repository links + VS Code handoff for the active project (Stage D).
/// Linking records an absolute path only — the folder is never moved or
/// modified, and deleting a link never touches repository files.
export function RepositoriesView({ projectId }: RepositoriesViewProps) {
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [vscode, setVscode] = useState<VsCodeStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [pathInput, setPathInput] = useState('');
  const [nameInput, setNameInput] = useState('');
  const [creating, setCreating] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);
  const [selectedRepoId, setSelectedRepoId] = useState<string | null>(null);
  const [formError, setFormError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loaded, status] = await Promise.all([
        command<BuildRepo[]>('list_build_repos', { projectId }),
        command<VsCodeStatus>('get_vscode_status'),
      ]);
      setRepos(loaded);
      setVscode(status);
      setSelectedRepoId((prev) =>
        prev !== null && loaded.some((r) => r.id === prev) ? prev : (loaded[0]?.id ?? null),
      );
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

  const openInVsCode = async (repoId: string, relativePath?: string, taskId?: string) => {
    setError(null);
    setNotice(null);
    try {
      const result = await command<VsCodeOpenResult>('open_in_vscode', {
        repoId,
        relativePath: relativePath ?? null,
        line: null,
        taskId: taskId ?? null,
      });
      setNotice(
        `Opened in VS Code: ${result.target} (for ${result.project_name}` +
          `${result.task_title ? ` — task: ${result.task_title}` : ''}). ` +
          'Return to this Build tab to continue.',
      );
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    setFormError(null);
    setError(null);
    const path = pathInput.trim();
    if (!path.startsWith('/')) {
      setFormError('Enter the absolute folder path of the repository (starting with /).');
      return;
    }
    if (nameInput.trim() !== '') {
      const titleError = validateBuildTitle(nameInput, 'Repository name');
      if (titleError) {
        setFormError(titleError);
        return;
      }
    }
    setCreating(true);
    try {
      const repo = await command<BuildRepo>('create_build_repo', {
        projectId,
        path,
        name: nameInput.trim() === '' ? null : nameInput.trim(),
      });
      setPathInput('');
      setNameInput('');
      setSelectedRepoId(repo.id);
      setNotice(`Linked repository ${repo.name}.`);
      await refresh();
    } catch (err: unknown) {
      setFormError(errorMessage(err));
    } finally {
      setCreating(false);
    }
  };

  const onDelete = async (repo: BuildRepo) => {
    setError(null);
    try {
      await command<void>('delete_build_repo', { repoId: repo.id });
      setConfirmDeleteId(null);
      setNotice(`Removed the link to ${repo.name}. The repository folder was not changed.`);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const selected = repos.find((r) => r.id === selectedRepoId) ?? null;
  const vscodeInstalled = vscode?.installed ?? false;

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Repositories</h2>
        <span className="build-view__hint">
          {vscode === null
            ? 'Checking VS Code…'
            : vscode.installed
              ? `VS Code CLI found: ${vscode.code_path}`
              : 'VS Code CLI not found — install VS Code or add `code` to PATH to enable Open in VS Code. Git status still works.'}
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
          Repository folder (absolute path)
          <input
            className="build-view__input"
            value={pathInput}
            onChange={(e) => setPathInput(e.target.value)}
            placeholder="/Users/you/project-repo"
            required
          />
        </label>
        <label className="build-view__field">
          Display name (optional)
          <input
            className="build-view__input"
            value={nameInput}
            onChange={(e) => setNameInput(e.target.value)}
            placeholder="Folder name is used when blank"
          />
        </label>
        {formError !== null ? (
          <p role="alert" className="error-text">
            {formError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creating}>
            {creating ? 'Linking…' : 'Link repository'}
          </button>
          <span className="build-view__hint">
            The folder stays where it is; NgWorkbench only records the link and reads Git status.
          </span>
        </div>
      </form>

      {loading && repos.length === 0 ? <p className="build-view__empty">Loading repositories…</p> : null}
      {!loading && repos.length === 0 ? (
        <p className="build-view__empty">No repositories linked yet. Link a Git folder above to see its status here.</p>
      ) : null}

      <ul className="build-view__list">
        {repos.map((repo) => (
          <li key={repo.id} className="build-view__repo-row">
            <div className="build-view__repo-main">
              <button
                type="button"
                className={repo.id === selectedRepoId ? 'build-view__repo-name build-view__repo-name--selected' : 'build-view__repo-name'}
                onClick={() => setSelectedRepoId(repo.id)}
                aria-pressed={repo.id === selectedRepoId}
              >
                {repo.name}
              </button>
              <span className="build-view__path">{repo.path}</span>
            </div>
            <div className="build-view__row">
              <button
                type="button"
                className="build-view__btn"
                disabled={!vscodeInstalled}
                title={vscodeInstalled ? 'Open this repository in VS Code' : 'VS Code CLI not found'}
                onClick={() => void openInVsCode(repo.id)}
              >
                Open in VS Code
              </button>
              {confirmDeleteId === repo.id ? (
                <>
                  <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDelete(repo)}>
                    Confirm unlink
                  </button>
                  <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(null)}>
                    Cancel
                  </button>
                </>
              ) : (
                <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteId(repo.id)}>
                  Unlink
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>

      {selected !== null ? (
        <GitStatusPanel
          key={selected.id}
          repoId={selected.id}
          repoName={selected.name}
          vscodeInstalled={vscodeInstalled}
          onOpenFile={(repoId, path) => void openInVsCode(repoId, path)}
        />
      ) : null}
    </section>
  );
}
