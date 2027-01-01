import { describe, it, expect } from 'vitest';
import { SHELL_SHORTCUTS, resolveShortcut } from '../../shell/shortcuts';
import { CONTAINER_KINDS, EDITOR_SHORTCUTS } from './container-format';
import {
  READ_ONLY_SAVE_ERROR,
  SHARED_SHORTCUTS,
  dirtyCloseDecision,
  editorCommandEnabled,
  editorCommandLabel,
  editorCommands,
  editorShortcutSheet,
  filterEditorCommands,
  type EditorCommandContext,
  type EditorCommandId,
} from './editor-commands';

const base: EditorCommandContext = {
  kind: 'document',
  hasDoc: true,
  dirty: true,
  saving: false,
  readOnly: false,
  focusMode: false,
  modalOpen: false,
};

const allIds: EditorCommandId[] = [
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

describe('editorCommands enablement (E6)', () => {
  it('needs an open document and no open modal', () => {
    for (const id of allIds) {
      expect(editorCommandEnabled(id, { ...base, hasDoc: false })).toBe(false);
      expect(editorCommandEnabled(id, { ...base, modalOpen: true })).toBe(false);
    }
  });

  it('enables Save and Discard only when dirty and not read-only', () => {
    expect(editorCommandEnabled('save', base)).toBe(true);
    expect(editorCommandEnabled('discard', base)).toBe(true);
    expect(editorCommandEnabled('save', { ...base, dirty: false })).toBe(false);
    expect(editorCommandEnabled('discard', { ...base, dirty: false })).toBe(false);
    expect(editorCommandEnabled('save', { ...base, saving: true })).toBe(false);
    expect(editorCommandEnabled('save', { ...base, readOnly: true })).toBe(false);
    expect(editorCommandEnabled('discard', { ...base, readOnly: true })).toBe(false);
  });

  it('disables Reload while saving or read-only and keeps it when clean', () => {
    expect(editorCommandEnabled('reload', { ...base, dirty: false })).toBe(true);
    expect(editorCommandEnabled('reload', { ...base, saving: true })).toBe(false);
    expect(editorCommandEnabled('reload', { ...base, readOnly: true })).toBe(false);
  });

  it('keeps view, panel, Focus, and Read-only commands in read-only', () => {
    const readOnly = { ...base, readOnly: true };
    for (const id of [
      'focus',
      'read-only',
      'history',
      'activity',
      'settings',
      'shortcuts',
      'find',
    ] as EditorCommandId[]) {
      expect(editorCommandEnabled(id, readOnly)).toBe(true);
    }
  });

  it('offers Find only for Document, the editor with a find bar', () => {
    expect(editorCommandEnabled('find', base)).toBe(true);
    for (const kind of ['slides', 'spreadsheet', 'canvas', null] as const) {
      expect(editorCommandEnabled('find', { ...base, kind })).toBe(false);
    }
  });

  it('lists all commands in fixed order with labels and keys', () => {
    const list = editorCommands(base);
    expect(list.map((c) => c.id)).toEqual(allIds);
    expect(list.every((c) => c.hint === 'Editor')).toBe(true);
    const save = list.find((c) => c.id === 'save');
    expect(save?.label).toBe('Save changes');
    expect(save?.keys).toBe('⌘/Ctrl+S');
    expect(list.find((c) => c.id === 'find')?.keys).toBe('⌘/Ctrl+F');
    expect(list.find((c) => c.id === 'shortcuts')?.keys).toBe('?');
    expect(list.find((c) => c.id === 'focus')?.keys).toBe('');
  });
});

describe('editor command labels and filtering (E6)', () => {
  it('shows the action a toggle will take', () => {
    expect(editorCommandLabel('focus', base)).toBe('Enter Focus mode');
    expect(editorCommandLabel('focus', { ...base, focusMode: true })).toBe('Exit Focus mode');
    expect(editorCommandLabel('read-only', base)).toBe('Turn Read-only on');
    expect(editorCommandLabel('read-only', { ...base, readOnly: true })).toBe(
      'Turn Read-only off',
    );
    expect(editorCommandLabel('save', { ...base, saving: true })).toBe('Saving…');
  });

  it('filters case-insensitively on label, hint, and keys', () => {
    const list = editorCommands(base);
    expect(filterEditorCommands(list, 'SAVE').map((c) => c.id)).toEqual(['save', 'discard']);
    expect(filterEditorCommands(list, '⌘/Ctrl+F').map((c) => c.id)).toEqual(['find']);
    expect(filterEditorCommands(list, 'platform').length).toBe(0);
    expect(filterEditorCommands(list, 'editor').map((c) => c.id)).toEqual(allIds);
    expect(filterEditorCommands(list, '  ').map((c) => c.id)).toEqual(allIds);
    expect(filterEditorCommands(list, 'read').map((c) => c.id)).toEqual(['read-only']);
  });
});

describe('shortcut sheet metadata (E6)', () => {
  it('every shared row has keys and a label', () => {
    for (const row of SHARED_SHORTCUTS) {
      expect(row.keys.trim().length).toBeGreaterThan(0);
      expect(row.label.trim().length).toBeGreaterThan(0);
    }
  });

  it('includes Save, palette, shortcuts, Focus exit, close tab, and studio switching', () => {
    const labels = SHARED_SHORTCUTS.map((row) => row.label).join(' | ');
    expect(labels).toContain('Save changes');
    expect(labels).toContain('command palette');
    expect(labels).toContain('Show keyboard shortcuts');
    expect(labels).toContain('Exit Focus mode');
    expect(labels).toContain('Close the active tab');
    expect(labels).toContain('Switch studio');
  });

  it('lists every shell shortcut row in the shared sheet and has a row for every shell action', () => {
    for (const row of SHELL_SHORTCUTS) expect(SHARED_SHORTCUTS).toContainEqual(row);
    const keys = new Set(SHARED_SHORTCUTS.map((row) => row.keys));
    const action = (key: string, shiftKey = false) =>
      resolveShortcut({ key, metaKey: true, shiftKey, altKey: false, inTextField: false }, 6);
    expect(action('k')).toEqual({ type: 'palette' });
    expect(action('w')).toEqual({ type: 'close-tab' });
    expect(action('\\')).toEqual({ type: 'toggle-inspector' });
    expect(action('N', true)).toEqual({ type: 'new-window' });
    expect(action('1')).toEqual({ type: 'studio', index: 0 });
    for (const key of ['⌘/Ctrl+K', '⌘/Ctrl+W', '⌘/Ctrl+\\', '⌘/Ctrl+Shift+N', '⌘/Ctrl+1…9']) {
      expect(keys.has(key)).toBe(true);
    }
  });

  it('gives a non-empty sheet with shared plus editor keys for every kind', () => {
    for (const kind of CONTAINER_KINDS) {
      expect(EDITOR_SHORTCUTS[kind].length).toBeGreaterThan(0);
      const sheet = editorShortcutSheet(kind);
      for (const shared of SHARED_SHORTCUTS) {
        expect(sheet.some((row) => row.keys === shared.keys && row.label === shared.label)).toBe(
          true,
        );
      }
      for (const editorRow of EDITOR_SHORTCUTS[kind]) {
        expect(sheet.some((row) => row.keys === editorRow.keys && row.label === editorRow.label)).toBe(
          true,
        );
      }
    }
  });

  it('lists Find only in the Document sheet and never duplicates a row', () => {
    const document = editorShortcutSheet('document');
    expect(document.filter((row) => row.keys === '⌘/Ctrl+F')).toEqual([
      { keys: '⌘/Ctrl+F', label: 'Open find and replace' },
    ]);
    const ids = document.map((row) => `${row.keys}|${row.label}`);
    expect(new Set(ids).size).toBe(ids.length);
    for (const kind of ['slides', 'spreadsheet', 'canvas'] as const) {
      expect(editorShortcutSheet(kind).some((row) => row.keys === '⌘/Ctrl+F')).toBe(false);
    }
  });

  it('returns shared keys only when no editor kind is known yet', () => {
    const sheet = editorShortcutSheet(null);
    expect(sheet).toEqual(SHARED_SHORTCUTS);
  });
});

describe('dirty-close decisions with Read-only (E6)', () => {
  it('proceeds at once for a clean tab regardless of choice', () => {
    expect(dirtyCloseDecision({ readOnly: true, dirty: false, choice: 'save' })).toEqual({
      proceed: true,
      error: null,
    });
  });

  it('Cancel never proceeds and Discard always proceeds', () => {
    expect(dirtyCloseDecision({ readOnly: false, dirty: true, choice: 'cancel' })).toEqual({
      proceed: false,
      error: null,
    });
    expect(dirtyCloseDecision({ readOnly: true, dirty: true, choice: 'discard' })).toEqual({
      proceed: true,
      error: null,
    });
  });

  it('refuses Save while read-only with a clear message', () => {
    expect(
      dirtyCloseDecision({
        readOnly: true,
        dirty: true,
        choice: 'save',
        saveResult: { ok: true },
      }),
    ).toEqual({ proceed: false, error: READ_ONLY_SAVE_ERROR });
  });

  it('Save proceeds on success and keeps the error on failure', () => {
    expect(
      dirtyCloseDecision({
        readOnly: false,
        dirty: true,
        choice: 'save',
        saveResult: { ok: true },
      }),
    ).toEqual({ proceed: true, error: null });
    expect(
      dirtyCloseDecision({
        readOnly: false,
        dirty: true,
        choice: 'save',
        saveResult: { ok: false, error: 'Disk full.' },
      }),
    ).toEqual({ proceed: false, error: 'Disk full.' });
    expect(
      dirtyCloseDecision({ readOnly: false, dirty: true, choice: 'save', saveResult: null }),
    ).toEqual({ proceed: false, error: 'Could not save the changes.' });
  });
});
