/// Pure formatting and validation helpers for the Create studio (Stage B).
/// No React, no IPC.
import type {
  ContainerInfo,
  ContainerKind,
  ContainerTemplate,
  TrashedContainerInfo,
} from '../../core-api/types';

export const CONTAINER_KINDS: ContainerKind[] = [
  'document',
  'slides',
  'spreadsheet',
  'canvas',
];

export const CONTAINER_KIND_LABELS: Record<ContainerKind, string> = {
  document: 'Document',
  slides: 'Slides',
  spreadsheet: 'Spreadsheet',
  canvas: 'Canvas',
};

/// Where each kind keeps its starter file and what format that file uses.
export const CONTAINER_KIND_HINTS: Record<ContainerKind, string> = {
  document: 'Markdown file (.md) in documents/.',
  slides: 'Markdown outline (.md) in slides/.',
  spreadsheet: 'CSV file (.csv) in spreadsheets/.',
  canvas: 'JSON node/edge skeleton (.canvas) in canvases/.',
};

const KIND_NOUNS: Record<ContainerKind, [string, string]> = {
  document: ['document', 'documents'],
  slides: ['deck', 'decks'],
  spreadsheet: ['spreadsheet', 'spreadsheets'],
  canvas: ['canvas', 'canvases'],
};

export const MAX_CONTAINER_TITLE_CHARS = 120;

export function isContainerKind(value: string): value is ContainerKind {
  return (CONTAINER_KINDS as string[]).includes(value);
}

/// Display label for a container kind; unknown values pass through unchanged.
export function kindLabel(kind: string): string {
  return isContainerKind(kind) ? CONTAINER_KIND_LABELS[kind] : kind;
}

/// Starter-file hint for a known kind, or an empty string.
export function kindHint(kind: string): string {
  return isContainerKind(kind) ? CONTAINER_KIND_HINTS[kind] : '';
}

/// Validate a new-container title; returns the first error message or null.
export function validateContainerTitle(input: string): string | null {
  const trimmed = input.trim();
  if (trimmed.length === 0) return 'Enter a title for the container.';
  if (trimmed.length > MAX_CONTAINER_TITLE_CHARS) {
    return `Titles can be at most ${MAX_CONTAINER_TITLE_CHARS} characters.`;
  }
  return null;
}

/// Human-readable file size; null, negative, or non-finite values show "—".
export function formatBytes(bytes: number | null): string {
  if (bytes === null || !Number.isFinite(bytes) || bytes < 0) return '—';
  if (bytes < 1024) return `${Math.floor(bytes)} B`;
  const units = ['KB', 'MB', 'GB'];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(1)} ${units[unit]}`;
}

/// Local calendar date for a file modification time; null/invalid show "—".
export function formatMtime(ms: number | null): string {
  if (ms === null) return '—';
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleDateString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
  });
}

/// Whether the container's file is on disk.
export function fileStatusLabel(container: ContainerInfo): string {
  return container.exists ? 'File found' : 'File missing';
}

/// "2 documents, 1 spreadsheet, 1 canvas" — item counts by kind, in kind order.
export function summarizeTemplateItems(template: ContainerTemplate): string {
  const counts = new Map<ContainerKind, number>();
  for (const item of template.items) {
    counts.set(item.kind, (counts.get(item.kind) ?? 0) + 1);
  }
  return CONTAINER_KINDS.filter((kind) => counts.has(kind))
    .map((kind) => {
      const count = counts.get(kind) ?? 0;
      const [singular, plural] = KIND_NOUNS[kind];
      return `${count} ${count === 1 ? singular : plural}`;
    })
    .join(', ');
}

/// Title of the built-in editor for each kind.
export const EDITOR_LABELS: Record<ContainerKind, string> = {
  document: 'Document editor',
  slides: 'Slides editor',
  spreadsheet: 'Spreadsheet editor',
  canvas: 'Canvas editor',
};

export function editorLabel(kind: string): string {
  return isContainerKind(kind) ? EDITOR_LABELS[kind] : 'Editor';
}

/// Number of lines in editor text; empty text has zero lines.
export function lineCount(text: string): number {
  if (text === '') return 0;
  return text.split('\n').length;
}

/// UTF-8 size in bytes (matches the backend editor limit check).
export function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}

/// Status text for a Trash row: ready, record only, or the reason it cannot be
/// restored.
export function trashStatusLabel(
  entry: Pick<TrashedContainerInfo, 'canRestore' | 'bytesAvailable' | 'reason'>,
): string {
  if (!entry.canRestore) return entry.reason ?? 'Unavailable';
  return entry.bytesAvailable ? 'Ready to restore' : 'Record only (Trash file missing)';
}

export interface EditorShortcut {
  keys: string;
  label: string;
}

/// Editor-specific keyboard shortcuts shown in the shell help. Save and
/// Focus-mode exit are shared by every editor and listed by the shell.
export const EDITOR_SHORTCUTS: Record<ContainerKind, EditorShortcut[]> = {
  document: [
    { keys: '⌘/Ctrl+B / I / K / E', label: 'Bold, italic, link, inline code' },
    { keys: '⌘/Ctrl+F', label: 'Open find and replace' },
    { keys: 'Enter / Shift+Enter (Find box)', label: 'Next / previous match' },
  ],
  slides: [
    { keys: '← / → or Space (Presenter)', label: 'Previous / next slide' },
    { keys: 'Home / End (Presenter)', label: 'First / last slide' },
    { keys: 'Esc (Presenter)', label: 'Exit Presenter view' },
  ],
  spreadsheet: [
    { keys: 'Arrows / Shift+Arrows', label: 'Move active cell / extend selection' },
    { keys: 'Type, Enter, or F2', label: 'Edit the active cell' },
    { keys: 'Tab / Shift+Tab', label: 'Commit and move right / left' },
    { keys: 'Esc (while editing)', label: 'Cancel the cell edit' },
    { keys: '⌘/Ctrl+C / V', label: 'Copy / paste tab-separated blocks' },
    { keys: 'Delete / Backspace', label: 'Clear the selected cells' },
    { keys: '⌘/Ctrl+Z / Shift+Z', label: 'Undo / redo' },
  ],
  canvas: [
    { keys: 'Arrows / Shift+Arrows', label: 'Nudge selected node (16 px with Snap on; Shift forces 16 px)' },
    { keys: 'Delete / Backspace', label: 'Delete selected node and its links' },
    { keys: '⌘/Ctrl+D', label: 'Duplicate selected node' },
    { keys: '⌘/Ctrl+Z / Shift+Z', label: 'Undo / redo' },
    { keys: 'Drag empty canvas / wheel', label: 'Pan the view' },
    { keys: '⌘/Ctrl+wheel', label: 'Zoom around the pointer' },
    { keys: 'Esc', label: 'Deselect the node' },
  ],
};
