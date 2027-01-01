/// Pure status-bar formatting for the shared editor frame (E1). No React,
/// no IPC. Each kind reports a position and a context detail; the status bar
/// adds byte size and saved state/time.
import { formatBytes, utf8ByteLength } from './container-format';
import { lineColumnAt } from './editor-input';

export type EditorPosition =
  | { kind: 'document'; line: number; column: number }
  | { kind: 'slides'; slideIndex: number; slideCount: number }
  | { kind: 'spreadsheet'; cell: string; range: string | null }
  | { kind: 'canvas'; selected: number; nodes: number; edges: number };

export interface EditorStatus {
  position: EditorPosition | null;
  detail: string | null;
}

const DASH = '—';

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/// Line and 1-based column of a caret offset in document text. Offsets are
/// clamped to the text; non-finite values show the first line.
export function documentLineColumn(
  text: string,
  caret: number,
): { line: number; column: number } {
  return lineColumnAt(text, caret);
}

/// Left-hand status label: `Ln 12, Col 4`, `Slide 3 of 12`, `B4` / `B4:D9`,
/// `2 nodes selected · 14 nodes · 21 links`. Invalid or empty positions show
/// an em dash.
export function formatPositionLabel(position: EditorPosition | null): string {
  if (position === null) return DASH;
  switch (position.kind) {
    case 'document': {
      if (
        !Number.isFinite(position.line) ||
        !Number.isFinite(position.column) ||
        position.line < 1 ||
        position.column < 1
      ) {
        return DASH;
      }
      return `Ln ${Math.floor(position.line)}, Col ${Math.floor(position.column)}`;
    }
    case 'slides': {
      if (
        !Number.isFinite(position.slideCount) ||
        !Number.isFinite(position.slideIndex) ||
        position.slideCount < 1
      ) {
        return DASH;
      }
      const count = Math.floor(position.slideCount);
      const index = Math.min(Math.max(Math.floor(position.slideIndex), 0), count - 1);
      return `Slide ${index + 1} of ${count}`;
    }
    case 'spreadsheet': {
      const cell = position.cell.trim();
      if (cell === '') return DASH;
      const range = position.range?.trim() ?? '';
      return range === '' ? cell : range;
    }
    case 'canvas': {
      if (!Number.isFinite(position.nodes) || position.nodes < 1) return DASH;
      const selected = Number.isFinite(position.selected)
        ? Math.max(0, Math.floor(position.selected))
        : 0;
      const edges = Number.isFinite(position.edges) ? Math.max(0, Math.floor(position.edges)) : 0;
      return `${plural(selected, 'node', 'nodes')} selected · ${plural(position.nodes, 'node', 'nodes')} · ${plural(edges, 'link', 'links')}`;
    }
  }
}

/// Context detail for a document: word count and (optionally) reading time.
export function wordCountLabel(words: number, readingMinutes: number | null): string {
  if (!Number.isFinite(words) || words < 0) return DASH;
  const safeWords = Math.floor(words);
  const wordsText = plural(safeWords, 'word', 'words');
  if (readingMinutes === null || !Number.isFinite(readingMinutes) || readingMinutes <= 0) {
    return wordsText;
  }
  const minutes = Math.max(1, Math.round(readingMinutes));
  return `${wordsText} · ${minutes} min read`;
}

/// Local clock time for a save timestamp (epoch ms); invalid values show an
/// em dash.
export function formatSavedAt(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return DASH;
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return DASH;
  return date.toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}

/// Right-hand saved-state text: saving, unsaved (with the last draft time
/// when one exists), or `Saved HH:MM`.
export function savedStateLabel(state: {
  dirty: boolean;
  saving: boolean;
  savedAtMs: number | null;
  draftAtMs?: number | null;
}): string {
  if (state.saving) return 'Saving…';
  if (state.dirty) {
    const draftAt = state.draftAtMs ?? null;
    if (draftAt !== null && Number.isFinite(draftAt)) {
      return `Unsaved changes · draft ${formatSavedAt(draftAt)}`;
    }
    return 'Unsaved changes';
  }
  return `Saved ${formatSavedAt(state.savedAtMs)}`;
}

/// UTF-8 byte size of the current editor text.
export function contentByteLabel(text: string): string {
  return formatBytes(utf8ByteLength(text));
}
