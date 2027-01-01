/// Pure helpers for the X8 sandboxed artifact preview pane (BN-7).
/// Supports `.md`/`.markdown` (Build-owned minimal Markdown model rendered as
/// React elements — never raw HTML injection) and `.html`/`.htm`/`.svg`
/// (rendered inside an `<iframe sandbox="" srcDoc={...} />` with scripts off).

export type PreviewKind = 'markdown' | 'html' | 'svg';

export const MAX_PREVIEW_BYTES = 512 * 1024;

export function previewKindForPath(path: string): PreviewKind | null {
  const lower = path.toLowerCase();
  if (lower.endsWith('.md') || lower.endsWith('.markdown')) return 'markdown';
  if (lower.endsWith('.html') || lower.endsWith('.htm')) return 'html';
  if (lower.endsWith('.svg')) return 'svg';
  return null;
}

/// Build the document passed to `<iframe sandbox="" srcDoc={...} />`.
/// Because `sandbox=""` disables scripts, forms, popups, and same-origin
/// access, embedded `<script>` tags or event handlers cannot run.
export function buildSandboxedSrcDoc(kind: 'html' | 'svg', source: string): string {
  if (kind === 'html') return source;
  return [
    '<!doctype html>',
    '<html><head><meta charset="utf-8">',
    '<style>html,body{margin:0;padding:12px;background:Canvas;color:CanvasText;display:flex;justify-content:center;align-items:flex-start;}svg{max-width:100%;height:auto;}</style>',
    '</head><body>',
    source,
    '</body></html>',
  ].join('');
}

export type InlineToken =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'strong'; text: string }
  | { kind: 'em'; text: string }
  | { kind: 'link'; label: string; href: string; safe: boolean };

export type PreviewBlock =
  | { kind: 'heading'; level: 1 | 2 | 3 | 4 | 5 | 6; tokens: InlineToken[] }
  | { kind: 'paragraph'; tokens: InlineToken[] }
  | { kind: 'code'; language: string; code: string }
  | { kind: 'blockquote'; tokens: InlineToken[] }
  | { kind: 'ul'; items: InlineToken[][] }
  | { kind: 'ol'; items: InlineToken[][] }
  | { kind: 'hr' };

export function isSafePreviewHref(href: string): boolean {
  const trimmed = href.trim().toLowerCase();
  if (trimmed === '') return false;
  if (trimmed.startsWith('#') || trimmed.startsWith('/') || trimmed.startsWith('./') || trimmed.startsWith('../')) {
    return true;
  }
  return trimmed.startsWith('https://') || trimmed.startsWith('http://') || trimmed.startsWith('mailto:');
}

export function parseInlineTokens(input: string): InlineToken[] {
  const tokens: InlineToken[] = [];
  let i = 0;
  let buf = '';
  const flush = () => {
    if (buf !== '') {
      tokens.push({ kind: 'text', text: buf });
      buf = '';
    }
  };

  while (i < input.length) {
    // Inline code `...`
    if (input[i] === '`') {
      const end = input.indexOf('`', i + 1);
      if (end > i + 1) {
        flush();
        tokens.push({ kind: 'code', text: input.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    // Bold **...**
    if (input[i] === '*' && input[i + 1] === '*') {
      const end = input.indexOf('**', i + 2);
      if (end > i + 2) {
        flush();
        tokens.push({ kind: 'strong', text: input.slice(i + 2, end) });
        i = end + 2;
        continue;
      }
    }
    // Italic *...*
    if (input[i] === '*' && input[i + 1] !== '*') {
      const end = input.indexOf('*', i + 1);
      if (end > i + 1) {
        flush();
        tokens.push({ kind: 'em', text: input.slice(i + 1, end) });
        i = end + 1;
        continue;
      }
    }
    // Link [label](href) with balanced parentheses inside href.
    if (input[i] === '[') {
      const closeBracket = input.indexOf(']', i + 1);
      if (closeBracket > i + 1 && input[closeBracket + 1] === '(') {
        let depth = 1;
        let j = closeBracket + 2;
        while (j < input.length && depth > 0) {
          if (input[j] === '(') depth += 1;
          else if (input[j] === ')') depth -= 1;
          if (depth > 0) j += 1;
        }
        if (depth === 0 && j > closeBracket + 2) {
          const label = input.slice(i + 1, closeBracket);
          const href = input.slice(closeBracket + 2, j).trim();
          flush();
          tokens.push({ kind: 'link', label, href, safe: isSafePreviewHref(href) });
          i = j + 1;
          continue;
        }
      }
    }
    buf += input[i];
    i += 1;
  }
  flush();
  return tokens;
}

export function parseMarkdownBlocks(source: string): PreviewBlock[] {
  const lines = source.replace(/\r\n?/g, '\n').split('\n');
  const blocks: PreviewBlock[] = [];
  let i = 0;

  while (i < lines.length) {
    const line = lines[i];
    const trimmed = line.trim();
    if (trimmed === '') {
      i += 1;
      continue;
    }

    // Fenced code block
    const fence = trimmed.match(/^```(.*)$/);
    if (fence) {
      const language = fence[1].trim();
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith('```')) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      blocks.push({ kind: 'code', language, code: codeLines.join('\n') });
      continue;
    }

    // Horizontal rule
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) {
      blocks.push({ kind: 'hr' });
      i += 1;
      continue;
    }

    // ATX heading
    const heading = trimmed.match(/^(#{1,6})\s+(.+)$/);
    if (heading) {
      const level = heading[1].length as 1 | 2 | 3 | 4 | 5 | 6;
      blocks.push({ kind: 'heading', level, tokens: parseInlineTokens(heading[2].trim()) });
      i += 1;
      continue;
    }

    // Blockquote
    if (trimmed.startsWith('>')) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith('>')) {
        quoteLines.push(lines[i].trim().replace(/^>\s?/, ''));
        i += 1;
      }
      blocks.push({ kind: 'blockquote', tokens: parseInlineTokens(quoteLines.join(' ')) });
      continue;
    }

    // Unordered list
    if (/^[-*+]\s+/.test(trimmed)) {
      const items: InlineToken[][] = [];
      while (i < lines.length && /^[-*+]\s+/.test(lines[i].trim())) {
        items.push(parseInlineTokens(lines[i].trim().replace(/^[-*+]\s+/, '')));
        i += 1;
      }
      blocks.push({ kind: 'ul', items });
      continue;
    }

    // Ordered list
    if (/^\d+\.\s+/.test(trimmed)) {
      const items: InlineToken[][] = [];
      while (i < lines.length && /^\d+\.\s+/.test(lines[i].trim())) {
        items.push(parseInlineTokens(lines[i].trim().replace(/^\d+\.\s+/, '')));
        i += 1;
      }
      blocks.push({ kind: 'ol', items });
      continue;
    }

    // Paragraph
    const paraLines: string[] = [];
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !lines[i].trim().startsWith('```') &&
      !/^(#{1,6})\s+/.test(lines[i].trim()) &&
      !lines[i].trim().startsWith('>') &&
      !/^[-*+]\s+/.test(lines[i].trim()) &&
      !/^\d+\.\s+/.test(lines[i].trim()) &&
      !/^(-{3,}|\*{3,}|_{3,})$/.test(lines[i].trim())
    ) {
      paraLines.push(lines[i].trim());
      i += 1;
    }
    blocks.push({ kind: 'paragraph', tokens: parseInlineTokens(paraLines.join(' ')) });
  }

  return blocks;
}
