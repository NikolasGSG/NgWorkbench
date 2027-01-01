import { describe, expect, it } from 'vitest';

import { applyReplacements, findMatches, nextMatchIndex } from './code-find';

describe('findMatches literal', () => {
  it('finds all literal occurrences honoring case', () => {
    const text = 'Foo foo FOO';
    const ci = findMatches(text, 'foo', { caseSensitive: false, useRegex: false });
    expect(ci.ok && ci.matches).toHaveLength(3);
    const cs = findMatches(text, 'foo', { caseSensitive: true, useRegex: false });
    expect(cs.ok && cs.matches).toEqual([{ start: 4, end: 7 }]);
  });

  it('treats the query literally when regex is off', () => {
    const result = findMatches('a+b axb', 'a+b', { caseSensitive: true, useRegex: false });
    expect(result.ok && result.matches).toEqual([{ start: 0, end: 3 }]);
  });
});

describe('findMatches regex', () => {
  it('supports patterns and reports invalid regex as an error', () => {
    const result = findMatches('a1 b22 c333', '\\d+', { caseSensitive: true, useRegex: true });
    expect(result.ok && result.matches.map((m) => m.end - m.start)).toEqual([1, 2, 3]);
    const bad = findMatches('text', '(', { caseSensitive: true, useRegex: true });
    expect(bad.ok).toBe(false);
  });

  it('empty query matches nothing; zero-width patterns terminate', () => {
    expect(findMatches('abc', '', { caseSensitive: true, useRegex: true })).toEqual({ ok: true, matches: [] });
    const zw = findMatches('ab', '(?:)', { caseSensitive: true, useRegex: true });
    expect(zw.ok).toBe(true);
  });
});

describe('nextMatchIndex + applyReplacements', () => {
  const matches = [
    { start: 0, end: 3 },
    { start: 10, end: 13 },
    { start: 20, end: 23 },
  ];

  it('navigates with wrapping', () => {
    expect(nextMatchIndex(matches, 0, 1)).toBe(0);
    expect(nextMatchIndex(matches, 1, 1)).toBe(1);
    expect(nextMatchIndex(matches, 99, 1)).toBe(0);
    expect(nextMatchIndex(matches, 15, -1)).toBe(1);
    expect(nextMatchIndex(matches, 0, -1)).toBe(2);
    expect(nextMatchIndex([], 0, 1)).toBe(-1);
  });

  it('replaces all ranges right-to-left', () => {
    expect(applyReplacements('foo bar foo', [{ start: 0, end: 3 }, { start: 8, end: 11 }], 'baz')).toBe('baz bar baz');
  });
});
