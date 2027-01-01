// O-02.2 minimal macOS Cmd shortcut set (D-032). Pure resolver: the App
// shell owns the DOM listener and dispatch. Non-palette shortcuts yield to
// text fields so typing is never hijacked; Cmd+K always toggles the palette.

/// Keys handled by the shell resolver below. The editor shortcut sheet lists
/// these rows, so a shell shortcut change has one source of truth (E6).
export interface ShellShortcutRow {
  keys: string;
  label: string;
}

export const SHELL_SHORTCUTS: ShellShortcutRow[] = [
  { keys: '⌘/Ctrl+K', label: 'Open the command palette' },
  { keys: '⌘/Ctrl+W', label: 'Close the active tab' },
  { keys: '⌘/Ctrl+\\', label: 'Show or hide the inspector' },
  { keys: '⌘/Ctrl+Shift+N', label: 'Open a new window' },
  { keys: '⌘/Ctrl+1…9', label: 'Switch studio' },
];

export type ShortcutAction =
  | { type: 'palette' }
  | { type: 'studio'; index: number }
  | { type: 'close-tab' }
  | { type: 'toggle-inspector' }
  | { type: 'new-window' };

export interface ShortcutInput {
  key: string;
  metaKey: boolean;
  shiftKey: boolean;
  altKey: boolean;
  inTextField: boolean;
}

export function resolveShortcut(input: ShortcutInput, studioCount: number): ShortcutAction | null {
  if (!input.metaKey || input.altKey) return null;
  const key = input.key;

  if (key === 'k' || key === 'K') return { type: 'palette' };
  if (input.inTextField) return null;

  if (input.shiftKey) {
    if (key === 'N' || key === 'n') return { type: 'new-window' };
    return null;
  }
  if (key === '\\') return { type: 'toggle-inspector' };
  if (key === 'w') return { type: 'close-tab' };
  if (/^[1-9]$/.test(key)) {
    const index = Number(key) - 1;
    if (index < studioCount) return { type: 'studio', index };
  }
  return null;
}
