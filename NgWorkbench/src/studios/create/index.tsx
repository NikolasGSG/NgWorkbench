import { Fragment, useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  ArtifactLink,
  ContainerInfo,
  ContainerKind,
  ContainerLibrary,
  ContainerTemplate,
  FileRef,
  Milestone,
  MoveOutcome,
  Project,
  RestoreOutcome,
  Task,
  TrashedContainerInfo,
  TrashOutcome,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { EditorDialog } from './EditorDialog';
import { ContainerSearch } from './ContainerSearch';
import { formatLibraryOpened, partitionLibrary } from './editor-library';
import {
  CONTAINER_KINDS,
  CONTAINER_KIND_LABELS,
  fileStatusLabel,
  formatBytes,
  formatMtime,
  kindHint,
  kindLabel,
  summarizeTemplateItems,
  trashStatusLabel,
  validateContainerTitle,
} from './container-format';

type CreateTab = 'containers' | 'templates' | 'transfer' | 'trash';

const TAB_LABELS: Record<CreateTab, string> = {
  containers: 'Containers',
  templates: 'Templates',
  transfer: 'Import & Export',
  trash: 'Trash',
};

const TABS: CreateTab[] = ['containers', 'templates', 'transfer', 'trash'];

type LinkTargetType = 'task' | 'milestone' | 'container' | 'project';
const LINK_TARGET_TYPES: LinkTargetType[] = ['task', 'milestone', 'container', 'project'];
const LINK_TARGET_LABELS: Record<LinkTargetType, string> = {
  task: 'Task',
  milestone: 'Milestone',
  container: 'Container',
  project: 'Project',
};

/// Create studio (Stage B): file-backed containers for documents, slides,
/// spreadsheets, and canvases, built-in templates, and an import/export view.
/// "Edit" opens the built-in plain-text editor for a container (Markdown,
/// slide outline, CSV, or canvas JSON); "Open" hands a file to the OS default
/// application. No studio-to-studio imports.
export default function CreateStudio() {
  const { activeProjectId, openArtifact } = useWorkspace();
  const [tab, setTab] = useState<CreateTab>('containers');
  const [containers, setContainers] = useState<ContainerInfo[] | null>(null);
  const [templates, setTemplates] = useState<ContainerTemplate[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  // New-container form.
  const [newKind, setNewKind] = useState<ContainerKind>('document');
  const [newTitle, setNewTitle] = useState('');
  // Templates tab.
  const [applyingId, setApplyingId] = useState<string | null>(null);
  // Import/export tab.
  const [exportDest, setExportDest] = useState('');
  const [importSource, setImportSource] = useState('');
  const [importDest, setImportDest] = useState('imports');
  // Cross-references (artifact graph) for the container row whose links are open.
  const [linksFor, setLinksFor] = useState<string | null>(null);
  const [links, setLinks] = useState<ArtifactLink[] | null>(null);
  const [linkTargets, setLinkTargets] = useState<{
    tasks: Task[];
    milestones: Milestone[];
    projects: Project[];
  } | null>(null);
  const [linkType, setLinkType] = useState<LinkTargetType>('task');
  const [linkTargetId, setLinkTargetId] = useState('');
  const [linkRelation, setLinkRelation] = useState('references');
  // Trash tab.
  const [trashed, setTrashed] = useState<TrashedContainerInfo[] | null>(null);
  // Library (Pinned / Recent groups and quick-open order, E8).
  const [library, setLibrary] = useState<ContainerLibrary | null>(null);
  // Rename dialog.
  const [renameFor, setRenameFor] = useState<ContainerInfo | null>(null);
  const [renameTitle, setRenameTitle] = useState('');
  const [renameFile, setRenameFile] = useState(false);
  // Move dialog.
  const [moveFor, setMoveFor] = useState<ContainerInfo | null>(null);
  const [moveProjects, setMoveProjects] = useState<Project[] | null>(null);
  const [moveTarget, setMoveTarget] = useState('');
  const [dialogBusy, setDialogBusy] = useState(false);
  const [dialogError, setDialogError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (activeProjectId === null) {
      setContainers(null);
      setTrashed(null);
      setLibrary(null);
      return;
    }
    setLoading(true);
    try {
      const [list, trash, lib] = await Promise.all([
        command<ContainerInfo[]>('list_containers', { projectId: activeProjectId }),
        command<TrashedContainerInfo[]>('list_trashed_containers', {
          projectId: activeProjectId,
        }),
        command<ContainerLibrary>('list_container_library', { projectId: activeProjectId }),
      ]);
      setContainers(list);
      setTrashed(trash);
      setLibrary(lib);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [activeProjectId]);

  useEffect(() => {
    setError(null);
    setNotice(null);
    setContainers(null);
    setTrashed(null);
    setLibrary(null);
    setRenameFor(null);
    setMoveFor(null);
    setDialogError(null);
    setLinksFor(null);
    setLinks(null);
    setLinkTargets(null);
    void refresh();
  }, [refresh]);

  useEffect(() => {
    command<ContainerTemplate[]>('list_container_templates')
      .then(setTemplates)
      .catch(() => setTemplates([]));
  }, []);

  // Containers and files change in other views and windows; refetch when the
  // core broadcasts a mutation (no-op outside Tauri).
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

  const submitCreate = async () => {
    if (activeProjectId === null) return;
    const invalid = validateContainerTitle(newTitle);
    if (invalid !== null) {
      setError(invalid);
      setNotice(null);
      return;
    }
    setError(null);
    setNotice(null);
    try {
      const info = await command<ContainerInfo>('create_container', {
        projectId: activeProjectId,
        kind: newKind,
        title: newTitle,
      });
      setNotice(
        `Created ${kindLabel(info.kind).toLowerCase()} “${info.title}” at ${info.relative_path}.`,
      );
      setNewTitle('');
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const openContainer = async (c: ContainerInfo) => {
    setError(null);
    setNotice(null);
    try {
      await command<void>('open_container_external', { id: c.id });
      setNotice(`Asked the system to open ${c.relative_path} with the default app.`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const removeContainer = async (c: ContainerInfo) => {
    setError(null);
    setNotice(null);
    try {
      const outcome = await command<TrashOutcome>('delete_container', { id: c.id });
      setNotice(
        outcome.notice ??
          `Moved “${c.title}” to the app Trash${outcome.trashPath !== null ? `: ${outcome.trashPath}` : ''}.`,
      );
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const togglePin = async (c: ContainerInfo, pinned: boolean) => {
    setError(null);
    setNotice(null);
    try {
      await command<void>('set_container_pinned', { id: c.id, pinned });
      setNotice(pinned ? `Pinned “${c.title}”.` : `Unpinned “${c.title}”.`);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const duplicateContainer = async (c: ContainerInfo) => {
    setError(null);
    setNotice(null);
    try {
      const copy = await command<ContainerInfo>('duplicate_container', { id: c.id });
      setNotice(`Duplicated “${c.title}” as “${copy.title}” at ${copy.relative_path}.`);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const closeRename = () => {
    setRenameFor(null);
    setDialogError(null);
  };

  const closeMove = () => {
    setMoveFor(null);
    setDialogError(null);
  };

  const openRename = (c: ContainerInfo) => {
    setError(null);
    setNotice(null);
    setDialogError(null);
    setRenameTitle(c.title);
    setRenameFile(false);
    setRenameFor(c);
  };

  const submitRename = async () => {
    if (renameFor === null) return;
    const invalid = validateContainerTitle(renameTitle);
    if (invalid !== null) {
      setDialogError(invalid);
      return;
    }
    setDialogError(null);
    setNotice(null);
    setDialogBusy(true);
    try {
      const updated = await command<ContainerInfo>('rename_container', {
        id: renameFor.id,
        title: renameTitle,
        renameFile,
      });
      setNotice(
        renameFile
          ? `Renamed to “${updated.title}” at ${updated.relative_path}.`
          : `Renamed to “${updated.title}”.`,
      );
      setRenameFor(null);
      await refresh();
    } catch (err: unknown) {
      setDialogError(errorMessage(err));
    } finally {
      setDialogBusy(false);
    }
  };

  const openMove = async (c: ContainerInfo) => {
    setError(null);
    setNotice(null);
    setDialogError(null);
    setMoveTarget('');
    setMoveProjects(null);
    setMoveFor(c);
    try {
      const projects = await command<Project[]>('list_projects');
      setMoveProjects(projects.filter((p) => p.deleted_at === null && p.id !== c.project_id));
    } catch (err: unknown) {
      setDialogError(errorMessage(err));
      setMoveProjects([]);
    }
  };

  const submitMove = async () => {
    if (moveFor === null) return;
    if (moveTarget === '') {
      setDialogError('Pick a project to move the container to.');
      return;
    }
    setDialogError(null);
    setNotice(null);
    setDialogBusy(true);
    try {
      const outcome = await command<MoveOutcome>('move_container', {
        id: moveFor.id,
        targetProjectId: moveTarget,
      });
      const destination =
        moveProjects?.find((p) => p.id === moveTarget)?.name ?? outcome.container.project_id;
      setNotice(
        outcome.notice ??
          `Moved “${outcome.container.title}” to ${destination} at ${outcome.container.relative_path}.`,
      );
      setMoveFor(null);
      await refresh();
    } catch (err: unknown) {
      setDialogError(errorMessage(err));
    } finally {
      setDialogBusy(false);
    }
  };

  const restoreContainer = async (t: TrashedContainerInfo) => {
    setError(null);
    setNotice(null);
    try {
      const outcome = await command<RestoreOutcome>('restore_container', { id: t.id });
      const missing = outcome.fileMissing
        ? ' The Trash file was missing, so the record was restored without its file.'
        : '';
      setNotice(
        `${outcome.notice ?? `Restored “${outcome.container.title}” at ${outcome.container.relative_path}.`}${missing}`,
      );
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const applyTemplate = async (template: ContainerTemplate) => {
    if (activeProjectId === null) return;
    setError(null);
    setNotice(null);
    setApplyingId(template.id);
    try {
      const created = await command<ContainerInfo[]>('apply_container_template', {
        projectId: activeProjectId,
        templateId: template.id,
      });
      setNotice(
        `Created ${created.length} container${created.length === 1 ? '' : 's'} from “${template.name}”.`,
      );
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setApplyingId(null);
    }
  };

  const exportContainer = async (c: ContainerInfo) => {
    const dest = exportDest.trim();
    if (dest === '') {
      setError('Enter a destination folder for the export.');
      setNotice(null);
      return;
    }
    setError(null);
    setNotice(null);
    try {
      const path = await command<string>('export_container', { id: c.id, destDir: dest });
      setNotice(`Exported “${c.title}” to ${path}`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const importFile = async () => {
    if (activeProjectId === null) return;
    setError(null);
    setNotice(null);
    try {
      const ref = await command<FileRef>('import_file', {
        projectId: activeProjectId,
        sourcePath: importSource,
        destDir: importDest,
      });
      setNotice(`Imported as ${ref.relative_path} (a file ref, not a container).`);
      setImportSource('');
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const loadLinkTargets = useCallback(async () => {
    if (activeProjectId === null || linkTargets !== null) return;
    try {
      const [tasks, milestones, projects] = await Promise.all([
        command<Task[]>('list_tasks', { projectId: activeProjectId }),
        command<Milestone[]>('list_milestones', { projectId: activeProjectId }),
        command<Project[]>('list_projects'),
      ]);
      setLinkTargets({ tasks, milestones, projects });
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [activeProjectId, linkTargets]);

  const loadLinks = useCallback(async (containerId: string) => {
    try {
      const [outgoing, backlinks] = await Promise.all([
        command<ArtifactLink[]>('list_outgoing', {
          sourceId: containerId,
          sourceType: 'container',
        }),
        command<ArtifactLink[]>('list_backlinks', {
          targetId: containerId,
          targetType: 'container',
        }),
      ]);
      setLinks([...outgoing, ...backlinks]);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  const toggleLinks = (c: ContainerInfo) => {
    setError(null);
    if (linksFor === c.id) {
      setLinksFor(null);
      setLinks(null);
      return;
    }
    setLinksFor(c.id);
    setLinks(null);
    setLinkTargetId('');
    void loadLinks(c.id);
    void loadLinkTargets();
  };

  const linkTargetLabel = (type: string, id: string): string => {
    if (type === 'task') {
      const hit = linkTargets?.tasks.find((t) => t.id === id);
      return hit ? `Task: ${hit.title}` : `Task ${id}`;
    }
    if (type === 'milestone') {
      const hit = linkTargets?.milestones.find((m) => m.id === id);
      return hit ? `Milestone: ${hit.name}` : `Milestone ${id}`;
    }
    if (type === 'project') {
      const hit = linkTargets?.projects.find((p) => p.id === id);
      return hit ? `Project: ${hit.name}` : `Project ${id}`;
    }
    if (type === 'container') {
      const hit = (containers ?? []).find((o) => o.id === id);
      return hit ? `Container: ${hit.title}` : `Container ${id}`;
    }
    return `${type} ${id}`;
  };

  const linkOptions = (
    type: LinkTargetType,
    c: ContainerInfo,
  ): Array<{ id: string; label: string }> => {
    if (type === 'container') {
      return (containers ?? [])
        .filter((o) => o.id !== c.id)
        .map((o) => ({ id: o.id, label: o.title }));
    }
    if (linkTargets === null) return [];
    if (type === 'task') return linkTargets.tasks.map((t) => ({ id: t.id, label: t.title }));
    if (type === 'milestone') {
      return linkTargets.milestones.map((m) => ({ id: m.id, label: m.name }));
    }
    return linkTargets.projects.map((p) => ({ id: p.id, label: p.name }));
  };

  const addLink = async (c: ContainerInfo) => {
    const relation = linkRelation.trim();
    if (linkTargetId === '') {
      setError('Pick a link target.');
      setNotice(null);
      return;
    }
    if (relation === '') {
      setError('Enter a relation label for the link.');
      setNotice(null);
      return;
    }
    setError(null);
    setNotice(null);
    try {
      await command<ArtifactLink>('create_link', {
        sourceId: c.id,
        sourceType: 'container',
        targetId: linkTargetId,
        targetType: linkType,
        relation,
      });
      setNotice('Link added.');
      setLinkTargetId('');
      await loadLinks(c.id);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const pinnedIds = new Set(
    (library?.entries ?? []).filter((entry) => entry.pinned).map((entry) => entry.container.id),
  );
  const libraryGroups = library !== null ? partitionLibrary(library.entries) : null;

  return (
    <section className="studio create-studio">
      <h1 className="studio__title">Create</h1>
      <p className="create-studio__intro">
        File-backed containers for documents, slides, spreadsheets, and canvases.
        Each container is one record plus a plain text file in the project
        folder. Use Edit to open a container in its own workspace tab: a split
        Markdown workbench with live preview and outline, a visual slide stage with
        presenter view, a keyboard-first spreadsheet with live formulas, or a
        zoomable canvas with minimap and snap. Open hands the file to your
        system&apos;s default app.
      </p>
      {activeProjectId === null ? (
        <>
          <p className="studio__placeholder">
            Select a project from the sidebar to create containers. You can still search
            containers in all projects below.
          </p>
          <ContainerSearch scopeProjectId={null} />
        </>
      ) : (
        <>
          <div className="create-studio__tabs" role="tablist" aria-label="Create studio views">
            {TABS.map((key) => (
              <button
                key={key}
                type="button"
                role="tab"
                aria-selected={tab === key}
                className={`create-studio__tab ${
                  tab === key ? 'create-studio__tab--active' : ''
                }`}
                onClick={() => {
                  setTab(key);
                  setError(null);
                }}
              >
                {TAB_LABELS[key]}
              </button>
            ))}
          </div>

          {error !== null ? (
            <p role="alert" className="error-text">
              {error}
            </p>
          ) : null}
          {notice !== null ? (
            <p role="status" className="create-studio__notice">
              {notice}
            </p>
          ) : null}

          {tab === 'containers' ? (
            <div className="create-studio__panel">
              <ContainerSearch scopeProjectId={activeProjectId} />

              <div className="create-studio__section">
                <h3 className="create-studio__section-title">New container</h3>
                <div className="create-studio__form-row">
                  <label className="create-studio__field">
                    Kind
                    <select
                      className="create-studio__select"
                      value={newKind}
                      onChange={(e) => setNewKind(e.target.value as ContainerKind)}
                    >
                      {CONTAINER_KINDS.map((kind) => (
                        <option key={kind} value={kind}>
                          {CONTAINER_KIND_LABELS[kind]}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="create-studio__field create-studio__field--grow">
                    Title
                    <input
                      className="create-studio__input"
                      value={newTitle}
                      placeholder="e.g. Project brief"
                      onChange={(e) => setNewTitle(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          void submitCreate();
                        }
                      }}
                    />
                  </label>
                  <button
                    type="button"
                    className="create-studio__btn"
                    onClick={() => void submitCreate()}
                  >
                    Create container
                  </button>
                </div>
                <p className="create-studio__hint">
                  {kindHint(newKind)} Starter content is plain text and is never
                  written over an existing file — a numbered suffix is added instead.
                </p>
              </div>

              {libraryGroups !== null ? (
                <>
                  <div className="create-studio__section">
                    <h3 className="create-studio__section-title">Pinned</h3>
                    {libraryGroups.pinned.length === 0 ? (
                      <p className="create-studio__hint">
                        Nothing pinned yet. Use Pin on a container row or in the editor.
                      </p>
                    ) : (
                      <ul className="create-studio__library-list">
                        {libraryGroups.pinned.map((entry) => (
                          <li key={entry.container.id} className="create-studio__library-item">
                            <button
                              type="button"
                              className="create-studio__link"
                              onClick={() =>
                                void openArtifact({
                                  entity_type: 'container',
                                  entity_id: entry.container.id,
                                })
                              }
                              title="Open the file in the built-in editor tab"
                            >
                              {entry.container.title}
                            </button>
                            <span className="create-studio__kind">
                              {kindLabel(entry.container.kind)}
                            </span>
                            <span className="create-studio__hint">
                              {entry.container.relative_path}
                            </span>
                            <button
                              type="button"
                              className="create-studio__btn create-studio__btn--small create-studio__btn--plain"
                              onClick={() => void togglePin(entry.container, false)}
                              title="Remove this container from Pinned"
                            >
                              Unpin
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                  <div className="create-studio__section">
                    <h3 className="create-studio__section-title">Recent</h3>
                    {libraryGroups.recent.length === 0 ? (
                      <p className="create-studio__hint">
                        Open a container and it will appear here. The last 10 opened containers
                        are shown.
                      </p>
                    ) : (
                      <ul className="create-studio__library-list">
                        {libraryGroups.recent.map((entry) => (
                          <li key={entry.container.id} className="create-studio__library-item">
                            <button
                              type="button"
                              className="create-studio__link"
                              onClick={() =>
                                void openArtifact({
                                  entity_type: 'container',
                                  entity_id: entry.container.id,
                                })
                              }
                              title="Open the file in the built-in editor tab"
                            >
                              {entry.container.title}
                            </button>
                            <span className="create-studio__kind">
                              {kindLabel(entry.container.kind)}
                            </span>
                            <span className="create-studio__hint">
                              opened {formatLibraryOpened(entry.lastOpenedAt)} · {entry.openCount}×
                            </span>
                            <button
                              type="button"
                              className="create-studio__btn create-studio__btn--small create-studio__btn--plain"
                              onClick={() => void togglePin(entry.container, true)}
                              title="Pin this container to the top of Create and quick open"
                            >
                              Pin
                            </button>
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                </>
              ) : null}

              <div className="create-studio__section">
                <h3 className="create-studio__section-title">
                  Containers{loading && containers !== null ? ' · Refreshing…' : ''}
                </h3>
                {containers === null ? (
                  <p className="create-studio__hint">
                    {loading ? 'Loading containers…' : 'No containers loaded.'}
                  </p>
                ) : containers.length === 0 ? (
                  <p className="create-studio__hint">
                    No containers in this project yet. Create one above or apply a
                    template.
                  </p>
                ) : (
                  <div className="create-studio__table-wrap">
                    <table className="create-studio__table">
                      <thead>
                        <tr>
                          <th scope="col">Title</th>
                          <th scope="col">Kind</th>
                          <th scope="col">File</th>
                          <th scope="col">Status</th>
                          <th scope="col" className="create-studio__num">
                            Size
                          </th>
                          <th scope="col">Created</th>
                          <th scope="col">File modified</th>
                          <th scope="col">Actions</th>
                        </tr>
                      </thead>
                      <tbody>
                        {containers.map((c) => (
                          <Fragment key={c.id}>
                            <tr>
                              <td className="create-studio__title-cell">{c.title}</td>
                              <td>
                                <span className="create-studio__kind">{kindLabel(c.kind)}</span>
                              </td>
                              <td className="create-studio__path">{c.relative_path}</td>
                              <td
                                className={
                                  c.exists
                                    ? 'create-studio__status'
                                    : 'create-studio__status create-studio__status--missing'
                                }
                              >
                                {fileStatusLabel(c)}
                              </td>
                              <td className="create-studio__num">
                                {c.exists ? formatBytes(c.size_bytes) : '—'}
                              </td>
                              <td>{formatMtime(c.created_at)}</td>
                              <td>{c.exists ? formatMtime(c.mtime) : '—'}</td>
                              <td className="create-studio__actions">
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  onClick={() =>
                                    void openArtifact({ entity_type: 'container', entity_id: c.id })
                                  }
                                  title={
                                    c.exists
                                      ? 'Open the file in the built-in editor tab'
                                      : 'Open the editor tab; the file is missing on disk'
                                  }
                                >
                                  Edit
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  disabled={!c.exists}
                                  onClick={() => void openContainer(c)}
                                  title="Open with the system default app"
                                >
                                  Open
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  onClick={() => toggleLinks(c)}
                                  aria-expanded={linksFor === c.id}
                                  title="Show and add cross-references for this container"
                                >
                                  {linksFor === c.id ? 'Hide links' : 'Links'}
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  aria-pressed={pinnedIds.has(c.id)}
                                  onClick={() => void togglePin(c, !pinnedIds.has(c.id))}
                                  title={
                                    pinnedIds.has(c.id)
                                      ? 'Remove this container from Pinned'
                                      : 'Pin this container to the top of Create and quick open'
                                  }
                                >
                                  {pinnedIds.has(c.id) ? 'Unpin' : 'Pin'}
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  onClick={() => void duplicateContainer(c)}
                                  title="Copy the file bytes into a new container"
                                >
                                  Duplicate
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  onClick={() => openRename(c)}
                                  title="Change the title and optionally the file name"
                                >
                                  Rename
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small"
                                  onClick={() => void openMove(c)}
                                  title="Copy the file into another project and remove it from this one"
                                >
                                  Move
                                </button>
                                <button
                                  type="button"
                                  className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
                                  onClick={() => void removeContainer(c)}
                                  title="Move the file to the app Trash and remove the container"
                                >
                                  Move to Trash
                                </button>
                              </td>
                            </tr>
                            {linksFor === c.id ? (
                              <tr className="create-studio__links-row">
                                <td colSpan={8}>
                                  <div className="create-studio__links">
                                    <strong className="create-studio__links-title">
                                      Cross-references
                                    </strong>
                                    {links === null ? (
                                      <p className="create-studio__hint">Loading links…</p>
                                    ) : links.length === 0 ? (
                                      <p className="create-studio__hint">No links yet.</p>
                                    ) : (
                                      <ul className="create-studio__link-list">
                                        {links.map((l) => {
                                          const outgoing = l.source_id === c.id;
                                          return (
                                            <li key={l.id}>
                                              {outgoing ? '→' : '←'} {l.relation}:{' '}
                                              {linkTargetLabel(
                                                outgoing ? l.target_type : l.source_type,
                                                outgoing ? l.target_id : l.source_id,
                                              )}
                                            </li>
                                          );
                                        })}
                                      </ul>
                                    )}
                                    <div className="create-studio__form-row">
                                      <label className="create-studio__field">
                                        Target kind
                                        <select
                                          className="create-studio__select"
                                          value={linkType}
                                          onChange={(e) => {
                                            setLinkType(e.target.value as LinkTargetType);
                                            setLinkTargetId('');
                                          }}
                                        >
                                          {LINK_TARGET_TYPES.map((type) => (
                                            <option key={type} value={type}>
                                              {LINK_TARGET_LABELS[type]}
                                            </option>
                                          ))}
                                        </select>
                                      </label>
                                      <label className="create-studio__field create-studio__field--grow">
                                        Target
                                        <select
                                          className="create-studio__select"
                                          value={linkTargetId}
                                          onChange={(e) => setLinkTargetId(e.target.value)}
                                        >
                                          <option value="">— select a target —</option>
                                          {linkOptions(linkType, c).map((o) => (
                                            <option key={o.id} value={o.id}>
                                              {o.label}
                                            </option>
                                          ))}
                                        </select>
                                      </label>
                                      <label className="create-studio__field">
                                        Relation
                                        <input
                                          className="create-studio__input"
                                          value={linkRelation}
                                          placeholder="references"
                                          onChange={(e) => setLinkRelation(e.target.value)}
                                        />
                                      </label>
                                      <button
                                        type="button"
                                        className="create-studio__btn create-studio__btn--small"
                                        onClick={() => void addLink(c)}
                                      >
                                        Add link
                                      </button>
                                    </div>
                                    <p className="create-studio__hint">
                                      Links live in the artifact graph and show here as outgoing
                                      (→) and incoming (←) references. Targets are this
                                      project&apos;s tasks, milestones, and other containers, plus
                                      every project.
                                    </p>
                                  </div>
                                </td>
                              </tr>
                            ) : null}
                          </Fragment>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          ) : null}

          {tab === 'templates' ? (
            <div className="create-studio__panel">
              <p className="create-studio__hint">
                Built-in templates only. Applying a template creates each item as a
                container in the active project; existing files are never
                overwritten — a numbered suffix is added instead.
              </p>
              <div className="create-studio__templates">
                {templates.map((template) => (
                  <article key={template.id} className="create-studio__template">
                    <h3 className="create-studio__template__name">{template.name}</h3>
                    <p className="create-studio__template__desc">{template.description}</p>
                    <ul className="create-studio__template__items">
                      {template.items.map((item) => (
                        <li key={`${item.kind}-${item.title}`}>
                          <span className="create-studio__kind">
                            {CONTAINER_KIND_LABELS[item.kind]}
                          </span>{' '}
                          {item.title}
                        </li>
                      ))}
                    </ul>
                    <p className="create-studio__hint">{summarizeTemplateItems(template)}</p>
                    <button
                      type="button"
                      className="create-studio__btn"
                      disabled={applyingId !== null}
                      onClick={() => void applyTemplate(template)}
                    >
                      {applyingId === template.id ? 'Applying…' : 'Apply template'}
                    </button>
                  </article>
                ))}
                {templates.length === 0 ? (
                  <p className="create-studio__hint">No templates available.</p>
                ) : null}
              </div>
            </div>
          ) : null}

          {tab === 'transfer' ? (
            <div className="create-studio__panel">
              <div className="create-studio__section">
                <h3 className="create-studio__section-title">Export a container</h3>
                <div className="create-studio__form-row">
                  <label className="create-studio__field create-studio__field--grow">
                    Destination folder on this computer
                    <input
                      className="create-studio__input"
                      value={exportDest}
                      placeholder="Absolute folder path, e.g. /Users/you/Desktop"
                      onChange={(e) => setExportDest(e.target.value)}
                    />
                  </label>
                </div>
                {containers === null || containers.length === 0 ? (
                  <p className="create-studio__hint">No containers to export yet.</p>
                ) : (
                  <div className="create-studio__table-wrap">
                    <table className="create-studio__table">
                      <thead>
                        <tr>
                          <th scope="col">Container</th>
                          <th scope="col">Kind</th>
                          <th scope="col">File</th>
                          <th scope="col">Actions</th>
                        </tr>
                      </thead>
                      <tbody>
                        {containers.map((c) => (
                          <tr key={c.id}>
                            <td className="create-studio__title-cell">{c.title}</td>
                            <td>
                              <span className="create-studio__kind">{kindLabel(c.kind)}</span>
                            </td>
                            <td className="create-studio__path">{c.relative_path}</td>
                            <td>
                              <button
                                type="button"
                                className="create-studio__btn create-studio__btn--small"
                                disabled={!c.exists || exportDest.trim() === ''}
                                onClick={() => void exportContainer(c)}
                              >
                                Export copy
                              </button>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
                <p className="create-studio__hint">
                  Export copies the file byte-for-byte into the chosen folder. The
                  project is not changed, and an existing file in the folder is never
                  overwritten — the copy gets a numbered name like “name 2.md”.
                </p>
              </div>

              <div className="create-studio__section">
                <h3 className="create-studio__section-title">Import a file into the project</h3>
                <div className="create-studio__form-row">
                  <label className="create-studio__field create-studio__field--grow">
                    Source file path on this computer
                    <input
                      className="create-studio__input"
                      value={importSource}
                      placeholder="/path/to/file"
                      onChange={(e) => setImportSource(e.target.value)}
                    />
                  </label>
                  <label className="create-studio__field">
                    Folder inside the project
                    <input
                      className="create-studio__input"
                      value={importDest}
                      placeholder="imports"
                      onChange={(e) => setImportDest(e.target.value)}
                    />
                  </label>
                  <button
                    type="button"
                    className="create-studio__btn"
                    disabled={importSource.trim() === ''}
                    onClick={() => void importFile()}
                  >
                    Import file
                  </button>
                </div>
                <p className="create-studio__hint">
                  Import copies the file into the project folder without overwriting (a
                  numbered name is used when the name exists) and registers it as a
                  file ref. It does not create a container and does not change the
                  file&apos;s format.
                </p>
              </div>

              <p className="create-studio__note">
                Format and fidelity limits: Stage B copies files exactly as they are
                — no conversion, no compression, no content loss. Starter files are
                plain Markdown, CSV text, and JSON. The built-in editors edit those
                plain-text formats only: Markdown for documents and slide outlines,
                RFC 4180 CSV for spreadsheets, and the documented node/link JSON for
                canvases. Rendered layouts, Office formats, and any other conversion
                or fidelity targets come only after owner approval (FULL-APP-PLAN §4);
                this stage offers containers, templates, import, export, built-in
                plain-text editors, and open-with-default-app.
              </p>
            </div>
          ) : null}

          {tab === 'trash' ? (
            <div className="create-studio__panel">
              <div className="create-studio__section">
                <h3 className="create-studio__section-title">Trash</h3>
                <p className="create-studio__hint">
                  Deleted containers keep their file bytes and a Trash record in the app data
                  folder. Restore returns the file to its original path, or to a numbered suffix
                  when that path is taken. The app never overwrites a file on restore. Permanent
                  removal is done in Finder.
                </p>
                {trashed === null ? (
                  <p className="create-studio__hint">
                    {loading ? 'Loading Trash…' : 'No Trash entries loaded.'}
                  </p>
                ) : trashed.length === 0 ? (
                  <p className="create-studio__hint">No deleted containers in this project.</p>
                ) : (
                  <div className="create-studio__table-wrap">
                    <table className="create-studio__table">
                      <thead>
                        <tr>
                          <th scope="col">Title</th>
                          <th scope="col">Kind</th>
                          <th scope="col">Original file</th>
                          <th scope="col">Status</th>
                          <th scope="col">Trashed</th>
                          <th scope="col">Actions</th>
                        </tr>
                      </thead>
                      <tbody>
                        {trashed.map((t) => (
                          <tr key={t.id}>
                            <td className="create-studio__title-cell">{t.title}</td>
                            <td>
                              <span className="create-studio__kind">{kindLabel(t.kind)}</span>
                            </td>
                            <td className="create-studio__path">
                              {t.originalRelativePath ?? '—'}
                            </td>
                            <td>{trashStatusLabel(t)}</td>
                            <td>{formatMtime(t.trashedAt ?? t.deletedAt)}</td>
                            <td className="create-studio__actions">
                              <button
                                type="button"
                                className="create-studio__btn create-studio__btn--small"
                                disabled={!t.canRestore}
                                title={t.reason ?? 'Restore the file and the container'}
                                onClick={() => void restoreContainer(t)}
                              >
                                Restore
                              </button>
                            </td>
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </div>
            </div>
          ) : null}

          {renameFor !== null ? (
            <EditorDialog
              title={`Rename “${renameFor.title}”`}
              onClose={closeRename}
              busy={dialogBusy}
            >
              {dialogError !== null ? (
                <p role="alert" className="error-text">
                  {dialogError}
                </p>
              ) : null}
              <div className="create-studio__form-row">
                <label className="create-studio__field create-studio__field--grow">
                  Title
                  <input
                    className="create-studio__input"
                    value={renameTitle}
                    onChange={(e) => setRenameTitle(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Enter') {
                        e.preventDefault();
                        void submitRename();
                      }
                    }}
                  />
                </label>
              </div>
              <label className="create-studio__check">
                <input
                  type="checkbox"
                  checked={renameFile}
                  onChange={(e) => setRenameFile(e.target.checked)}
                />
                Also rename the file to match the new title (same folder; a numbered suffix is
                added if the name is taken)
              </label>
              <div className="create-studio__form-row">
                <button
                  type="button"
                  className="create-studio__btn"
                  disabled={dialogBusy}
                  onClick={() => void submitRename()}
                >
                  {dialogBusy ? 'Renaming…' : 'Rename'}
                </button>
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--plain"
                  disabled={dialogBusy}
                  onClick={closeRename}
                >
                  Cancel
                </button>
              </div>
            </EditorDialog>
          ) : null}

          {moveFor !== null ? (
            <EditorDialog
              title={`Move “${moveFor.title}”`}
              onClose={closeMove}
              busy={dialogBusy}
            >
              {dialogError !== null ? (
                <p role="alert" className="error-text">
                  {dialogError}
                </p>
              ) : null}
              <p className="create-studio__hint">
                Move copies the file into the other project, updates the container, and then
                removes the old file. If the old file cannot be removed, both copies stay and a
                notice shows the leftover path. Links, history, and drafts stay with the
                container.
              </p>
              {moveProjects === null ? (
                <p className="create-studio__hint">Loading projects…</p>
              ) : moveProjects.length === 0 ? (
                <p className="create-studio__hint">
                  No other projects are available. Create another project first.
                </p>
              ) : (
                <label className="create-studio__field">
                  Target project
                  <select
                    className="create-studio__select"
                    value={moveTarget}
                    onChange={(e) => setMoveTarget(e.target.value)}
                  >
                    <option value="">— select a project —</option>
                    {moveProjects.map((p) => (
                      <option key={p.id} value={p.id}>
                        {p.name}
                      </option>
                    ))}
                  </select>
                </label>
              )}
              <div className="create-studio__form-row">
                <button
                  type="button"
                  className="create-studio__btn"
                  disabled={dialogBusy || moveTarget === ''}
                  onClick={() => void submitMove()}
                >
                  {dialogBusy ? 'Moving…' : 'Move'}
                </button>
                <button
                  type="button"
                  className="create-studio__btn create-studio__btn--plain"
                  disabled={dialogBusy}
                  onClick={closeMove}
                >
                  Cancel
                </button>
              </div>
            </EditorDialog>
          ) : null}
        </>
      )}
    </section>
  );
}
