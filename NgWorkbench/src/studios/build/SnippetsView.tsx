import { useCallback, useEffect, useMemo, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { BuildRepo, BuildSnippet, EnvNote } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { snippetMatchesFilter, validateBuildTitle } from './build-format';
import { setPendingFileContext } from './code-context';
import { parseSourceRef } from './code-snippets';
import { buildFileTabId } from './code-tree';

interface SnippetsViewProps {
  projectId: string;
}

/// Code snippets and development-environment notes (Stage D): snippets are
/// stored with language and source reference and filterable in place;
/// env notes record repeatable local setup steps. Both can optionally
/// belong to a linked repository of the same project.
export function SnippetsView({ projectId }: SnippetsViewProps) {
  const { openArtifact } = useWorkspace();
  const [snippets, setSnippets] = useState<BuildSnippet[]>([]);
  const [notes, setNotes] = useState<EnvNote[]>([]);
  const [repos, setRepos] = useState<BuildRepo[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [filter, setFilter] = useState('');

  const [snippetTitle, setSnippetTitle] = useState('');
  const [snippetLanguage, setSnippetLanguage] = useState('');
  const [snippetCode, setSnippetCode] = useState('');
  const [snippetSource, setSnippetSource] = useState('');
  const [snippetRepoId, setSnippetRepoId] = useState('');
  const [snippetError, setSnippetError] = useState<string | null>(null);
  const [creatingSnippet, setCreatingSnippet] = useState(false);

  const [noteTitle, setNoteTitle] = useState('');
  const [noteBody, setNoteBody] = useState('');
  const [noteRepoId, setNoteRepoId] = useState('');
  const [noteError, setNoteError] = useState<string | null>(null);
  const [creatingNote, setCreatingNote] = useState(false);

  const [confirmDeleteSnippetId, setConfirmDeleteSnippetId] = useState<string | null>(null);
  const [confirmDeleteNoteId, setConfirmDeleteNoteId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [loadedSnippets, loadedNotes, loadedRepos] = await Promise.all([
        command<BuildSnippet[]>('list_build_snippets', { projectId }),
        command<EnvNote[]>('list_env_notes', { projectId }),
        command<BuildRepo[]>('list_build_repos', { projectId }),
      ]);
      setSnippets(loadedSnippets);
      setNotes(loadedNotes);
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

  const visibleSnippets = useMemo(
    () => snippets.filter((s) => snippetMatchesFilter(s, filter)),
    [snippets, filter],
  );

  const repoName = (id: string | null) =>
    id ? (repos.find((r) => r.id === id)?.name ?? 'repository') : null;

  const repoOptions = (value: string, onChange: (v: string) => void, label: string) => (
    <label className="build-view__field">
      {label}
      <select className="build-view__select" value={value} onChange={(e) => onChange(e.target.value)}>
        <option value="">No repository</option>
        {repos.map((r) => (
          <option key={r.id} value={r.id}>
            {r.name}
          </option>
        ))}
      </select>
    </label>
  );

  const onCreateSnippet = async (e: React.FormEvent) => {
    e.preventDefault();
    setSnippetError(null);
    setError(null);
    const titleError = validateBuildTitle(snippetTitle, 'Snippet title');
    if (titleError) {
      setSnippetError(titleError);
      return;
    }
    if (snippetCode.trim() === '') {
      setSnippetError('Snippet code must not be empty.');
      return;
    }
    setCreatingSnippet(true);
    try {
      await command<BuildSnippet>('create_build_snippet', {
        projectId,
        repoId: snippetRepoId === '' ? null : snippetRepoId,
        title: snippetTitle.trim(),
        language: snippetLanguage.trim(),
        code: snippetCode.trim(),
        sourceRef: snippetSource.trim(),
      });
      setSnippetTitle('');
      setSnippetLanguage('');
      setSnippetCode('');
      setSnippetSource('');
      setSnippetRepoId('');
      await refresh();
    } catch (err: unknown) {
      setSnippetError(errorMessage(err));
    } finally {
      setCreatingSnippet(false);
    }
  };

  const onCreateNote = async (e: React.FormEvent) => {
    e.preventDefault();
    setNoteError(null);
    setError(null);
    const titleError = validateBuildTitle(noteTitle, 'Note title');
    if (titleError) {
      setNoteError(titleError);
      return;
    }
    setCreatingNote(true);
    try {
      await command<EnvNote>('create_env_note', {
        projectId,
        repoId: noteRepoId === '' ? null : noteRepoId,
        title: noteTitle.trim(),
        body: noteBody.trim(),
      });
      setNoteTitle('');
      setNoteBody('');
      setNoteRepoId('');
      await refresh();
    } catch (err: unknown) {
      setNoteError(errorMessage(err));
    } finally {
      setCreatingNote(false);
    }
  };

  const onDeleteSnippet = async (id: string) => {
    setError(null);
    try {
      await command<void>('delete_build_snippet', { snippetId: id });
      setConfirmDeleteSnippetId(null);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const onDeleteNote = async (id: string) => {
    setError(null);
    try {
      await command<void>('delete_env_note', { noteId: id });
      setConfirmDeleteNoteId(null);
      await refresh();
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  return (
    <section className="build-view">
      <header className="build-view__header">
        <h2 className="build-view__title">Snippets &amp; environment</h2>
        <span className="build-view__hint">Reusable code snippets and repeatable local setup notes.</span>
      </header>

      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      <form className="build-view__form" onSubmit={(e) => void onCreateSnippet(e)}>
        <h3 className="build-view__panel-title">New snippet</h3>
        <label className="build-view__field">
          Title
          <input className="build-view__input" value={snippetTitle} onChange={(e) => setSnippetTitle(e.target.value)} placeholder="Retry helper" required />
        </label>
        <label className="build-view__field">
          Language
          <input className="build-view__input" value={snippetLanguage} onChange={(e) => setSnippetLanguage(e.target.value)} placeholder="rust" />
        </label>
        <label className="build-view__field">
          Code
          <textarea className="build-view__textarea build-view__mono" value={snippetCode} onChange={(e) => setSnippetCode(e.target.value)} placeholder="Paste the snippet…" required />
        </label>
        <label className="build-view__field">
          Source reference (optional)
          <input className="build-view__input" value={snippetSource} onChange={(e) => setSnippetSource(e.target.value)} placeholder="src/retry.rs:10" />
        </label>
        {repoOptions(snippetRepoId, setSnippetRepoId, 'Repository (optional)')}
        {snippetError !== null ? (
          <p role="alert" className="error-text">
            {snippetError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creatingSnippet}>
            {creatingSnippet ? 'Storing…' : 'Store snippet'}
          </button>
        </div>
      </form>

      <label className="build-view__field">
        Filter snippets
        <input className="build-view__input" value={filter} onChange={(e) => setFilter(e.target.value)} placeholder="Search title, language, code, or source…" />
      </label>

      {loading && snippets.length === 0 ? <p className="build-view__empty">Loading snippets…</p> : null}
      {!loading && visibleSnippets.length === 0 ? (
        <p className="build-view__empty">
          {snippets.length === 0 ? 'No snippets stored yet.' : 'No snippets match the filter.'}
        </p>
      ) : null}
      {visibleSnippets.map((snippet) => (
        <section key={snippet.id} className="build-view__panel" aria-label={`Snippet ${snippet.title}`}>
          <div className="build-view__row">
            <h3 className="build-view__panel-title">{snippet.title}</h3>
            {snippet.language !== '' ? <span className="build-view__badge">{snippet.language}</span> : null}
            {repoName(snippet.repo_id) ? <span className="build-view__path">{repoName(snippet.repo_id)}</span> : null}
            {snippet.source_ref !== '' ? (
              snippet.repo_id && parseSourceRef(snippet.source_ref) ? (
                <button
                  type="button"
                  className="build-view__btn"
                  onClick={() => {
                    const parsedRef = parseSourceRef(snippet.source_ref);
                    if (!parsedRef || !snippet.repo_id) return;
                    setPendingFileContext({
                      kind: 'snippet',
                      id: snippet.id,
                      label: snippet.title,
                      path: parsedRef.path,
                    });
                    void openArtifact({
                      entity_type: 'build_file',
                      entity_id: buildFileTabId(snippet.repo_id, parsedRef.path),
                    });
                  }}
                >
                  {snippet.source_ref}
                </button>
              ) : (
                <span className="build-view__path">{snippet.source_ref}</span>
              )
            ) : null}
            <span className="build-view__path">{new Date(snippet.updated_at).toLocaleDateString()}</span>
            {confirmDeleteSnippetId === snippet.id ? (
              <>
                <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDeleteSnippet(snippet.id)}>
                  Confirm delete
                </button>
                <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteSnippetId(null)}>
                  Cancel
                </button>
              </>
            ) : (
              <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteSnippetId(snippet.id)}>
                Delete
              </button>
            )}
          </div>
          <pre className="build-view__output">{snippet.code}</pre>
        </section>
      ))}

      <form className="build-view__form" onSubmit={(e) => void onCreateNote(e)}>
        <h3 className="build-view__panel-title">New environment note</h3>
        <label className="build-view__field">
          Title
          <input className="build-view__input" value={noteTitle} onChange={(e) => setNoteTitle(e.target.value)} placeholder="Local setup" required />
        </label>
        <label className="build-view__field">
          Setup steps
          <textarea className="build-view__textarea" value={noteBody} onChange={(e) => setNoteBody(e.target.value)} placeholder={"cp .env.example .env\n…"} />
        </label>
        {repoOptions(noteRepoId, setNoteRepoId, 'Repository (optional)')}
        {noteError !== null ? (
          <p role="alert" className="error-text">
            {noteError}
          </p>
        ) : null}
        <div className="build-view__row">
          <button type="submit" className="build-view__btn" disabled={creatingNote}>
            {creatingNote ? 'Storing…' : 'Store note'}
          </button>
        </div>
      </form>

      <h3 className="build-view__section-title">Environment notes</h3>
      {!loading && notes.length === 0 ? <p className="build-view__empty">No environment notes yet.</p> : null}
      <ul className="build-view__list">
        {notes.map((note) => (
          <li key={note.id} className="build-view__repo-row">
            <div className="build-view__repo-main">
              <span className="build-view__repo-name">{note.title}</span>
              {note.body !== '' ? <span className="build-view__note">{note.body}</span> : null}
              <span className="build-view__path">
                {[repoName(note.repo_id), `updated ${new Date(note.updated_at).toLocaleDateString()}`].filter(Boolean).join(' · ')}
              </span>
            </div>
            <div className="build-view__row">
              {confirmDeleteNoteId === note.id ? (
                <>
                  <button type="button" className="build-view__btn build-view__btn--danger" onClick={() => void onDeleteNote(note.id)}>
                    Confirm delete
                  </button>
                  <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteNoteId(null)}>
                    Cancel
                  </button>
                </>
              ) : (
                <button type="button" className="build-view__btn" onClick={() => setConfirmDeleteNoteId(note.id)}>
                  Delete
                </button>
              )}
            </div>
          </li>
        ))}
      </ul>
    </section>
  );
}
