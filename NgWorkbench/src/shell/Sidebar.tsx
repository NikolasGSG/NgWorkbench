import { useCallback, useEffect, useState } from 'react';
import { command } from '../core-api/client';
import { errorMessage } from '../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../core-api/events';
import type { AppInfo, BackupInfo, PortInfo, Project, SearchHit } from '../core-api/types';
import { studios } from '../studios/manifest';
import { useWorkspace } from '../workspace/context';

/// Studio navigation, project switcher, global search, integration-port
/// status, and the local backup boundary (Phases 4–5, D-032/D-034).
export function Sidebar() {
  const {
    activeStudio,
    setActiveStudio,
    activeProjectId,
    openArtifact,
    dbError,
  } = useWorkspace();
  const [version, setVersion] = useState('');
  const [projects, setProjects] = useState<Project[]>([]);
  const [deletedProjects, setDeletedProjects] = useState<Project[]>([]);
  const [listError, setListError] = useState<string | null>(null);
  const [newName, setNewName] = useState('');
  const [newRoot, setNewRoot] = useState('');
  const [searchQuery, setSearchQuery] = useState('');
  const [searchResults, setSearchResults] = useState<SearchHit[]>([]);
  const [ports, setPorts] = useState<PortInfo[]>([]);
  const [exportDest, setExportDest] = useState('');
  const [backupPath, setBackupPath] = useState('');
  const [backupMessage, setBackupMessage] = useState<string | null>(null);
  const [restoreArmed, setRestoreArmed] = useState(false);

  useEffect(() => {
    command<AppInfo>('app_info')
      .then((info) => setVersion(info.version))
      .catch(() => setVersion(''));
    command<PortInfo[]>('list_integration_ports')
      .then(setPorts)
      .catch(() => setPorts([]));
  }, []);

  const refreshLists = useCallback(() => {
    command<Project[]>('list_projects')
      .then((list) => {
        setProjects(list);
        setListError(null);
      })
      .catch((error: unknown) => setListError(errorMessage(error)));
    command<Project[]>('list_deleted_projects')
      .then(setDeletedProjects)
      .catch(() => setDeletedProjects([]));
  }, []);

  useEffect(() => {
    refreshLists();
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, refreshLists)
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, [refreshLists]);

  // Debounced global search (FTS5, rebuild-on-search in the command layer).
  useEffect(() => {
    if (searchQuery.trim().length < 2) {
      setSearchResults([]);
      return;
    }
    const timer = setTimeout(() => {
      command<SearchHit[]>('search_queries', { query: searchQuery })
        .then(setSearchResults)
        .catch(() => setSearchResults([]));
    }, 250);
    return () => clearTimeout(timer);
  }, [searchQuery]);

  const selectProject = (project: Project) => {
    // openArtifact switches the active project only after the dirty-tab guard
    // allows it, so Cancel leaves the previous project selected.
    void openArtifact({ entity_type: 'project', entity_id: project.id });
  };

  return (
    <nav className="sidebar" aria-label="Studios">
      <div className="sidebar__brand">NgWorkbench</div>
      <ul className="sidebar__nav">
        {studios.list().map((studio) => (
          <li key={studio.id}>
            <button
              type="button"
              className="sidebar__item"
              aria-current={activeStudio === studio.id ? 'page' : undefined}
              onClick={() => setActiveStudio(studio.id)}
            >
              {studio.navLabel}
            </button>
          </li>
        ))}
      </ul>

      <div className="sidebar__section">
        <h2 className="sidebar__heading">Search</h2>
        <input
          className="sidebar__search"
          aria-label="Search projects, tasks, notes, and files"
          placeholder="Search…"
          value={searchQuery}
          onChange={(e) => setSearchQuery(e.target.value)}
        />
        {searchResults.length > 0 ? (
          <ul className="sidebar__results">
            {searchResults.slice(0, 8).map((hit) => (
              <li key={`${hit.entity_type}:${hit.entity_id}`}>
                <button
                  type="button"
                  className="sidebar__result"
                  onClick={() =>
                    void openArtifact({ entity_type: hit.entity_type, entity_id: hit.entity_id })
                  }
                >
                  {hit.title} <span className="artifact__hint">({hit.entity_type})</span>
                </button>
              </li>
            ))}
          </ul>
        ) : null}
      </div>

      <div className="sidebar__section">
        <h2 className="sidebar__heading">Projects</h2>
        {listError !== null ? (
          <p role="alert" className="error-text">
            {listError}
          </p>
        ) : null}
        {dbError !== null && dbError !== listError ? (
          <p role="alert" className="error-text">
            {dbError}
          </p>
        ) : null}
        {projects.length === 0 ? (
          <p className="sidebar__hint">No projects yet.</p>
        ) : (
          <ul className="sidebar__projects">
            {projects.map((project) => (
              <li key={project.id}>
                <button
                  type="button"
                  className="sidebar__item"
                  aria-current={activeProjectId === project.id ? 'page' : undefined}
                  onClick={() => selectProject(project)}
                >
                  {project.name}
                </button>
              </li>
            ))}
          </ul>
        )}
        <form
          className="sidebar__form"
          onSubmit={(e) => {
            e.preventDefault();
            command<Project>('create_project', {
              name: newName,
              rootPath: newRoot,
              description: '',
            })
              .then((project) => {
                setNewName('');
                setNewRoot('');
                selectProject(project);
              })
              .catch((error: unknown) => setListError(errorMessage(error)));
          }}
        >
          <input
            aria-label="New project name"
            placeholder="Project name"
            value={newName}
            onChange={(e) => setNewName(e.target.value)}
            required
          />
          <input
            aria-label="New project folder path"
            placeholder="/path/to/project folder"
            value={newRoot}
            onChange={(e) => setNewRoot(e.target.value)}
            required
          />
          <button type="submit">Create project</button>
        </form>
        {deletedProjects.length > 0 ? (
          <>
            <h3 className="sidebar__heading">Deleted projects</h3>
            <ul className="sidebar__projects">
              {deletedProjects.map((project) => (
                <li key={project.id} className="sidebar__deleted-row">
                  <span>{project.name}</span>
                  <button
                    type="button"
                    onClick={() => {
                      command<void>('restore_project', { id: project.id })
                        .then(refreshLists)
                        .catch((error: unknown) => setListError(errorMessage(error)));
                    }}
                  >
                    Restore
                  </button>
                </li>
              ))}
            </ul>
          </>
        ) : null}
      </div>

      <div className="sidebar__section">
        <h2 className="sidebar__heading">Integrations</h2>
        {ports.length === 0 ? (
          <p className="sidebar__hint">No integration ports.</p>
        ) : (
          <ul className="sidebar__ports">
            {ports.map((port) => (
              <li key={port.id}>
                {port.display_name} — <span className="artifact__hint">{port.status}</span>
              </li>
            ))}
          </ul>
        )}
        <p className="sidebar__hint">Ports only; nothing connects in this milestone.</p>
      </div>

      <div className="sidebar__section">
        <h2 className="sidebar__heading">Local backup</h2>
        <form
          className="sidebar__form"
          onSubmit={(e) => {
            e.preventDefault();
            command<string>('export_cache_backup', { destination: exportDest })
              .then((dest) => setBackupMessage(`Exported encrypted backup to ${dest}`))
              .catch((error: unknown) => setBackupMessage(errorMessage(error)));
          }}
        >
          <input
            aria-label="Backup export destination path"
            placeholder="/path/to/backup-YYYYMMDD.db"
            value={exportDest}
            onChange={(e) => setExportDest(e.target.value)}
            required
          />
          <button type="submit">Export encrypted backup</button>
        </form>
        <div className="sidebar__form">
          <input
            aria-label="Backup file path to validate or restore"
            placeholder="/path/to/backup.db"
            value={backupPath}
            onChange={(e) => {
              setBackupPath(e.target.value);
              setRestoreArmed(false);
            }}
          />
          <button
            type="button"
            onClick={() => {
              command<BackupInfo>('validate_cache_backup', { path: backupPath })
                .then(
                  (info) =>
                    `Valid backup: schema v${info.schema_version}, ${info.project_count} projects, ${info.task_count} tasks, ${info.note_count} notes`,
                )
                .then(setBackupMessage)
                .catch((error: unknown) => setBackupMessage(errorMessage(error)));
            }}
          >
            Validate backup
          </button>
          <button
            type="button"
            onClick={() => {
              if (!restoreArmed) {
                setRestoreArmed(true);
                setBackupMessage('Click again to confirm restore (pending outbox ops block it).');
                return;
              }
              command<void>('restore_cache_backup', { path: backupPath })
                .then(() => {
                  setRestoreArmed(false);
                  setBackupMessage('Cache restored from backup.');
                })
                .catch((error: unknown) => setBackupMessage(errorMessage(error)));
            }}
          >
            {restoreArmed ? 'Confirm restore' : 'Restore cache from backup'}
          </button>
        </div>
        {backupMessage !== null ? <p className="sidebar__hint">{backupMessage}</p> : null}
      </div>

      <div className="sidebar__footer">{version ? `v${version}` : ''}</div>
    </nav>
  );
}
