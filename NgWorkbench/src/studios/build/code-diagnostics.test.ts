import { describe, expect, it } from 'vitest';
import {
  clearRepoDiagnostics,
  diagnosticSeverityByLine,
  diagnosticsForFile,
  diagnosticTextRanges,
  getRepoDiagnostics,
  parseDiagnostics,
  setRepoDiagnostics,
  subscribeRepoDiagnostics,
} from './code-diagnostics';

describe('code-diagnostics parsers (N6 / X10)', () => {
  it('parses rustc/cargo errors and warnings with workingDir prefix', () => {
    const out = [
      'error[E0308]: mismatched types',
      '  --> src/core/build.rs:42:13',
      '   |',
      'warning: unused variable: `x`',
      '  --> src/main.rs:9:9',
      'error: could not compile `app`',
    ].join('\n');
    const items = parseDiagnostics(out, 'src-tauri');
    expect(items).toEqual([
      {
        path: 'src-tauri/src/core/build.rs',
        line: 42,
        col: 13,
        severity: 'error',
        message: 'mismatched types',
        source: 'rustc',
      },
      {
        path: 'src-tauri/src/main.rs',
        line: 9,
        col: 9,
        severity: 'warning',
        message: 'unused variable: `x`',
        source: 'rustc',
      },
    ]);
  });

  it('parses tsc both default and pretty formats', () => {
    const out = [
      "src/app.ts(12,5): error TS2322: Type 'string' is not assignable to type 'number'.",
      'src/util.ts:7:3 - warning TS6133: unused var.',
    ].join('\n');
    const items = parseDiagnostics(out);
    expect(items).toHaveLength(2);
    expect(items[0]).toMatchObject({ path: 'src/app.ts', line: 12, col: 5, severity: 'error', source: 'tsc' });
    expect(items[1]).toMatchObject({ path: 'src/util.ts', line: 7, col: 3, severity: 'warning', source: 'tsc' });
  });

  it('parses pytest traceback and short lines', () => {
    const out = [
      '  File "tests/test_math.py", line 19, in test_add',
      '    assert add(1, 2) == 4',
      'AssertionError: expected 4',
      'tests/test_other.py:5: ValueError: bad input',
    ].join('\n');
    const items = parseDiagnostics(out);
    expect(items).toEqual([
      {
        path: 'tests/test_math.py',
        line: 19,
        col: null,
        severity: 'error',
        message: 'AssertionError: expected 4',
        source: 'pytest',
      },
      {
        path: 'tests/test_other.py',
        line: 5,
        col: null,
        severity: 'error',
        message: 'ValueError: bad input',
        source: 'pytest',
      },
    ]);
  });

  it('parses generic path:line fallback while ignoring URLs and timestamps', () => {
    const out = [
      'https://example.com:443: not a file',
      '12:34:56: timestamp line',
      'src/parser.c:10:4: warning: implicit cast',
      'src/parser.c:10:4: warning: implicit cast', // duplicate ignored
    ].join('\n');
    const items = parseDiagnostics(out);
    expect(items).toEqual([
      {
        path: 'src/parser.c',
        line: 10,
        col: 4,
        severity: 'warning',
        message: 'warning: implicit cast',
        source: 'generic',
      },
    ]);
  });

  it('filters per file, ranks line severities, computes text ranges, and notifies subscribers', () => {
    const items = [
      { path: 'src/a.ts', line: 2, col: 1, severity: 'warning' as const, message: 'w', source: 'tsc' as const },
      { path: 'src/a.ts', line: 2, col: 5, severity: 'error' as const, message: 'e', source: 'tsc' as const },
      { path: 'src/b.ts', line: 1, col: 1, severity: 'error' as const, message: 'other', source: 'tsc' as const },
    ];
    const forA = diagnosticsForFile(items, 'src/a.ts');
    expect(forA).toHaveLength(2);
    expect(diagnosticSeverityByLine(forA).get(2)).toBe('error');

    const text = 'line1\n  badCall();\nline3';
    expect(diagnosticTextRanges(text, forA)).toEqual([{ start: 8, end: 18 }]);

    const seen: number[] = [];
    const off = subscribeRepoDiagnostics('repo-1', (snap) => seen.push(snap?.items.length ?? -1));
    setRepoDiagnostics('repo-1', 'Typecheck', items);
    expect(getRepoDiagnostics('repo-1')?.items).toHaveLength(3);
    clearRepoDiagnostics('repo-1');
    off();
    expect(seen).toEqual([3, -1]);
  });
});
