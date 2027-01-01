import type { RefObject } from 'react';
import type { ContainerDraft } from '../../core-api/types';
import { draftIsStale, draftWindowLabel } from './editor-session';
import { contentByteLabel, formatSavedAt } from './editor-status';

export interface DiskFileState {
  mtime: number;
  sizeBytes: number;
}

interface DraftRecoveryBannerProps {
  drafts: ContainerDraft[];
  warning: string | null;
  currentWindow: string;
  disk: DiskFileState | null;
  busy: boolean;
  bannerRef: RefObject<HTMLDivElement | null>;
  onRecover: (draft: ContainerDraft) => void;
  onCompare: (draft: ContainerDraft) => void;
  onDiscard: (draft: ContainerDraft) => void;
}

/// Recovery banner for drafts that differ from the file on disk (E3). Lists
/// this window's draft first, then other windows. Focus lands on the banner
/// when it first appears (§6.8).
export function DraftRecoveryBanner({
  drafts,
  warning,
  currentWindow,
  disk,
  busy,
  bannerRef,
  onRecover,
  onCompare,
  onDiscard,
}: DraftRecoveryBannerProps) {
  return (
    <div
      className="editor-banner"
      ref={bannerRef}
      tabIndex={-1}
      role="status"
      aria-label="Draft recovery"
    >
      {warning !== null ? (
        <p className="editor-banner__warning" role="alert">
          {warning}
        </p>
      ) : null}
      {drafts.length > 0 ? (
        <>
          <p className="editor-banner__title">Unsaved draft found</p>
          <p className="editor-banner__hint">
            {disk === null
              ? 'The file is missing on disk. Drafts are saved in the app; Recover loads the draft as unsaved text.'
              : 'Drafts are saved in the app and never change the file until you save. Recover loads the draft as unsaved text and keeps its original file base.'}
          </p>
          <ul className="editor-banner__list">
            {drafts.map((draft) => {
              const stale = draft.stale || draftIsStale(draft, disk);
              return (
                <li key={draft.windowLabel} className="editor-banner__item">
                  <span className="editor-banner__text">
                    Draft from {draftWindowLabel(draft.windowLabel, currentWindow)} ·{' '}
                    {formatSavedAt(draft.savedAt)} · {contentByteLabel(draft.content)}
                    {stale ? ' · Based on an older file version' : ''}
                  </span>
                  <span className="editor-banner__actions">
                    <button
                      type="button"
                      className="create-studio__btn create-studio__btn--small"
                      disabled={busy}
                      onClick={() => onRecover(draft)}
                    >
                      Recover
                    </button>
                    <button
                      type="button"
                      className="create-studio__btn create-studio__btn--small"
                      disabled={busy}
                      onClick={() => onCompare(draft)}
                    >
                      Compare
                    </button>
                    <button
                      type="button"
                      className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
                      disabled={busy}
                      onClick={() => onDiscard(draft)}
                    >
                      Discard
                    </button>
                  </span>
                </li>
              );
            })}
          </ul>
        </>
      ) : null}
    </div>
  );
}
