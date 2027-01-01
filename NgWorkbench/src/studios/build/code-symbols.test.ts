import { describe, expect, it } from 'vitest';

import { extractSymbols, symbolForLine } from './code-symbols';

const SAMPLE = [
  'import { x } from "./x";',
  'export function fetchUser(id) {',
  '  const LIMIT = 10;',
  '}',
  'class ApiClient {',
  '  get(path) {',
  '    return path;',
  '  }',
  '}',
  'pub fn main() {',
  'fn helper() {}',
  'def python_thing():',
  'interface Shape {',
  'type Alias = string;',
  'let arrow = () => 1;',
].join('\n');

describe('extractSymbols', () => {
  it('finds declarations with kinds and lines', () => {
    const symbols = extractSymbols(SAMPLE);
    expect(symbols).toContainEqual({ name: 'fetchUser', kind: 'function', line: 2 });
    expect(symbols).toContainEqual({ name: 'LIMIT', kind: 'const', line: 3 });
    expect(symbols).toContainEqual({ name: 'ApiClient', kind: 'class', line: 5 });
    expect(symbols).toContainEqual({ name: 'get', kind: 'method', line: 6 });
    expect(symbols).toContainEqual({ name: 'main', kind: 'function', line: 10 });
    expect(symbols).toContainEqual({ name: 'helper', kind: 'function', line: 11 });
    expect(symbols).toContainEqual({ name: 'python_thing', kind: 'function', line: 12 });
    expect(symbols).toContainEqual({ name: 'Shape', kind: 'interface', line: 13 });
    expect(symbols).toContainEqual({ name: 'Alias', kind: 'type', line: 14 });
    expect(symbols).toContainEqual({ name: 'arrow', kind: 'const', line: 15 });
  });

  it('does not treat control flow as methods', () => {
    const symbols = extractSymbols('if (x) {\nwhile (y) {\nfor (;;) {\n');
    expect(symbols).toEqual([]);
  });

  it('symbolForLine returns the enclosing/last symbol', () => {
    const symbols = extractSymbols(SAMPLE);
    expect(symbolForLine(symbols, 1)).toBeNull();
    expect(symbolForLine(symbols, 2)?.name).toBe('fetchUser');
    expect(symbolForLine(symbols, 7)?.name).toBe('get');
    expect(symbolForLine(symbols, 99)?.name).toBe('arrow');
  });
});
