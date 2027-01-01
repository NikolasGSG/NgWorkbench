/// Pure search-jump helpers (E9, C14): map a container kind, its text, a
/// query, and a 0-based match ordinal to an editor location. Document uses
/// line/column offsets, Slides a slide index and outline line, Spreadsheet a
/// cell row/col/ref (quoted multiline cells included), Canvas a node or edge
/// id. No React, no IPC.
import type { ContainerKind } from '../../core-api/types';
import { parseCanvas } from './canvas-model';
import { columnLabel, parseCsv } from './csv-model';
import { parseSlides } from './slides-model';

export type EditorLocation =
  | { kind: 'text'; line: number; column: number; offset: number; length: number }
  | { kind: 'slide'; slide: number; line: number }
  | { kind: 'cell'; row: number; col: number; ref: string }
  | { kind: 'node'; id: string }
  | { kind: 'edge'; id: string };

/// One resolved jump handed from ContainerEditor to the active kind editor.
export interface EditorJumpRequest {
  seq: number;
  location: EditorLocation;
}

export interface LiteralMatch {
  index: number;
  length: number;
}

/// Lowercase each code point without changing the string length, so folded
/// match indexes map 1:1 to the original text.
function foldText(text: string): string {
  let out = '';
  for (const ch of text) {
    const low = ch.toLowerCase();
    out += low.length === ch.length ? low : ch;
  }
  return out;
}

/// Literal, case-insensitive, non-overlapping matches of `query` in `text`.
export function findLiteralMatches(text: string, query: string): LiteralMatch[] {
  const needle = foldText(query);
  if (needle === '') return [];
  const hay = foldText(text);
  const out: LiteralMatch[] = [];
  let from = 0;
  while (from + needle.length <= hay.length) {
    const index = hay.indexOf(needle, from);
    if (index === -1) break;
    out.push({ index, length: needle.length });
    from = index + needle.length;
  }
  return out;
}

/// The literal text used for locating a match: the full trimmed query when it
/// occurs in the file, else its first word (so a multi-word FTS hit still
/// jumps somewhere useful).
export function effectiveNeedle(text: string, query: string): string {
  const trimmed = query.trim();
  if (trimmed === '') return '';
  if (findLiteralMatches(text, trimmed).length > 0) return trimmed;
  const first = trimmed.split(/\s+/)[0] ?? '';
  return first !== trimmed ? first : trimmed;
}

function documentLocation(text: string, needle: string, matchIndex: number): EditorLocation | null {
  const match = findLiteralMatches(text, needle)[matchIndex];
  if (match === undefined) return null;
  let line = 1;
  let lineStart = 0;
  for (let i = 0; i < match.index; i++) {
    if (text[i] === '\n') {
      line += 1;
      lineStart = i + 1;
    }
  }
  return {
    kind: 'text',
    line,
    column: match.index - lineStart + 1,
    offset: match.index,
    length: match.length,
  };
}

function slidesLocation(text: string, needle: string, matchIndex: number): EditorLocation | null {
  const parsed = parseSlides(text);
  if (!parsed.ok) return null;
  const lines = text.split(/\r?\n/);
  const slideLines: number[] = [];
  const bulletLines: number[][] = [];
  let deckLine = 1;
  let currentSlide = -1;
  for (let i = 0; i < lines.length; i++) {
    if (lines[i].startsWith('## ')) {
      slideLines.push(i + 1);
      bulletLines.push([]);
      currentSlide += 1;
    } else if (i === 0 && lines[i].startsWith('# ')) {
      deckLine = i + 1;
    } else if (currentSlide >= 0 && lines[i].startsWith('- ')) {
      bulletLines[currentSlide].push(i + 1);
    }
  }
  let ordinal = 0;
  const take = (field: string, slide: number, line: number): EditorLocation | null => {
    const count = findLiteralMatches(field, needle).length;
    if (matchIndex < ordinal + count) return { kind: 'slide', slide, line };
    ordinal += count;
    return null;
  };
  const deckTitle = take(parsed.deck.title, 0, deckLine);
  if (deckTitle !== null) return deckTitle;
  for (let s = 0; s < parsed.deck.slides.length; s++) {
    const slide = parsed.deck.slides[s];
    const line = slideLines[s] ?? deckLine;
    const titleHit = take(slide.title, s, line);
    if (titleHit !== null) return titleHit;
    for (let b = 0; b < slide.bullets.length; b++) {
      const bulletHit = take(slide.bullets[b], s, bulletLines[s]?.[b] ?? line);
      if (bulletHit !== null) return bulletHit;
    }
  }
  return null;
}

function spreadsheetLocation(text: string, needle: string, matchIndex: number): EditorLocation | null {
  const parsed = parseCsv(text);
  if (!parsed.ok) return null;
  let ordinal = 0;
  for (let row = 0; row < parsed.rows.length; row++) {
    const cells = parsed.rows[row];
    for (let col = 0; col < cells.length; col++) {
      const count = findLiteralMatches(cells[col], needle).length;
      if (matchIndex < ordinal + count) {
        return { kind: 'cell', row, col, ref: `${columnLabel(col)}${row + 1}` };
      }
      ordinal += count;
    }
  }
  return null;
}

function canvasLocation(text: string, needle: string, matchIndex: number): EditorLocation | null {
  const parsed = parseCanvas(text);
  if (!parsed.ok) return null;
  let ordinal = 0;
  for (const node of parsed.doc.nodes) {
    const count = findLiteralMatches(node.title, needle).length;
    if (matchIndex < ordinal + count) return { kind: 'node', id: node.id };
    ordinal += count;
  }
  for (const edge of parsed.doc.edges) {
    const count = findLiteralMatches(edge.label, needle).length;
    if (matchIndex < ordinal + count) return { kind: 'edge', id: edge.id };
    ordinal += count;
  }
  return null;
}

/// Resolve a match to a location in the opened file. Returns null when the
/// query no longer occurs there (or the file cannot be parsed), so the caller
/// can open at the top with a notice.
export function locateMatch(
  kind: ContainerKind,
  text: string,
  query: string,
  matchIndex: number,
): EditorLocation | null {
  if (!Number.isInteger(matchIndex) || matchIndex < 0) return null;
  const needle = effectiveNeedle(text, query);
  if (needle === '') return null;
  switch (kind) {
    case 'document':
      return documentLocation(text, needle, matchIndex);
    case 'slides':
      return slidesLocation(text, needle, matchIndex);
    case 'spreadsheet':
      return spreadsheetLocation(text, needle, matchIndex);
    case 'canvas':
      return canvasLocation(text, needle, matchIndex);
  }
}

/// Split a backend snippet (`…text [match] text…`) into highlighted parts.
/// Returns null when the snippet has no bracket markers.
export function splitSnippet(
  snippet: string,
): { before: string; match: string; after: string } | null {
  const open = snippet.indexOf('[');
  if (open === -1) return null;
  const close = snippet.indexOf(']', open + 1);
  if (close === -1) return null;
  return {
    before: snippet.slice(0, open),
    match: snippet.slice(open + 1, close),
    after: snippet.slice(close + 1),
  };
}
