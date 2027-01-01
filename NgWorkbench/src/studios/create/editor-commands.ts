/// Pure editor command metadata and decisions for E6 (C3, C4, C9): palette
/// command descriptors, enablement, labels, palette filtering, dirty-close
/// decisions with Read-only, and the complete shortcut sheet. No React, no IPC.
import type { ContainerKind } from '../../core-api/types';
import { SHELL_SHORTCUTS } from '../../shell/shortcuts';
import type { GuardChoice, SaveResult } from '../../workspace/close-guard';
import { EDITOR_SHORTCUTS, type EditorShortcut } from './container-format';

export type EditorCommandId =
  | 'save'
  | 'find'
  | 'focus'
  | 'read-only'
  | 'history'
  | 'activity'
  | 'settings'
  | 'shortcuts'
  | 'discard'
  | 'reload';

/// State that decides which editor commands exist and can run.
export interface EditorCommandContext {
  kind: ContainerKind | null;
  hasDoc: boolean;
  dirty: boolean;
  saving: boolean;
  readOnly: boolean;
  focusMode: boolean;
  /// A dialog, conflict view, or recovery prompt is open.
  modalOpen: boolean;
}

/// One palette command descriptor for the active editor.
export interface EditorCommandDescriptor {
  id: EditorCommandId;
  label: string;
  hint: string;
  keys: string;
  enabled: boolean;
}

/// Message used when Save is refused because Read-only is on.
export const READ_ONLY_SAVE_ERROR =
  'Read-only is on. Turn it off to save, or discard the changes.';

/// Keys shared by every editor and the shell, listed first in the shortcut
/// sheet. Shell rows come from the shell resolver's own list so the two
/// cannot drift; Find lives only in the Document editor list until the other
/// editors get their own find bars (E11–E15).
export const SHARED_SHORTCUTS: EditorShortcut[] = [
  { keys: '⌘/Ctrl+S', label: 'Save changes' },
  SHELL_SHORTCUTS[0],
  { keys: '?', label: 'Show keyboard shortcuts' },
  { keys: 'Esc (Focus mode)', label: 'Exit Focus mode' },
  ...SHELL_SHORTCUTS.slice(1),
];

/// Enablement for one editor command. Commands need an open document and no
/// open modal. Read-only turns off Save, Discard, and Reload; view and panel
/// commands stay available.
export function editorCommandEnabled(
  id: EditorCommandId,
  ctx: EditorCommandContext,
): boolean {
  if (!ctx.hasDoc || ctx.modalOpen) return false;
  switch (id) {
    case 'save':
    case 'discard':
      return ctx.dirty && !ctx.saving && !ctx.readOnly;
    case 'reload':
      return !ctx.saving && !ctx.readOnly;
    case 'find':
      // Document is the only editor with an in-editor find bar in this slice.
      return ctx.kind === 'document';
    case 'focus':
    case 'read-only':
    case 'history':
    case 'activity':
    case 'settings':
    case 'shortcuts':
      return true;
  }
}

/// Label for one editor command; toggles show the action they will perform.
export function editorCommandLabel(id: EditorCommandId, ctx: EditorCommandContext): string {
  switch (id) {
    case 'save':
      return ctx.saving ? 'Saving…' : 'Save changes';
    case 'find':
      return 'Find in file';
    case 'focus':
      return ctx.focusMode ? 'Exit Focus mode' : 'Enter Focus mode';
    case 'read-only':
      return ctx.readOnly ? 'Turn Read-only off' : 'Turn Read-only on';
    case 'history':
      return 'Show version history';
    case 'activity':
      return 'Show activity';
    case 'settings':
      return 'Open editor settings';
    case 'shortcuts':
      return 'Show keyboard shortcuts';
    case 'discard':
      return 'Discard unsaved changes';
    case 'reload':
      return 'Reload from disk';
  }
}

const COMMAND_ORDER: EditorCommandId[] = [
  'save',
  'find',
  'focus',
  'read-only',
  'history',
  'activity',
  'settings',
  'shortcuts',
  'discard',
  'reload',
];

function commandKeys(id: EditorCommandId, ctx: EditorCommandContext): string {
  switch (id) {
    case 'save':
      return '⌘/Ctrl+S';
    case 'find':
      return '⌘/Ctrl+F';
    case 'focus':
      return ctx.focusMode ? 'Esc exits' : '';
    case 'shortcuts':
      return '?';
    default:
      return '';
  }
}

/// All editor palette commands in fixed order with labels and enablement.
export function editorCommands(ctx: EditorCommandContext): EditorCommandDescriptor[] {
  return COMMAND_ORDER.map((id) => ({
    id,
    label: editorCommandLabel(id, ctx),
    hint: 'Editor',
    keys: commandKeys(id, ctx),
    enabled: editorCommandEnabled(id, ctx),
  }));
}

/// Case-insensitive palette filter over label, hint, and keys (same rule as
/// the shell palette, extended with keys so "⌘s" finds Save).
export function filterEditorCommands<T extends { label: string; hint: string; keys?: string }>(
  commands: readonly T[],
  query: string,
): T[] {
  const needle = query.trim().toLowerCase();
  if (needle === '') return [...commands];
  return commands.filter(
    (command) =>
      command.label.toLowerCase().includes(needle) ||
      command.hint.toLowerCase().includes(needle) ||
      (command.keys ?? '').toLowerCase().includes(needle),
  );
}

/// Result of a choice in the shared Save / Discard / Cancel close dialog.
export interface DirtyCloseDecision {
  proceed: boolean;
  error: string | null;
}

/// Dirty-tab close decision with Read-only considered. A clean tab proceeds
/// at once; Cancel never proceeds; Discard always proceeds; Save proceeds only
/// when it succeeds and is refused while Read-only is on.
export function dirtyCloseDecision(input: {
  readOnly: boolean;
  dirty: boolean;
  choice: GuardChoice;
  saveResult?: SaveResult | null;
}): DirtyCloseDecision {
  if (!input.dirty) return { proceed: true, error: null };
  if (input.choice === 'cancel') return { proceed: false, error: null };
  if (input.choice === 'discard') return { proceed: true, error: null };
  if (input.readOnly) return { proceed: false, error: READ_ONLY_SAVE_ERROR };
  const result = input.saveResult ?? null;
  if (result !== null && result.ok) return { proceed: true, error: null };
  return { proceed: false, error: result?.error ?? 'Could not save the changes.' };
}

/// Complete shortcut sheet for one editor kind: shared shell/editor keys
/// first, then the current editor's keys. Duplicate key+label rows are kept
/// once.
export function editorShortcutSheet(kind: ContainerKind | null): EditorShortcut[] {
  const editorRows = kind === null ? [] : EDITOR_SHORTCUTS[kind];
  const seen = new Set<string>();
  const rows: EditorShortcut[] = [];
  for (const row of [...SHARED_SHORTCUTS, ...editorRows]) {
    const id = `${row.keys}|${row.label}`;
    if (seen.has(id)) continue;
    seen.add(id);
    rows.push({ keys: row.keys, label: row.label });
  }
  return rows;
}
