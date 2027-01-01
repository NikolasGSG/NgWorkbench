import { describe, it, expect } from 'vitest';
import {
  effectiveNeedle,
  findLiteralMatches,
  locateMatch,
  splitSnippet,
} from './editor-search-location';

describe('literal matching', () => {
  it('finds case-insensitive non-overlapping matches with exact indexes', () => {
    const matches = findLiteralMatches('Needle one, NEEDLE two, needle', 'needle');
    expect(matches.map((m) => m.index)).toEqual([0, 12, 24]);
    expect(matches.every((m) => m.length === 6)).toBe(true);
    expect(findLiteralMatches('aaaa', 'aa').map((m) => m.index)).toEqual([0, 2]);
    expect(findLiteralMatches('abc', '')).toEqual([]);
  });

  it('keeps indexes stable with multi-byte and accented text', () => {
    const text = 'héllo needle — ünïcode';
    const matches = findLiteralMatches(text, 'NEEDLE');
    expect(matches).toHaveLength(1);
    expect(text.slice(matches[0].index, matches[0].index + matches[0].length)).toBe('needle');
  });

  it('falls back to the first word when the full phrase is absent', () => {
    expect(effectiveNeedle('alpha beta gamma', 'alpha beta')).toBe('alpha beta');
    expect(effectiveNeedle('alpha only', 'alpha beta')).toBe('alpha');
    expect(effectiveNeedle('anything', '   ')).toBe('');
  });
});

describe('document locations', () => {
  it('maps the match ordinal to line, column, and offset', () => {
    const text = '# Title\n\nFirst needle here.\nSecond line with needle.\n';
    const first = locateMatch('document', text, 'needle', 0);
    expect(first).toEqual({ kind: 'text', line: 3, column: 7, offset: 15, length: 6 });
    const second = locateMatch('document', text, 'needle', 1);
    expect(second).toMatchObject({ kind: 'text', line: 4, column: 18 });
    expect(locateMatch('document', text, 'needle', 2)).toBeNull();
    expect(locateMatch('document', text, 'absent', 0)).toBeNull();
  });

  it('uses the first word of a multi-word query when needed', () => {
    const loc = locateMatch('document', 'line one\nalpha only', 'alpha beta', 0);
    expect(loc).toMatchObject({ kind: 'text', line: 2, column: 1, offset: 9 });
  });
});

describe('slides locations', () => {
  const outline = '# Deck needle\n\n## First needle\n- bullet with needle\n\n## Second\n- tail needle\n';

  it('locates deck title, slide title, and bullet matches', () => {
    expect(locateMatch('slides', outline, 'needle', 0)).toEqual({
      kind: 'slide',
      slide: 0,
      line: 1,
    });
    expect(locateMatch('slides', outline, 'needle', 1)).toEqual({
      kind: 'slide',
      slide: 0,
      line: 3,
    });
    expect(locateMatch('slides', outline, 'needle', 2)).toEqual({
      kind: 'slide',
      slide: 0,
      line: 4,
    });
    expect(locateMatch('slides', outline, 'needle', 3)).toEqual({
      kind: 'slide',
      slide: 1,
      line: 7,
    });
  });

  it('returns null for out-of-range matches and invalid outlines', () => {
    expect(locateMatch('slides', outline, 'needle', 4)).toBeNull();
    expect(locateMatch('slides', '  indented\n## Slide', 'indented', 0)).toBeNull();
  });
});

describe('spreadsheet locations', () => {
  const csv = 'Item,Note\nAlpha,"quoted needle\nsecond needle line"\nBeta,needle\n';

  it('locates cells by row, column, and ref including quoted multiline cells', () => {
    expect(locateMatch('spreadsheet', csv, 'needle', 0)).toEqual({
      kind: 'cell',
      row: 1,
      col: 1,
      ref: 'B2',
    });
    expect(locateMatch('spreadsheet', csv, 'needle', 1)).toEqual({
      kind: 'cell',
      row: 1,
      col: 1,
      ref: 'B2',
    });
    expect(locateMatch('spreadsheet', csv, 'needle', 2)).toEqual({
      kind: 'cell',
      row: 2,
      col: 1,
      ref: 'B3',
    });
    expect(locateMatch('spreadsheet', csv, 'needle', 3)).toBeNull();
  });

  it('returns null for a malformed sheet', () => {
    expect(locateMatch('spreadsheet', 'a,"unclosed\nb,c', 'a', 0)).toBeNull();
  });
});

describe('canvas locations', () => {
  const json = JSON.stringify(
    {
      nodes: [
        { id: 'n1', title: 'Needle node', x: 0, y: 0 },
        { id: 'n2', title: 'Other', x: 10, y: 0 },
      ],
      edges: [{ id: 'e1', from: 'n1', to: 'n2', label: 'needle link' }],
    },
    null,
    2,
  );

  it('locates node titles first, then edge labels', () => {
    expect(locateMatch('canvas', json, 'needle', 0)).toEqual({ kind: 'node', id: 'n1' });
    expect(locateMatch('canvas', json, 'needle', 1)).toEqual({ kind: 'edge', id: 'e1' });
    expect(locateMatch('canvas', json, 'needle', 2)).toBeNull();
  });

  it('returns null for invalid canvas JSON', () => {
    expect(locateMatch('canvas', '{not json', 'needle', 0)).toBeNull();
  });

  it('rejects negative or non-integer ordinals', () => {
    expect(locateMatch('document', 'needle', 'needle', -1)).toBeNull();
    expect(locateMatch('document', 'needle', 'needle', 1.5)).toBeNull();
  });
});

describe('snippets', () => {
  it('splits bracketed snippets into parts', () => {
    expect(splitSnippet('…Find the [needle] here…')).toEqual({
      before: '…Find the ',
      match: 'needle',
      after: ' here…',
    });
    expect(splitSnippet('no markers')).toBeNull();
    expect(splitSnippet('only [open')).toBeNull();
  });
});
