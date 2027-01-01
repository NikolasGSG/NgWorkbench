/// Pure Markdown model for the Research note preview/outline/find (U1).
/// Research-local by design (no studio→studio imports): a deliberately
/// small, safe subset — block parsing plus inline bold/italic/strike/code/
/// links rendered by React, never raw HTML. The Markdown source text in
/// the note file remains the single authoritative representation.

export type Inline =
  | { kind: 'text'; text: string }
  | { kind: 'bold' | 'italic' | 'strike' | 'code'; text: string }
  | {
      kind: 'link';
      text: string;
      href: string;
      internal: { entityType: string; entityId: string } | null;
    };

export type Block =
  | { kind: 'heading'; level: number; text: string; inlines: Inline[]; line: number }
  | { kind: 'paragraph'; inlines: Inline[]; line: number }
  | {
      kind: 'list';
      ordered: boolean;
      items: Array<{
        inlines: Inline[];
        line: number;
        task: 'todo' | 'done' | null;
      }>;
      line: number;
    }
  | { kind: 'blockquote'; inlines: Inline[]; line: number }
  | { kind: 'code'; text: string; line: number }
  | { kind: 'hr'; line: number }
  | { kind: 'table'; header: string[]; rows: string[][]; line: number };

export interface HeadingRef {
  level: number;
  text: string;
  line: number;
}

const NGW_SCHEME = 'ngw://';

export function parseNgwHref(href: string): { entityType: string; entityId: string } | null {
  if (!href.startsWith(NGW_SCHEME)) return null;
  const rest = href.slice(NGW_SCHEME.length);
  const slash = rest.indexOf('/');
  if (slash <= 0 || slash === rest.length - 1) return null;
  return { entityType: rest.slice(0, slash), entityId: rest.slice(slash + 1) };
}

/** Parse inline Markdown into safe segments. Unmatched markers stay literal. */
export function parseInline(text: string): Inline[] {
  const out: Inline[] = [];
  let i = 0;
  let buffer = '';
  const flush = () => {
    if (buffer !== '') {
      out.push({ kind: 'text', text: buffer });
      buffer = '';
    }
  };
  while (i < text.length) {
    const ch = text[i];
    // Code span (binds tightest).
    if (ch === '`') {
      const end = text.indexOf('`', i + 1);
      if (end > i + 1) {
        flush();
        out.push({ kind: 'code', text: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    // Link [label](href)
    if (ch === '[') {
      const labelEnd = text.indexOf(']', i + 1);
      if (labelEnd > i + 1 && text[labelEnd + 1] === '(') {
        const hrefEnd = text.indexOf(')', labelEnd + 2);
        if (hrefEnd > labelEnd + 2) {
          flush();
          const href = text.slice(labelEnd + 2, hrefEnd).trim();
          out.push({
            kind: 'link',
            text: text.slice(i + 1, labelEnd),
            href,
            internal: parseNgwHref(href),
          });
          i = hrefEnd + 1;
          continue;
        }
      }
    }
    // Bold **text** / __text__
    if ((ch === '*' && text[i + 1] === '*') || (ch === '_' && text[i + 1] === '_')) {
      const marker = text.slice(i, i + 2);
      const end = text.indexOf(marker, i + 2);
      if (end > i + 2) {
        flush();
        out.push({ kind: 'bold', text: text.slice(i + 2, end) });
        i = end + 2;
        continue;
      }
    }
    // Strikethrough ~~text~~
    if (ch === '~' && text[i + 1] === '~') {
      const end = text.indexOf('~~', i + 2);
      if (end > i + 2) {
        flush();
        out.push({ kind: 'strike', text: text.slice(i + 2, end) });
        i = end + 2;
        continue;
      }
    }
    // Italic *text* / _text_ (no intra-word underscore emphasis)
    if (ch === '*' || (ch === '_' && (i === 0 || /\s/.test(text[i - 1])))) {
      const end = text.indexOf(ch, i + 1);
      if (end > i + 1) {
        flush();
        out.push({ kind: 'italic', text: text.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    buffer += ch;
    i += 1;
  }
  flush();
  return out;
}

export function inlinesToPlainText(inlines: readonly Inline[]): string {
  return inlines.map((part) => part.text).join('');
}

function isTableDivider(line: string): boolean {
  return /^\s*\|?[\s:|-]+\|?\s*$/.test(line) && line.includes('-') && line.includes('|');
}

function splitTableRow(line: string): string[] {
  const trimmed = line.trim().replace(/^\|/, '').replace(/\|$/, '');
  return trimmed.split('|').map((cell) => cell.trim().replace(/\\\|/g, '|'));
}

/** Parse Markdown source into the preview block model (1-based line numbers). */
export function parseMarkdown(input: string): Block[] {
  const lines = input.replace(/\r\n|\r/g, '\n').split('\n');
  const blocks: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const raw = lines[i];
    const lineNo = i + 1;
    const trimmed = raw.trim();

    if (trimmed === '') {
      i += 1;
      continue;
    }
    // Fenced code.
    if (trimmed.startsWith('```')) {
      const body: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        body.push(lines[i]);
        i += 1;
      }
      i += 1; // closing fence (or EOF)
      blocks.push({ kind: 'code', text: body.join('\n'), line: lineNo });
      continue;
    }
    // Heading.
    const heading = /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(raw.trimEnd());
    if (heading) {
      const text = heading[2];
      blocks.push({ kind: 'heading', level: heading[1].length, text, inlines: parseInline(text), line: lineNo });
      i += 1;
      continue;
    }
    // Horizontal rule.
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push({ kind: 'hr', line: lineNo });
      i += 1;
      continue;
    }
    // Blockquote (consecutive > lines merged).
    if (trimmed.startsWith('>')) {
      const parts: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        parts.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      blocks.push({ kind: 'blockquote', inlines: parseInline(parts.join(' ')), line: lineNo });
      continue;
    }
    // List (consecutive items of the same orderedness).
    const firstItem = /^\s*([-*+]|\d+[.)])\s+/.exec(raw);
    if (firstItem) {
      const ordered = /\d/.test(firstItem[1]);
      const items: Array<{ inlines: Inline[]; line: number; task: 'todo' | 'done' | null }> = [];
      while (i < lines.length) {
        const m = /^\s*([-*+]|\d+[.)])\s+(.*)$/.exec(lines[i]);
        if (!m || /\d/.test(m[1]) !== ordered) break;
        const body = m[2];
        const taskMatch = /^\[([ xX])\]\s+(.*)$/.exec(body);
        if (taskMatch) {
          items.push({
            inlines: parseInline(taskMatch[2]),
            line: i + 1,
            task: taskMatch[1].toLowerCase() === 'x' ? 'done' : 'todo',
          });
        } else {
          items.push({ inlines: parseInline(body), line: i + 1, task: null });
        }
        i += 1;
      }
      blocks.push({ kind: 'list', ordered, items, line: lineNo });
      continue;
    }
    // Pipe table: header row + divider + data rows.
    if (trimmed.includes('|') && i + 1 < lines.length && isTableDivider(lines[i + 1])) {
      const header = splitTableRow(raw);
      i += 2;
      const rows: string[][] = [];
      while (i < lines.length && lines[i].trim().includes('|') && lines[i].trim() !== '') {
        rows.push(splitTableRow(lines[i]));
        i += 1;
      }
      blocks.push({ kind: 'table', header, rows, line: lineNo });
      continue;
    }
    // Paragraph: consecutive non-blank lines that do not start a new block.
    const parts: string[] = [trimmed];
    i += 1;
    while (i < lines.length) {
      const next = lines[i];
      const nextTrimmed = next.trim();
      if (
        nextTrimmed === '' ||
        /^#{1,6}\s+/.test(nextTrimmed) ||
        nextTrimmed.startsWith('>') ||
        nextTrimmed.startsWith('```') ||
        /^\s*([-*+]|\d+[.)])\s+/.test(next) ||
        /^(-{3,}|\*{3,}|_{3,})$/.test(nextTrimmed)
      ) {
        break;
      }
      parts.push(nextTrimmed);
      i += 1;
    }
    blocks.push({ kind: 'paragraph', inlines: parseInline(parts.join(' ')), line: lineNo });
  }
  return blocks;
}

export function extractHeadings(text: string): HeadingRef[] {
  const headings: HeadingRef[] = [];
  let inFence = false;
  const lines = text.replace(/\r\n|\r/g, '\n').split('\n');
  lines.forEach((raw, idx) => {
    if (raw.trim().startsWith('```')) {
      inFence = !inFence;
      return;
    }
    if (inFence) return;
    const m = /^(#{1,6})\s+(.*?)\s*#*\s*$/.exec(raw.trimEnd());
    if (m) headings.push({ level: m[1].length, text: m[2], line: idx + 1 });
  });
  return headings;
}

/** Plain-text first paragraph (for synthesis snippets), or '' when none. */
export function firstParagraphText(text: string): string {
  for (const block of parseMarkdown(text)) {
    if (block.kind === 'paragraph') {
      const plain = inlinesToPlainText(block.inlines).trim();
      if (plain !== '') return plain;
    }
  }
  return '';
}

/** Character offset of the start of a 1-based line. */
export function lineStartOffset(text: string, line: number): number {
  if (line <= 1) return 0;
  let seen = 0;
  for (let i = 0; i < text.length; i += 1) {
    if (text[i] === '\n') {
      seen += 1;
      if (seen === line - 1) return i + 1;
    }
  }
  return text.length;
}

/** Toggle a task marker on one source line; null when the line is not a task item. */
export function toggleTaskLine(text: string, line: number): string | null {
  const lines = text.split('\n');
  const idx = line - 1;
  if (idx < 0 || idx >= lines.length) return null;
  const m = /^(\s*[-*+]\s+)\[([ xX])\](\s+.*)$/.exec(lines[idx]);
  if (!m) return null;
  const next = m[2].toLowerCase() === 'x' ? ' ' : 'x';
  lines[idx] = `${m[1]}[${next}]${m[3]}`;
  return lines.join('\n');
}

export interface TextMatchRef {
  start: number;
  end: number;
  line: number;
}

/** Literal find (case option) with 1-based line numbers. */
export function findMatches(text: string, query: string, caseSensitive: boolean): TextMatchRef[] {
  if (query === '') return [];
  const out: TextMatchRef[] = [];
  const needle = caseSensitive ? query : query.toLowerCase();
  let from = 0;
  for (;;) {
    let found = -1;
    if (caseSensitive) {
      found = text.indexOf(query, from);
    } else {
      // Per-position compare keeps offsets exact even for exotic casing.
      for (let i = from; i + query.length <= text.length; i += 1) {
        if (text.slice(i, i + query.length).toLowerCase() === needle) {
          found = i;
          break;
        }
      }
    }
    if (found < 0) break;
    const line = text.slice(0, found).split('\n').length;
    out.push({ start: found, end: found + query.length, line });
    from = found + Math.max(1, query.length);
  }
  return out;
}

export function replaceMatch(text: string, match: TextMatchRef, replacement: string): string {
  return text.slice(0, match.start) + replacement + text.slice(match.end);
}

/** Replace all literal occurrences; returns the new text and the count. */
export function replaceAllMatches(
  text: string,
  query: string,
  caseSensitive: boolean,
  replacement: string,
): { text: string; count: number } {
  const matches = findMatches(text, query, caseSensitive);
  if (matches.length === 0) return { text, count: 0 };
  let next = text;
  // Replace from the end so earlier offsets stay valid.
  for (let i = matches.length - 1; i >= 0; i -= 1) {
    next = replaceMatch(next, matches[i], replacement);
  }
  return { text: next, count: matches.length };
}
