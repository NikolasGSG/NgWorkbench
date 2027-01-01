import { describe, expect, it } from 'vitest';

import {
  applyDeleteBackward,
  applyDeleteForward,
  applyInsert,
  columnSelections,
  nextOccurrenceRange,
} from './code-cursors';

describe('applyInsert', () => {
  it('replaces every selection and reports cursors in order', () => {
    const result = applyInsert('foo bar foo', [{ start: 0, end: 3 }, { start: 8, end: 11 }], 'baz');
    expect(result.text).toBe('baz bar baz');
    expect(result.cursors).toEqual([3, 11]);
  });

  it('inserts at collapsed cursors', () => {
    const result = applyInsert('ab\ncd', [{ start: 1, end: 1 }, { start: 4, end: 4 }], 'X');
    expect(result.text).toBe('aXb\ncXd');
    expect(result.cursors).toEqual([2, 6]);
  });
});

describe('deletes', () => {
  it('backspace deletes ranges or the preceding char', () => {
    expect(applyDeleteBackward('hello world', [{ start: 6, end: 11 }]).text).toBe('hello ');
    expect(applyDeleteBackward('ab', [{ start: 2, end: 2 }]).text).toBe('a');
    const multi = applyDeleteBackward('aXbXc', [{ start: 2, end: 2 }, { start: 4, end: 4 }]);
    expect(multi.text).toBe('abc');
    expect(multi.cursors).toEqual([1, 2]);
  });

  it('delete-forward deletes ranges or the following char', () => {
    expect(applyDeleteForward('hello', [{ start: 0, end: 0 }]).text).toBe('ello');
    expect(applyDeleteForward('hello world', [{ start: 6, end: 11 }]).text).toBe('hello ');
    const multi = applyDeleteForward('aXbXc', [{ start: 1, end: 1 }, { start: 3, end: 3 }]);
    expect(multi.text).toBe('abc');
    expect(multi.cursors).toEqual([1, 2]);
  });
});

describe('nextOccurrenceRange', () => {
  it('finds the next occurrence after an offset, wrapping around', () => {
    const text = 'count and count and count';
    expect(nextOccurrenceRange(text, 'count', 0, [])).toEqual({ start: 10, end: 15 });
    expect(nextOccurrenceRange(text, 'count', 20, [])).toEqual({ start: 0, end: 5 });
    expect(nextOccurrenceRange(text, 'count', 0, [{ start: 10, end: 15 }])).toEqual({ start: 20, end: 25 });
    expect(nextOccurrenceRange(text, 'zzz', 0, [])).toBeNull();
  });
});

describe('columnSelections', () => {
  it('builds one range per line between anchor and focus columns', () => {
    const text = 'abcd\nefgh\nijkl';
    // Anchor at line0 col1 (offset 1), focus at line2 col3 (offset 13).
    expect(columnSelections(text, 1, 13)).toEqual([
      { start: 1, end: 3 },
      { start: 6, end: 8 },
      { start: 11, end: 13 },
    ]);
    // Reversed direction yields the same rectangle.
    expect(columnSelections(text, 13, 1)).toEqual(columnSelections(text, 1, 13));
  });

  it('clamps to shorter lines', () => {
    const text = 'longline\nx\nlongline';
    const ranges = columnSelections(text, 2, 19);
    expect(ranges[1]).toEqual({ start: 10, end: 10 }); // 'x' line clamps to its end
  });
});
