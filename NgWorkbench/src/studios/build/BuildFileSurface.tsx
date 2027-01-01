import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type {
  BuildEditorSettings,
  BuildRepo,
  BuildSnippet,
  DevCommand,
  DevCommandResult,
  GitStatus,
  RepoFileBlame,
  RepoFileContent,
  VsCodeOpenResult,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import type { TabRef } from '../../workspace/state';
import { gitBranchLabel } from './build-format';
import { indexBlameByLine } from './code-blame';
import {
  clearRepoDiagnostics,
  diagnosticsForFile,
  getRepoDiagnostics,
  subscribeRepoDiagnostics,
  type RepoDiagnosticsSnapshot,
} from './code-diagnostics';
import { extractSymbols, symbolForLine, SYMBOL_KIND_LABELS } from './code-symbols';
import { setPendingFileContext, takePendingFileContext, type FileContext } from './code-context';
import { previewKindForPath } from './code-preview';
import { languageForPath } from './code-snippets';
import { buildFileTabId, lineColAt, offsetAtLine, parseBuildFileTabId, utf8ByteLength } from './code-tree';
import { isLargeForHighlight, wordAtOffset } from './code-tokenize';
import { applyReplacements, findMatches, nextMatchIndex } from './code-find';
import { AiChatPanel } from './AiChatPanel';
import { CodeMirrorEditor, type CodeEditorHandle } from './CodeMirrorEditor';

const MAX_GUTTER_LINES = 10000;
import { DiffView } from './DiffView';
import { useRepoWatch } from './useRepoWatch';
import { PreviewPane } from './PreviewPane';
import { ReferencesPanel } from './ReferencesPanel';
import { SecondaryPane } from './SecondaryPane';

/// Editor surface for one `build_file` workspace tab (BN-2 core; highlight
/// overlay, split panes, blame/preview/AI dock arrive in later BN slices).
/// Registers the workspace dirty guard so tab close/switch/studio switch
/// ask Save/Discard/Cancel through the shell dialog, and saves through
/// `save_repo_file` with mtime+size conflict checks.
export function BuildFileSurface({ tab }: { tab: TabRef }) {
  const { registerTabTitle, registerEditorGuard, openArtifact } = useWorkspace();
  const parsed = parseBuildFileTabId(tab.entity_id);
  const repoId = parsed?.repoId ?? '';
  const path = parsed?.path ?? '';

  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [text, setText] = useState('');
  const [savedText, setSavedText] = useState('');
  const [savedMtime, setSavedMtime] = useState<number | null>(null);
  const [savedSize, setSavedSize] = useState<number | null>(null);
  const [fileName, setFileName] = useState(path.split('/').pop() ?? path);
  const [cursor, setCursor] = useState({ line: 1, col: 1 });
  const [wrap, setWrap] = useState(false);
  const [gotoLine, setGotoLine] = useState('');
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [confirmReload, setConfirmReload] = useState(false);
  const [saving, setSaving] = useState(false);
  const [cursorOffset, setCursorOffset] = useState(0);
  const [locked, setLocked] = useState(false);
  const [settings, setSettings] = useState<BuildEditorSettings>({
    word_wrap: false,
    font_size: 13,
    tab_size: 2,
    auto_close: true,
    format_on_save_command_id: null,
  });
  const [fileContext, setFileContext] = useState<FileContext | null>(null);
  const [branchText, setBranchText] = useState<string | null>(null);
  const [projectId, setProjectId] = useState<string | null>(null);
  const [showSymbols, setShowSymbols] = useState(false);
  const [snippetPickerOpen, setSnippetPickerOpen] = useState(false);
  const [snippetList, setSnippetList] = useState<BuildSnippet[]>([]);
  const [saveSnippetOpen, setSaveSnippetOpen] = useState(false);
  const [saveSnippetTitle, setSaveSnippetTitle] = useState('');
  const [cursorCount, setCursorCount] = useState(1);
  const [findOpen, setFindOpen] = useState(false);
  const [findQuery, setFindQuery] = useState('');
  const [replaceText, setReplaceText] = useState('');
  const [findCaseSensitive, setFindCaseSensitive] = useState(false);
  const [findUseRegex, setFindUseRegex] = useState(false);
  const [formatCommands, setFormatCommands] = useState<DevCommand[]>([]);
  const textRef = useRef(text);
  textRef.current = text;

  const [showDiff, setShowDiff] = useState(false);
  const [splitPath, setSplitPath] = useState<string | null>(null);
  const [splitPickerOpen, setSplitPickerOpen] = useState(false);
  const [splitFiles, setSplitFiles] = useState<import('../../core-api/types').RepoFileEntry[]>([]);
  const [showBlame, setShowBlame] = useState(false);
  const [blameLoading, setBlameLoading] = useState(false);
  const [blameData, setBlameData] = useState<RepoFileBlame | null>(null);
  const [showPreview, setShowPreview] = useState(false);
  const [refsOpen, setRefsOpen] = useState(false);
  const [refsQuery, setRefsQuery] = useState('');
  const [showProblems, setShowProblems] = useState(false);
  const [problemsAllRepo, setProblemsAllRepo] = useState(false);
  const [showAi, setShowAi] = useState(false);
  const [diagSnapshot, setDiagSnapshot] = useState<RepoDiagnosticsSnapshot | null>(() =>
    repoId ? getRepoDiagnostics(repoId) : null,
  );
  const pendingLineRef = useRef<number | null>(null);

  const editorRef = useRef<CodeEditorHandle | null>(null);

  const dirty = text !== savedText;

  const load = useCallback(async () => {
    if (parsed === null) {
      setError('This tab does not point at a repository file.');
      setLoading(false);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<RepoFileContent>('read_repo_file', {
        repoId,
        relativePath: path,
      });
      setText(loaded.content);
      setSavedText(loaded.content);
      setSavedMtime(loaded.mtime);
      setSavedSize(loaded.size_bytes);
      setFileName(loaded.name);
      registerTabTitle(tab, loaded.name);
      setCursor({ line: 1, col: 1 });
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [repoId, path, registerTabTitle]);

  useEffect(() => {
    void load();
  }, [load]);

  // BI-2: live filesystem watcher — silently reloads clean buffers when the
  // file changes on disk; surfaces a non-destructive notice when dirty.
  useRepoWatch(repoId, (ev) => {
    if (ev.git_changed && repoId !== '') {
      void command<GitStatus>('get_git_status', { repoId })
        .then((st) => setBranchText(gitBranchLabel(st)))
        .catch(() => undefined);
    }
    if (!ev.paths.includes(path)) return;
    if (dirty) {
      setNotice('This file changed on disk; press Reload from disk to adopt external changes or Save to check for conflicts.');
      return;
    }
    void command<RepoFileContent>('read_repo_file', { repoId, relativePath: path })
      .then((fresh) => {
        if (fresh.mtime !== savedMtime || fresh.size_bytes !== savedSize) {
          setText(fresh.content);
          setSavedText(fresh.content);
          setSavedMtime(fresh.mtime);
          setSavedSize(fresh.size_bytes);
          setNotice('Reloaded external disk change.');
        }
      })
      .catch(() => undefined);
  });

  // Editor settings (BN-3): loaded once; wrap initializes from storage.
  useEffect(() => {
    let cancelled = false;
    void command<BuildEditorSettings>('get_build_editor_settings')
      .then((loaded) => {
        if (cancelled) return;
        setSettings(loaded);
        setWrap(loaded.word_wrap);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, []);

  const updateSettings = async (patch: Partial<BuildEditorSettings>) => {
    const next = { ...settings, ...patch };
    try {
      const savedSettings = await command<BuildEditorSettings>('set_build_editor_settings', {
        wordWrap: next.word_wrap,
        fontSize: next.font_size,
        tabSize: next.tab_size,
        autoClose: next.auto_close,
        formatOnSaveCommandId: next.format_on_save_command_id,
      });
      setSettings(savedSettings);
      if (patch.word_wrap !== undefined) setWrap(savedSettings.word_wrap);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  // BN-4: one-shot open context (X6), repo project (snippets), branch chip.
  useEffect(() => {
    const ctx = takePendingFileContext(path);
    setFileContext(ctx);
    pendingLineRef.current = ctx?.line ?? null;
    let cancelled = false;
    void command<BuildRepo>('get_build_repo', { repoId })
      .then((repo) => {
        if (!cancelled) setProjectId(repo.project_id);
      })
      .catch(() => undefined);
    void command<GitStatus>('get_git_status', { repoId })
      .then((status) => {
        if (!cancelled) setBranchText(gitBranchLabel(status));
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [repoId, path]);

  // Format-on-save candidates (BN-6): the project's stored dev commands.
  useEffect(() => {
    if (projectId === null) return;
    let cancelled = false;
    void command<DevCommand[]>('list_dev_commands', { projectId })
      .then((loaded) => {
        if (!cancelled) setFormatCommands(loaded);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [projectId]);

  const findResult = useMemo(
    () =>
      findOpen
        ? findMatches(text, findQuery, { caseSensitive: findCaseSensitive, useRegex: findUseRegex })
        : { ok: true as const, matches: [] },
    [findOpen, text, findQuery, findCaseSensitive, findUseRegex],
  );
  const findMatchesList = findResult.ok ? findResult.matches : [];
  const findCurrentIndex = findMatchesList.length
    ? nextMatchIndex(findMatchesList, cursorOffset, 1)
    : -1;

  // X10: subscribe to diagnostics parsed from dev-command runs for this repo.
  useEffect(() => {
    setDiagSnapshot(repoId ? getRepoDiagnostics(repoId) : null);
    if (!repoId) return;
    return subscribeRepoDiagnostics(repoId, (snap) => setDiagSnapshot(snap));
  }, [repoId]);

  const large = useMemo(() => isLargeForHighlight(text), [text]);
  const previewKind = useMemo(() => previewKindForPath(path), [path]);
  const blameByLine = useMemo(
    () => (showBlame && !large && blameData ? indexBlameByLine(blameData.lines) : null),
    [showBlame, large, blameData],
  );
  const fileDiagnostics = useMemo(
    () => (diagSnapshot ? diagnosticsForFile(diagSnapshot.items, path) : []),
    [diagSnapshot, path],
  );
  const symbols = useMemo(() => (large ? [] : extractSymbols(text)), [text, large]);
  const currentSymbol = useMemo(() => symbolForLine(symbols, cursor.line), [symbols, cursor.line]);

  const jumpToLineNumber = useCallback((lineNum: number) => {
    editorRef.current?.jumpToLine(lineNum);
  }, []);

  // Jump to pending line once content finishes loading (X9 references / BN-8 diagnostics).
  useEffect(() => {
    if (loading || pendingLineRef.current === null) return;
    const target = pendingLineRef.current;
    pendingLineRef.current = null;
    window.setTimeout(() => jumpToLineNumber(target), 0);
  }, [loading, text, jumpToLineNumber]);

  const loadBlame = useCallback(async () => {
    if (large) {
      setBlameData(null);
      return;
    }
    setBlameLoading(true);
    setError(null);
    try {
      const res = await command<RepoFileBlame>('get_repo_file_blame', {
        repoId,
        relativePath: path,
        maxLines: 2000,
      });
      setBlameData(res);
    } catch (err: unknown) {
      setError(errorMessage(err));
      setShowBlame(false);
      setBlameData(null);
    } finally {
      setBlameLoading(false);
    }
  }, [repoId, path, large]);

  const toggleBlame = () => {
    if (showBlame) {
      setShowBlame(false);
      return;
    }
    setShowBlame(true);
    void loadBlame();
  };

  const openReferences = () => {
    const word = wordAtOffset(text, cursorOffset)?.word ?? '';
    setRefsQuery(word);
    setRefsOpen(true);
  };

  const openReferenceHit = (hitPath: string, hitLine: number) => {
    if (hitPath === path) {
      jumpToLineNumber(hitLine);
      return;
    }
    setPendingFileContext({
      kind: 'reference',
      id: '',
      label: `${refsQuery || 'reference'} (${path})`,
      path: hitPath,
      line: hitLine,
    });
    void openArtifact({ entity_type: 'build_file', entity_id: buildFileTabId(repoId, hitPath) });
  };

  const getEditorSelection = useCallback(() => {
    const sel = editorRef.current?.getSelection();
    return sel ?? null;
  }, []);

  // Apply AI-suggested code as an UNSAVED edit (never auto-saves).
  const applyAiCodeToEditor = useCallback(
    (code: string) => {
      if (locked) return;
      editorRef.current?.replaceSelection(code);
      setNotice(null);
    },
    [locked],
  );

  const jumpToSymbol = (name: string, line: number) => {
    const lineOffset = offsetAtLine(text, line);
    const at = text.indexOf(name, lineOffset);
    const start = at >= 0 ? at : lineOffset;
    editorRef.current?.selectRange(start, start + name.length);
    editorRef.current?.focus();
  };

  const jumpToMatch = (direction: 1 | -1) => {
    if (findMatchesList.length === 0) return;
    const sel = editorRef.current?.getSelection();
    const from = direction === 1 ? (sel?.to ?? 0) : (sel?.from ?? 0);
    const idx = nextMatchIndex(findMatchesList, from, direction);
    if (idx < 0) return;
    const m = findMatchesList[idx];
    editorRef.current?.selectRange(m.start, m.end);
  };

  const replaceCurrentMatch = () => {
    if (locked || findMatchesList.length === 0) return;
    const sel = editorRef.current?.getSelection();
    if (!sel) return;
    const current = findMatchesList.find((m) => m.start === sel.from && m.end === sel.to);
    if (!current) {
      jumpToMatch(1);
      return;
    }
    const nextText = applyReplacements(text, [current], replaceText);
    setText(nextText);
    window.setTimeout(() => editorRef.current?.selectRange(sel.from, sel.from + replaceText.length), 0);
  };

  const replaceAllMatches = () => {
    if (locked || findMatchesList.length === 0) return;
    setText(applyReplacements(text, findMatchesList, replaceText));
    setNotice(`Replaced ${findMatchesList.length} match${findMatchesList.length === 1 ? '' : 'es'}.`);
  };

  const openSplitPicker = async () => {
    if (splitPickerOpen) {
      setSplitPickerOpen(false);
      return;
    }
    setSplitPickerOpen(true);
    setError(null);
    try {
      const list = await command<import('../../core-api/types').RepoFileList>('list_repo_files', {
        repoId,
      });
      setSplitFiles(list.files);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const insertSnippet = (code: string) => {
    if (locked) return;
    editorRef.current?.insertSnippet(code);
    setSnippetPickerOpen(false);
  };

  const openSnippetPicker = async () => {
    if (snippetPickerOpen) {
      setSnippetPickerOpen(false);
      return;
    }
    setSnippetPickerOpen(true);
    if (projectId === null) {
      setError('Project is not known for this repository yet.');
      return;
    }
    try {
      setSnippetList(await command<BuildSnippet[]>('list_build_snippets', { projectId }));
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const saveSelectionAsSnippet = async () => {
    if (!projectId) return;
    const selection = editorRef.current?.getSelection();
    if (!selection) return;
    const code = selection.text;
    const title = saveSnippetTitle.trim();
    if (code.trim() === '' || title === '') {
      setError('Select some code and give the snippet a title first.');
      return;
    }
    setError(null);
    try {
      await command<BuildSnippet>('create_build_snippet', {
        projectId,
        repoId,
        title,
        language: languageForPath(path),
        code,
        sourceRef: `${path}:${lineColAt(text, selection.from).line}`,
      });
      setSaveSnippetOpen(false);
      setSaveSnippetTitle('');
      setNotice(`Snippet “${title}” stored.`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };
  const doSave = useCallback(async (): Promise<{ ok: boolean; error?: string | null }> => {
    if (parsed === null) return { ok: false, error: 'No file is open.' };
    setSaving(true);
    setError(null);
    try {
      const saved = await command<RepoFileContent>('save_repo_file', {
        repoId,
        relativePath: path,
        content: text,
        expectedMtime: savedMtime,
        expectedSize: savedSize,
      });
      setSavedText(saved.content);
      setSavedMtime(saved.mtime);
      setSavedSize(saved.size_bytes);
      setNotice(`Saved ${new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })}`);
      // Format-on-save (BN-6): run the configured formatter dev command, then
      // adopt whatever it wrote (only if the user has not typed since).
      const formatId = settings.format_on_save_command_id;
      if (formatId) {
        try {
          const result = await command<DevCommandResult>('run_dev_command', {
            commandId: formatId,
          });
          const fresh = await command<RepoFileContent>('read_repo_file', {
            repoId,
            relativePath: path,
          });
          if (textRef.current === saved.content) {
            setText(fresh.content);
            setSavedText(fresh.content);
            setSavedMtime(fresh.mtime);
            setSavedSize(fresh.size_bytes);
          }
          setNotice(
            result.exit_code === 0
              ? 'Saved and formatted'
              : `Saved, but formatter exited ${result.exit_code ?? 'without a code'}`,
          );
        } catch (formatErr: unknown) {
          setNotice(`Saved, but formatter could not run: ${errorMessage(formatErr)}`);
        }
      }
      return { ok: true };
    } catch (err: unknown) {
      const message = errorMessage(err);
      setError(message);
      return { ok: false, error: message };
    } finally {
      setSaving(false);
    }
  }, [parsed, repoId, path, text, savedMtime, savedSize, settings.format_on_save_command_id]);

  // Dirty guard registration (refs keep the guard current without re-registering).
  const dirtyRef = useRef(dirty);
  dirtyRef.current = dirty;
  const saveRef = useRef(doSave);
  saveRef.current = doSave;
  const savedTextRef = useRef(savedText);
  savedTextRef.current = savedText;
  useEffect(() => {
    return registerEditorGuard(tab, {
      isDirty: () => dirtyRef.current,
      save: async () => saveRef.current(),
      discard: () => {
        setText(savedTextRef.current);
      },
    });
  }, [registerEditorGuard, tab]);

  // Browser-level unload warning while dirty (window close paths).
  useEffect(() => {
    if (!dirty) return;
    const handler = (e: BeforeUnloadEvent) => {
      e.preventDefault();
    };
    window.addEventListener('beforeunload', handler);
    return () => window.removeEventListener('beforeunload', handler);
  }, [dirty]);


  const jumpToLine = () => {
    const n = Number(gotoLine);
    if (!Number.isFinite(n) || n < 1) return;
    editorRef.current?.jumpToLine(n);
  };

  const openInVsCode = async () => {
    setError(null);
    try {
      await command<VsCodeOpenResult>('open_in_vscode', {
        repoId,
        relativePath: path,
        line: cursor.line,
        taskId: null,
      });
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const lines = text.split('\n');

  if (loading && savedText === '' && text === '') {
    return (
      <div className="code-editor-surface">
        <p className="build-view__empty" role="status">
          Loading {path}…
        </p>
      </div>
    );
  }

  return (
    <div className="code-editor-surface">
      <header className="code-editor-surface__header">
        <h2 className="code-editor-surface__title">{fileName}</h2>
        {dirty ? <span className="code-editor-surface__dirty">● Unsaved changes</span> : null}
        <span className="code-editor-surface__path">{path}</span>
        <span className="build-view__row">
          <button type="button" className="build-view__btn" onClick={() => void doSave()} disabled={!dirty || saving}>
            {saving ? 'Saving…' : 'Save'}
          </button>
          {confirmDiscard ? (
            <>
              <button
                type="button"
                className="build-view__btn build-view__btn--danger"
                onClick={() => {
                  setText(savedText);
                  setConfirmDiscard(false);
                }}
              >
                Confirm discard
              </button>
              <button type="button" className="build-view__btn" onClick={() => setConfirmDiscard(false)}>
                Cancel
              </button>
            </>
          ) : (
            <button type="button" className="build-view__btn" onClick={() => setConfirmDiscard(true)} disabled={!dirty}>
              Discard changes
            </button>
          )}
          {confirmReload ? (
            <>
              <button
                type="button"
                className="build-view__btn build-view__btn--danger"
                onClick={() => {
                  setConfirmReload(false);
                  void load();
                }}
              >
                Confirm reload
              </button>
              <button type="button" className="build-view__btn" onClick={() => setConfirmReload(false)}>
                Cancel
              </button>
            </>
          ) : (
            <button
              type="button"
              className="build-view__btn"
              onClick={() => (dirty ? setConfirmReload(true) : void load())}
            >
              Reload from disk
            </button>
          )}
          <button type="button" className="build-view__btn" onClick={() => void openInVsCode()}>
            Open in VS Code
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setShowSymbols((v) => !v)}
            aria-pressed={showSymbols}
          >
            Symbols
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setShowDiff((v) => !v)}
            aria-pressed={showDiff}
          >
            Diff
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => void openSplitPicker()}
            aria-pressed={splitPath !== null}
          >
            Split…
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setFindOpen((v) => !v)}
            aria-pressed={findOpen}
          >
            Find
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={toggleBlame}
            aria-pressed={showBlame}
            disabled={large || blameLoading}
            title={large ? 'Blame is disabled on very large files' : 'Toggle read-only Git blame gutter'}
          >
            {blameLoading ? 'Blame…' : 'Blame'}
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={openReferences}
            aria-pressed={refsOpen}
            title="Find references to the word at the cursor across this repo"
          >
            References
          </button>
          {previewKind !== null ? (
            <button
              type="button"
              className="build-view__btn"
              onClick={() => setShowPreview((v) => !v)}
              aria-pressed={showPreview}
              title={`Toggle sandboxed ${previewKind} preview`}
            >
              Preview
            </button>
          ) : null}
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setShowProblems((v) => !v)}
            aria-pressed={showProblems}
            title="Show diagnostics parsed from recent dev-command runs"
          >
            Problems{fileDiagnostics.length > 0 ? ` (${fileDiagnostics.length})` : ''}
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setShowAi((v) => !v)}
            aria-pressed={showAi}
            title="Open AI chat dock (off by default; explicit context attachments only)"
          >
            AI Chat
          </button>
          <button type="button" className="build-view__btn" onClick={() => void openSnippetPicker()} disabled={locked}>
            Insert snippet
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setSaveSnippetOpen((v) => !v)}
            disabled={locked}
          >
            Save selection as snippet
          </button>
          <button
            type="button"
            className="build-view__btn"
            onClick={() => setLocked((v) => !v)}
            aria-pressed={locked}
            title="Read-only lock for this file (this session)"
          >
            {locked ? 'Unlock' : 'Lock'}
          </button>
          <label className="build-view__note">
            <input
              type="checkbox"
              checked={wrap}
              onChange={(e) => {
                setWrap(e.target.checked);
                void updateSettings({ word_wrap: e.target.checked });
              }}
            />{' '}
            Wrap
          </label>
          <label className="build-view__note">
            Font{' '}
            <select
              className="build-view__select"
              value={settings.font_size}
              aria-label="Editor font size"
              onChange={(e) => void updateSettings({ font_size: Number(e.target.value) })}
            >
              {[10, 11, 12, 13, 14, 15, 16, 18, 20, 24].map((s) => (
                <option key={s} value={s}>
                  {s}px
                </option>
              ))}
            </select>
          </label>
          <label className="build-view__note">
            Tab{' '}
            <select
              className="build-view__select"
              value={settings.tab_size}
              aria-label="Editor tab size"
              onChange={(e) => void updateSettings({ tab_size: Number(e.target.value) })}
            >
              {[2, 4, 8].map((s) => (
                <option key={s} value={s}>
                  {s}
                </option>
              ))}
            </select>
          </label>
          <label className="build-view__note">
            Format on save{' '}
            <select
              className="build-view__select"
              value={settings.format_on_save_command_id ?? ''}
              aria-label="Format on save command"
              onChange={(e) =>
                void updateSettings({ format_on_save_command_id: e.target.value === '' ? null : e.target.value })
              }
            >
              <option value="">None</option>
              {formatCommands.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </label>
          <span className="build-view__row">
            <input
              className="build-view__input code-editor-surface__goto-input"
              value={gotoLine}
              onChange={(e) => setGotoLine(e.target.value)}
              placeholder="Line"
              inputMode="numeric"
              aria-label="Go to line"
            />
            <button type="button" className="build-view__btn" onClick={jumpToLine}>
              Go
            </button>
          </span>
        </span>
      </header>

      <div className="code-editor-surface__body">
        {findOpen ? (
          <div className="build-view__row code-findbar" role="search" aria-label="Find and replace">
            <input
              className="build-view__input"
              value={findQuery}
              onChange={(e) => setFindQuery(e.target.value)}
              placeholder="Find"
              aria-label="Find"
              autoFocus
            />
            <input
              className="build-view__input"
              value={replaceText}
              onChange={(e) => setReplaceText(e.target.value)}
              placeholder="Replace"
              aria-label="Replace"
            />
            <label className="build-view__note">
              <input
                type="checkbox"
                checked={findCaseSensitive}
                onChange={(e) => setFindCaseSensitive(e.target.checked)}
              />{' '}
              Match case
            </label>
            <label className="build-view__note">
              <input type="checkbox" checked={findUseRegex} onChange={(e) => setFindUseRegex(e.target.checked)} /> Regex
            </label>
            <button type="button" className="build-view__btn" onClick={() => jumpToMatch(-1)}>
              ▲ Prev
            </button>
            <button type="button" className="build-view__btn" onClick={() => jumpToMatch(1)}>
              Next ▼
            </button>
            <button type="button" className="build-view__btn" onClick={replaceCurrentMatch} disabled={locked}>
              Replace
            </button>
            <button type="button" className="build-view__btn" onClick={replaceAllMatches} disabled={locked}>
              Replace all
            </button>
            <button type="button" className="build-view__btn" onClick={() => setFindOpen(false)}>
              Close
            </button>
            {!findResult.ok ? (
              <span role="alert" className="error-text">
                Invalid regex: {findResult.error}
              </span>
            ) : (
              <span className="build-view__note">
                {findQuery === ''
                  ? ''
                  : findMatchesList.length === 0
                    ? 'No matches'
                    : `${findCurrentIndex + 1} of ${findMatchesList.length}`}
              </span>
            )}
          </div>
        ) : null}
        <nav className="build-view__note code-breadcrumb" aria-label="Breadcrumb">
          {path.split('/').join(' › ')}
          {currentSymbol ? ` › ${SYMBOL_KIND_LABELS[currentSymbol.kind]} ${currentSymbol.name}` : ''}
        </nav>
        {fileContext !== null || branchText !== null ? (
          <div className="code-context-strip" role="status">
            {branchText !== null ? <span className="build-view__badge">Branch: {branchText}</span> : null}
            {fileContext !== null ? (
              <span className="build-view__badge">
                Opened from {fileContext.kind}: {fileContext.label}
              </span>
            ) : null}
            {fileContext?.kind === 'task' ? (
              <button
                type="button"
                className="build-view__btn"
                onClick={() => void openArtifact({ entity_type: 'task', entity_id: fileContext.id })}
              >
                Open task
              </button>
            ) : null}
          </div>
        ) : null}
        {showSymbols ? (
          <section className="build-view__panel" aria-label="Symbols in this file">
            <h3 className="build-view__panel-title">Symbols</h3>
            {symbols.length === 0 ? (
              <p className="build-view__empty">No symbols detected in this file (heuristic scan).</p>
            ) : (
              <div>
                {symbols.slice(0, 200).map((sym, i) => (
                  <div key={`${sym.line}:${sym.name}:${i}`} className="build-view__link-row">
                    <span className="build-view__badge">{SYMBOL_KIND_LABELS[sym.kind]}</span>
                    <button type="button" className="build-view__btn" onClick={() => jumpToSymbol(sym.name, sym.line)}>
                      {sym.name}
                    </button>
                    <span className="build-view__path">line {sym.line}</span>
                  </div>
                ))}
              </div>
            )}
          </section>
        ) : null}
        {snippetPickerOpen ? (
          <section className="build-view__panel" aria-label="Insert snippet">
            <h3 className="build-view__panel-title">Insert snippet at cursor</h3>
            {snippetList.length === 0 ? (
              <p className="build-view__empty">No snippets stored for this project yet — create one in the Snippets tab.</p>
            ) : (
              <div>
                {snippetList.map((s) => (
                  <div key={s.id} className="build-view__link-row">
                    <button type="button" className="build-view__btn" onClick={() => insertSnippet(s.code)}>
                      Insert: {s.title}
                    </button>
                    {s.language !== '' ? <span className="build-view__badge">{s.language}</span> : null}
                    {s.source_ref !== '' ? <span className="build-view__path">{s.source_ref}</span> : null}
                  </div>
                ))}
              </div>
            )}
            <p className="build-view__note">Tab moves between $1, $2… placeholders; typing exits tabstop mode.</p>
          </section>
        ) : null}
        {splitPickerOpen ? (
          <section className="build-view__panel" aria-label="Choose split file">
            <h3 className="build-view__panel-title">Open second file in split pane</h3>
            {splitPath !== null ? (
              <p className="build-view__note">A split pane is already open ({splitPath}). Pick another file to replace it.</p>
            ) : null}
            <div>
              {splitFiles
                .filter((f) => f.path !== path)
                .slice(0, 100)
                .map((f) => (
                  <div key={f.path} className="build-view__link-row">
                    <button
                      type="button"
                      className="build-view__btn"
                      onClick={() => {
                        setSplitPath(f.path);
                        setSplitPickerOpen(false);
                      }}
                    >
                      {f.path}
                    </button>
                  </div>
                ))}
            </div>
          </section>
        ) : null}
        {saveSnippetOpen ? (
          <div className="build-view__row">
            <input
              className="build-view__input"
              value={saveSnippetTitle}
              onChange={(e) => setSaveSnippetTitle(e.target.value)}
              placeholder="Snippet title"
              aria-label="Snippet title"
            />
            <button type="button" className="build-view__btn" onClick={() => void saveSelectionAsSnippet()}>
              Store selection as snippet
            </button>
            <button type="button" className="build-view__btn" onClick={() => setSaveSnippetOpen(false)}>
              Cancel
            </button>
          </div>
        ) : null}
        {error !== null ? (
          <p role="alert" className="error-text">
            {error}
          </p>
        ) : null}
        {notice !== null && !dirty ? (
          <p role="status" className="build-view__notice">
            {notice}
          </p>
        ) : null}

        {locked ? (
          <p role="status" className="build-view__note">
            Read-only lock is on for this file (this session). Unlock to edit.
          </p>
        ) : null}

        <div className={splitPath !== null || (showPreview && previewKind !== null) ? 'code-split-row' : undefined}>
          <div className="code-split-pane">
            <CodeMirrorEditor
              ref={editorRef}
              path={path}
              text={text}
              settings={settings}
              wrap={wrap}
              locked={locked}
              ariaLabel={`Editor for ${path}`}
              blameByLine={blameByLine}
              diagnostics={fileDiagnostics}
              onChangeText={(value) => {
                setText(value);
                setNotice(null);
              }}
              onCursorChange={(info) => {
                setCursor({ line: info.line, col: info.col });
                setCursorOffset(info.offset);
                setCursorCount(info.cursorCount);
              }}
              onSaveShortcut={() => {
                if (dirtyRef.current) void saveRef.current();
              }}
              onFindShortcut={() => setFindOpen(true)}
            />
          </div>
          {showPreview && previewKind !== null ? (
            <PreviewPane
              path={path}
              kind={previewKind}
              source={text}
              onClose={() => setShowPreview(false)}
            />
          ) : null}
          {splitPath !== null ? (
            <SecondaryPane
              key={splitPath}
              repoId={repoId}
              path={splitPath}
              settings={settings}
              onClose={() => setSplitPath(null)}
            />
          ) : null}
        </div>

        {refsOpen ? (
          <ReferencesPanel
            repoId={repoId}
            currentPath={path}
            initialQuery={refsQuery}
            onOpenHit={openReferenceHit}
            onClose={() => setRefsOpen(false)}
          />
        ) : null}

        {showProblems ? (
          <section className="build-view__panel code-problems" aria-label="Problems from dev commands">
            <div className="build-view__row">
              <h3 className="build-view__panel-title">
                Problems{diagSnapshot ? ` — ${diagSnapshot.commandName}` : ''}
              </h3>
              <label className="build-view__note">
                <input
                  type="checkbox"
                  checked={problemsAllRepo}
                  onChange={(e) => setProblemsAllRepo(e.target.checked)}
                />{' '}
                All repo files ({diagSnapshot?.items.length ?? 0})
              </label>
              {diagSnapshot ? (
                <button
                  type="button"
                  className="build-view__btn"
                  onClick={() => clearRepoDiagnostics(repoId)}
                >
                  Clear
                </button>
              ) : null}
              <button type="button" className="build-view__btn" onClick={() => setShowProblems(false)}>
                Close
              </button>
            </div>
            <p className="build-view__note">
              Heuristic diagnostics parsed from the last dev-command run for this repository (not an LSP).
            </p>
            {(problemsAllRepo ? (diagSnapshot?.items ?? []) : fileDiagnostics).length === 0 ? (
              <p className="build-view__empty">
                No diagnostics {problemsAllRepo ? 'for this repository' : 'for this file'}. Run a build/test command in
                the Dev Commands tab to populate problems.
              </p>
            ) : (
              <div className="code-problems__list">
                {(problemsAllRepo ? (diagSnapshot?.items ?? []) : fileDiagnostics).map((d, i) => (
                  <div key={`${d.path}:${d.line}:${i}`} className="build-view__link-row">
                    <span className={`build-view__badge ${d.severity === 'error' ? 'build-view__badge--bad' : ''}`}>
                      {d.severity}
                    </span>
                    <button
                      type="button"
                      className="build-view__btn"
                      onClick={() => {
                        if (d.path === path) {
                          jumpToLineNumber(d.line);
                        } else {
                          setPendingFileContext({
                            kind: 'diagnostic',
                            id: '',
                            label: `${d.severity}: ${d.message}`,
                            path: d.path,
                            line: d.line,
                          });
                          void openArtifact({ entity_type: 'build_file', entity_id: buildFileTabId(repoId, d.path) });
                        }
                      }}
                    >
                      {d.path === path ? `line ${d.line}` : `${d.path}:${d.line}`}
                      {d.col !== null ? `:${d.col}` : ''}
                    </button>
                    <span>{d.message}</span>
                  </div>
                ))}
              </div>
            )}
          </section>
        ) : null}

        {showDiff ? <DiffView repoId={repoId} relativePath={path} /> : null}

        {showAi ? (
          <AiChatPanel
            projectId={projectId}
            filePath={path}
            fileContent={text}
            locked={locked}
            getSelection={getEditorSelection}
            fileDiagnostics={fileDiagnostics}
            onApplyCode={applyAiCodeToEditor}
            onClose={() => setShowAi(false)}
          />
        ) : null}

        <div className="code-editor-surface__statusbar">
          <span>
            Ln {cursor.line}, Col {cursor.col}
            {cursorCount > 1 ? ` · +${cursorCount - 1} extra cursor${cursorCount > 2 ? 's' : ''} (Esc clears)` : ''}
            {showBlame && blameData?.truncated ? ' · blame capped at first 2000 lines' : ''}
            {large ? ' · large file: highlighting/blame off' : ''}
            {lines.length > MAX_GUTTER_LINES ? ` · gutter capped at ${MAX_GUTTER_LINES} of ${lines.length} lines` : ''}
          </span>
          <span>
            {utf8ByteLength(text)} bytes · {locked ? 'Locked' : dirty ? 'Unsaved changes' : savedMtime ? 'Saved' : '—'}
          </span>
        </div>
      </div>
    </div>
  );
}
