import { describe, expect, it } from 'vitest';

import { applyTabstops, languageForPath, parseSourceRef } from './code-snippets';

describe('applyTabstops', () => {
  it('expands numbered stops and defaults in tab order', () => {
    const result = applyTabstops('fn $1(${2:name}: ${3:Type}) { $0 }');
    expect(result.text).toBe('fn (name: Type) {  }');
    expect(result.stops.map((s) => s.index)).toEqual([1, 2, 3, 0]);
    expect(result.text.slice(result.stops[1].start, result.stops[1].end)).toBe('name');
  });

  it('handles no tabstops and bare $0', () => {
    expect(applyTabstops('plain code')).toEqual({ text: 'plain code', stops: [] });
    const end = applyTabstops('abc$0');
    expect(end.text).toBe('abc');
    expect(end.stops).toEqual([{ start: 3, end: 3, index: 0 }]);
  });

  it('orders repeated indices by position', () => {
    const result = applyTabstops('$2 $1 $2');
    expect(result.stops.map((s) => s.index)).toEqual([1, 2, 2]);
  });
});

describe('languageForPath', () => {
  it('maps common extensions and unknowns', () => {
    expect(languageForPath('src/main.rs')).toBe('rust');
    expect(languageForPath('a/b.tsx')).toBe('typescriptreact');
    expect(languageForPath('script.py')).toBe('python');
    expect(languageForPath('Makefile')).toBe('');
    expect(languageForPath('.gitignore')).toBe('');
    expect(languageForPath('data.zzz')).toBe('');
  });
});

describe('parseSourceRef', () => {
  it('parses path:line and plain paths', () => {
    expect(parseSourceRef('src/main.rs:42')).toEqual({ path: 'src/main.rs', line: 42 });
    expect(parseSourceRef('README.md')).toEqual({ path: 'README.md', line: null });
    expect(parseSourceRef('  ')).toBeNull();
    expect(parseSourceRef('')).toBeNull();
  });
});
