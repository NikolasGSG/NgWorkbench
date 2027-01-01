/// Pure lightweight syntax highlighting helpers for the Build code surface
/// (BN-3, X2). No React, no IPC, no dependencies. The tokenizer partitions
/// the input exactly (concatenating token texts reproduces the source), so
/// the overlay layer can sit behind the textarea with identical metrics.
import { utf8ByteLength } from './code-tree';

export type TokenKind = 'plain' | 'comment' | 'string' | 'keyword' | 'number';

export interface CodeToken {
  text: string;
  start: number;
  end: number;
  kind: TokenKind;
}

export interface TextRange {
  start: number;
  end: number;
}

export const HIGHLIGHT_MAX_BYTES = 512 * 1024;
export const HIGHLIGHT_MAX_LINES = 10000;

/// Degraded mode for very large files: highlighting (and later blame) off.
export function isLargeForHighlight(text: string): boolean {
  if (utf8ByteLength(text) > HIGHLIGHT_MAX_BYTES) return true;
  let lines = 1;
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === '\n') lines += 1;
    if (lines > HIGHLIGHT_MAX_LINES) return true;
  }
  return false;
}

const KEYWORDS = new Set([
  'async', 'await', 'break', 'class', 'const', 'continue', 'def', 'del', 'delete', 'do',
  'else', 'enum', 'export', 'extends', 'false', 'fn', 'for', 'from', 'function', 'if',
  'impl', 'import', 'in', 'interface', 'is', 'let', 'match', 'new', 'None', 'null', 'of',
  'pass', 'pub', 'raise', 'return', 'self', 'static', 'struct', 'super', 'switch', 'this',
  'throw', 'trait', 'true', 'try', 'type', 'typeof', 'use', 'var', 'while', 'yield',
  'True', 'False', 'print', 'println',
]);

const IDENT_START = /[A-Za-z_$]/;
const IDENT_PART = /[A-Za-z0-9_$]/;
const DIGIT = /[0-9]/;

function isIdentStart(ch: string): boolean {
  return IDENT_START.test(ch);
}
function isIdentPart(ch: string): boolean {
  return IDENT_PART.test(ch);
}

/// Tokenize source into exact-cover tokens. Deliberately heuristic:
/// line/block comments, strings, numbers, and a broad keyword set.
export function tokenizeCode(text: string): CodeToken[] {
  const tokens: CodeToken[] = [];
  const push = (start: number, end: number, kind: TokenKind) => {
    if (end <= start) return;
    const last = tokens[tokens.length - 1];
    if (last && last.kind === kind && last.end === start) {
      last.text += text.slice(start, end);
      last.end = end;
    } else {
      tokens.push({ text: text.slice(start, end), start, end, kind });
    }
  };

  let i = 0;
  let atLineStart = true; // only whitespace seen since the last newline
  while (i < text.length) {
    const ch = text[i];
    const next = text[i + 1] ?? '';

    if (ch === '\n') {
      push(i, i + 1, 'plain');
      i += 1;
      atLineStart = true;
      continue;
    }
    if (ch === ' ' || ch === '\t' || ch === '\r') {
      push(i, i + 1, 'plain');
      i += 1;
      continue;
    }
    // Line comments. `#` counts at line start except `#[...]` attributes.
    if ((ch === '/' && next === '/') || (ch === '#' && atLineStart && next !== '[')) {
      let j = i;
      while (j < text.length && text[j] !== '\n') j += 1;
      push(i, j, 'comment');
      i = j;
      continue;
    }
    // Block comments.
    if (ch === '/' && next === '*') {
      let j = text.indexOf('*/', i + 2);
      j = j === -1 ? text.length : j + 2;
      push(i, j, 'comment');
      i = j;
      atLineStart = false;
      continue;
    }
    // Strings (single, double, backtick) with backslash escapes.
    if (ch === "'" || ch === '"' || ch === '`') {
      let j = i + 1;
      while (j < text.length) {
        if (text[j] === '\\') {
          j += 2;
          continue;
        }
        if (text[j] === ch) {
          j += 1;
          break;
        }
        j += 1;
      }
      push(i, Math.min(j, text.length), 'string');
      i = j;
      atLineStart = false;
      continue;
    }
    // Numbers.
    if (DIGIT.test(ch)) {
      let j = i + 1;
      while (j < text.length && /[0-9a-fA-FxXoObBeE._]/.test(text[j])) j += 1;
      push(i, j, 'number');
      i = j;
      atLineStart = false;
      continue;
    }
    // Identifiers / keywords.
    if (isIdentStart(ch)) {
      let j = i + 1;
      while (j < text.length && isIdentPart(text[j])) j += 1;
      const word = text.slice(i, j);
      push(i, j, KEYWORDS.has(word) ? 'keyword' : 'plain');
      i = j;
      atLineStart = false;
      continue;
    }
    push(i, i + 1, 'plain');
    i += 1;
    atLineStart = false;
  }
  return tokens;
}

/// The identifier word touching `offset` (either side), or null.
export function wordAtOffset(text: string, offset: number): { word: string; start: number; end: number } | null {
  let start = Math.max(0, Math.min(offset, text.length));
  let end = start;
  if (end < text.length && isIdentPart(text[end])) {
    while (start > 0 && isIdentPart(text[start - 1])) start -= 1;
    while (end < text.length && isIdentPart(text[end])) end += 1;
  } else if (start > 0 && isIdentPart(text[start - 1])) {
    end = start;
    while (start > 0 && isIdentPart(text[start - 1])) start -= 1;
  } else {
    return null;
  }
  const word = text.slice(start, end);
  if (word === '' || !isIdentStart(word[0])) return null;
  return { word, start, end };
}

/// All whole-word occurrence ranges of the word at `offset` (capped).
export function occurrenceRanges(text: string, offset: number, cap = 200): TextRange[] {
  const found = wordAtOffset(text, offset);
  if (!found) return [];
  const ranges: TextRange[] = [];
  let from = 0;
  for (;;) {
    const idx = text.indexOf(found.word, from);
    if (idx === -1 || ranges.length >= cap) break;
    const before = idx > 0 ? text[idx - 1] : '';
    const after = idx + found.word.length < text.length ? text[idx + found.word.length] : '';
    if (!isIdentPart(before) && !isIdentPart(after)) {
      ranges.push({ start: idx, end: idx + found.word.length });
    }
    from = idx + Math.max(1, found.word.length);
  }
  return ranges;
}

const OPEN_TO_CLOSE: Record<string, string> = { '(': ')', '[': ']', '{': '}' };
const CLOSE_TO_OPEN: Record<string, string> = { ')': '(', ']': '[', '}': '{' };

/// Matching bracket pair for the bracket at/adjacent to `offset`, ignoring
/// brackets inside strings and comments. Returns both offsets or null.
export function matchingBracket(text: string, offset: number): { open: number; close: number } | null {
  const plain = tokenizeCode(text).filter((t) => t.kind === 'plain');
  const brackets: Array<{ index: number; ch: string }> = [];
  for (const token of plain) {
    for (let i = token.start; i < token.end; i += 1) {
      const ch = text[i];
      if (OPEN_TO_CLOSE[ch] || CLOSE_TO_OPEN[ch]) brackets.push({ index: i, ch });
    }
  }
  const at = (idx: number) => brackets.find((b) => b.index === idx) ?? null;
  const candidate = at(offset) ?? at(offset - 1);
  if (!candidate) return null;

  const pos = brackets.findIndex((b) => b.index === candidate.index);
  if (OPEN_TO_CLOSE[candidate.ch]) {
    const stack: string[] = [OPEN_TO_CLOSE[candidate.ch]];
    for (let k = pos + 1; k < brackets.length; k += 1) {
      const b = brackets[k];
      if (OPEN_TO_CLOSE[b.ch]) stack.push(OPEN_TO_CLOSE[b.ch]);
      else if (CLOSE_TO_OPEN[b.ch]) {
        if (stack.pop() !== b.ch) return null;
        if (stack.length === 0) return { open: candidate.index, close: b.index };
      }
    }
    return null;
  }
  const stack: string[] = [CLOSE_TO_OPEN[candidate.ch]];
  for (let k = pos - 1; k >= 0; k -= 1) {
    const b = brackets[k];
    if (CLOSE_TO_OPEN[b.ch]) stack.push(CLOSE_TO_OPEN[b.ch]);
    else if (OPEN_TO_CLOSE[b.ch]) {
      if (stack.pop() !== b.ch) return null;
      if (stack.length === 0) return { open: b.index, close: candidate.index };
    }
  }
  return null;
}

export interface HighlightSegment {
  text: string;
  kind: TokenKind;
  highlighted: boolean;
  diagnostic?: boolean;
}

/// Split tokens at highlight-range (and optional diagnostic-range) boundaries
/// for overlay rendering.
export function segmentsWithRanges(
  tokens: readonly CodeToken[],
  ranges: readonly TextRange[],
  diagnosticRanges: readonly TextRange[] = [],
): HighlightSegment[] {
  const sorted = [...ranges].sort((a, b) => a.start - b.start);
  const sortedDiag = [...diagnosticRanges].sort((a, b) => a.start - b.start);
  const segments: HighlightSegment[] = [];
  const inRanges = (list: readonly TextRange[], start: number, end: number) =>
    list.some((r) => start < r.end && end > r.start);

  for (const token of tokens) {
    const cuts = new Set<number>([token.start, token.end]);
    for (const r of sorted) {
      if (r.start > token.start && r.start < token.end) cuts.add(r.start);
      if (r.end > token.start && r.end < token.end) cuts.add(r.end);
    }
    for (const r of sortedDiag) {
      if (r.start > token.start && r.start < token.end) cuts.add(r.start);
      if (r.end > token.start && r.end < token.end) cuts.add(r.end);
    }
    const points = [...cuts].sort((a, b) => a - b);
    for (let i = 0; i + 1 < points.length; i += 1) {
      const s = points[i];
      const e = points[i + 1];
      if (e <= s) continue;
      const diagnostic = sortedDiag.length > 0 && inRanges(sortedDiag, s, e);
      segments.push({
        text: token.text.slice(s - token.start, e - token.start),
        kind: token.kind,
        highlighted: inRanges(sorted, s, e),
        ...(diagnostic ? { diagnostic: true } : {}),
      });
    }
  }
  return segments;
}
