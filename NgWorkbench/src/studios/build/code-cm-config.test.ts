import { describe, expect, it } from 'vitest';
import {
  buildCmDiagnostics,
  languageExtensionForPath,
  languageLabelForPath,
  normalizeSnippetTemplate,
} from './code-cm-config';
import type { CodeDiagnostic } from './code-diagnostics';

describe('code-cm-config', () => {
  it('maps file extensions to language labels and CodeMirror extensions', () => {
    expect(languageLabelForPath('src/main.rs')).toBe('Rust');
    expect(languageLabelForPath('src/App.tsx')).toBe('TSX');
    expect(languageLabelForPath('scripts/check.py')).toBe('Python');
    expect(languageLabelForPath('README.md')).toBe('Markdown');
    expect(languageLabelForPath('notes.txt')).toBe('Plain text');

    expect(languageExtensionForPath('src/main.rs')).toHaveLength(1);
    expect(languageExtensionForPath('src/App.tsx')).toHaveLength(1);
    expect(languageExtensionForPath('data/config.yaml')).toHaveLength(1);
    expect(languageExtensionForPath('notes.txt')).toHaveLength(0);
  });

  it('converts diagnostics to clamped CodeMirror lint ranges', () => {
    const text = 'fn main() {\n    let broken = 1;\n}\n';
    const diags: CodeDiagnostic[] = [
      {
        path: 'src/main.rs',
        line: 2,
        col: 9,
        severity: 'error',
        message: 'unused variable',
        source: 'rustc',
      },
      {
        path: 'src/main.rs',
        line: 99,
        col: null,
        severity: 'warning',
        message: 'past eof',
        source: 'generic',
      },
    ];
    const mapped = buildCmDiagnostics(text, diags);
    expect(mapped).toHaveLength(2);
    expect(text.slice(mapped[0].from, mapped[0].to)).toBe('broken');
    expect(mapped[0].severity).toBe('error');
    expect(mapped[1].from).toBeLessThanOrEqual(text.length);
    expect(mapped[1].to).toBeLessThanOrEqual(text.length);
    expect(mapped[1].severity).toBe('warning');
  });

  it('normalizes $1 placeholders for CodeMirror snippets while keeping ${1:default}', () => {
    expect(normalizeSnippetTemplate('fn $1($2) { ${3:todo} }')).toBe(
      'fn ${1}(${2}) { ${3:todo} }',
    );
  });
});
