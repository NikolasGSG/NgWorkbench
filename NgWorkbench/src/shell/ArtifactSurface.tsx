import { useEffect, useState } from 'react';
import { command } from '../core-api/client';
import { errorMessage } from '../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../core-api/events';
import type { Decision, FileRef, Note, Project, RescanReport, Task } from '../core-api/types';
import { BuildFileSurface } from '../studios/build/BuildFileSurface';
import { ContainerEditor } from '../studios/create/ContainerEditor';
import { NoteEditor } from '../studios/research/NoteEditor';
import { SourceDetail } from '../studios/research/SourcesView';
import { useWorkspace } from '../workspace/context';
import type { TabRef } from '../workspace/state';

interface Loaded {
  project: Project | null;
  task: Task | null;
  note: Note | null;
  decision: Decision | null;
  tasks: Task[];
  notes: Note[];
  files: FileRef[];
}

const EMPTY: Loaded = {
  project: null,
  task: null,
  note: null,
  decision: null,
  tasks: [],
  notes: [],
  files: [],
};

function reportSummary(report: RescanReport): string {
  return `Rescan: ${report.added.length} added · ${report.changed.length} changed · ${report.missing.length} missing · ${report.unchanged} unchanged`;
}

/// Record surface for the active artifact tab (Phases 4–5): project/task
/// metadata, cross-links, and — for projects — the filesystem section
/// (scan/rescan report, import, relocate, Trash, backup queue; D-034).
/// Note/source tabs render the Research studio editors (Stage C).
export function ArtifactSurface({ tab }: { tab: TabRef }) {
  const { openArtifact, setActiveProjectId, registerTabTitle, closeTab } = useWorkspace();
  const [data, setData] = useState<Loaded>(EMPTY);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [newTaskTitle, setNewTaskTitle] = useState('');
  const [newNoteTitle, setNewNoteTitle] = useState('');
  const [newNotePath, setNewNotePath] = useState('');
  const [report, setReport] = useState<RescanReport | null>(null);
  const [fileMessage, setFileMessage] = useState<string | null>(null);
  const [importSource, setImportSource] = useState('');
  const [importDest, setImportDest] = useState('imports');
  const [relocateRoot, setRelocateRoot] = useState('');

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => {
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        let loaded = EMPTY;
        if (tab.entity_type === 'container') {
          // Container tabs render the Create studio editor; it loads its own content.
        } else if (tab.entity_type === 'project') {
          const project = await command<Project | null>('get_project', { id: tab.entity_id });
          if (project) registerTabTitle(tab, project.name);
          const [tasks, notes, files] = project
            ? await Promise.all([
                command<Task[]>('list_tasks', { projectId: tab.entity_id }),
                command<Note[]>('list_notes', { projectId: tab.entity_id }),
                command<FileRef[]>('list_files', { projectId: tab.entity_id }),
              ])
            : [[], [], []];
          loaded = { ...EMPTY, project, tasks, notes, files };
        } else if (tab.entity_type === 'task') {
          const task = await command<Task | null>('get_task', { id: tab.entity_id });
          if (task) registerTabTitle(tab, task.title);
          loaded = { ...EMPTY, task };
        } else if (tab.entity_type === 'note') {
          const note = await command<Note | null>('get_note', { id: tab.entity_id });
          if (note) registerTabTitle(tab, note.title);
          loaded = { ...EMPTY, note };
        } else if (tab.entity_type === 'decision_log') {
          const decision = await command<Decision | null>('get_decision', { id: tab.entity_id });
          if (decision) registerTabTitle(tab, decision.title);
          loaded = { ...EMPTY, decision };
        }
        if (!cancelled) {
          setData(loaded);
          setError(null);
        }
      } catch (e) {
        if (!cancelled) setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [tab.entity_type, tab.entity_id, reloadKey, registerTabTitle]);

  const openProject = (projectId: string) => {
    setActiveProjectId(projectId);
    void openArtifact({ entity_type: 'project', entity_id: projectId });
  };

  const reload = () => setReloadKey((k) => k + 1);

  if (error !== null) {
    return (
      <div className="artifact">
        <p role="alert" className="error-text">
          {error}
        </p>
      </div>
    );
  }

  if (tab.entity_type === 'container') {
    return <ContainerEditor containerId={tab.entity_id} />;
  }

  if (tab.entity_type === 'build_file') {
    return <BuildFileSurface tab={tab} />;
  }

  if (tab.entity_type === 'note') {
    return <NoteEditor noteId={tab.entity_id} />;
  }

  if (tab.entity_type === 'research_source') {
    return (
      <div className="artifact">
        <SourceDetail sourceId={tab.entity_id} />
      </div>
    );
  }

  if (tab.entity_type === 'project') {
    const p = data.project;
    if (!p) {
      return (
        <div className="artifact">
          <p>This project no longer exists.</p>
          <button type="button" onClick={() => closeTab(tab)}>
            Close tab
          </button>
        </div>
      );
    }
    return (
      <div className="artifact">
        <h2 className="studio__title">{p.name}</h2>
        <dl className="artifact__meta">
          <dt>Folder</dt>
          <dd>{p.root_path}</dd>
          {p.description !== '' ? (
            <>
              <dt>Description</dt>
              <dd>{p.description}</dd>
            </>
          ) : null}
        </dl>
        <h3>Tasks</h3>
        {data.tasks.length === 0 ? (
          <p className="studio__placeholder">No tasks yet.</p>
        ) : (
          <ul className="artifact__list">
            {data.tasks.map((t) => (
              <li key={t.id}>
                <button
                  type="button"
                  onClick={() => void openArtifact({ entity_type: 'task', entity_id: t.id })}
                >
                  {t.title}
                </button>{' '}
                <span className="artifact__hint">({t.status})</span>
              </li>
            ))}
          </ul>
        )}
        <form
          className="artifact__form"
          onSubmit={(e) => {
            e.preventDefault();
            void command<Task>('create_task', {
              projectId: p.id,
              title: newTaskTitle,
              parentTaskId: null,
              estimateMinutes: null,
            })
              .then(() => {
                setNewTaskTitle('');
                reload();
              })
              .catch((err: unknown) => setError(errorMessage(err)));
          }}
        >
          <input
            aria-label="New task title"
            value={newTaskTitle}
            onChange={(e) => setNewTaskTitle(e.target.value)}
            required
          />
          <button type="submit">Add task</button>
        </form>
        <h3>Notes</h3>
        {data.notes.length === 0 ? (
          <p className="studio__placeholder">No notes yet.</p>
        ) : (
          <ul className="artifact__list">
            {data.notes.map((n) => (
              <li key={n.id}>
                <button
                  type="button"
                  onClick={() => void openArtifact({ entity_type: 'note', entity_id: n.id })}
                >
                  {n.title}
                </button>{' '}
                <span className="artifact__hint">({n.relative_path})</span>
              </li>
            ))}
          </ul>
        )}
        <form
          className="artifact__form"
          onSubmit={(e) => {
            e.preventDefault();
            void command<Note>('create_note', {
              projectId: p.id,
              title: newNoteTitle,
              relativePath: newNotePath,
            })
              .then(() => {
                setNewNoteTitle('');
                setNewNotePath('');
                reload();
              })
              .catch((err: unknown) => setError(errorMessage(err)));
          }}
        >
          <input
            aria-label="New note title"
            value={newNoteTitle}
            onChange={(e) => setNewNoteTitle(e.target.value)}
            required
          />
          <input
            aria-label="New note relative path"
            placeholder="notes/new-note.md"
            value={newNotePath}
            onChange={(e) => setNewNotePath(e.target.value)}
            required
          />
          <button type="submit">Add note</button>
        </form>

        <h3>Files</h3>
        <div className="artifact__form">
          <button
            type="button"
            onClick={() => {
              command<RescanReport>('rescan_project', { projectId: p.id })
                .then((r) => {
                  setReport(r);
                  reload();
                })
                .catch((err: unknown) => setFileMessage(errorMessage(err)));
            }}
          >
            Rescan folder
          </button>
        </div>
        {report !== null ? (
          <>
            <p className="artifact__report">{reportSummary(report)}</p>
            {report.missing.length > 0 ? (
              <p className="error-text">Missing: {report.missing.join(', ')}</p>
            ) : null}
          </>
        ) : null}
        {fileMessage !== null ? <p className="artifact__report">{fileMessage}</p> : null}
        {data.files.length === 0 ? (
          <p className="studio__placeholder">No registered files. Rescan the folder to register them.</p>
        ) : (
          <ul className="artifact__list">
            {data.files.map((f) => (
              <li key={f.id} className="artifact__file-row">
                <span>
                  {f.relative_path}{' '}
                  <span className="artifact__hint">
                    ({f.size_bytes === null ? 'unknown size' : `${f.size_bytes} bytes`})
                  </span>
                </span>
                <button
                  type="button"
                  aria-label={`Move ${f.relative_path} to Trash`}
                  onClick={() => {
                    command<string>('trash_file', { fileRefId: f.id })
                      .then((dest) => {
                        setFileMessage(`Moved to Trash: ${dest}`);
                        reload();
                      })
                      .catch((err: unknown) => setFileMessage(errorMessage(err)));
                  }}
                >
                  Trash
                </button>
              </li>
            ))}
          </ul>
        )}
        <form
          className="artifact__form"
          onSubmit={(e) => {
            e.preventDefault();
            command<FileRef>('import_file', {
              projectId: p.id,
              sourcePath: importSource,
              destDir: importDest,
            })
              .then((f) => {
                setFileMessage(`Imported as ${f.relative_path}`);
                reload();
              })
              .catch((err: unknown) => setFileMessage(errorMessage(err)));
          }}
        >
          <input
            aria-label="Import source file path"
            placeholder="/path/to/source file"
            value={importSource}
            onChange={(e) => setImportSource(e.target.value)}
            required
          />
          <input
            aria-label="Import destination folder relative to project"
            placeholder="imports"
            value={importDest}
            onChange={(e) => setImportDest(e.target.value)}
          />
          <button type="submit">Import file</button>
        </form>
        <form
          className="artifact__form"
          onSubmit={(e) => {
            e.preventDefault();
            command<RescanReport>('relocate_project', {
              projectId: p.id,
              newRootPath: relocateRoot,
            })
              .then((r) => {
                setReport(r);
                setFileMessage(`Project folder updated to ${relocateRoot}`);
                reload();
              })
              .catch((err: unknown) => setFileMessage(errorMessage(err)));
          }}
        >
          <input
            aria-label="New project folder path after moving it"
            placeholder="New folder path after a move"
            value={relocateRoot}
            onChange={(e) => setRelocateRoot(e.target.value)}
            required
          />
          <button type="submit">Update folder location</button>
        </form>
      </div>
    );
  }

  if (tab.entity_type === 'task' && data.task) {
    const t = data.task;
    return (
      <div className="artifact">
        <h2 className="studio__title">{t.title}</h2>
        <dl className="artifact__meta">
          <dt>Status</dt>
          <dd>{t.status}</dd>
          <dt>Priority</dt>
          <dd>{t.priority}</dd>
          <dt>Estimate</dt>
          <dd>{t.estimate_minutes === null ? '—' : `${t.estimate_minutes} min`}</dd>
        </dl>
        <button type="button" onClick={() => openProject(t.project_id)}>
          Open project
        </button>
      </div>
    );
  }

  if (tab.entity_type === 'decision_log' && data.decision) {
    const d = data.decision;
    return (
      <div className="artifact">
        <h2 className="studio__title">{d.title}</h2>
        <dl className="artifact__meta">
          <dt>Decided</dt>
          <dd>{d.decided_at !== null ? new Date(d.decided_at).toLocaleDateString() : '—'}</dd>
        </dl>
        <p className="research__decision-body">{d.body}</p>
        <p className="studio__placeholder">
          Decisions are recorded in the Plan studio; Research links to them here.
        </p>
        <button type="button" onClick={() => openProject(d.project_id)}>
          Open project
        </button>
      </div>
    );
  }

  return (
    <div className="artifact">
      <p>This {tab.entity_type} no longer exists.</p>
      <button type="button" onClick={() => closeTab(tab)}>
        Close tab
      </button>
    </div>
  );
}
