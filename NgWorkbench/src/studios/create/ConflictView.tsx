import type { ReactNode } from 'react';
import type { ContainerConflict, ContainerDiskState } from '../../core-api/types';
import { formatBytes } from './container-format';
import { conflictSummary } from './editor-session';
import { formatSavedAt } from './editor-status';
import { EditorDialog } from './EditorDialog';

interface ConflictViewProps {
  title: string;
  localTitle: string;
  localText: string;
  localNote?: string | null;
  disk: ContainerDiskState;
  expectedMtime?: number | null;
  expectedSize?: number | null;
  reason?: ContainerConflict['reason'] | null;
  busy?: boolean;
  onClose: () => void;
  children: ReactNode;
}

/// Shared conflict view (E4): two Tab-accessible read-only panes (local text
/// and the file on disk), base-vs-disk metadata, the reason line, and the
/// resolution actions. Used for Save conflicts and draft Compare (C6/C8).
export function ConflictView({
  title,
  localTitle,
  localText,
  localNote = null,
  disk,
  expectedMtime = null,
  expectedSize = null,
  reason = null,
  busy = false,
  onClose,
  children,
}: ConflictViewProps) {
  const baseMeta = `${expectedMtime !== null ? formatSavedAt(expectedMtime) : '—'}${
    expectedSize !== null ? ` · ${formatBytes(expectedSize)}` : ''
  }`;
  const diskMeta = disk.exists
    ? `${disk.mtime !== null ? formatSavedAt(disk.mtime) : '—'}${
        disk.sizeBytes !== null ? ` · ${formatBytes(disk.sizeBytes)}` : ''
      }`
    : 'missing';
  return (
    <EditorDialog title={title} role="alertdialog" busy={busy} onClose={onClose}>
      <div className="editor-conflict">
        {reason !== null ? (
          <p className="editor-conflict__reason" role="alert">
            {conflictSummary({ reason })}
          </p>
        ) : null}
        <p className="editor-conflict__meta">
          Base: {baseMeta} · Disk: {diskMeta}
        </p>
        <div className="editor-conflict__panes">
          <section className="editor-conflict__pane" aria-label={localTitle}>
            <h3 className="editor-conflict__title">{localTitle}</h3>
            {localNote !== null ? (
              <p className="editor-conflict__warning">{localNote}</p>
            ) : null}
            <pre className="editor-conflict__text" tabIndex={0} aria-label={`${localTitle} text`}>
              {localText}
            </pre>
          </section>
          <section className="editor-conflict__pane" aria-label="File on disk">
            <h3 className="editor-conflict__title">File on disk</h3>
            {!disk.exists ? (
              <p className="editor-conflict__warning">The file is missing on disk.</p>
            ) : disk.content === null ? (
              <p className="editor-conflict__warning">
                {disk.readError ?? 'The file on disk cannot be read as text.'}
              </p>
            ) : (
              <pre className="editor-conflict__text" tabIndex={0} aria-label="File on disk text">
                {disk.content}
              </pre>
            )}
          </section>
        </div>
      </div>
      <div className="editor-dialog__actions editor-conflict__actions">{children}</div>
    </EditorDialog>
  );
}
