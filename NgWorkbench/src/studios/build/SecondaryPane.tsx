import { useCallback, useEffect, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { BuildEditorSettings, RepoFileContent } from '../../core-api/types';
import { CodeMirrorEditor, type CodeEditorHandle } from './CodeMirrorEditor';
import { utf8ByteLength } from './code-tree';
import { useRepoWatch } from './useRepoWatch';

interface SecondaryPaneProps {
  repoId: string;
  path: string;
  settings: BuildEditorSettings;
  onClose: () => void;
}

/// Second editor pane for split view (BN-5, X5). Owns its file's
/// load/save/dirty state independently of the primary tab pane.
/// Limitation (documented): the secondary pane does not register with the
/// workspace dirty guard — closing a dirty split asks inline first, and
/// the primary tab's guard covers tab/window-level actions.
export function SecondaryPane({ repoId, path, settings, onClose }: SecondaryPaneProps) {
  const [text, setText] = useState('');
  const [savedText, setSavedText] = useState('');
  const [savedMtime, setSavedMtime] = useState<number | null>(null);
  const [savedSize, setSavedSize] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [cursor, setCursor] = useState({ line: 1, col: 1 });
  const [confirmDiscard, setConfirmDiscard] = useState(false);
  const [confirmClose, setConfirmClose] = useState(false);
  const editorRef = useRef<CodeEditorHandle | null>(null);

  const dirty = text !== savedText;
  const name = path.split('/').pop() ?? path;

  const load = useCallback(async () => {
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
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [repoId, path]);

  useEffect(() => {
    void load();
  }, [load]);

  useRepoWatch(repoId, (ev) => {
    if (!ev.paths.includes(path)) return;
    if (dirty) {
      setError('This file changed on disk; reload or save carefully.');
      return;
    }
    void command<RepoFileContent>('read_repo_file', { repoId, relativePath: path })
      .then((fresh) => {
        if (fresh.mtime !== savedMtime || fresh.size_bytes !== savedSize) {
          setText(fresh.content);
          setSavedText(fresh.content);
          setSavedMtime(fresh.mtime);
          setSavedSize(fresh.size_bytes);
        }
      })
      .catch(() => undefined);
  });

  const save = async () => {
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
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  };

  const requestClose = () => {
    if (dirty) setConfirmClose(true);
    else onClose();
  };

  return (
    <section className="code-secondary" aria-label={`Split pane ${path}`}>
      <div className="code-secondary__header">
        <span className="build-view__repo-name">{name}</span>
        {dirty ? <span className="code-editor-surface__dirty">● Unsaved</span> : null}
        <span className="build-view__row">
          <button type="button" className="build-view__btn" onClick={() => void save()} disabled={!dirty}>
            Save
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
              Discard
            </button>
          )}
          {confirmClose ? (
            <>
              <button type="button" className="build-view__btn build-view__btn--danger" onClick={onClose}>
                Confirm close (lose changes)
              </button>
              <button type="button" className="build-view__btn" onClick={() => setConfirmClose(false)}>
                Cancel
              </button>
            </>
          ) : (
            <button type="button" className="build-view__btn" onClick={requestClose}>
              Close pane
            </button>
          )}
        </span>
      </div>
      {loading ? <p className="build-view__empty">Loading {path}…</p> : null}
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      <CodeMirrorEditor
        ref={editorRef}
        path={path}
        text={text}
        settings={settings}
        wrap={settings.word_wrap}
        locked={false}
        ariaLabel={`Split editor for ${path}`}
        onChangeText={(value) => {
          setText(value);
        }}
        onCursorChange={(info) => {
          setCursor({ line: info.line, col: info.col });
        }}
      />
      <div className="code-editor-surface__statusbar">
        <span>
          Ln {cursor.line}, Col {cursor.col}
        </span>
        <span>{utf8ByteLength(text)} bytes</span>
      </div>
    </section>
  );
}
