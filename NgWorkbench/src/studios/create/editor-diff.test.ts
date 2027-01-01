import { describe, it, expect } from 'vitest';
import { DIFF_MAX_EDITS, diffText, normalizeNewlines, wordDiff } from './editor-diff';

describe('newline normalization', () => {
  it('normalizes CRLF and lone CR to LF', () => {
    expect(normalizeNewlines('a\r\nb\rc\n')).toBe('a\nb\nc\n');
  });

  it('treats CRLF and LF copies as identical', () => {
    const diff = diffText('a\r\nb\r\nc', 'a\nb\nc');
    expect(diff.tooLarge).toBe(false);
    expect(diff.added).toBe(0);
    expect(diff.removed).toBe(0);
    expect(diff.unchanged).toBe(3);
    expect(diff.rows).toEqual([]);
    expect(diffText('a\rb', 'a\nb').edits).toBe(0);
  });
});

describe('line diff', () => {
  it('reports additions with new line numbers', () => {
    const diff = diffText('a\nb', 'a\nb\nc\nd');
    expect(diff.added).toBe(2);
    expect(diff.removed).toBe(0);
    expect(diff.unchanged).toBe(2);
    const visible = diff.rows.filter((row) => row.kind !== 'gap');
    expect(visible.map((row) => row.kind)).toEqual(['same', 'same', 'added', 'added']);
    const added = visible.filter((row) => row.kind === 'added');
    expect(
      added.map((row) => (row.kind === 'added' ? [row.newLine, row.text] : null)),
    ).toEqual([
      [3, 'c'],
      [4, 'd'],
    ]);
  });

  it('reports removals and handles empty inputs', () => {
    const diff = diffText('a\nb\nc', 'a\nc');
    expect(diff.removed).toBe(1);
    expect(diff.added).toBe(0);
    expect(diff.unchanged).toBe(2);
    const removed = diff.rows.find((row) => row.kind === 'removed');
    expect(
      removed !== undefined && removed.kind === 'removed'
        ? [removed.oldLine, removed.text]
        : null,
    ).toEqual([2, 'b']);
    expect(diffText('', '').rows).toEqual([]);
    expect(diffText('', 'new').added).toBe(1);
    expect(diffText('old', '').removed).toBe(1);
  });

  it('pairs changed lines and adds word-level segments', () => {
    const diff = diffText('a\nhello brave world\nc', 'a\nhello big world\nc');
    expect(diff.added).toBe(1);
    expect(diff.removed).toBe(1);
    expect(diff.unchanged).toBe(2);
    const changed = diff.rows.find((row) => row.kind === 'changed');
    if (changed === undefined || changed.kind !== 'changed') {
      throw new Error('expected a changed row');
    }
    expect([changed.oldLine, changed.newLine]).toEqual([2, 2]);
    expect(changed.removedText).toBe('hello brave world');
    expect(changed.addedText).toBe('hello big world');
    expect(changed.words).toEqual([
      { kind: 'same', text: 'hello ' },
      { kind: 'removed', text: 'brave' },
      { kind: 'added', text: 'big' },
      { kind: 'same', text: ' world' },
    ]);
  });

  it('collapses long unchanged runs into gap rows', () => {
    const oldLines = Array.from({ length: 20 }, (_, i) => `line ${i}`);
    const newLines = [...oldLines];
    newLines[10] = 'line ten';
    const diff = diffText(oldLines.join('\n'), newLines.join('\n'));
    expect(diff.tooLarge).toBe(false);
    expect(diff.rows.some((row) => row.kind === 'gap')).toBe(true);
    const sameCount = diff.rows.filter((row) => row.kind === 'same').length;
    expect(sameCount).toBeLessThanOrEqual(4);
    expect(diff.unchanged).toBe(19);
  });

  it('trims common prefix and suffix before the cell cap', () => {
    const prefix = Array.from({ length: 1200 }, (_, i) => `prefix ${i}`);
    const suffix = Array.from({ length: 1200 }, (_, i) => `suffix ${i}`);
    const oldText = [...prefix, 'old middle', ...suffix].join('\n');
    const newText = [...prefix, 'new middle', ...suffix].join('\n');
    // Without prefix/suffix trim this would be 2401 × 2401 > the cell cap.
    const diff = diffText(oldText, newText);
    expect(diff.tooLarge).toBe(false);
    expect(diff.added).toBe(1);
    expect(diff.removed).toBe(1);
    expect(diff.unchanged).toBe(2400);
    expect(diff.rows.some((row) => row.kind === 'changed')).toBe(true);
  });

  it('returns too large when the trimmed middle exceeds the cell cap', () => {
    const oldText = Array.from({ length: 1500 }, (_, i) => `old ${i}`).join('\n');
    const newText = Array.from({ length: 1500 }, (_, i) => `new ${i}`).join('\n');
    const diff = diffText(oldText, newText);
    expect(diff.tooLarge).toBe(true);
    expect(diff.rows).toEqual([]);
    expect(diff.oldLines).toBe(1500);
    expect(diff.newLines).toBe(1500);
  });

  it('returns too large when the edit count exceeds the edit cap', () => {
    const lines = Array.from({ length: DIFF_MAX_EDITS + 1 }, (_, i) => `line ${i}`).join('\n');
    const diff = diffText(lines, '');
    expect(diff.tooLarge).toBe(true);
    expect(diff.removed).toBe(DIFF_MAX_EDITS + 1);
    expect(diff.edits).toBe(DIFF_MAX_EDITS + 1);
    expect(diff.rows).toEqual([]);
    // At the cap the diff still renders.
    const atCap = Array.from({ length: DIFF_MAX_EDITS }, (_, i) => `line ${i}`).join('\n');
    const ok = diffText(atCap, '');
    expect(ok.tooLarge).toBe(false);
    expect(ok.edits).toBe(DIFF_MAX_EDITS);
  });

  it('keeps word diff reconstructable for small and large word changes', () => {
    const oldLine = 'alpha beta gamma delta epsilon';
    const newLine = 'alpha zeta gamma theta epsilon';
    const segments = wordDiff(oldLine, newLine);
    expect(segments.filter((s) => s.kind !== 'added').map((s) => s.text).join('')).toBe(oldLine);
    expect(segments.filter((s) => s.kind !== 'removed').map((s) => s.text).join('')).toBe(newLine);
    // Completely different long lines fall back but still reconstruct both.
    const a = Array.from({ length: 300 }, (_, i) => `a${i}`).join(' ');
    const b = Array.from({ length: 300 }, (_, i) => `b${i}`).join(' ');
    const big = wordDiff(a, b);
    expect(big.filter((s) => s.kind !== 'added').map((s) => s.text).join('')).toBe(a);
    expect(big.filter((s) => s.kind !== 'removed').map((s) => s.text).join('')).toBe(b);
  });
});
