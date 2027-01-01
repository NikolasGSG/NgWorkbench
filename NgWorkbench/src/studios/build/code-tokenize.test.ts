import { describe, expect, it } from 'vitest';

import {
  isLargeForHighlight,
  matchingBracket,
  occurrenceRanges,
  segmentsWithRanges,
  tokenizeCode,
  wordAtOffset,
} from './code-tokenize';

const SAMPLES = [
  '',
  'fn main() { println!("hi"); }\n',
  '// comment with "quotes"\nlet x = "a // not comment";\n',
  "/* block\ncomment */ const s = 'it\\'s';\n",
  '#!/bin/sh\necho hi # trailing\n',
  'let n = 42 + 0xFF + 1_000 + 3.14;\n',
  'if (x) { return foo(bar); } else { throw new Error("x"); }\n',
  'unterminated "string',
  '/* unterminated comment',
];

describe('tokenizeCode', () => {
  it('partitions every sample exactly (offsets contiguous, text preserved)', () => {
    for (const sample of SAMPLES) {
      const tokens = tokenizeCode(sample);
      expect(tokens.map((t) => t.text).join('')).toBe(sample);
      let at = 0;
      for (const t of tokens) {
        expect(t.start).toBe(at);
        at = t.end;
      }
      expect(at).toBe(sample.length);
    }
  });

  it('classifies comments, strings, keywords, and numbers', () => {
    const text = '// hi\nlet x = "str"; // tail\n/* b */ 42';
    const tokens = tokenizeCode(text);
    const kinds = tokens.map((t) => `${t.kind}:${t.text}`);
    expect(kinds).toContain('comment:// hi');
    expect(kinds).toContain('keyword:let');
    expect(kinds).toContain('string:"str"');
    expect(kinds).toContain('comment:// tail');
    expect(kinds).toContain('comment:/* b */');
    expect(kinds).toContain('number:42');
  });

  it('hash comments only at line start (Rust attributes stay code)', () => {
    const tokens = tokenizeCode('#[derive(Debug)]\n# heading\nx = 1 # trailing\n');
    const comments = tokens.filter((t) => t.kind === 'comment').map((t) => t.text);
    expect(comments).toEqual(['# heading']);
  });

  it('does not end strings on escaped quotes', () => {
    const tokens = tokenizeCode(`let s = "a\\"b"; let t = 1;`);
    const strings = tokens.filter((t) => t.kind === 'string').map((t) => t.text);
    expect(strings).toEqual(['"a\\"b"']);
  });
});

describe('wordAtOffset + occurrenceRanges', () => {
  const text = 'let count = count + count2 + recount;';

  it('finds the word on either side of the offset', () => {
    expect(wordAtOffset(text, 5)?.word).toBe('count');
    expect(wordAtOffset(text, 9)?.word).toBe('count'); // just after the word
    expect(wordAtOffset(text, 0)?.word).toBe('let');
    expect(wordAtOffset('  ', 1)).toBeNull();
    expect(wordAtOffset('42 + 1', 1)).toBeNull();
  });

  it('returns whole-word occurrences only, capped', () => {
    const ranges = occurrenceRanges(text, 5);
    expect(ranges).toHaveLength(2); // not count2, not recount
    expect(ranges[0]).toEqual({ start: 4, end: 9 });
    const many = 'x '.repeat(50) + 'x';
    expect(occurrenceRanges(many, 0, 5)).toHaveLength(5);
    expect(occurrenceRanges(text, 0)).toHaveLength(1); // "let" occurs once
  });
});

describe('matchingBracket', () => {
  it('matches nested pairs from either side', () => {
    const text = 'f(a, [b, {c}]);';
    expect(matchingBracket(text, 1)).toEqual({ open: 1, close: 13 });
    expect(matchingBracket(text, 13)).toEqual({ open: 1, close: 13 });
    expect(matchingBracket(text, 5)).toEqual({ open: 5, close: 12 });
  });

  it('ignores brackets in strings and comments', () => {
    const text = 'let s = "("; // )\nfoo(bar);';
    const open = text.indexOf('foo(') + 3;
    expect(matchingBracket(text, open)).toEqual({ open, close: text.indexOf(');') });
    expect(matchingBracket(text, text.indexOf('"(') + 1)).toBeNull();
  });

  it('returns null for unbalanced or non-bracket positions', () => {
    expect(matchingBracket('(open', 0)).toBeNull();
    expect(matchingBracket('plain text', 2)).toBeNull();
    expect(matchingBracket('([)]', 0)).toBeNull();
  });
});

describe('segmentsWithRanges', () => {
  it('splits tokens at range boundaries and flags highlighted parts', () => {
    const text = 'let count = 1;';
    const segments = segmentsWithRanges(tokenizeCode(text), [{ start: 4, end: 9 }]);
    expect(segments.map((s) => s.text).join('')).toBe(text);
    const highlighted = segments.filter((s) => s.highlighted);
    expect(highlighted.map((s) => s.text).join('')).toBe('count');
  });
});

describe('isLargeForHighlight', () => {
  it('flags by bytes and by lines', () => {
    expect(isLargeForHighlight('x'.repeat(600 * 1024))).toBe(true);
    expect(isLargeForHighlight('x\n'.repeat(10001))).toBe(true);
    expect(isLargeForHighlight('fn main() {}\n')).toBe(false);
  });
});
