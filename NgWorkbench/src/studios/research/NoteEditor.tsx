import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { NoteContent, NoteDraft } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import type { SaveResult } from '../../workspace/close-guard';
import type { TabRef } from '../../workspace/state';
import { HistoryPanel } from './HistoryPanel';
import { LinksPanel } from './LinksPanel';
import { PinButton } from './PinButton';
import { MarkdownPreview } from './MarkdownPreview';
import {
  extractHeadings,
  findMatches,
  lineStartOffset,
  replaceAllMatches,
  replaceMatch,
  toggleTaskLine,
  type TextMatchRef,
} from './note-markdown';
import { consumePendingLine } from './pending-location';
import {
  caretLineCol,
  countWords,
  formatBytes,
  formatTime,
  utf8ByteLength,
} from './research-format';
import { TagsEditor } from './TagsEditor';

interface BaseState {
  mtime: number | null;
  size: number | null;
}

/// Markdown note editor for a note tab (Stage C R2): source editing with the
/// shared dirty-tab guard, mtime+size conflict-safe saves, per-window draft
/// autosave/recovery (R6), and explicit create-file for missing files.
/// A missing file is never silently recreated by Save.
export function NoteEditor({ noteId }: { noteId: string }) {
  const { label, registerTabTitle, registerEditorGuard, closeTab, pendingGuard, openArtifact } =
    useWorkspace();
  const tabRef: TabRef = useMemo(
    () => ({ entity_type: 'note', entity_id: noteId }),
    [noteId],
  );

  const [doc, setDoc] = useState<NoteContent | null>(null);
  const [text, setText] = useState('');
  const [savedText, setSavedText] = useState('');
  const [base, setBase] = useState<BaseState>({ mtime: null, size: null });
  const [loading, setLoading] = useState(true);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [savedAtLabel, setSavedAtLabel] = useState<string | null>(null);
  const [caret, setCaret] = useState(0);
  const [drafts, setDrafts] = useState<NoteDraft[]>([]);
  const [draftNotice, setDraftNotice] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [saving, setSaving] = useState(false);
  const [mode, setMode] = useState<'source' | 'split' | 'preview'>('source');
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState('');
  const [replaceText, setReplaceText] = useState('');
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [pendingJump, setPendingJump] = useState<number | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const findInputRef = useRef<HTMLInputElement | null>(null);

  const textRef = useRef('');
  const savedTextRef = useRef('');
  const baseRef = useRef<BaseState>({ mtime: null, size: null });
  const docRef = useRef<NoteContent | null>(null);
  useEffect(() => {
    textRef.current = text;
  }, [text]);
  useEffect(() => {
    savedTextRef.current = savedText;
  }, [savedText]);
  useEffect(() => {
    baseRef.current = base;
  }, [base]);
  useEffect(() => {
    docRef.current = doc;
  }, [doc]);

  const dirty = text !== savedText;

  const load = useCallback(async () => {
    setLoading(true);
    setLoadError(null);
    try {
      const loaded = await command<NoteContent>('read_note_content', { id: noteId });
      setDoc(loaded);
      setText(loaded.content);
      setSavedText(loaded.content);
      setBase({ mtime: loaded.mtime, size: loaded.size_bytes });
      setSavedAtLabel(null);
      setError(null);
      setPendingJump(consumePendingLine(noteId));
      registerTabTitle(tabRef, loaded.title);
      void command<void>('record_research_opened', { entityType: 'note', entityId: noteId }).catch(
        () => undefined,
      );
      try {
        const found = await command<NoteDraft[]>('list_note_drafts', { noteId });
        setDrafts(found.filter((d) => d.content !== loaded.content));
      } catch {
        setDrafts([]);
      }
    } catch (e) {
      setDoc(null);
      setLoadError(errorMessage(e));
      setDrafts([]);
    } finally {
      setLoading(false);
    }
  }, [noteId, tabRef, registerTabTitle]);

  useEffect(() => {
    void load();
  }, [load, reloadKey]);

  const scrollToLine = useCallback((line: number) => {
    const el = textareaRef.current;
    if (el === null) return;
    const parsed = Number.parseFloat(window.getComputedStyle(el).lineHeight);
    const lineHeight = Number.isFinite(parsed) && parsed > 0 ? parsed : 21;
    el.scrollTop = Math.max(0, (line - 1) * lineHeight - el.clientHeight / 3);
  }, []);

  const jumpToOffset = useCallback(
    (start: number, end: number, line: number) => {
      const el = textareaRef.current;
      if (el === null) return;
      el.focus();
      el.setSelectionRange(start, end);
      setCaret(end);
      scrollToLine(line);
    },
    [scrollToLine],
  );

  const jumpToLine = useCallback(
    (line: number) => {
      const current = textRef.current;
      const start = lineStartOffset(current, line);
      const newline = current.indexOf('\n', start);
      const end = newline === -1 ? current.length : newline;
      jumpToOffset(start, end, line);
    },
    [jumpToOffset],
  );

  // Pending search jump (consumed on load).
  useEffect(() => {
    if (doc === null || pendingJump === null) return;
    const line = pendingJump;
    setPendingJump(null);
    // The textarea renders with this commit; jump on the next frame.
    requestAnimationFrame(() => {
      jumpToLine(line);
      setNotice(`Found at line ${line} (from search).`);
    });
  }, [doc, pendingJump, jumpToLine]);

  const headings = useMemo(() => extractHeadings(text), [text]);
  const matches: TextMatchRef[] = useMemo(
    () => (findOpen ? findMatches(text, findQuery, caseSensitive) : []),
    [findOpen, text, findQuery, caseSensitive],
  );

  const jumpToMatch = useCallback(
    (match: TextMatchRef) => jumpToOffset(match.start, match.end, match.line),
    [jumpToOffset],
  );

  const findNext = useCallback(
    (direction: 1 | -1) => {
      if (matches.length === 0) return;
      const at = caret;
      let target: TextMatchRef | undefined;
      if (direction === 1) {
        target = matches.find((m) => m.start >= at) ?? matches[0];
      } else {
        target = [...matches].reverse().find((m) => m.start < at) ?? matches[matches.length - 1];
      }
      jumpToMatch(target);
    },
    [matches, caret, jumpToMatch],
  );

  const replaceOne = () => {
    const target = matches.find((m) => m.start >= caret) ?? matches[0];
    if (target === undefined) return;
    const next = replaceMatch(textRef.current, target, replaceText);
    setText(next);
    setNotice(`Replaced 1 occurrence.`);
    requestAnimationFrame(() => {
      const el = textareaRef.current;
      if (el !== null) {
        const at = target.start + replaceText.length;
        el.focus();
        el.setSelectionRange(at, at);
        setCaret(at);
      }
    });
  };

  const replaceAll = () => {
    const result = replaceAllMatches(textRef.current, findQuery, caseSensitive, replaceText);
    if (result.count === 0) return;
    setText(result.text);
    setNotice(`Replaced ${result.count} occurrence${result.count === 1 ? '' : 's'}.`);
  };

  const toggleTaskInPreview = (line: number) => {
    const next = toggleTaskLine(textRef.current, line);
    if (next !== null) {
      setText(next);
      setNotice('Task updated (unsaved).');
    }
  };

  // Another window saved this note: reload if the user has no unsaved text;
  // otherwise leave their text alone (their next save will conflict safely).
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => {
      if (!dirty && doc !== null) setReloadKey((k) => k + 1);
    })
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, [dirty, doc]);

  const discardDraft = useCallback(
    async (windowLabel: string) => {
      try {
        await command<void>('discard_note_draft', { noteId, windowLabel });
      } catch {
        // Draft cleanup failure is non-fatal; a stale draft banner may reappear.
      }
      setDrafts((current) => current.filter((d) => d.window_label !== windowLabel));
    },
    [noteId],
  );

  const save = useCallback(async (): Promise<SaveResult> => {
    const current = textRef.current;
    const sentBase = baseRef.current;
    setSaving(true);
    setError(null);
    try {
      const saved = await command<NoteContent>('save_note_content', {
        id: noteId,
        content: current,
        expectedMtime: sentBase.mtime,
        expectedSize: sentBase.size,
      });
      setDoc(saved);
      setSavedText(saved.content);
      setBase({ mtime: saved.mtime, size: saved.size_bytes });
      setSavedAtLabel(formatTime(Date.now()));
      setNotice('All changes saved.');
      // Keep anything typed while the save was in flight as unsaved changes.
      if (textRef.current === current) setText(saved.content);
      void discardDraft(label);
      return { ok: true };
    } catch (e) {
      const message = errorMessage(e);
      setError(message);
      setNotice(null);
      return { ok: false, error: message };
    } finally {
      setSaving(false);
    }
  }, [noteId, label, discardDraft]);

  const doDiscard = useCallback(() => {
    setText(savedTextRef.current);
    setError(null);
    setNotice(null);
    void discardDraft(label);
  }, [label, discardDraft]);

  useEffect(() => {
    if (doc === null) return;
    return registerEditorGuard(tabRef, {
      isDirty: () => textRef.current !== savedTextRef.current,
      save,
      discard: doDiscard,
    });
  }, [doc, tabRef, registerEditorGuard, save, doDiscard]);

  // Cmd/Ctrl+S saves (never bypasses an open guard dialog).
  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey) return;
      if (event.key.toLowerCase() !== 's') return;
      event.preventDefault();
      if (pendingGuard !== null || docRef.current === null) return;
      if (textRef.current === savedTextRef.current) return;
      void save();
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [pendingGuard, save]);

  // Browser-level guard while dirty (shell guard covers tab/studio switches).
  useEffect(() => {
    if (!dirty) return;
    const handler = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = '';
    };
    window.addEventListener('beforeunload', handler);
    return () => window.removeEventListener('beforeunload', handler);
  }, [dirty]);

  // Draft autosave: debounce after edits; drafts never touch the note file.
  useEffect(() => {
    if (doc === null || !dirty) return;
    const timer = setTimeout(() => {
      command<NoteDraft>('save_note_draft', {
        noteId,
        windowLabel: label,
        content: textRef.current,
        baseMtime: baseRef.current.mtime,
        baseSize: baseRef.current.size,
      })
        .then((saved) => setDraftNotice(`Draft saved ${formatTime(saved.saved_at)}`))
        .catch((e: unknown) => setDraftNotice(`Draft could not be saved: ${errorMessage(e)}`));
    }, 1500);
    return () => clearTimeout(timer);
  }, [text, dirty, doc, noteId, label]);

  const recoverDraft = (draft: NoteDraft) => {
    setText(draft.content);
    // Keep the draft's base so a disk change since the draft was taken
    // conflicts on save instead of being silently overwritten.
    setBase({ mtime: draft.base_mtime, size: draft.base_size });
    setDrafts((current) => current.filter((d) => d.window_label !== draft.window_label));
    setNotice(
      `Recovered draft from ${draft.window_label} saved ${formatTime(draft.saved_at)}. It is unsaved until you save.`,
    );
    setError(null);
  };

  const reloadFromDisk = () => {
    if (dirty && !window.confirm('Reload from disk? Your unsaved changes will be discarded.')) {
      return;
    }
    void discardDraft(label);
    setReloadKey((k) => k + 1);
  };

  const discardChanges = () => {
    if (dirty && !window.confirm('Discard unsaved changes to this note?')) return;
    doDiscard();
  };

  const createFile = () => {
    setLoadError(null);
    void command<NoteContent>('create_note_file', { id: noteId })
      .then(() => setReloadKey((k) => k + 1))
      .catch((e: unknown) => setLoadError(errorMessage(e)));
  };

  if (loading) {
    return (
      <div className="artifact research-editor">
        <p role="status" className="studio__placeholder">
          Loading note…
        </p>
      </div>
    );
  }

  if (doc === null) {
    return (
      <div className="artifact research-editor">
        <h2 className="studio__title">Note</h2>
        {loadError !== null ? (
          <p role="alert" className="error-text">
            {loadError}
          </p>
        ) : null}
        <p className="studio__placeholder">
          This note file cannot be opened. Nothing was changed. If the file is missing, you can
          create it explicitly; otherwise open it in your default app to fix it, then try again.
        </p>
        <div className="research-editor__actions">
          <button type="button" onClick={createFile}>
            Create file
          </button>
          <button type="button" onClick={() => setReloadKey((k) => k + 1)}>
            Try again
          </button>
          <button type="button" onClick={() => closeTab(tabRef)}>
            Close tab
          </button>
        </div>
      </div>
    );
  }

  const position = caretLineCol(text, caret);

  const currentMatchIndex =
    matches.length === 0 ? -1 : Math.max(0, matches.findIndex((m) => m.start >= caret));

  return (
    <div
      className="artifact research-editor"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'f') {
          e.preventDefault();
          setFindOpen(true);
          requestAnimationFrame(() => findInputRef.current?.focus());
        }
      }}
    >
      <h2 className="studio__title">{doc.title}</h2>
      <dl className="artifact__meta">
        <dt>File</dt>
        <dd>{doc.relative_path}</dd>
        <dt>Project</dt>
        <dd>
          <button type="button" onClick={() => void openArtifact({ entity_type: 'project', entity_id: doc.project_id })}>
            Open project
          </button>
        </dd>
      </dl>

      {drafts.length > 0 ? (
        <div className="research-editor__drafts" role="status">
          <p>
            {drafts.length === 1 ? 'A draft from an unsaved session exists.' : `${drafts.length} drafts from unsaved sessions exist.`}{' '}
            Recovering loads the draft text as unsaved changes; saving still checks the file on disk.
          </p>
          <ul>
            {drafts.map((draft) => (
              <li key={draft.window_label}>
                <span>
                  {draft.window_label} · saved {formatTime(draft.saved_at)}
                </span>{' '}
                <button type="button" onClick={() => recoverDraft(draft)}>
                  Recover draft
                </button>{' '}
                <button type="button" onClick={() => void discardDraft(draft.window_label)}>
                  Discard draft
                </button>
              </li>
            ))}
          </ul>
        </div>
      ) : null}

      <div className="research-editor__actions">
        <button type="button" onClick={() => void save()} disabled={!dirty || saving}>
          {saving ? 'Saving…' : 'Save'}
        </button>
        <button type="button" onClick={discardChanges} disabled={!dirty}>
          Discard changes
        </button>
        <button type="button" onClick={reloadFromDisk}>
          Reload from disk
        </button>
        <button
          type="button"
          onClick={() =>
            void command<void>('open_note_external', { id: noteId }).catch((e: unknown) =>
              setError(errorMessage(e)),
            )
          }
        >
          Open in default app
        </button>
        <button type="button" onClick={() => closeTab(tabRef)}>
          Close tab
        </button>
        <span className="research-editor__modes" role="group" aria-label="Editor mode">
          {(['source', 'split', 'preview'] as const).map((m) => (
            <button
              key={m}
              type="button"
              aria-pressed={mode === m}
              className={mode === m ? 'research-editor__mode--active' : undefined}
              onClick={() => setMode(m)}
            >
              {m[0].toUpperCase() + m.slice(1)}
            </button>
          ))}
        </span>
        <button type="button" aria-expanded={historyOpen} onClick={() => setHistoryOpen((v) => !v)}>
          History
        </button>
        <PinButton entityType="note" entityId={noteId} projectId={doc.project_id} />
        <button
          type="button"
          aria-expanded={findOpen}
          onClick={() => {
            setFindOpen((open) => !open);
            if (!findOpen) requestAnimationFrame(() => findInputRef.current?.focus());
          }}
        >
          Find & replace
        </button>
      </div>

      {findOpen ? (
        <form
          className="research-editor__find"
          aria-label="Find and replace"
          onSubmit={(e) => {
            e.preventDefault();
            findNext(1);
          }}
        >
          <label>
            Find
            <input
              ref={findInputRef}
              aria-label="Find text"
              value={findQuery}
              onChange={(e) => setFindQuery(e.target.value)}
              placeholder="Text to find…"
            />
          </label>
          <label>
            Replace with
            <input
              aria-label="Replace text"
              value={replaceText}
              onChange={(e) => setReplaceText(e.target.value)}
            />
          </label>
          <label className="research-editor__case">
            <input
              type="checkbox"
              checked={caseSensitive}
              onChange={(e) => setCaseSensitive(e.target.checked)}
            />{' '}
            Case sensitive
          </label>
          <span role="status" className="research__hint">
            {findQuery === ''
              ? 'Type to search.'
              : matches.length === 0
                ? 'No matches.'
                : `${currentMatchIndex + 1} of ${matches.length}`}
          </span>
          <button type="button" onClick={() => findNext(-1)} disabled={matches.length === 0}>
            Previous
          </button>
          <button type="submit" disabled={matches.length === 0}>
            Next
          </button>
          <button type="button" onClick={replaceOne} disabled={matches.length === 0}>
            Replace
          </button>
          <button type="button" onClick={replaceAll} disabled={matches.length === 0}>
            Replace all
          </button>
          <button type="button" onClick={() => setFindOpen(false)}>
            Close find
          </button>
        </form>
      ) : null}

      {error !== null ? (
        <p role="alert" className="error-text">
          {error} Your text is still in the editor.
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="research-editor__notice">
          {notice}
        </p>
      ) : null}
      {draftNotice !== null && dirty ? (
        <p role="status" className="research__hint">
          {draftNotice}
        </p>
      ) : null}

      <div className="research-editor__body">
        {headings.length > 0 && mode !== 'preview' ? (
          <nav className="research-editor__outline" aria-label="Note outline">
            <h3>Outline</h3>
            <ul>
              {headings.map((heading) => (
                <li key={heading.line} style={{ marginLeft: `${(heading.level - 1) * 12}px` }}>
                  <button type="button" onClick={() => jumpToLine(heading.line)}>
                    {heading.text}
                  </button>
                </li>
              ))}
            </ul>
          </nav>
        ) : null}
        {mode !== 'preview' ? (
          <textarea
            ref={textareaRef}
            className="research-editor__source"
            aria-label="Note content (Markdown)"
            value={text}
            spellCheck
            onChange={(e) => {
              setText(e.target.value);
              setCaret(e.target.selectionStart);
              setNotice(null);
            }}
            onSelect={(e) => setCaret(e.currentTarget.selectionStart)}
            onClick={(e) => setCaret(e.currentTarget.selectionStart)}
            onKeyUp={(e) => setCaret(e.currentTarget.selectionStart)}
          />
        ) : null}
        {mode !== 'source' ? (
          <MarkdownPreview text={text} interactive={mode !== 'preview'} onToggleTask={toggleTaskInPreview} />
        ) : null}
      </div>

      <p role="status" className="research__statusbar">
        Ln {position.line}, Col {position.col} · {countWords(text)} words ·{' '}
        {formatBytes(utf8ByteLength(text))} ·{' '}
        {dirty ? '● Unsaved changes' : savedAtLabel !== null ? `Saved ${savedAtLabel}` : 'All changes saved'}
      </p>

      {historyOpen ? (
        <HistoryPanel
          noteId={noteId}
          currentText={text}
          expectedMtime={base.mtime}
          expectedSize={base.size}
          onRestored={() => setReloadKey((k) => k + 1)}
        />
      ) : null}

      <TagsEditor entityType="note" entityId={noteId} />
      <LinksPanel entityType="note" entityId={noteId} projectId={doc.project_id} />
    </div>
  );
}
