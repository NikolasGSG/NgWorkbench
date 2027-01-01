import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  DeletedResearch,
  FolderImportReport,
  Note,
  NoteInfo,
  NoteTemplate,
  ResearchSavedView,
  Tag,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import {
  dedupeTagNames,
  EMPTY_NOTES_FILTER,
  fileStatus,
  formatBytes,
  formatDateTime,
  parseNotesFilter,
  slugify,
  validateTagName,
  validateTitle,
  type NotesViewFilter,
} from './research-format';

/// Notes library for the active project (Stage C R1): create (file + row),
/// list with on-disk file facts, rename, open externally, delete to Trash.
export function NotesView({ projectId }: { projectId: string }) {
  const { openArtifact } = useWorkspace();
  const [notes, setNotes] = useState<NoteInfo[]>([]);
  const [templates, setTemplates] = useState<NoteTemplate[]>([]);
  const [projectTags, setProjectTags] = useState<Tag[]>([]);
  const [deletedNotes, setDeletedNotes] = useState<Note[]>([]);
  const [savedViews, setSavedViews] = useState<ResearchSavedView[]>([]);
  const [filter, setFilter] = useState<NotesViewFilter>(EMPTY_NOTES_FILTER);
  const [saveViewName, setSaveViewName] = useState('');
  const [selectedBulk, setSelectedBulk] = useState<string[]>([]);
  const [bulkTag, setBulkTag] = useState('');
  const [bulkDeleteArmed, setBulkDeleteArmed] = useState(false);
  const [importSourceDir, setImportSourceDir] = useState('');
  const [importDestFolder, setImportDestFolder] = useState('notes');
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  const [newTitle, setNewTitle] = useState('');
  const [newTemplate, setNewTemplate] = useState('none');
  const [editingId, setEditingId] = useState<string | null>(null);
  const [editTitle, setEditTitle] = useState('');
  const [editRenameFile, setEditRenameFile] = useState(false);
  const [armedDeleteId, setArmedDeleteId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    try {
      const [loaded, tmpls, tags, deleted, views] = await Promise.all([
        command<NoteInfo[]>('list_note_infos', { projectId }),
        command<NoteTemplate[]>('list_note_templates'),
        command<Tag[]>('list_project_tags', { projectId }),
        command<DeletedResearch>('list_deleted_research', { projectId }),
        command<ResearchSavedView[]>('list_research_saved_views', { projectId, kind: 'notes' }),
      ]);
      setNotes(loaded);
      setTemplates(tmpls);
      setProjectTags(tags);
      setDeletedNotes(deleted.notes);
      setSavedViews(views);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const visible = notes.filter((n) => {
    if (filter.tagId !== '' && !n.tags.some((t) => t.id === filter.tagId)) return false;
    const needle = filter.text.trim().toLowerCase();
    if (needle === '') return true;
    return `${n.title} ${n.relative_path}`.toLowerCase().includes(needle);
  });

  const createNote = (e: React.FormEvent) => {
    e.preventDefault();
    const problem = validateTitle(newTitle);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setError(null);
    void command<NoteInfo>('create_research_note', {
      projectId,
      title: newTitle.trim(),
      templateId: newTemplate === 'none' ? null : newTemplate,
    })
      .then((created) => {
        setNewTitle('');
        setNotice(`Created ${created.relative_path}`);
        setReloadKey((k) => k + 1);
        void openArtifact({ entity_type: 'note', entity_id: created.id });
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const saveRename = (note: NoteInfo) => {
    const problem = validateTitle(editTitle);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setError(null);
    void command<NoteInfo>('update_note_title', { id: note.id, title: editTitle.trim() })
      .then(async (updated) => {
        if (editRenameFile && slugify(updated.title) !== '') {
          const renamed = await command<NoteInfo>('rename_note_file', { id: note.id });
          setNotice(`Renamed file to ${renamed.relative_path}`);
        } else {
          setNotice(`Renamed note to ${updated.title}`);
        }
        setEditingId(null);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const deleteNote = (note: NoteInfo) => {
    setError(null);
    void command<string | null>('delete_note', { id: note.id })
      .then((dest) => {
        setArmedDeleteId(null);
        setNotice(
          dest !== null
            ? `Moved ${note.relative_path} to Trash (${dest}).`
            : `Deleted note ${note.title}; its file was already missing.`,
        );
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const toggleBulk = (id: string) =>
    setSelectedBulk((current) =>
      current.includes(id) ? current.filter((x) => x !== id) : [...current, id],
    );

  const applyBulkTag = () => {
    const name = bulkTag.trim();
    const problem = validateTagName(name);
    if (problem !== null) {
      setError(problem);
      return;
    }
    const targets = notes.filter((n) => selectedBulk.includes(n.id));
    void Promise.all(
      targets.map((note) =>
        command('set_entity_tags', {
          entityType: 'note',
          entityId: note.id,
          tags: dedupeTagNames([...note.tags.map((t) => t.name), name]),
        }),
      ),
    )
      .then(() => {
        setNotice(`Tagged ${targets.length} note(s) with ${name}.`);
        setBulkTag('');
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const applyBulkDelete = () => {
    void Promise.all(selectedBulk.map((id) => command('delete_note', { id })))
      .then(() => {
        setNotice(`Deleted ${selectedBulk.length} note(s) to Trash.`);
        setSelectedBulk([]);
        setBulkDeleteArmed(false);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const importFromFolder = () => {
    setError(null);
    void command<FolderImportReport>('import_notes_from_folder', {
      projectId,
      sourceDir: importSourceDir.trim(),
      destFolder: importDestFolder.trim() === '' ? 'notes' : importDestFolder.trim(),
    })
      .then((report) => {
        setNotice(
          `Folder import: ${report.imported} imported, ${report.skipped_existing} already existed, ${report.skipped_invalid} invalid or too large skipped.`,
        );
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  const saveCurrentView = () => {
    const name = saveViewName.trim();
    if (name === '') return;
    void command<ResearchSavedView>('create_research_saved_view', {
      projectId,
      kind: 'notes',
      name,
      filterJson: JSON.stringify(filter),
    })
      .then(() => {
        setSaveViewName('');
        setNotice(`Saved view ${name}.`);
        setReloadKey((k) => k + 1);
      })
      .catch((err: unknown) => setError(errorMessage(err)));
  };

  return (
    <section className="research__view" aria-label="Notes">
      <form className="research__form" onSubmit={createNote}>
        <label>
          New note title
          <input
            aria-label="New note title"
            value={newTitle}
            onChange={(e) => setNewTitle(e.target.value)}
            placeholder="Research question…"
          />
        </label>
        <label>
          Template
          <select
            aria-label="Note template"
            value={newTemplate}
            onChange={(e) => setNewTemplate(e.target.value)}
          >
            <option value="none">None (plain)</option>
            {templates.map((t) => (
              <option key={t.id} value={t.id}>
                {t.label}
              </option>
            ))}
          </select>
        </label>
        <button type="submit" disabled={newTitle.trim() === ''}>
          Create note
        </button>
        {newTemplate !== 'none' ? (
          <span className="research__hint">
            {templates.find((t) => t.id === newTemplate)?.description ?? ''}
          </span>
        ) : null}
      </form>

      <div className="research__filterbar">
        <label>
          Import folder
          <input
            aria-label="Folder to import Markdown notes from"
            value={importSourceDir}
            onChange={(e) => setImportSourceDir(e.target.value)}
            placeholder="/path/to/markdown folder"
          />
        </label>
        <label>
          Into project folder
          <input
            aria-label="Project folder to import notes into"
            value={importDestFolder}
            onChange={(e) => setImportDestFolder(e.target.value)}
          />
        </label>
        <button type="button" disabled={importSourceDir.trim() === ''} onClick={importFromFolder}>
          Import Markdown folder
        </button>
        <span className="research__hint">Existing files are never overwritten.</span>
      </div>

      <div className="research__filterbar">
        <label>
          Filter notes by text
          <input
            aria-label="Filter notes by text"
            value={filter.text}
            onChange={(e) => setFilter({ ...filter, text: e.target.value })}
            placeholder="title or path…"
          />
        </label>
        {projectTags.length > 0 ? (
          <label>
            Filter by tag
            <select
              aria-label="Filter notes by tag"
              value={filter.tagId}
              onChange={(e) => setFilter({ ...filter, tagId: e.target.value })}
            >
              <option value="">All tags</option>
              {projectTags.map((tag) => (
                <option key={tag.id} value={tag.id}>
                  {tag.name}
                </option>
              ))}
            </select>
          </label>
        ) : null}
      </div>

      <div className="research__savedviews">
        <span className="research__hint">Saved views:</span>{' '}
        {savedViews.map((view) => (
          <span key={view.id} className="research__savedview-chip">
            <button type="button" onClick={() => setFilter(parseNotesFilter(view.filter_json))}>
              {view.name}
            </button>{' '}
            <button
              type="button"
              aria-label={`Delete saved view ${view.name}`}
              onClick={() =>
                void command<void>('delete_research_saved_view', { id: view.id }).then(() =>
                  setReloadKey((k) => k + 1),
                )
              }
            >
              ×
            </button>
          </span>
        ))}
        <input
          aria-label="Saved view name"
          value={saveViewName}
          onChange={(e) => setSaveViewName(e.target.value)}
          placeholder="View name"
        />
        <button type="button" onClick={saveCurrentView} disabled={saveViewName.trim() === ''}>
          Save current filter
        </button>
      </div>

      {selectedBulk.length > 0 ? (
        <div className="research__bulkbar" role="status">
          <span>{selectedBulk.length} selected</span>{' '}
          <input
            aria-label="Tag to add to selected notes"
            value={bulkTag}
            onChange={(e) => setBulkTag(e.target.value)}
            placeholder="tag name"
          />{' '}
          <button type="button" disabled={bulkTag.trim() === ''} onClick={applyBulkTag}>
            Add tag to selected
          </button>{' '}
          {bulkDeleteArmed ? (
            <>
              <button type="button" className="research__btn-danger" onClick={applyBulkDelete}>
                Confirm delete selected
              </button>
              <button type="button" onClick={() => setBulkDeleteArmed(false)}>
                Keep
              </button>
            </>
          ) : (
            <button type="button" onClick={() => setBulkDeleteArmed(true)}>
              Delete selected
            </button>
          )}
        </div>
      ) : null}

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="research__notice">
          {notice}
        </p>
      ) : null}

      {loading ? (
        <p role="status" className="studio__placeholder">
          Loading notes…
        </p>
      ) : visible.length === 0 ? (
        <p className="studio__placeholder">
          {notes.length === 0 ? 'No notes yet. Create the first one above.' : 'No notes match the current filter.'}
        </p>
      ) : (
        <div className="research__table-wrap">
          <table className="research__table">
            <thead>
              <tr>
                <th scope="col">
                  <span className="research__hint">Select</span>
                </th>
                <th scope="col">Title</th>
                <th scope="col">File</th>
                <th scope="col">Status</th>
                <th scope="col">Size</th>
                <th scope="col">Modified</th>
                <th scope="col">Tags</th>
                <th scope="col">Actions</th>
              </tr>
            </thead>
            <tbody>
              {visible.map((note) => {
                const status = fileStatus(note);
                const isEditing = editingId === note.id;
                return (
                  <tr key={note.id}>
                    <td>
                      <input
                        type="checkbox"
                        aria-label={`Select ${note.title} for bulk actions`}
                        checked={selectedBulk.includes(note.id)}
                        onChange={() => toggleBulk(note.id)}
                      />
                    </td>
                    <td>
                      {isEditing ? (
                        <span className="research__rename">
                          <input
                            aria-label={`Rename ${note.title}`}
                            value={editTitle}
                            onChange={(e) => setEditTitle(e.target.value)}
                          />
                          <label>
                            <input
                              type="checkbox"
                              checked={editRenameFile}
                              onChange={(e) => setEditRenameFile(e.target.checked)}
                            />{' '}
                            Rename file too
                          </label>
                          <button type="button" onClick={() => saveRename(note)}>
                            Save name
                          </button>
                          <button type="button" onClick={() => setEditingId(null)}>
                            Cancel
                          </button>
                        </span>
                      ) : (
                        <button
                          type="button"
                          className="research__title-btn"
                          onClick={() => void openArtifact({ entity_type: 'note', entity_id: note.id })}
                        >
                          {note.title}
                        </button>
                      )}
                    </td>
                    <td className="research__path">{note.relative_path}</td>
                    <td>
                      <span className={status === 'Missing' ? 'research__status--missing' : 'research__status'}>
                        {status === 'Missing' ? '⚠ Missing' : status}
                      </span>
                    </td>
                    <td>{formatBytes(note.size_bytes)}</td>
                    <td>{formatDateTime(note.mtime)}</td>
                    <td>
                      {note.tags.length === 0 ? '—' : note.tags.map((t) => t.name).join(', ')}
                    </td>
                    <td>
                      <span className="research__actions">
                        <button
                          type="button"
                          onClick={() => void openArtifact({ entity_type: 'note', entity_id: note.id })}
                        >
                          Open
                        </button>
                        <button
                          type="button"
                          onClick={() => {
                            setEditingId(note.id);
                            setEditTitle(note.title);
                            setEditRenameFile(false);
                          }}
                        >
                          Rename
                        </button>
                        <button
                          type="button"
                          aria-label={`Open ${note.title} in default app`}
                          onClick={() =>
                            void command<void>('open_note_external', { id: note.id }).catch(
                              (err: unknown) => setError(errorMessage(err)),
                            )
                          }
                        >
                          Default app
                        </button>
                        {armedDeleteId === note.id ? (
                          <>
                            <button type="button" className="research__btn-danger" onClick={() => deleteNote(note)}>
                              Confirm delete
                            </button>
                            <button type="button" onClick={() => setArmedDeleteId(null)}>
                              Keep
                            </button>
                          </>
                        ) : (
                          <button type="button" onClick={() => setArmedDeleteId(note.id)}>
                            Delete
                          </button>
                        )}
                      </span>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>
      )}

      {deletedNotes.length > 0 ? (
        <section aria-label="Deleted notes">
          <h3 className="research__section-title">Deleted notes</h3>
          <p className="research__hint">
            Restoring brings the record back; if its file was moved to Trash, open the note and use
            Create file to recreate it.
          </p>
          <ul className="research__check-list">
            {deletedNotes.map((note) => (
              <li key={note.id}>
                {note.title} — {note.relative_path}{' '}
                <button
                  type="button"
                  onClick={() =>
                    void command<NoteInfo>('restore_research_note', { id: note.id })
                      .then(() => {
                        setNotice(`Restored note ${note.title}.`);
                        setReloadKey((k) => k + 1);
                      })
                      .catch((err: unknown) => setError(errorMessage(err)))
                  }
                >
                  Restore
                </button>
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </section>
  );
}
