/// Pure draft session rules for the Create editors (E3, C6): autosave
/// scheduling (1.5 s idle and at least every configured interval) and
/// recovery choices (which drafts apply, auto-clear, confirmation, stale
/// base). No React, no IPC.
import type { ContainerConflict, ContainerDraft } from '../../core-api/types';
import { AUTOSAVE_MAX_SECONDS, AUTOSAVE_MIN_SECONDS } from './editor-settings';

export const AUTOSAVE_IDLE_MS = 1500;
export const DEFAULT_AUTOSAVE_SECONDS = 15;

export interface AutosaveClock {
  now: number;
  lastEditAt: number;
  /// First edit of the current dirty burst; anchors the interval deadline
  /// before any draft exists so continuous typing cannot starve autosave.
  firstEditAt: number;
  lastDraftAt: number | null;
  intervalSeconds: number;
}

/// Configured interval clamped to 5–300 s; invalid values fall back to 15 s.
export function autosaveIntervalSeconds(seconds: number): number {
  if (!Number.isFinite(seconds)) return DEFAULT_AUTOSAVE_SECONDS;
  return Math.min(Math.max(Math.round(seconds), AUTOSAVE_MIN_SECONDS), AUTOSAVE_MAX_SECONDS);
}

/// Milliseconds until the next draft write: 1.5 s after the last edit, but
/// never later than the configured interval after the last draft write (or
/// after the first edit of the dirty burst when no draft exists yet). Values
/// in the past clamp to 0 (write now).
export function nextDraftDelayMs(clock: AutosaveClock): number {
  const intervalMs = autosaveIntervalSeconds(clock.intervalSeconds) * 1000;
  const idleDeadline = clock.lastEditAt + AUTOSAVE_IDLE_MS;
  const anchor = clock.lastDraftAt ?? clock.firstEditAt;
  const deadline = Math.min(idleDeadline, anchor + intervalMs);
  return Math.max(0, deadline - clock.now);
}

export interface DraftRecoveryView {
  /// This window's differing draft, shown first.
  current: ContainerDraft | null;
  /// Differing drafts from other windows, newest first.
  others: ContainerDraft[];
  /// Drafts equal to the file on disk; the caller clears them silently.
  autoClear: ContainerDraft[];
}

/// Split listed drafts for an open container against the file text on disk:
/// equal drafts auto-clear, differing drafts are offered for recovery with
/// this window's draft first and other windows newest first. A null disk
/// content (missing/unreadable file) never auto-clears a draft.
export function classifyDrafts(
  drafts: ContainerDraft[],
  diskContent: string | null,
  currentWindowLabel: string,
): DraftRecoveryView {
  const autoClear: ContainerDraft[] = [];
  const applicable: ContainerDraft[] = [];
  for (const draft of drafts) {
    if (diskContent !== null && draft.content === diskContent) autoClear.push(draft);
    else applicable.push(draft);
  }
  applicable.sort(
    (a, b) => b.savedAt - a.savedAt || a.windowLabel.localeCompare(b.windowLabel),
  );
  const current = applicable.find((d) => d.windowLabel === currentWindowLabel) ?? null;
  const others = applicable.filter((d) => d.windowLabel !== currentWindowLabel);
  return { current, others, autoClear };
}

/// Banner order: this window's draft first, then the other windows.
export function orderedDrafts(view: DraftRecoveryView): ContainerDraft[] {
  return view.current === null ? view.others : [view.current, ...view.others];
}

/// Banner source text for a draft.
export function draftWindowLabel(windowLabel: string, currentWindowLabel: string): string {
  return windowLabel === currentWindowLabel ? 'this window' : `window ${windowLabel}`;
}

/// True when the file on disk no longer matches the draft's base mtime/size.
/// Mirrors `draft_is_stale` in Rust core/editor_store.rs. A draft with no
/// base was taken while the file was missing.
export function draftIsStale(
  draft: Pick<ContainerDraft, 'baseMtime' | 'baseSize'>,
  disk: { mtime: number; sizeBytes: number } | null,
): boolean {
  const hasMtime = draft.baseMtime !== null;
  const hasSize = draft.baseSize !== null;
  if (!hasMtime && !hasSize) return disk !== null;
  if (hasMtime && hasSize) {
    return disk === null || disk.mtime !== draft.baseMtime || disk.sizeBytes !== draft.baseSize;
  }
  return true;
}

export type RecoveryChoice = 'recover' | 'compare' | 'discard';

export interface RecoveryEffect {
  /// Load the draft text into the editor as unsaved text.
  loadsText: boolean;
  /// Keep or re-save the draft under this window so a close cannot lose it.
  keepsDraft: boolean;
  /// Open the two-sided compare view; text stays as it is.
  opensCompare: boolean;
  /// Remove the draft file from app data.
  removesDraft: boolean;
  /// Ask before replacing unsaved text already in the editor.
  needsConfirm: boolean;
}

/// What each recovery choice does. Recover replaces the editor text when it
/// has no unsaved edits and asks first while dirty. Compare changes no text
/// and no draft. Discard removes the draft and asks nothing.
export function recoveryEffect(choice: RecoveryChoice, dirty: boolean): RecoveryEffect {
  switch (choice) {
    case 'recover':
      return {
        loadsText: true,
        keepsDraft: true,
        opensCompare: false,
        removesDraft: false,
        needsConfirm: dirty,
      };
    case 'compare':
      return {
        loadsText: false,
        keepsDraft: true,
        opensCompare: true,
        removesDraft: false,
        needsConfirm: false,
      };
    case 'discard':
      return {
        loadsText: false,
        keepsDraft: false,
        opensCompare: false,
        removesDraft: true,
        needsConfirm: false,
      };
  }
}

/// Recover asks first when the editor has unsaved text; other choices never ask.
export function recoveryNeedsConfirm(choice: RecoveryChoice, dirty: boolean): boolean {
  return recoveryEffect(choice, dirty).needsConfirm;
}

export interface ConflictActionAvailability {
  /// Close the conflict view and keep the unsaved text (always allowed).
  keepEditing: boolean;
  /// Reload from disk: needs readable text on disk (discards local + draft).
  reload: boolean;
  /// Save mine as copy into a new container (always allowed).
  saveCopy: boolean;
  /// Overwrite the file: only a readable changed disk may be overwritten.
  overwrite: boolean;
  /// Recreate the file: only when the file is missing.
  recreate: boolean;
}

/// Which conflict actions can run for a conflict's disk state (E4).
export function conflictActionAvailability(conflict: ContainerConflict): ConflictActionAvailability {
  const readable = conflict.disk.exists && conflict.disk.content !== null;
  return {
    keepEditing: true,
    reload: readable,
    saveCopy: true,
    overwrite: readable,
    recreate: conflict.reason === 'missing' && !conflict.disk.exists,
  };
}

/// What Read-only mode changes (E6, C9): edits, Save, drafts, and edit tools
/// are off while Read-only is on; the text in memory stays intact.
export interface ReadOnlyEffect {
  editsDisabled: boolean;
  saveDisabled: boolean;
  draftsPaused: boolean;
  editToolsHidden: boolean;
}

export function readOnlyEffect(readOnly: boolean): ReadOnlyEffect {
  return readOnly
    ? { editsDisabled: true, saveDisabled: true, draftsPaused: true, editToolsHidden: true }
    : { editsDisabled: false, saveDisabled: false, draftsPaused: false, editToolsHidden: false };
}

/// One-line reason shown at the top of the conflict view.
export function conflictSummary(conflict: Pick<ContainerConflict, 'reason'>): string {
  switch (conflict.reason) {
    case 'changed':
      return 'The file changed on disk since it was opened.';
    case 'missing':
      return 'The file was deleted or moved on disk.';
    case 'unreadable':
      return 'The file on disk is not readable as text.';
    case 'too_large':
      return 'The file on disk is larger than the 2 MiB editor limit.';
  }
}
