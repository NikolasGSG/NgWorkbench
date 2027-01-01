/// Pure formatting/validation helpers for the Research studio.
/// Mirrors the Rust limits in `core/research.rs`; no React, no IPC.

import type { NoteInfo, ResearchSource, SourceStatus, SourceType } from '../../core-api/types';

export const MAX_TITLE_CHARS = 120;
export const MAX_TAG_CHARS = 48;
export const MAX_SLUG_CHARS = 48;
export const MAX_TEXT_BYTES = 2 * 1024 * 1024;
export const NOTES_FOLDER = 'notes';

export function slugify(title: string): string {
  let out = '';
  let pendingSeparator = false;
  for (const ch of title.trim()) {
    if (/[\p{L}\p{N}]/u.test(ch)) {
      if (pendingSeparator && out !== '') out += '-';
      pendingSeparator = false;
      out += ch.toLowerCase();
      if ([...out].length >= MAX_SLUG_CHARS) break;
    } else {
      pendingSeparator = true;
    }
  }
  const trimmed = out.replace(/-+$/u, '');
  return trimmed === '' ? 'untitled' : trimmed;
}

export function defaultNotePath(title: string): string {
  return `${NOTES_FOLDER}/${slugify(title)}.md`;
}

export function defaultReadingNotePath(sourceTitle: string): string {
  return `${NOTES_FOLDER}/${slugify(sourceTitle)}-reading.md`;
}

/** Collision-free variant of a display path (`base`, then stem-2, stem-3…). */
export function collisionFreePath(base: string, taken: (candidate: string) => boolean): string {
  if (!taken(base)) return base;
  const dot = base.lastIndexOf('.');
  const stem = dot > 0 && !base.slice(0, dot).endsWith('/') ? base.slice(0, dot) : base;
  const ext = stem === base ? '' : base.slice(dot);
  let n = 2;
  for (;;) {
    const candidate = `${stem}-${n}${ext}`;
    if (!taken(candidate)) return candidate;
    n += 1;
  }
}

/** Error message, or null when the title is acceptable. */
export function validateTitle(title: string): string | null {
  const trimmed = title.trim();
  if (trimmed === '') return 'Title must not be empty.';
  if ([...trimmed].length > MAX_TITLE_CHARS) {
    return `Title is too long (max ${MAX_TITLE_CHARS} characters).`;
  }
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return 'Title must not contain control characters.';
  return null;
}

/** Trimmed title when valid, else null. */
export function trimmedTitle(title: string): string | null {
  return validateTitle(title) === null ? title.trim() : null;
}

/** Error message, or null when the tag name is acceptable. */
export function validateTagName(name: string): string | null {
  const trimmed = name.trim();
  if (trimmed === '') return 'Tag name must not be empty.';
  if ([...trimmed].length > MAX_TAG_CHARS) {
    return `Tag name is too long (max ${MAX_TAG_CHARS} characters).`;
  }
  // eslint-disable-next-line no-control-regex
  if (/[\u0000-\u001f\u007f]/.test(trimmed)) return 'Tag name must not contain control characters.';
  return null;
}

/** Split free-form tag input (commas/newlines) into deduplicated names. */
export function parseTagsInput(input: string): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const part of input.split(/[,\n]/)) {
    const name = part.trim();
    if (name === '') continue;
    const key = name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(name);
  }
  return out;
}

/** Deduplicate tag names case-insensitively, keeping first-seen casing. */
export function dedupeTagNames(names: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of names) {
    const name = raw.trim();
    if (name === '') continue;
    const key = name.toLowerCase();
    if (seen.has(key)) continue;
    seen.add(key);
    out.push(name);
  }
  return out;
}

export type NoteFileStatus = 'On disk' | 'Missing' | 'Too large';

export function fileStatus(info: Pick<NoteInfo, 'exists' | 'size_bytes'>): NoteFileStatus {
  if (!info.exists) return 'Missing';
  if (info.size_bytes !== null && info.size_bytes > MAX_TEXT_BYTES) return 'Too large';
  return 'On disk';
}

export function formatBytes(size: number | null): string {
  if (size === null) return '—';
  if (size < 1024) return `${size} B`;
  if (size < 1024 * 1024) return `${(size / 1024).toFixed(1)} KiB`;
  return `${(size / (1024 * 1024)).toFixed(1)} MiB`;
}

export function formatDateTime(ms: number | null): string {
  if (ms === null) return '—';
  return new Date(ms).toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function formatTime(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { hour: '2-digit', minute: '2-digit' });
}

/** 1-based line/column for a caret offset into `text`. */
export function caretLineCol(text: string, caret: number): { line: number; col: number } {
  const clamped = Math.max(0, Math.min(caret, text.length));
  const before = text.slice(0, clamped);
  const line = before.split('\n').length;
  const lastBreak = before.lastIndexOf('\n');
  return { line, col: clamped - lastBreak };
}

export function countWords(text: string): number {
  const trimmed = text.trim();
  if (trimmed === '') return 0;
  return trimmed.split(/\s+/).length;
}

export function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}

export const SOURCE_TYPE_OPTIONS: ReadonlyArray<{ value: SourceType; label: string }> = [
  { value: 'web', label: 'Web page' },
  { value: 'book', label: 'Book' },
  { value: 'paper', label: 'Paper' },
  { value: 'article', label: 'Article' },
  { value: 'video', label: 'Video' },
  { value: 'other', label: 'Other' },
];

export const SOURCE_STATUS_OPTIONS: ReadonlyArray<{ value: SourceStatus; label: string }> = [
  { value: 'to_read', label: 'To read' },
  { value: 'reading', label: 'Reading' },
  { value: 'read', label: 'Read' },
];

export function sourceTypeLabel(value: string): string {
  return SOURCE_TYPE_OPTIONS.find((o) => o.value === value)?.label ?? value;
}

export function sourceStatusLabel(value: string): string {
  return SOURCE_STATUS_OPTIONS.find((o) => o.value === value)?.label ?? value;
}

/** Error message, or null when the year input (empty allowed) is acceptable. */
export function validateYearInput(input: string): string | null {
  const trimmed = input.trim();
  if (trimmed === '') return null;
  if (!/^\d+$/.test(trimmed)) return 'Year must be a whole number between 0 and 9999.';
  const year = Number(trimmed);
  if (!Number.isInteger(year) || year < 0 || year > 9999) {
    return 'Year must be a whole number between 0 and 9999.';
  }
  return null;
}

/** Parse a year input to a number, or null for empty/invalid (validate first). */
export function parseYearInput(input: string): number | null {
  const trimmed = input.trim();
  if (trimmed === '') return null;
  const year = Number(trimmed);
  return Number.isInteger(year) ? year : null;
}

export interface CitationFields {
  title: string;
  authors: string;
  year: number | null;
  source_type: SourceType | string;
  url: string;
  doi: string;
  publisher: string;
}

/** Plain author-year citation; missing parts are omitted cleanly. */
export function plainCitation(fields: CitationFields): string {
  const parts: string[] = [];
  const authors = fields.authors.trim();
  const head =
    authors !== '' && fields.year !== null
      ? `${authors} (${fields.year})`
      : authors !== ''
        ? authors
        : fields.year !== null
          ? `(${fields.year})`
          : '';
  const stripDot = (s: string) => s.replace(/\.+$/u, '');
  if (head !== '') parts.push(stripDot(head));
  parts.push(stripDot(fields.title.trim()));
  if (fields.publisher.trim() !== '') parts.push(stripDot(fields.publisher.trim()));
  if (fields.url.trim() !== '') parts.push(fields.url.trim());
  return parts.filter((p) => p !== '').join('. ');
}

export type CitationStyle = 'plain' | 'apa' | 'mla' | 'chicago';

export const CITATION_STYLE_OPTIONS: ReadonlyArray<{ value: CitationStyle; label: string }> = [
  { value: 'plain', label: 'Plain' },
  { value: 'apa', label: 'APA' },
  { value: 'mla', label: 'MLA' },
  { value: 'chicago', label: 'Chicago (author-date)' },
];

function stripTrailingDot(s: string): string {
  return s.replace(/\.+$/u, '');
}

function doiUrlPart(fields: CitationFields): string {
  const doi = fields.doi.trim().replace(/^https?:\/\/(dx\.)?doi\.org\//i, '');
  if (doi !== '') return `https://doi.org/${doi}`;
  return fields.url.trim();
}

/** APA-style citation; missing parts omitted cleanly. */
export function apaCitation(fields: CitationFields): string {
  const parts: string[] = [];
  const authors = fields.authors.trim();
  const authorHead = authors !== '' ? `${stripTrailingDot(authors)}.` : '';
  const yearPart = fields.year !== null ? `(${fields.year})` : '';
  const head = [authorHead, yearPart].filter(Boolean).join(' ');
  if (head !== '') parts.push(head);
  parts.push(stripTrailingDot(fields.title.trim()));
  if (fields.publisher.trim() !== '') parts.push(stripTrailingDot(fields.publisher.trim()));
  const link = doiUrlPart(fields);
  if (link !== '') parts.push(link);
  return parts.filter(Boolean).join('. ');
}

/** MLA-style citation (works-cited entry, simplified). */
export function mlaCitation(fields: CitationFields): string {
  const segments: string[] = [];
  const authors = fields.authors.trim();
  if (authors !== '') segments.push(`${stripTrailingDot(authors)}.`);
  segments.push(`"${stripTrailingDot(fields.title.trim())}."`);
  const tail: string[] = [];
  if (fields.publisher.trim() !== '') tail.push(stripTrailingDot(fields.publisher.trim()));
  if (fields.year !== null) tail.push(String(fields.year));
  const link = doiUrlPart(fields);
  if (link !== '') tail.push(link);
  if (tail.length > 0) segments.push(`${tail.join(', ')}.`);
  return segments.filter(Boolean).join(' ');
}

/** Chicago author-date citation (simplified bibliography entry). */
export function chicagoCitation(fields: CitationFields): string {
  const segments: string[] = [];
  const authors = fields.authors.trim();
  const yearPart = fields.year !== null ? `${fields.year}.` : '';
  const head = [authors !== '' ? `${stripTrailingDot(authors)}.` : '', yearPart]
    .filter(Boolean)
    .join(' ');
  if (head !== '') segments.push(head);
  segments.push(`${stripTrailingDot(fields.title.trim())}.`);
  const tail: string[] = [];
  if (fields.publisher.trim() !== '') tail.push(stripTrailingDot(fields.publisher.trim()));
  const link = doiUrlPart(fields);
  if (link !== '') tail.push(link);
  if (tail.length > 0) segments.push(tail.join('. ') + '.');
  return segments.filter(Boolean).join(' ');
}

/** Citation in the selected style (plain = original format). */
export function citationInStyle(fields: CitationFields, style: CitationStyle): string {
  switch (style) {
    case 'apa':
      return apaCitation(fields);
    case 'mla':
      return mlaCitation(fields);
    case 'chicago':
      return chicagoCitation(fields);
    case 'plain':
      return plainCitation(fields);
  }
}

function bibEscape(value: string): string {
  return value.replace(/\\/g, '').replace(/[{}]/g, '').replace(/\s+/g, ' ').trim();
}

function bibKey(fields: CitationFields): string {
  const firstAuthor = fields.authors.split(/[;]/)[0]?.trim() ?? '';
  // "Doe, J." style puts the surname before the comma; "J. Doe" puts it last.
  const surnameRaw = firstAuthor.includes(',')
    ? (firstAuthor.split(',')[0] ?? '')
    : (firstAuthor.split(/\s+/).filter(Boolean).pop() ?? '');
  const surname = surnameRaw.toLowerCase().replace(/[^a-z0-9]/g, '');
  const year = fields.year !== null ? String(fields.year) : 'nd';
  const base = surname === '' ? 'anon' : surname;
  return `${base}${year}`;
}

const BIB_ENTRY_TYPES: Record<string, string> = {
  paper: 'article',
  article: 'article',
  book: 'book',
  web: 'misc',
  video: 'misc',
  other: 'misc',
};

/** BibTeX entry; absent fields are omitted, values are brace-safe. */
export function bibtexCitation(fields: CitationFields): string {
  const entryType = BIB_ENTRY_TYPES[fields.source_type] ?? 'misc';
  const lines: string[] = [];
  const add = (name: string, value: string) => {
    const escaped = bibEscape(value);
    if (escaped !== '') lines.push(`  ${name} = {${escaped}}`);
  };
  add('author', fields.authors);
  add('title', fields.title);
  if (fields.year !== null) lines.push(`  year = {${fields.year}}`);
  add('publisher', fields.publisher);
  add('url', fields.url);
  add('doi', fields.doi);
  return `@${entryType}{${bibKey(fields)},\n${lines.join(',\n')}\n}`;
}

export interface LineDiff {
  tooLarge: boolean;
  added: string[];
  removed: string[];
  unchanged: number;
}

/**
 * Bounded line diff (LCS) from `oldText` to `newText`: `added` holds lines
 * present only in the new text, `removed` only in the old. Falls back to
 * `tooLarge` when the line-product cap is exceeded (no partial results).
 */
export function diffLines(oldText: string, newText: string): LineDiff {
  const a = oldText.split('\n');
  const b = newText.split('\n');
  const MAX_CELLS = 1_000_000;
  if (a.length * b.length > MAX_CELLS) {
    return { tooLarge: true, added: [], removed: [], unchanged: 0 };
  }
  const cols = b.length + 1;
  const dp = new Uint32Array((a.length + 1) * cols);
  for (let i = a.length - 1; i >= 0; i -= 1) {
    for (let j = b.length - 1; j >= 0; j -= 1) {
      dp[i * cols + j] =
        a[i] === b[j]
          ? dp[(i + 1) * cols + (j + 1)] + 1
          : Math.max(dp[(i + 1) * cols + j], dp[i * cols + (j + 1)]);
    }
  }
  const added: string[] = [];
  const removed: string[] = [];
  let unchanged = 0;
  let i = 0;
  let j = 0;
  while (i < a.length && j < b.length) {
    if (a[i] === b[j]) {
      unchanged += 1;
      i += 1;
      j += 1;
    } else if (dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)]) {
      removed.push(a[i]);
      i += 1;
    } else {
      added.push(b[j]);
      j += 1;
    }
  }
  while (i < a.length) {
    removed.push(a[i]);
    i += 1;
  }
  while (j < b.length) {
    added.push(b[j]);
    j += 1;
  }
  return { tooLarge: false, added, removed, unchanged };
}

/** Reasons a source is missing citable details (mirrors the checks view). */
export function missingSourceReasons(source: ResearchSource): string[] {
  const reasons: string[] = [];
  if (source.authors.trim() === '') reasons.push('no authors');
  if (source.year === null) reasons.push('no year');
  if (source.url.trim() === '' && source.doi.trim() === '') reasons.push('no URL or DOI');
  return reasons;
}

// ---------- Saved-view filters (U4) ----------

export interface NotesViewFilter {
  tagId: string;
  text: string;
}

export interface SourcesViewFilter {
  status: string;
  type: string;
  text: string;
}

export const EMPTY_NOTES_FILTER: NotesViewFilter = { tagId: '', text: '' };
export const EMPTY_SOURCES_FILTER: SourcesViewFilter = { status: '', type: '', text: '' };

function parseJsonObject(json: string): Record<string, unknown> {
  try {
    const value: unknown = JSON.parse(json);
    return typeof value === 'object' && value !== null ? (value as Record<string, unknown>) : {};
  } catch {
    return {};
  }
}

export function parseNotesFilter(json: string): NotesViewFilter {
  const obj = parseJsonObject(json);
  return {
    tagId: typeof obj.tagId === 'string' ? obj.tagId : '',
    text: typeof obj.text === 'string' ? obj.text : '',
  };
}

export function parseSourcesFilter(json: string): SourcesViewFilter {
  const obj = parseJsonObject(json);
  const statuses = SOURCE_STATUS_OPTIONS.map((o) => o.value as string);
  const types = SOURCE_TYPE_OPTIONS.map((o) => o.value as string);
  return {
    status:
      typeof obj.status === 'string' && statuses.includes(obj.status) ? obj.status : '',
    type: typeof obj.type === 'string' && types.includes(obj.type) ? obj.type : '',
    text: typeof obj.text === 'string' ? obj.text : '',
  };
}

export function normalizeDoi(doi: string): string {
  return doi
    .trim()
    .toLowerCase()
    .replace(/^https?:\/\/(dx\.)?doi\.org\//, '')
    .replace(/^doi:\s*/, '');
}

export function normalizeTitleKey(title: string): string {
  return title
    .toLowerCase()
    .replace(/[^a-z0-9\s]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

export interface DuplicatePair {
  keepId: string;
  dropId: string;
  reason: string;
}

/** Possible duplicate source pairs (same normalized DOI, or title+year). */
export function findDuplicatePairs(sources: readonly ResearchSource[]): DuplicatePair[] {
  const pairs: DuplicatePair[] = [];
  const dropped = new Set<string>();
  for (let i = 0; i < sources.length; i += 1) {
    const a = sources[i];
    if (dropped.has(a.id)) continue;
    for (let j = i + 1; j < sources.length; j += 1) {
      const b = sources[j];
      if (dropped.has(b.id)) continue;
      const doiA = normalizeDoi(a.doi);
      const byDoi = doiA !== '' && doiA === normalizeDoi(b.doi);
      const byTitle =
        !byDoi &&
        normalizeTitleKey(a.title) !== '' &&
        normalizeTitleKey(a.title) === normalizeTitleKey(b.title) &&
        a.year !== null &&
        a.year === b.year;
      if (byDoi || byTitle) {
        pairs.push({
          keepId: a.id,
          dropId: b.id,
          reason: byDoi ? `same DOI ${doiA}` : `same title and year (${a.year})`,
        });
        dropped.add(b.id);
      }
    }
  }
  return pairs;
}

// ---------- Synthesis assembly (U5) ----------

export interface SynthesisSection {
  noteId: string;
  title: string;
  headings: string[];
  snippet: string;
}

/** Assemble a synthesis note's Markdown from linked-note sections. */
export function buildSynthesisMarkdown(
  anchorTitle: string,
  sections: readonly SynthesisSection[],
): string {
  const lines: string[] = [`# Synthesis: ${anchorTitle}`, ''];
  if (sections.length === 0) {
    lines.push('No linked notes were found for this anchor yet.', '');
    return lines.join('\n');
  }
  for (const section of sections) {
    lines.push(`## [${section.title}](ngw://note/${section.noteId})`, '');
    if (section.snippet.trim() !== '') {
      lines.push(section.snippet.trim(), '');
    }
    if (section.headings.length > 0) {
      for (const heading of section.headings) {
        lines.push(`- ${heading}`);
      }
      lines.push('');
    }
  }
  lines.push('## My synthesis', '', '');
  return lines.join('\n');
}
