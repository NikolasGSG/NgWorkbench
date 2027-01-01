/// Pure CodeMirror 6 configuration helpers (BI-3): language detection,
/// token-only syntax highlight classes, diagnostic range mapping, and
/// snippet tabstop conversion.
import type { Extension } from '@codemirror/state';
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import { tags as t } from '@lezer/highlight';
import type { Diagnostic } from '@codemirror/lint';
import { javascript } from '@codemirror/lang-javascript';
import { rust } from '@codemirror/lang-rust';
import { python } from '@codemirror/lang-python';
import { json } from '@codemirror/lang-json';
import { markdown } from '@codemirror/lang-markdown';
import { html } from '@codemirror/lang-html';
import { css } from '@codemirror/lang-css';
import { sql } from '@codemirror/lang-sql';
import { yaml } from '@codemirror/lang-yaml';
import { cpp } from '@codemirror/lang-cpp';
import { go } from '@codemirror/lang-go';
import type { CodeDiagnostic } from './code-diagnostics';

function extOf(path: string): string {
  const base = path.split('/').pop() ?? path;
  const dot = base.lastIndexOf('.');
  return dot > 0 ? base.slice(dot + 1).toLowerCase() : '';
}

/// Human-readable language label for the editor status bar.
export function languageLabelForPath(path: string): string {
  switch (extOf(path)) {
    case 'rs':
      return 'Rust';
    case 'ts':
      return 'TypeScript';
    case 'tsx':
      return 'TSX';
    case 'js':
    case 'mjs':
    case 'cjs':
      return 'JavaScript';
    case 'jsx':
      return 'JSX';
    case 'py':
      return 'Python';
    case 'json':
    case 'jsonc':
      return 'JSON';
    case 'md':
    case 'markdown':
      return 'Markdown';
    case 'html':
    case 'htm':
      return 'HTML';
    case 'svg':
      return 'SVG';
    case 'css':
      return 'CSS';
    case 'sql':
      return 'SQL';
    case 'yml':
    case 'yaml':
      return 'YAML';
    case 'c':
    case 'h':
      return 'C';
    case 'cc':
    case 'cpp':
    case 'cxx':
    case 'hpp':
      return 'C++';
    case 'go':
      return 'Go';
    default:
      return 'Plain text';
  }
}

/// Lezer language extension matching the file extension.
export function languageExtensionForPath(path: string): Extension[] {
  switch (extOf(path)) {
    case 'rs':
      return [rust()];
    case 'ts':
      return [javascript({ typescript: true })];
    case 'tsx':
      return [javascript({ typescript: true, jsx: true })];
    case 'js':
    case 'mjs':
    case 'cjs':
      return [javascript()];
    case 'jsx':
      return [javascript({ jsx: true })];
    case 'py':
      return [python()];
    case 'json':
    case 'jsonc':
      return [json()];
    case 'md':
    case 'markdown':
      return [markdown()];
    case 'html':
    case 'htm':
    case 'svg':
      return [html()];
    case 'css':
      return [css()];
    case 'sql':
      return [sql()];
    case 'yml':
    case 'yaml':
      return [yaml()];
    case 'c':
    case 'cc':
    case 'cpp':
    case 'cxx':
    case 'h':
    case 'hpp':
      return [cpp()];
    case 'go':
      return [go()];
    default:
      return [];
  }
}

/// Syntax highlighting mapped strictly to Build Studio CSS token classes
/// (no raw hex colors; all colors come from `src/design/tokens.css`).
export const buildSyntaxHighlight = syntaxHighlighting(
  HighlightStyle.define([
    { tag: [t.keyword, t.controlKeyword, t.operatorKeyword, t.definitionKeyword, t.moduleKeyword], class: 'code-token--keyword' },
    { tag: [t.string, t.special(t.string), t.regexp], class: 'code-token--string' },
    { tag: [t.comment, t.lineComment, t.blockComment, t.docComment], class: 'code-token--comment' },
    { tag: [t.number, t.integer, t.float, t.bool, t.null, t.atom], class: 'code-token--number' },
    { tag: [t.typeName, t.className, t.namespace, t.tagName], class: 'code-token--type' },
    { tag: [t.macroName, t.meta, t.attributeName, t.annotation], class: 'code-token--macro' },
    { tag: [t.function(t.variableName), t.function(t.propertyName)], class: 'code-token--fn' },
    { tag: [t.heading], class: 'code-token--keyword' },
    { tag: [t.link, t.url], class: 'code-token--string' },
  ]),
);

/// Convert Build Studio diagnostics (from Dev Commands or LSP) into
/// `@codemirror/lint` Diagnostic objects clamped to valid document offsets.
export function buildCmDiagnostics(
  text: string,
  diagnostics: readonly CodeDiagnostic[],
): Diagnostic[] {
  if (diagnostics.length === 0) return [];
  const lineStarts: number[] = [0];
  for (let i = 0; i < text.length; i += 1) {
    if (text.charCodeAt(i) === 10) lineStarts.push(i + 1);
  }
  const docLen = text.length;
  const out: Diagnostic[] = [];
  for (const d of diagnostics) {
    const lineIdx = Math.max(0, Math.min(d.line - 1, lineStarts.length - 1));
    const lineStart = lineStarts[lineIdx];
    const lineEndRaw =
      lineIdx + 1 < lineStarts.length ? lineStarts[lineIdx + 1] - 1 : docLen;
    const lineEnd = Math.max(lineStart, lineEndRaw);
    const colOffset = d.col !== null && d.col > 0 ? d.col - 1 : 0;
    const from = Math.min(lineStart + colOffset, lineEnd);
    let to = from;
    if (from < lineEnd) {
      // Highlight the token at the column, or at least one character.
      let end = from;
      while (end < lineEnd && /[\w$]/.test(text[end])) end += 1;
      to = end > from ? end : Math.min(from + 1, lineEnd);
    } else if (lineStart < lineEnd) {
      to = lineEnd;
    }
    const sev: Diagnostic['severity'] =
      d.severity === 'error' ? 'error' : d.severity === 'warning' ? 'warning' : 'info';
    out.push({
      from: Math.max(0, Math.min(from, docLen)),
      to: Math.max(0, Math.min(Math.max(from, to), docLen)),
      severity: sev,
      source: d.source,
      message: d.message,
    });
  }
  return out;
}

/// Normalize `$1` / `${1:default}` snippet templates for CodeMirror's
/// `snippet()` utility (which expects `${1}` or `${1:default}`).
export function normalizeSnippetTemplate(code: string): string {
  return code.replace(/\$(\d+)\b/g, (_m, n: string) => `\${${n}}`);
}
