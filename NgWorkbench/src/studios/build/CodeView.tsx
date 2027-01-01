import { useCallback, useEffect, useMemo, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { BuildRepo, RepoFileContent, RepoFileList } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { buildFileTabId, buildFileTree, treeDirPaths, type FileTreeNode } from './code-tree';
import { setPendingFileContext } from './code-context';
import { fuzzyFilterFiles } from './code-search';
import { RepoReplacePanel } from './RepoReplacePanel';
import { useRepoWatch } from './useRepoWatch';

interface CodeViewProps {
  projectId: string;
}

type TreeAction =
  | { kind: 'new_file'; dirPrefix: string }
  | { kind: 'new_dir'; dirPrefix: string }
  | { kind: 'rename'; fromPath: string };

/// Code tab of the Build studio: pick a linked repository, browse/create/
/// rename/trash files and folders, fuzzy quick-open, and run repo-wide
/// preview-before-apply Search & Replace.
export function CodeView({ projectId }: CodeViewProps) {
  const { openArtifact } = useWorkspace();
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [repoId, setRepoId] = useState('');
  const [fileList, setFileList] = useState<RepoFileList | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<Set<string>>(new Set());
  const [quickOpen, setQuickOpen] = useState(false);
  const [quickQuery, setQuickQuery] = useState('');
  const [replaceOpen, setReplaceOpen] = useState(false);
  const [treeAction, setTreeAction] = useState<TreeAction | null>(null);
  const [actionInput, setActionInput] = useState('');
  const [actionBusy, setActionBusy] = useState(false);
  const [confirmTrashPath, setConfirmTrashPath] = useState<string | null>(null);

  const loadFiles = useCallback(async (id: string, preserveExpanded = false) => {
    if (id === '') {
      setFileList(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const list = await command<RepoFileList>('list_repo_files', { repoId: id });
      setFileList(list);
      if (!preserveExpanded) {
        const dirs = treeDirPaths(buildFileTree(list.files, list.dirs ?? []));
        setExpanded(new Set(list.files.length <= 300 ? dirs : []));
      }
    } catch (err: unknown) {
      setError(errorMessage(err));
      setFileList(null);
    } finally {
      setLoading(false);
    }
  }, []);

  const refresh = useCallback(async () => {
    setError(null);
    try {
      const loaded = await command<BuildRepo[]>('list_build_repos', { projectId });
      setRepos(loaded);
      const effective = repoId !== '' && loaded.some((r) => r.id === repoId) ? repoId : (loaded[0]?.id ?? '');
      setRepoId(effective);
      await loadFiles(effective, effective === repoId && fileList !== null);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, repoId, loadFiles, fileList]);

  useEffect(() => {
    void refresh();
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

  useRepoWatch(repoId, (ev) => {
    if (ev.paths.length > 0) {
      void loadFiles(repoId, true);
    }
  });

  const tree = useMemo(
    () => (fileList ? buildFileTree(fileList.files, fileList.dirs ?? []) : []),
    [fileList],
  );
  const quickHits = useMemo(
    () => (fileList ? fuzzyFilterFiles(fileList.files, quickQuery) : []),
    [fileList, quickQuery],
  );

  const openFile = (path: string, line?: number) => {
    if (line !== undefined) {
      setPendingFileContext({
        kind: 'reference',
        id: `${repoId}:${path}:${line}`,
        label: `Search & Replace :${line}`,
        path,
        line,
      });
    }
    void openArtifact({ entity_type: 'build_file', entity_id: buildFileTabId(repoId, path) });
  };

  const toggleDir = (path: string) => {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  };

  const startAction = (action: TreeAction) => {
    setConfirmTrashPath(null);
    setError(null);
    setNotice(null);
    setTreeAction(action);
    if (action.kind === 'rename') {
      setActionInput(action.fromPath);
    } else {
      setActionInput(action.dirPrefix === '' ? '' : `${action.dirPrefix}/`);
    }
  };

  const submitTreeAction = async () => {
    if (treeAction === null || repoId === '') return;
    const value = actionInput.trim();
    if (value === '') {
      setError('Enter a relative path.');
      return;
    }
    setActionBusy(true);
    setError(null);
    setNotice(null);
    try {
      if (treeAction.kind === 'new_file') {
        const created = await command<RepoFileContent>('create_repo_file', {
          repoId,
          relativePath: value,
          content: '',
        });
        setTreeAction(null);
        setActionInput('');
        setNotice(`Created ${created.path}`);
        await loadFiles(repoId, true);
        openFile(created.path);
      } else if (treeAction.kind === 'new_dir') {
        const created = await command<string>('create_repo_dir', {
          repoId,
          relativePath: value,
        });
        setTreeAction(null);
        setActionInput('');
        setExpanded((prev) => new Set([...prev, created]));
        setNotice(`Created folder ${created}/`);
        await loadFiles(repoId, true);
      } else {
        const moved = await command<string>('rename_repo_path', {
          repoId,
          fromPath: treeAction.fromPath,
          toPath: value,
        });
        setTreeAction(null);
        setActionInput('');
        setNotice(`Renamed ${treeAction.fromPath} → ${moved}`);
        await loadFiles(repoId, true);
      }
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setActionBusy(false);
    }
  };

  const confirmTrash = async (path: string) => {
    setActionBusy(true);
    setError(null);
    setNotice(null);
    try {
      await command<string>('trash_repo_path', { repoId, relativePath: path });
      setConfirmTrashPath(null);
      setNotice(`Moved ${path} to Trash.`);
      await loadFiles(repoId, true);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setActionBusy(false);
    }
  };

  const renderNodes = (nodes: FileTreeNode[]) => (
    <ul className="code-tree__list">
      {nodes.map((node) =>
        node.kind === 'dir' ? (
          <li key={node.path}>
            <div className="code-tree__row">
              <button
                type="button"
                className="code-tree__toggle"
                onClick={() => toggleDir(node.path)}
                aria-expanded={expanded.has(node.path)}
              >
                {expanded.has(node.path) ? '▾' : '▸'} {node.name}/
              </button>
              <span className="code-tree__actions">
                <button
                  type="button"
                  className="code-tree__action-btn"
                  title={`New file in ${node.path}`}
                  onClick={() => startAction({ kind: 'new_file', dirPrefix: node.path })}
                >
                  +File
                </button>
                <button
                  type="button"
                  className="code-tree__action-btn"
                  title={`New folder in ${node.path}`}
                  onClick={() => startAction({ kind: 'new_dir', dirPrefix: node.path })}
                >
                  +Dir
                </button>
                <button
                  type="button"
                  className="code-tree__action-btn"
                  title={`Rename or move ${node.path}`}
                  onClick={() => startAction({ kind: 'rename', fromPath: node.path })}
                >
                  Rename
                </button>
                {confirmTrashPath === node.path ? (
                  <>
                    <button
                      type="button"
                      className="code-tree__action-btn code-tree__action-btn--danger"
                      disabled={actionBusy}
                      onClick={() => void confirmTrash(node.path)}
                    >
                      Move to Trash
                    </button>
                    <button
                      type="button"
                      className="code-tree__action-btn"
                      onClick={() => setConfirmTrashPath(null)}
                    >
                      Cancel
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    className="code-tree__action-btn"
                    title={`Move ${node.path} to Trash`}
                    onClick={() => setConfirmTrashPath(node.path)}
                  >
                    Trash
                  </button>
                )}
              </span>
            </div>
            {expanded.has(node.path) ? renderNodes(node.children) : null}
          </li>
        ) : (
          <li key={node.path}>
            <div className="code-tree__row">
              <button
                type="button"
                className="code-tree__file"
                onClick={() => openFile(node.path)}
              >
                {node.name}
              </button>
              <span className="code-tree__actions">
                <button
                  type="button"
                  className="code-tree__action-btn"
                  title={`Rename or move ${node.path}`}
                  onClick={() => startAction({ kind: 'rename', fromPath: node.path })}
                >
                  Rename
                </button>
                {confirmTrashPath === node.path ? (
                  <>
                    <button
                      type="button"
                      className="code-tree__action-btn code-tree__action-btn--danger"
                      disabled={actionBusy}
                      onClick={() => void confirmTrash(node.path)}
                    >
                      Move to Trash
                    </button>
                    <button
                      type="button"
                      className="code-tree__action-btn"
                      onClick={() => setConfirmTrashPath(null)}
                    >
                      Cancel
                    </button>
                  </>
                ) : (
                  <button
                    type="button"
                    className="code-tree__action-btn"
                    title={`Move ${node.path} to Trash`}
                    onClick={() => setConfirmTrashPath(node.path)}
                  >
                    Trash
                  </button>
                )}
              </span>
            </div>
          </li>
        ),
      )}
    </ul>
  );

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Code</h2>
        <span className="build-view__hint">Browse, create, rename, or search &amp; replace files in a linked repository.</span>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="build-view__note">
          {notice}
        </p>
      ) : null}

      <label className="build-view__field">
        Repository
        <select
          className="build-view__select"
          value={repoId}
          onChange={(e) => {
            setRepoId(e.target.value);
            setTreeAction(null);
            setConfirmTrashPath(null);
            void loadFiles(e.target.value);
          }}
        >
          {repos.length === 0 ? <option value="">No repositories linked</option> : null}
          {repos.map((r) => (
            <option key={r.id} value={r.id}>
              {r.name}
            </option>
          ))}
        </select>
      </label>

      {repos.length === 0 ? (
        <p className="build-view__empty">Link a repository in the Repositories tab first, then browse its code here.</p>
      ) : (
        <>
          <div className="build-view__row">
            <button type="button" className="build-view__btn" onClick={() => void loadFiles(repoId, true)} disabled={loading}>
              {loading ? 'Refreshing…' : 'Refresh files'}
            </button>
            <button
              type="button"
              className="build-view__btn"
              onClick={() => startAction({ kind: 'new_file', dirPrefix: '' })}
            >
              + New file
            </button>
            <button
              type="button"
              className="build-view__btn"
              onClick={() => startAction({ kind: 'new_dir', dirPrefix: '' })}
            >
              + New folder
            </button>
            <button
              type="button"
              className="build-view__btn"
              onClick={() => setQuickOpen((v) => !v)}
              aria-pressed={quickOpen}
              title="Fuzzy file finder"
            >
              Quick open…
            </button>
            <button
              type="button"
              className="build-view__btn"
              onClick={() => setReplaceOpen((v) => !v)}
              aria-pressed={replaceOpen}
            >
              Search &amp; replace
            </button>
            {fileList?.truncated ? (
              <span className="build-view__note">Showing the first 5000 files (repository is larger).</span>
            ) : null}
            {fileList ? (
              <span className="build-view__note">
                {fileList.files.length} file{fileList.files.length === 1 ? '' : 's'} · build/dependency folders hidden
              </span>
            ) : null}
          </div>

          {treeAction !== null ? (
            <div className="build-view__panel">
              <div className="build-view__row">
                <span className="build-view__note">
                  {treeAction.kind === 'new_file'
                    ? 'New file path'
                    : treeAction.kind === 'new_dir'
                      ? 'New folder path'
                      : `Rename / move ${treeAction.fromPath} to`}
                </span>
                <input
                  className="build-view__input"
                  value={actionInput}
                  onChange={(e) => setActionInput(e.target.value)}
                  placeholder="e.g. src/utils/helper.rs"
                  aria-label="Repository relative path"
                  autoFocus
                  onKeyDown={(e) => {
                    if (e.key === 'Enter') {
                      e.preventDefault();
                      void submitTreeAction();
                    } else if (e.key === 'Escape') {
                      setTreeAction(null);
                    }
                  }}
                />
                <button
                  type="button"
                  className="build-view__btn"
                  disabled={actionBusy || actionInput.trim() === ''}
                  onClick={() => void submitTreeAction()}
                >
                  {actionBusy ? 'Working…' : treeAction.kind === 'rename' ? 'Rename' : 'Create'}
                </button>
                <button type="button" className="build-view__btn" onClick={() => setTreeAction(null)}>
                  Cancel
                </button>
              </div>
            </div>
          ) : null}

          {replaceOpen ? (
            <RepoReplacePanel
              repoId={repoId}
              onOpenHit={(path, line) => openFile(path, line)}
              onApplied={() => void loadFiles(repoId, true)}
              onClose={() => setReplaceOpen(false)}
            />
          ) : null}

          {quickOpen ? (
            <div className="build-view__panel code-quickopen">
              <input
                className="build-view__input"
                value={quickQuery}
                onChange={(e) => setQuickQuery(e.target.value)}
                placeholder="Type part of a file path…"
                aria-label="Quick open file"
                autoFocus
                onKeyDown={(e) => {
                  if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'p') {
                    e.preventDefault();
                    setQuickOpen(false);
                  } else if (e.key === 'Enter' && quickHits[0]) {
                    openFile(quickHits[0].entry.path);
                    setQuickOpen(false);
                  } else if (e.key === 'Escape') {
                    setQuickOpen(false);
                  }
                }}
              />
              {quickHits.length === 0 ? (
                <p className="build-view__empty">No files match.</p>
              ) : (
                <div>
                  {quickHits.map((hit) => (
                    <div key={hit.entry.path} className="build-view__link-row">
                      <button
                        type="button"
                        className="build-view__btn"
                        onClick={() => {
                          openFile(hit.entry.path);
                          setQuickOpen(false);
                        }}
                      >
                        {hit.entry.path}
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          ) : null}
          {loading && fileList === null ? <p className="build-view__empty">Loading files…</p> : null}
          {fileList !== null && fileList.files.length === 0 && (fileList.dirs?.length ?? 0) === 0 ? (
            <p className="build-view__empty">No files found in this repository.</p>
          ) : null}
          <nav className="code-tree" aria-label="Repository files">
            {renderNodes(tree)}
          </nav>
        </>
      )}
    </section>
  );
}
