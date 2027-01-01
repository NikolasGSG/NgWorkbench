import { useEffect, useMemo, useRef, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { ContainerVersionInfo, ContainerVersionList } from '../../core-api/types';
import { diffText } from './editor-diff';
import {
  HISTORY_LIMIT,
  HISTORY_MAX_BYTES,
  historyCapHint,
  historyCapNotice,
  restoreConfirmMessage,
  versionEntryLabel,
  versionTitle,
} from './editor-versions';
import { EditorDialog } from './EditorDialog';
import { EmptyState } from './EmptyState';

interface HistoryPanelProps {
  containerId: string;
  /// Saved file text on disk (not unsaved editor text) for the diff.
  currentText: string;
  dirty: boolean;
  busy: boolean;
  readOnly?: boolean;
  error: string | null;
  onClose: () => void;
  onClearError: () => void;
  onRestore: (version: ContainerVersionInfo, content: string) => void;
}

/// Saved-version history for one container (E5, C7): lists snapshots newest
/// first with time, revision, source, and size; reads one and shows a bounded
/// line diff with word-level changes against the current saved file; asks for
/// confirmation and restores through the safe-save path.
export function HistoryPanel({
  containerId,
  currentText,
  dirty,
  busy,
  readOnly = false,
  error,
  onClose,
  onClearError,
  onRestore,
}: HistoryPanelProps) {
  const [list, setList] = useState<ContainerVersionList | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [reloadKey, setReloadKey] = useState(0);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedContent, setSelectedContent] = useState<string | null>(null);
  const [readError, setReadError] = useState<string | null>(null);
  const [readBusy, setReadBusy] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const readSeqRef = useRef(0);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setLoadError(null);
    command<ContainerVersionList>('list_container_versions', { containerId })
      .then((loaded) => {
        if (!cancelled) setList(loaded);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setList(null);
          setLoadError(errorMessage(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [containerId, reloadKey]);

  const versions = list?.versions ?? [];
  const selected = versions.find((version) => version.id === selectedId) ?? null;
  const diff = useMemo(
    () =>
      selectedContent === null || selected === null
        ? null
        : diffText(selectedContent, currentText),
    [selectedContent, selected, currentText],
  );

  const select = (version: ContainerVersionInfo) => {
    const seq = readSeqRef.current + 1;
    readSeqRef.current = seq;
    setConfirming(false);
    setReadError(null);
    onClearError();
    setSelectedId(version.id);
    setSelectedContent(null);
    if (version.error !== null) return;
    setReadBusy(true);
    void command<string>('read_container_version', {
      containerId,
      versionId: version.id,
    })
      .then((content) => {
        if (readSeqRef.current === seq) setSelectedContent(content);
      })
      .catch((err: unknown) => {
        if (readSeqRef.current === seq) setReadError(errorMessage(err));
      })
      .finally(() => {
        if (readSeqRef.current === seq) setReadBusy(false);
      });
  };

  const limit = list?.limit ?? HISTORY_LIMIT;
  const maxBytes = list?.maxBytes ?? HISTORY_MAX_BYTES;
  const capNotice = historyCapNotice(versions, limit, maxBytes);
  const busyNow = busy || readBusy;

  return (
    <EditorDialog title="Version history" busy={busy} onClose={onClose}>
      {error !== null ? (
        <p role="alert" className="editor-history__error">
          {error}
        </p>
      ) : null}
      {loadError !== null ? (
        <div role="alert" className="editor-history__error">
          <p role="alert">{loadError}</p>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            onClick={() => setReloadKey((key) => key + 1)}
          >
            Try again
          </button>
        </div>
      ) : loading ? (
        <p role="status">Loading saved versions…</p>
      ) : versions.length === 0 ? (
        <>
          <EmptyState title="No saved versions yet">
            Saving this file creates its first version. The newest saved versions are kept in the
            app data folder.
          </EmptyState>
          <p className="editor-history__hint">{historyCapHint(limit, maxBytes)}</p>
          <div className="editor-dialog__actions">
            <button type="button" className="create-studio__btn" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      ) : (
        <>
          {capNotice !== null ? (
            <p role="status" className="editor-history__cap">
              {capNotice}
            </p>
          ) : null}
          <ul className="editor-history__list" aria-label="Saved versions">
            {versions.map((version) => {
              const active = version.id === selectedId;
              const broken = version.error !== null;
              return (
                <li key={version.id}>
                  <button
                    type="button"
                    className={
                      active
                        ? 'editor-history__item editor-history__item--active'
                        : 'editor-history__item'
                    }
                    aria-pressed={active}
                    onClick={() => select(version)}
                  >
                    <span className="editor-history__item-title">
                      {versionEntryLabel(version)}
                    </span>
                    {broken ? (
                      <span className="editor-history__item-error">{version.error}</span>
                    ) : null}
                  </button>
                </li>
              );
            })}
          </ul>
          <p className="editor-history__hint">{historyCapHint(limit, maxBytes)}</p>

          {readError !== null ? (
            <p role="alert" className="editor-history__error">
              {readError}
            </p>
          ) : null}

          {selected !== null && selectedContent !== null && diff !== null ? (
            <section className="editor-diff" aria-label="Version diff">
              <h3 className="editor-diff__title">
                Changes from {versionTitle(selected).toLowerCase()} to the current saved file
              </h3>
              {diff.tooLarge ? (
                <p role="status" className="editor-diff__note">
                  Diff too large to show. This version has {diff.oldLines} line(s); the current
                  saved file has {diff.newLines} line(s).
                </p>
              ) : diff.added === 0 && diff.removed === 0 ? (
                <p role="status" className="editor-diff__note">
                  No differences from the current saved file.
                </p>
              ) : (
                <>
                  <p role="status" className="editor-diff__summary">
                    {diff.added} line(s) added, {diff.removed} line(s) removed, {diff.unchanged}{' '}
                    unchanged.
                  </p>
                  <ol className="editor-diff__rows" aria-label="Line diff">
                    {diff.rows.map((row, idx) => {
                      if (row.kind === 'gap') {
                        return (
                          <li key={`gap-${idx}`} className="editor-diff__gap">
                            {row.count} unchanged line(s)
                          </li>
                        );
                      }
                      if (row.kind === 'changed') {
                        return (
                          <li
                            key={`row-${idx}`}
                            className="editor-diff__row editor-diff__row--changed"
                          >
                            <span className="editor-diff__num">
                              {row.oldLine} → {row.newLine}
                            </span>
                            <span className="editor-diff__text">
                              {(row.words ?? []).map((segment, segIdx) => (
                                <span
                                  key={segIdx}
                                  className={`editor-diff__word editor-diff__word--${segment.kind}`}
                                >
                                  {segment.text}
                                </span>
                              ))}
                            </span>
                          </li>
                        );
                      }
                      const marker =
                        row.kind === 'removed' ? '−' : row.kind === 'added' ? '+' : ' ';
                      return (
                        <li
                          key={`row-${idx}`}
                          className={`editor-diff__row editor-diff__row--${row.kind}`}
                        >
                          <span className="editor-diff__num">
                            {row.kind === 'removed'
                              ? `− ${row.oldLine}`
                              : row.kind === 'added'
                                ? `+ ${row.newLine}`
                                : `  ${row.oldLine}`}
                          </span>
                          <span className="editor-diff__text">
                            {marker} {row.text}
                          </span>
                        </li>
                      );
                    })}
                  </ol>
                </>
              )}
              {dirty ? (
                <p className="editor-diff__note">
                  The diff compares with the saved file. Your unsaved editor text is not included.
                </p>
              ) : null}
            </section>
          ) : null}

          {selected !== null && selectedContent !== null ? (
            confirming ? (
              <div
                className="editor-history__confirm"
                role="alertdialog"
                aria-label="Confirm version restore"
              >
                <p className="editor-dialog__message">
                  {restoreConfirmMessage(selected, dirty)}
                </p>
                <div className="editor-dialog__actions">
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--danger"
                    disabled={busyNow || readOnly}
                    title={readOnly ? 'Read-only is on' : undefined}
                    onClick={() => {
                      setConfirming(false);
                      onRestore(selected, selectedContent);
                    }}
                  >
                    Restore version
                  </button>
                  <button
                    type="button"
                    className="create-studio__btn"
                    disabled={busy}
                    onClick={() => setConfirming(false)}
                  >
                    Cancel
                  </button>
                </div>
              </div>
            ) : (
              <div className="editor-dialog__actions">
                <button
                  type="button"
                  className="create-studio__btn"
                  disabled={busyNow || readOnly}
                  title={readOnly ? 'Read-only is on' : undefined}
                  onClick={() => setConfirming(true)}
                >
                  Restore this version…
                </button>
                <button type="button" className="create-studio__btn" onClick={onClose}>
                  Close
                </button>
              </div>
            )
          ) : (
            <div className="editor-dialog__actions">
              <button type="button" className="create-studio__btn" onClick={onClose}>
                Close
              </button>
            </div>
          )}
          {readOnly ? (
            <p className="editor-history__hint">
              Read-only is on. Turn it off to restore a version. You can still compare versions.
            </p>
          ) : null}
        </>
      )}
    </EditorDialog>
  );
}
