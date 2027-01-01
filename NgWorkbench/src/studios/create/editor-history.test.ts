import { describe, expect, it } from 'vitest';
import {
  DEFAULT_HISTORY_LIMIT,
  canRedoHistory,
  canUndoHistory,
  commitHistoryChange,
  createHistory,
  previewHistory,
  pushHistory,
  redoHistory,
  undoHistory,
} from './editor-history';

describe('editor history', () => {
  it('starts empty and records undo/redo steps', () => {
    let h = createHistory('a');
    expect(canUndoHistory(h)).toBe(false);
    expect(canRedoHistory(h)).toBe(false);
    h = pushHistory(h, 'b');
    h = pushHistory(h, 'c');
    expect(h.past).toEqual(['a', 'b']);
    expect(h.present).toBe('c');
    expect(canUndoHistory(h)).toBe(true);

    h = undoHistory(h);
    expect(h.present).toBe('b');
    expect(canRedoHistory(h)).toBe(true);
    h = redoHistory(h);
    expect(h.present).toBe('c');
    expect(h.future).toEqual([]);
    expect(undoHistory(undoHistory(undoHistory(h))).present).toBe('a');
    expect(redoHistory(createHistory('a')).present).toBe('a');
  });

  it('ignores no-op pushes and clears the redo future on a new edit', () => {
    let h = createHistory({ n: 1 });
    const same = pushHistory(h, h.present);
    expect(same).toBe(h);
    h = pushHistory(h, { n: 2 });
    h = undoHistory(h);
    expect(h.future).toHaveLength(1);
    h = pushHistory(h, { n: 3 });
    expect(h.future).toEqual([]);
    expect(h.past).toHaveLength(1);
  });

  it('caps the undo stack and keeps the most recent steps', () => {
    let h = createHistory(0, 3);
    for (let i = 1; i <= 5; i++) h = pushHistory(h, i);
    expect(h.past).toEqual([2, 3, 4]);
    expect(h.limit).toBe(3);
    expect(createHistory(0).limit).toBe(DEFAULT_HISTORY_LIMIT);
    expect(createHistory(0, 0).limit).toBe(DEFAULT_HISTORY_LIMIT);
    expect(createHistory(0, Number.NaN).limit).toBe(DEFAULT_HISTORY_LIMIT);
  });

  it('coalesces consecutive pushes with the same key', () => {
    let h = createHistory('start');
    h = pushHistory(h, 'ab', { coalesceKey: 'title' });
    h = pushHistory(h, 'abc', { coalesceKey: 'title' });
    h = pushHistory(h, 'abcd', { coalesceKey: 'title' });
    expect(h.past).toEqual(['start']);
    expect(h.present).toBe('abcd');
    h = pushHistory(h, 'other', { coalesceKey: 'other-field' });
    expect(h.past).toEqual(['start', 'abcd']);
    // A null key never coalesces, even after another null-key push.
    h = pushHistory(h, 'x');
    h = pushHistory(h, 'y');
    expect(h.past).toHaveLength(4);
    // Undo clears the coalescing run so a later edit becomes a new step.
    h = undoHistory(h);
    h = pushHistory(h, 'z', { coalesceKey: 'other-field' });
    expect(h.past.length).toBeGreaterThan(0);
    expect(h.future).toEqual([]);
  });

  it('turns a previewed drag into one undo step', () => {
    let h = createHistory({ x: 0 });
    const before = h.present;
    h = previewHistory(h, { x: 5 });
    h = previewHistory(h, { x: 10 });
    expect(h.present).toEqual({ x: 10 });
    expect(h.past).toEqual([]);
    h = commitHistoryChange(h, before);
    expect(h.past).toEqual([{ x: 0 }]);
    expect(h.present).toEqual({ x: 10 });

    // A gesture that ends where it started records nothing.
    let unchanged = createHistory({ x: 0 });
    const start = unchanged.present;
    unchanged = previewHistory(unchanged, { x: 3 });
    unchanged = previewHistory(unchanged, start);
    unchanged = commitHistoryChange(unchanged, start);
    expect(unchanged.past).toEqual([]);

    // Previewing keeps the redo future until the gesture commits.
    let withFuture = pushHistory(createHistory(0), 1);
    withFuture = undoHistory(withFuture);
    withFuture = previewHistory(withFuture, 2);
    expect(withFuture.future).toEqual([1]);
    withFuture = commitHistoryChange(withFuture, 0);
    expect(withFuture.future).toEqual([]);
  });

  it('keeps a separate present when the caller mutates its own copy', () => {
    const first = { items: ['a'] };
    let h = createHistory(first);
    const second = { items: ['a', 'b'] };
    h = pushHistory(h, second);
    h = undoHistory(h);
    expect(h.present).toBe(first);
    expect(h.present.items).toEqual(['a']);
  });
});
