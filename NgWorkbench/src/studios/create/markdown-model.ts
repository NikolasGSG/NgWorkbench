/// Pure Markdown model for the Create studio document editor.
/// The file on disk is always the source text exactly as edited. This module
/// only derives a preview structure, an outline, statistics, formatting
/// transforms, and find/replace results from that text. Raw HTML is never
/// interpreted: tags in the text render as literal text in the preview.
/// No React, no IPC.

export type MarkdownAlign = 'left' | 'center' | 'right';

export interface MarkdownListItem {
  text: string;
  /// null = ordinary item; false/true = unchecked/checked task item.
  checked: boolean | null;
  line: number;
}

export type MarkdownBlock =
  | { type: 'heading'; level: 1 | 2 | 3 | 4 | 5 | 6; text: string; line: number }
  | { type: 'paragraph'; text: string; line: number }
  | { type: 'list'; ordered: boolean; start: number; items: MarkdownListItem[]; line: number }
  | { type: 'quote'; text: string; line: number }
  | { type: 'code'; language: string; text: string; line: number }
  | { type: 'rule'; line: number }
  | {
      type: 'table';
      header: string[];
      align: Array<MarkdownAlign | null>;
      rows: string[][];
      line: number;
    };

export type InlineToken =
  | { type: 'text'; text: string }
  | { type: 'code'; text: string }
  | { type: 'strong'; children: InlineToken[] }
  | { type: 'em'; children: InlineToken[] }
  | { type: 'del'; children: InlineToken[] }
  | { type: 'link'; text: string; url: string };

export interface MarkdownHeading {
  level: number;
  text: string;
  blockIndex: number;
  line: number;
}

export interface DocumentStats {
  words: number;
  characters: number;
  lines: number;
  headings: number;
  readingMinutes: number;
}

const FENCE_RE = /^\s{0,3}(`{3,}|~{3,})\s*([^`\s]*)\s*$/;
const HEADING_RE = /^(#{1,6})(?:\s+(.*))?\s*$/;
const RULE_RE = /^\s{0,3}([-*_])(?:\s*\1){2,}\s*$/;
const UNORDERED_RE = /^\s{0,3}[-*+]\s+(.*)$/;
const ORDERED_RE = /^\s{0,3}(\d+)[.)]\s+(.*)$/;
const TASK_RE = /^\[( |x|X)\]\s+(.*)$/;
const QUOTE_RE = /^\s{0,3}>\s?(.*)$/;

function isBlank(line: string): boolean {
  return line.trim() === '';
}

function isRule(line: string): boolean {
  return RULE_RE.test(line);
}

function isTableDelimiter(line: string): boolean {
  if (!line.includes('-')) return false;
  const cells = splitTableRow(line);
  if (cells.length === 0) return false;
  return cells.every((cell) => /^:?-{3,}:?$/.test(cell.trim()));
}

function splitTableRow(line: string): string[] {
  let trimmed = line.trim();
  if (trimmed.startsWith('|')) trimmed = trimmed.slice(1);
  if (trimmed.endsWith('|') && !trimmed.endsWith('\\|')) trimmed = trimmed.slice(0, -1);
  const cells: string[] = [];
  let cell = '';
  let i = 0;
  while (i < trimmed.length) {
    const ch = trimmed[i];
    if (ch === '\\' && trimmed[i + 1] === '|') {
      cell += '|';
      i += 2;
      continue;
    }
    if (ch === '|') {
      cells.push(cell.trim());
      cell = '';
      i += 1;
      continue;
    }
    cell += ch;
    i += 1;
  }
  cells.push(cell.trim());
  return cells;
}

function tableAlign(cell: string): MarkdownAlign | null {
  const clean = cell.trim();
  const left = clean.startsWith(':');
  const right = clean.endsWith(':');
  if (left && right) return 'center';
  if (right) return 'right';
  if (left) return 'left';
  return null;
}

function isTableStart(lines: string[], index: number): boolean {
  if (index + 1 >= lines.length) return false;
  if (!lines[index].includes('|')) return false;
  if (!isTableDelimiter(lines[index + 1])) return false;
  return true;
}

function isBlockStart(lines: string[], index: number): boolean {
  if (index >= lines.length) return false;
  const line = lines[index];
  if (isBlank(line)) return true;
  if (FENCE_RE.test(line)) return true;
  if (HEADING_RE.test(line)) return true;
  if (isRule(line)) return true;
  if (QUOTE_RE.test(line)) return true;
  if (UNORDERED_RE.test(line) || ORDERED_RE.test(line)) return true;
  if (isTableStart(lines, index)) return true;
  return false;
}

/// Parse Markdown source into preview blocks. This is deliberately a
/// readable subset: unsupported constructs stay as paragraph text and the
/// source is never changed.
export function parseMarkdown(text: string): MarkdownBlock[] {
  const lines = text.split(/\r?\n/);
  const blocks: MarkdownBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    if (isBlank(line)) {
      i += 1;
      continue;
    }

    const fence = FENCE_RE.exec(line);
    if (fence !== null) {
      const marker = fence[1];
      const language = fence[2] ?? '';
      const startLine = i + 1;
      const body: string[] = [];
      i += 1;
      while (i < lines.length) {
        const closing = FENCE_RE.exec(lines[i]);
        if (
          closing !== null &&
          closing[1][0] === marker[0] &&
          closing[1].length >= marker.length &&
          closing[2] === ''
        ) {
          i += 1;
          break;
        }
        body.push(lines[i]);
        i += 1;
      }
      // A file that ends with a newline inside an unclosed fence has a
      // trailing empty split entry; it is not an extra visible code line.
      if (i >= lines.length && body.length > 0 && body[body.length - 1] === '') {
        body.pop();
      }
      blocks.push({ type: 'code', language, text: body.join('\n'), line: startLine });
      continue;
    }

    const heading = HEADING_RE.exec(line);
    if (heading !== null) {
      blocks.push({
        type: 'heading',
        level: heading[1].length as 1 | 2 | 3 | 4 | 5 | 6,
        text: (heading[2] ?? '').trim(),
        line: i + 1,
      });
      i += 1;
      continue;
    }

    if (isRule(line)) {
      blocks.push({ type: 'rule', line: i + 1 });
      i += 1;
      continue;
    }

    if (QUOTE_RE.test(line)) {
      const quoteLines: string[] = [];
      while (i < lines.length && QUOTE_RE.test(lines[i])) {
        const m = QUOTE_RE.exec(lines[i]);
        quoteLines.push(m?.[1] ?? '');
        i += 1;
      }
      blocks.push({ type: 'quote', text: quoteLines.join('\n'), line: i - quoteLines.length + 1 });
      continue;
    }

    if (isTableStart(lines, i)) {
      const header = splitTableRow(lines[i]);
      const delimiter = splitTableRow(lines[i + 1]);
      const align: Array<MarkdownAlign | null> = header.map((_, c) =>
        c < delimiter.length ? tableAlign(delimiter[c]) : null,
      );
      i += 2;
      const rows: string[][] = [];
      let width = header.length;
      while (i < lines.length && !isBlank(lines[i]) && lines[i].includes('|')) {
        const cells = splitTableRow(lines[i]);
        width = Math.max(width, cells.length);
        rows.push(cells);
        i += 1;
      }
      while (header.length < width) header.push('');
      while (align.length < width) align.push(null);
      const paddedRows = rows.map((row) => {
        const next = [...row];
        while (next.length < width) next.push('');
        return next;
      });
      blocks.push({ type: 'table', header, align, rows: paddedRows, line: i - rows.length - 1 });
      continue;
    }

    const unordered = UNORDERED_RE.exec(line);
    const ordered = ORDERED_RE.exec(line);
    if (unordered !== null || ordered !== null) {
      const isOrdered = unordered === null;
      const start = isOrdered ? Number.parseInt(ordered?.[1] ?? '1', 10) : 1;
      const items: MarkdownListItem[] = [];
      const firstLine = i + 1;
      while (i < lines.length) {
        const current = lines[i];
        const u = UNORDERED_RE.exec(current);
        const o = ORDERED_RE.exec(current);
        if (isOrdered && o === null) break;
        if (!isOrdered && u === null) break;
        const raw = (isOrdered ? o?.[2] : u?.[1]) ?? '';
        const task = !isOrdered ? TASK_RE.exec(raw) : null;
        if (task !== null) {
          items.push({
            text: task[2],
            checked: task[1].toLowerCase() === 'x',
            line: i + 1,
          });
        } else {
          items.push({ text: raw, checked: null, line: i + 1 });
        }
        i += 1;
      }
      blocks.push({ type: 'list', ordered: isOrdered, start, items, line: firstLine });
      continue;
    }

    // Paragraph: collect text until the next blank line or block opener.
    const paragraph: string[] = [];
    const firstLine = i + 1;
    paragraph.push(line);
    i += 1;
    while (i < lines.length && !isBlockStart(lines, i)) {
      paragraph.push(lines[i]);
      i += 1;
    }
    blocks.push({ type: 'paragraph', text: paragraph.join('\n'), line: firstLine });
  }

  return blocks;
}

/// Headings in document order, with the block index for preview scrolling.
export function outlineFromBlocks(blocks: MarkdownBlock[]): MarkdownHeading[] {
  const headings: MarkdownHeading[] = [];
  blocks.forEach((block, blockIndex) => {
    if (block.type === 'heading') {
      headings.push({
        level: block.level,
        text: block.text === '' ? 'Untitled heading' : block.text,
        blockIndex,
        line: block.line,
      });
    }
  });
  return headings;
}

export function markdownOutline(text: string): MarkdownHeading[] {
  return outlineFromBlocks(parseMarkdown(text));
}

/// Visible words from parsed blocks (formatting marks, code fences, and
/// table pipes do not count as words). Characters and lines describe the
/// source text the user is editing.
export function documentStats(text: string): DocumentStats {
  const blocks = parseMarkdown(text);
  const chunks: string[] = [];
  let headings = 0;
  for (const block of blocks) {
    if (block.type === 'heading') {
      headings += 1;
      chunks.push(block.text);
    } else if (block.type === 'paragraph' || block.type === 'quote' || block.type === 'code') {
      chunks.push(block.text);
    } else if (block.type === 'list') {
      for (const item of block.items) chunks.push(item.text);
    } else if (block.type === 'table') {
      chunks.push(...block.header);
      for (const row of block.rows) chunks.push(...row);
    }
  }
  const visible = chunks
    .join(' ')
    .replace(/[`*_~#>|[\]()]/g, ' ')
    .trim();
  const words = visible === '' ? 0 : visible.split(/\s+/).filter((w) => w !== '').length;
  const characters = text.length;
  const lines = text === '' ? 0 : text.split('\n').length;
  return {
    words,
    characters,
    lines,
    headings,
    readingMinutes: words === 0 ? 0 : Math.ceil(words / 200),
  };
}

// ---------------------------------------------------------------------------
// Inline parsing
// ---------------------------------------------------------------------------

function isWordChar(ch: string | undefined): boolean {
  return ch !== undefined && /[A-Za-z0-9]/.test(ch);
}

function findClosingDelimiter(text: string, delim: string, from: number): number {
  let i = from;
  while (i <= text.length - delim.length) {
    if (text[i] === '\\') {
      i += 2;
      continue;
    }
    if (text.startsWith(delim, i)) {
      if (delim === '_') {
        const after = text[i + 1];
        if (isWordChar(after)) {
          i += 1;
          continue;
        }
      }
      return i;
    }
    i += 1;
  }
  return -1;
}

function pushText(tokens: InlineToken[], text: string): void {
  if (text === '') return;
  const last = tokens[tokens.length - 1];
  if (last && last.type === 'text') {
    last.text += text;
  } else {
    tokens.push({ type: 'text', text });
  }
}

function findLinkUrlEnd(text: string, from: number): number {
  let depth = 1;
  for (let i = from; i < text.length; i++) {
    if (text[i] === '\\') {
      i += 1;
      continue;
    }
    if (text[i] === '(') depth += 1;
    else if (text[i] === ')') {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return -1;
}

function parseInlineInternal(text: string, depth: number): InlineToken[] {
  const tokens: InlineToken[] = [];
  let i = 0;
  let buffer = '';
  const flush = () => {
    pushText(tokens, buffer);
    buffer = '';
  };

  while (i < text.length) {
    const ch = text[i];

    if (ch === '\\' && i + 1 < text.length && /[\\`*_{}[\]()#+\-.!~|>]/.test(text[i + 1])) {
      buffer += text[i + 1];
      i += 2;
      continue;
    }

    if (ch === '`') {
      const end = text.indexOf('`', i + 1);
      if (end > i + 1) {
        flush();
        tokens.push({ type: 'code', text: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
      buffer += ch;
      i += 1;
      continue;
    }

    if (ch === '!' && text[i + 1] === '[') {
      // Image syntax renders as its alt text; the preview never loads remote
      // content. The source text is unchanged.
      const close = text.indexOf(']', i + 2);
      if (close > i + 2 && text[close + 1] === '(') {
        const endParen = text.indexOf(')', close + 2);
        if (endParen > close + 2) {
          flush();
          tokens.push({ type: 'text', text: `[image: ${text.slice(i + 2, close)}]` });
          i = endParen + 1;
          continue;
        }
      }
    }

    if (ch === '[') {
      const close = text.indexOf(']', i + 1);
      if (close > i + 1 && text[close + 1] === '(') {
        const endParen = findLinkUrlEnd(text, close + 2);
        if (endParen > close + 2) {
          const label = text.slice(i + 1, close);
          const url = text.slice(close + 2, endParen).trim();
          if (url !== '') {
            flush();
            tokens.push({ type: 'link', text: label, url });
            i = endParen + 1;
            continue;
          }
        }
      }
      buffer += ch;
      i += 1;
      continue;
    }

    if (depth < 4 && text.startsWith('**', i)) {
      let close = findClosingDelimiter(text, '**', i + 3);
      // In "**bold *italic***", the closing run is three stars: the first
      // closes the italic span and the last two close the strong span.
      if (close !== -1 && text[close + 2] === '*') close += 1;
      if (close > i + 2) {
        flush();
        tokens.push({
          type: 'strong',
          children: parseInlineInternal(text.slice(i + 2, close), depth + 1),
        });
        i = close + 2;
        continue;
      }
    }

    if (depth < 4 && text.startsWith('__', i) && !isWordChar(text[i - 1])) {
      const close = findClosingDelimiter(text, '__', i + 3);
      if (close > i + 2 && !isWordChar(text[close + 2])) {
        flush();
        tokens.push({
          type: 'strong',
          children: parseInlineInternal(text.slice(i + 2, close), depth + 1),
        });
        i = close + 2;
        continue;
      }
    }

    if (depth < 4 && text.startsWith('~~', i)) {
      const close = findClosingDelimiter(text, '~~', i + 3);
      if (close > i + 2) {
        flush();
        tokens.push({
          type: 'del',
          children: parseInlineInternal(text.slice(i + 2, close), depth + 1),
        });
        i = close + 2;
        continue;
      }
    }

    if (depth < 4 && (ch === '*' || ch === '_')) {
      const openOk = ch !== '_' || !isWordChar(text[i - 1]);
      const afterOpen = text[i + 1];
      if (openOk && afterOpen !== undefined && !/\s/.test(afterOpen)) {
        const close = findClosingDelimiter(text, ch, i + 2);
        if (close > i + 1) {
          flush();
          tokens.push({
            type: 'em',
            children: parseInlineInternal(text.slice(i + 1, close), depth + 1),
          });
          i = close + 1;
          continue;
        }
      }
    }

    buffer += ch;
    i += 1;
  }

  flush();
  return tokens;
}

/// Parse inline Markdown (bold, italic, strikethrough, code, links) into
/// safe tokens. Unmatched markers stay literal text.
export function parseInline(text: string): InlineToken[] {
  return parseInlineInternal(text, 0);
}

// ---------------------------------------------------------------------------
// Selection-aware formatting transforms
// ---------------------------------------------------------------------------

export interface TextEdit {
  text: string;
  selectionStart: number;
  selectionEnd: number;
}

export type LinePrefixCommand =
  | 'h1'
  | 'h2'
  | 'h3'
  | 'bullet'
  | 'ordered'
  | 'task'
  | 'quote';

function clampRange(text: string, start: number, end: number): [number, number] {
  const s = Math.max(0, Math.min(text.length, Math.min(start, end)));
  const e = Math.max(0, Math.min(text.length, Math.max(start, end)));
  return [s, e];
}

function lineBounds(text: string, start: number, end: number): [number, number] {
  const lineStart = text.lastIndexOf('\n', start - 1) + 1;
  // A selection that ends just after a line break covers only the lines
  // before that break, not the untouched line after it.
  const rangeEnd = end > start && text[end - 1] === '\n' ? end - 1 : end;
  let lineEnd = text.indexOf('\n', rangeEnd);
  if (lineEnd === -1) lineEnd = text.length;
  return [lineStart, lineEnd];
}

const STRIP_BLOCK_PREFIX: Array<[RegExp, string]> = [
  [/^#{1,6}\s+/, ''],
  [/^[-*+]\s+\[[ xX]\]\s+/, ''],
  [/^[-*+]\s+/, ''],
  [/^\d+[.)]\s+/, ''],
  [/^>\s?/, ''],
];

function stripBlockPrefixes(line: string): string {
  let out = line;
  let changed = true;
  while (changed) {
    changed = false;
    for (const [re] of STRIP_BLOCK_PREFIX) {
      if (re.test(out)) {
        out = out.replace(re, '');
        changed = true;
      }
    }
  }
  return out;
}

function linePrefixFor(command: LinePrefixCommand, index: number): string {
  switch (command) {
    case 'h1':
      return '# ';
    case 'h2':
      return '## ';
    case 'h3':
      return '### ';
    case 'bullet':
      return '- ';
    case 'ordered':
      return `${index + 1}. `;
    case 'task':
      return '- [ ] ';
    case 'quote':
      return '> ';
  }
}

function hasPrefixFor(command: LinePrefixCommand, line: string): boolean {
  switch (command) {
    case 'h1':
      return /^#\s/.test(line);
    case 'h2':
      return /^##\s/.test(line);
    case 'h3':
      return /^###\s/.test(line);
    case 'bullet':
      return /^[-*+]\s+/.test(line) && !/^[-*+]\s+\[[ xX]\]\s+/.test(line);
    case 'ordered':
      return /^\d+[.)]\s+/.test(line);
    case 'task':
      return /^[-*+]\s+\[[ xX]\]\s+/.test(line);
    case 'quote':
      return /^>\s?/.test(line);
  }
}

/// Block style on the line at `position`, for the toolbar selector.
/// A line can carry several markers (`> - item`); the outer block wins so
/// choosing another style replaces the visible structure.
export function blockStyleAt(
  text: string,
  position: number,
): LinePrefixCommand | 'paragraph' {
  const pos = Math.max(0, Math.min(text.length, position));
  const lineStart = text.lastIndexOf('\n', pos - 1) + 1;
  let lineEnd = text.indexOf('\n', pos);
  if (lineEnd === -1) lineEnd = text.length;
  const line = text.slice(lineStart, lineEnd);
  const order: LinePrefixCommand[] = ['quote', 'ordered', 'task', 'bullet', 'h3', 'h2', 'h1'];
  for (const command of order) {
    if (hasPrefixFor(command, line)) return command;
  }
  return 'paragraph';
}

/// Toggle a line-level Markdown prefix (heading, list, task list, quote) on
/// every line touched by the selection. Empty lines stay empty. Selecting an
/// already-prefixed block removes the prefix. The returned selection covers
/// the transformed lines.
export function toggleLinePrefix(
  text: string,
  start: number,
  end: number,
  command: LinePrefixCommand,
): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const [blockStart, blockEnd] = lineBounds(text, s, e);
  const before = text.slice(0, blockStart);
  const block = text.slice(blockStart, blockEnd);
  const after = text.slice(blockEnd);
  const lines = block.split('\n');
  const nonEmpty = lines.filter((line) => line.trim() !== '');
  const allPrefixed =
    nonEmpty.length > 0 && nonEmpty.every((line) => hasPrefixFor(command, line));

  let itemIndex = 0;
  const nextLines = lines.map((line) => {
    if (line.trim() === '') return line;
    if (allPrefixed) {
      if (command === 'quote') return line.replace(/^>\s?/, '');
      if (command === 'task') return line.replace(/^[-*+]\s+\[[ xX]\]\s+/, '');
      if (command === 'ordered') return line.replace(/^\d+[.)]\s+/, '');
      if (command === 'bullet') return line.replace(/^[-*+]\s+/, '');
      return line.replace(/^#{1,6}\s+/, '');
    }
    // Quoting keeps inner list markers (`> - item`); the other commands
    // replace any existing block prefix with the chosen one.
    const clean = command === 'quote' ? line.replace(/^>\s?/, '') : stripBlockPrefixes(line);
    const prefix =
      command === 'ordered' ? linePrefixFor(command, itemIndex) : linePrefixFor(command, 0);
    itemIndex += 1;
    return `${prefix}${clean}`;
  });
  if (command !== 'ordered' || allPrefixed) itemIndex = 0;
  const nextBlock = nextLines.join('\n');
  const nextText = before + nextBlock + after;
  return {
    text: nextText,
    selectionStart: blockStart,
    selectionEnd: blockStart + nextBlock.length,
  };
}

/// Wrap or unwrap the selected text with inline markers (for example `**`
/// for bold or `` ` `` for code). With no selection, insert the markers and
/// select the placeholder word.
export function wrapInline(
  text: string,
  start: number,
  end: number,
  marker: string,
  placeholder = 'text',
): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const before = text.slice(0, s);
  const selected = text.slice(s, e);
  const after = text.slice(e);
  const markerLen = marker.length;
  const alreadyWrapped =
    before.endsWith(marker) && after.startsWith(marker) && selected !== '';
  if (alreadyWrapped) {
    const nextText =
      before.slice(0, before.length - markerLen) + selected + after.slice(markerLen);
    return {
      text: nextText,
      selectionStart: s - markerLen,
      selectionEnd: e - markerLen,
    };
  }
  if (selected === '') {
    const nextText = `${before}${marker}${placeholder}${marker}${after}`;
    return {
      text: nextText,
      selectionStart: s + markerLen,
      selectionEnd: s + markerLen + placeholder.length,
    };
  }
  const selectedWrapped =
    selected.length >= markerLen * 2 &&
    selected.startsWith(marker) &&
    selected.endsWith(marker);
  if (selectedWrapped) {
    const inner = selected.slice(markerLen, selected.length - markerLen);
    return {
      text: before + inner + after,
      selectionStart: s,
      selectionEnd: s + inner.length,
    };
  }
  return {
    text: `${before}${marker}${selected}${marker}${after}`,
    selectionStart: s + markerLen,
    selectionEnd: e + markerLen,
  };
}

/// Insert a Markdown link. The selected text becomes the label (or "link
/// text" when nothing is selected) and the URL placeholder is selected so
/// the next paste or typing replaces it.
export function insertMarkdownLink(text: string, start: number, end: number): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const before = text.slice(0, s);
  const selected = text.slice(s, e);
  const after = text.slice(e);
  const label = selected === '' ? 'link text' : selected;
  const url = 'https://';
  const snippet = `[${label}](${url})`;
  const urlStart = s + label.length + 3; // '[' + label + ']('
  return {
    text: before + snippet + after,
    selectionStart: urlStart,
    selectionEnd: urlStart + url.length,
  };
}

/// Insert a standalone block snippet on its own lines, separated from
/// surrounding text by blank lines. `cursorOffset` is relative to `snippet`.
export function insertBlockSnippet(
  text: string,
  start: number,
  end: number,
  snippet: string,
  cursorOffset: number = snippet.length,
): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const before = text.slice(0, s);
  const after = text.slice(e);
  const lead = before === '' || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n';
  const trail = after === '' || after.startsWith('\n\n') ? '' : after.startsWith('\n') ? '\n' : '\n\n';
  const insert = lead + snippet + trail;
  const insertionStart = s + lead.length;
  const nextText = before + insert + after;
  return {
    text: nextText,
    selectionStart: insertionStart + cursorOffset,
    selectionEnd: insertionStart + cursorOffset,
  };
}

export function insertCodeBlock(text: string, start: number, end: number): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const selected = text.slice(s, e);
  if (selected !== '') {
    const before = text.slice(0, s);
    const after = text.slice(e);
    const lead = before === '' || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n';
    const trail = after === '' || after.startsWith('\n\n') ? '' : after.startsWith('\n') ? '\n' : '\n\n';
    const snippet = `\`\`\`\n${selected}\n\`\`\``;
    const insertionStart = s + lead.length;
    return {
      text: before + lead + snippet + trail + after,
      selectionStart: insertionStart + 4,
      selectionEnd: insertionStart + 4 + selected.length,
    };
  }
  return insertBlockSnippet(text, s, e, '```\n\n```', 4);
}

export function insertHorizontalRule(text: string, start: number, end: number): TextEdit {
  return insertBlockSnippet(text, start, end, '---', 3);
}

export function insertTableSnippet(text: string, start: number, end: number): TextEdit {
  const [s, e] = clampRange(text, start, end);
  const before = text.slice(0, s);
  const after = text.slice(e);
  const lead = before === '' || before.endsWith('\n\n') ? '' : before.endsWith('\n') ? '\n' : '\n\n';
  const trail = after === '' || after.startsWith('\n\n') ? '' : after.startsWith('\n') ? '\n' : '\n\n';
  const snippet = '| Column 1 | Column 2 |\n| --- | --- |\n|  |  |';
  const snippetStart = s + lead.length;
  // Select the first header label so typing replaces it.
  return {
    text: before + lead + snippet + trail + after,
    selectionStart: snippetStart + 2,
    selectionEnd: snippetStart + 10,
  };
}

// ---------------------------------------------------------------------------
// Find and replace (literal, non-overlapping)
// ---------------------------------------------------------------------------

export interface FindOptions {
  caseSensitive?: boolean;
}

export interface FindMatch {
  start: number;
  end: number;
}

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/// All literal, non-overlapping matches in document order. An empty query
/// returns no matches.
export function findMatches(text: string, query: string, options: FindOptions = {}): FindMatch[] {
  if (query === '') return [];
  const flags = options.caseSensitive === true ? 'g' : 'gi';
  const re = new RegExp(escapeRegExp(query), flags);
  const matches: FindMatch[] = [];
  let m: RegExpExecArray | null;
  while ((m = re.exec(text)) !== null) {
    matches.push({ start: m.index, end: m.index + m[0].length });
    if (m[0].length === 0) re.lastIndex += 1;
  }
  return matches;
}

/// Index of the first match at or after `from` (wrapping to the first match),
/// or -1 when there are no matches.
export function nextMatchIndex(matches: FindMatch[], from: number): number {
  if (matches.length === 0) return -1;
  const hit = matches.findIndex((m) => m.start >= from);
  return hit === -1 ? 0 : hit;
}

/// Replace one match. Returns the new text and the caret position after the
/// replacement.
export function replaceMatch(
  text: string,
  match: FindMatch,
  replacement: string,
): TextEdit {
  const nextText = text.slice(0, match.start) + replacement + text.slice(match.end);
  const caret = match.start + replacement.length;
  return { text: nextText, selectionStart: caret, selectionEnd: caret };
}

/// Replace every literal match in one pass (case sensitivity per options).
export function replaceAllMatches(
  text: string,
  query: string,
  replacement: string,
  options: FindOptions = {},
): { text: string; count: number; selectionStart: number; selectionEnd: number } {
  const matches = findMatches(text, query, options);
  if (matches.length === 0) {
    return { text, count: 0, selectionStart: text.length, selectionEnd: text.length };
  }
  let out = '';
  let cursor = 0;
  for (const match of matches) {
    out += text.slice(cursor, match.start) + replacement;
    cursor = match.end;
  }
  out += text.slice(cursor);
  const caret = text.length + matches.length * (replacement.length - query.length);
  return { text: out, count: matches.length, selectionStart: caret, selectionEnd: caret };
}

/// Preview URL safety: only http(s) and mailto links are presented as links;
/// anything else (for example `javascript:`) is shown as plain text.
export function isSafeLinkUrl(url: string): boolean {
  const clean = url.trim().toLowerCase();
  return clean.startsWith('http://') || clean.startsWith('https://') || clean.startsWith('mailto:');
}
