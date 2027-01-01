/// Pure dirty-tab guard decisions (E1). No React, no IPC.
import { tabKey, type TabRef } from './state';

/// Result of an editor's save attempt; `error` is shown when `ok` is false.
export interface SaveResult {
  ok: boolean;
  error?: string | null;
  /// The save opened a conflict view instead of finishing; the guard closes so
  /// only the conflict view is on screen.
  conflict?: boolean;
}

/// What the mounted container editor registers with the workspace: a dirty
/// check, a save that resolves after the write attempt, and a discard.
export interface EditorGuard {
  isDirty: () => boolean;
  save: () => Promise<SaveResult>;
  /// Discard unsaved text; resolves after this window's draft is cleared so
  /// an approved window close can wait for cleanup before destroying it.
  discard: () => Promise<void> | void;
  /// Best-effort draft write before an approved window close (E3).
  flushDraft?: () => Promise<void> | void;
}

/// An action that would unload the guarded tab. `ref` is the tab whose guard
/// decides; `target` (or `studioId`) is where the action goes on success.
export type GuardedAction =
  | { kind: 'close'; ref: TabRef }
  | { kind: 'window'; ref: TabRef }
  | { kind: 'activate'; ref: TabRef; target: TabRef }
  | { kind: 'studio'; ref: TabRef; studioId: string }
  | { kind: 'open'; ref: TabRef; target: TabRef };

/// A guarded action held while the Save / Discard / Cancel dialog is open.
export interface PendingGuard {
  action: GuardedAction;
  title: string;
}

export type GuardChoice = 'save' | 'discard' | 'cancel';

export interface GuardResolution {
  proceed: boolean;
  error: string | null;
}

/// Ask only when a guard exists and reports unsaved changes.
export function shouldAskBeforeLeaving(guard: EditorGuard | null | undefined): boolean {
  return guard !== null && guard !== undefined && guard.isDirty();
}

/// Whether a pending guarded action belongs to the tab that shows the dialog.
export function guardTargetsTab(action: GuardedAction, tab: TabRef): boolean {
  return tabKey(action.ref) === tabKey(tab);
}

/// Dialog title and message for a pending action; an empty title falls back to
/// "this tab".
export function guardPrompt(
  action: GuardedAction,
  tabTitle: string,
): { title: string; message: string } {
  const trimmed = tabTitle.trim();
  const name = trimmed === '' ? 'this tab' : `“${trimmed}”`;
  const ending =
    action.kind === 'close'
      ? 'before closing the tab?'
      : action.kind === 'window'
        ? 'before closing the window?'
        : 'before leaving it?';
  return {
    title: 'Unsaved changes',
    message: `Save changes to ${name} ${ending}`,
  };
}

/// Decide whether the guarded action may run after the user's choice. Save
/// proceeds only on success; Cancel never proceeds; Discard always proceeds.
/// A failed save keeps its error text.
export function guardProceeds(
  choice: GuardChoice,
  result: SaveResult | null,
): GuardResolution {
  if (choice === 'cancel') return { proceed: false, error: null };
  if (choice === 'discard') return { proceed: true, error: null };
  if (result !== null && result.ok) return { proceed: true, error: null };
  return { proceed: false, error: result?.error ?? null };
}
