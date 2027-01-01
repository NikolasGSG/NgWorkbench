import { useEffect, useMemo, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { NoteVersionInfo } from '../../core-api/types';
import { diffLines, formatBytes, formatDateTime } from './research-format';

interface HistoryPanelProps {
  noteId: string;
  currentText: string;
  expectedMtime: number | null;
  expectedSize: number | null;
  onRestored: () => void;
}

/// Saved-version history for one note (U2): list snapshots, preview the
/// bounded diff against the current text, restore through the safe save.
export function HistoryPanel({
  noteId,
  currentText,
  expectedMtime,
  expectedSize,
  onRestored,
}: HistoryPanelProps) {
  const [versions, setVersions] = useState<NoteVersionInfo[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedContent, setSelectedContent] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    command<NoteVersionInfo[]>('list_note_versions', { noteId })
      .then((loaded) => {
        if (!cancelled) setVersions(loaded);
      })
      .catch((e: unknown) => {
        if (!cancelled) setError(errorMessage(e));
      });
    return () => {
      cancelled = true;
    };
  }, [noteId]);

  const diff = useMemo(
    () => (selectedContent === null ? null : diffLines(currentText, selectedContent)),
    [currentText, selectedContent],
  );

  const select = (version: NoteVersionInfo) => {
    setError(null);
    setNotice(null);
    void command<string>('read_note_version', { noteId, versionId: version.id })
      .then((content) => {
        setSelectedId(version.id);
        setSelectedContent(content);
      })
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  const restore = () => {
    if (selectedId === null) return;
    if (!window.confirm('Restore this version? Current text becomes a new saved version first via the normal save path on restore.')) {
      return;
    }
    setError(null);
    void command('restore_note_version', {
      noteId,
      versionId: selectedId,
      expectedMtime,
      expectedSize,
    })
      .then(() => {
        setNotice('Version restored.');
        onRestored();
      })
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  return (
    <section className="research__history" aria-label="Version history">
      <h3 className="research__section-title">Version history</h3>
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
      {versions.length === 0 ? (
        <p className="studio__placeholder">
          No saved versions yet. Saving this note creates its first snapshot.
        </p>
      ) : (
        <>
          <ul className="research__history-list">
            {versions.map((version) => (
              <li key={version.id}>
                <button
                  type="button"
                  aria-pressed={selectedId === version.id}
                  onClick={() => select(version)}
                >
                  {formatDateTime(version.created_at)} · revision {version.revision} ·{' '}
                  {formatBytes(version.size_bytes)}
                </button>
              </li>
            ))}
          </ul>
          {selectedId !== null && diff !== null ? (
            <div className="research__history-diff">
              {diff.tooLarge ? (
                <p role="status">This version is too large for a line diff.</p>
              ) : (
                <>
                  <p role="status">
                    Restoring would add {diff.added.length} line(s) and remove {diff.removed.length}{' '}
                    line(s); {diff.unchanged} line(s) unchanged.
                  </p>
                  {diff.removed.slice(0, 20).map((line, idx) => (
                    <p key={`r-${idx}`} className="research__diff-removed">
                      − {line}
                    </p>
                  ))}
                  {diff.added.slice(0, 20).map((line, idx) => (
                    <p key={`a-${idx}`} className="research__diff-added">
                      + {line}
                    </p>
                  ))}
                </>
              )}
              <button type="button" onClick={restore}>
                Restore this version
              </button>
            </div>
          ) : null}
        </>
      )}
    </section>
  );
}
