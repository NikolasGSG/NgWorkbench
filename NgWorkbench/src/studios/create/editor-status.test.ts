import { describe, it, expect } from 'vitest';
import {
  contentByteLabel,
  documentLineColumn,
  formatPositionLabel,
  formatSavedAt,
  savedStateLabel,
  wordCountLabel,
  type EditorPosition,
} from './editor-status';

describe('documentLineColumn', () => {
  it('reports line 1, column 1 at the start and counts newlines', () => {
    expect(documentLineColumn('', 0)).toEqual({ line: 1, column: 1 });
    expect(documentLineColumn('hello\nworld', 0)).toEqual({ line: 1, column: 1 });
    expect(documentLineColumn('hello\nworld', 5)).toEqual({ line: 1, column: 6 });
    expect(documentLineColumn('hello\nworld', 6)).toEqual({ line: 2, column: 1 });
    expect(documentLineColumn('hello\nworld', 11)).toEqual({ line: 2, column: 6 });
  });

  it('clamps out-of-range offsets and treats CRLF by its newline', () => {
    expect(documentLineColumn('a\r\nb', 4)).toEqual({ line: 2, column: 2 });
    expect(documentLineColumn('abc', -5)).toEqual({ line: 1, column: 1 });
    expect(documentLineColumn('abc', 99)).toEqual({ line: 1, column: 4 });
    expect(documentLineColumn('abc', Number.NaN)).toEqual({ line: 1, column: 1 });
  });
});

describe('formatPositionLabel', () => {
  it('formats every kind and falls back to an em dash', () => {
    const cases: Array<[EditorPosition | null, string]> = [
      [null, '—'],
      [{ kind: 'document', line: 12, column: 4 }, 'Ln 12, Col 4'],
      [{ kind: 'slides', slideIndex: 2, slideCount: 12 }, 'Slide 3 of 12'],
      [{ kind: 'spreadsheet', cell: 'B4', range: null }, 'B4'],
      [{ kind: 'spreadsheet', cell: 'B4', range: 'B4:D9' }, 'B4:D9'],
      [
        { kind: 'canvas', selected: 2, nodes: 14, edges: 21 },
        '2 nodes selected · 14 nodes · 21 links',
      ],
      [
        { kind: 'canvas', selected: 1, nodes: 1, edges: 0 },
        '1 node selected · 1 node · 0 links',
      ],
    ];
    for (const [position, label] of cases) {
      expect(formatPositionLabel(position)).toBe(label);
    }
  });

  it('rejects empty or invalid positions', () => {
    expect(formatPositionLabel({ kind: 'document', line: 0, column: 1 })).toBe('—');
    expect(formatPositionLabel({ kind: 'slides', slideIndex: 0, slideCount: 0 })).toBe('—');
    expect(formatPositionLabel({ kind: 'spreadsheet', cell: '  ', range: null })).toBe('—');
    expect(formatPositionLabel({ kind: 'canvas', selected: 0, nodes: 0, edges: 0 })).toBe('—');
  });

  it('clamps the slide index into the deck', () => {
    expect(formatPositionLabel({ kind: 'slides', slideIndex: 99, slideCount: 3 })).toBe(
      'Slide 3 of 3',
    );
    expect(formatPositionLabel({ kind: 'slides', slideIndex: -4, slideCount: 3 })).toBe(
      'Slide 1 of 3',
    );
  });
});

describe('wordCountLabel', () => {
  it('shows words and optional reading time', () => {
    expect(wordCountLabel(0, null)).toBe('0 words');
    expect(wordCountLabel(1, null)).toBe('1 word');
    expect(wordCountLabel(201, 2)).toBe('201 words · 2 min read');
    expect(wordCountLabel(5, null)).toBe('5 words');
    expect(wordCountLabel(Number.NaN, null)).toBe('—');
  });
});

describe('saved state labels', () => {
  it('formats local clock time and rejects invalid timestamps', () => {
    const ms = new Date(2026, 11, 30, 14, 5).getTime();
    const expected = new Date(ms).toLocaleTimeString(undefined, {
      hour: '2-digit',
      minute: '2-digit',
    });
    expect(formatSavedAt(ms)).toBe(expected);
    expect(formatSavedAt(null)).toBe('—');
    expect(formatSavedAt(Number.NaN)).toBe('—');
  });

  it('prefers saving, then dirty, then the saved time', () => {
    const ms = new Date(2026, 11, 30, 14, 5).getTime();
    expect(savedStateLabel({ dirty: true, saving: true, savedAtMs: ms })).toBe('Saving…');
    expect(savedStateLabel({ dirty: true, saving: false, savedAtMs: ms })).toBe(
      'Unsaved changes',
    );
    expect(
      savedStateLabel({ dirty: true, saving: false, savedAtMs: ms, draftAtMs: ms }),
    ).toBe(`Unsaved changes · draft ${formatSavedAt(ms)}`);
    expect(
      savedStateLabel({ dirty: true, saving: false, savedAtMs: ms, draftAtMs: Number.NaN }),
    ).toBe('Unsaved changes');
    expect(
      savedStateLabel({ dirty: false, saving: false, savedAtMs: ms, draftAtMs: ms }),
    ).toBe(`Saved ${formatSavedAt(ms)}`);
  });
});

describe('contentByteLabel', () => {
  it('shows a UTF-8 byte size', () => {
    expect(contentByteLabel('')).toBe('0 B');
    expect(contentByteLabel('abc')).toBe('3 B');
    expect(contentByteLabel('é')).toBe('2 B');
  });
});
