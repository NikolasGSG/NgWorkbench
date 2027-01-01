import { describe, expect, it } from 'vitest';
import {
  extractHeadings,
  findMatches,
  firstParagraphText,
  lineStartOffset,
  parseInline,
  parseMarkdown,
  parseNgwHref,
  replaceAllMatches,
  replaceMatch,
  toggleTaskLine,
} from './note-markdown';

describe('inline parsing', () => {
  it('parses bold/italic/code/strike and keeps unmatched markers literal', () => {
    const parts = parseInline('a **bold** *it* `code` ~~gone~~ 2 * 3');
    expect(parts.map((p) => p.kind)).toEqual(['text', 'bold', 'text', 'italic', 'text', 'code', 'text', 'strike', 'text']);
    expect(parseInline('plain * text')[0]).toEqual({ kind: 'text', text: 'plain * text' });
  });

  it('parses internal ngw links and leaves external links unlinked-internal', () => {
    const parts = parseInline('[Task](ngw://task/abc-123) and [web](https://example.invalid)');
    expect(parts[0]).toEqual({
      kind: 'link',
      text: 'Task',
      href: 'ngw://task/abc-123',
      internal: { entityType: 'task', entityId: 'abc-123' },
    });
    const web = parts.find((p) => p.kind === 'link' && p.href.startsWith('https://'));
    expect(web).toMatchObject({ href: 'https://example.invalid', internal: null });
    expect(parseNgwHref('ngw://task')).toBeNull();
    expect(parseNgwHref('https://x.invalid')).toBeNull();
  });
});

describe('block parsing', () => {
  const doc = [
    '# Title',
    '',
    'Hello **world**.',
    '',
    '- [ ] first task',
    '- [x] second done',
    '- plain item',
    '',
    '> quoted',
    '',
    '| A | B |',
    '|---|---|',
    '| 1 | 2 |',
    '',
    '```',
    'code <b>raw</b>',
    '```',
    '',
    '---',
  ].join('\n');

  it('parses headings, tasks, quote, table, code, hr', () => {
    const blocks = parseMarkdown(doc);
    expect(blocks.map((b) => b.kind)).toEqual([
      'heading',
      'paragraph',
      'list',
      'blockquote',
      'table',
      'code',
      'hr',
    ]);
    const list = blocks[2];
    if (list.kind !== 'list') throw new Error('expected list');
    expect(list.items.map((i) => i.task)).toEqual(['todo', 'done', null]);
    expect(list.items[0].line).toBe(5);
    const table = blocks[4];
    if (table.kind !== 'table') throw new Error('expected table');
    expect(table.header).toEqual(['A', 'B']);
    expect(table.rows).toEqual([['1', '2']]);
    const code = blocks[5];
    if (code.kind !== 'code') throw new Error('expected code');
    expect(code.text).toBe('code <b>raw</b>'); // fenced code stays raw text, never HTML
  });

  it('extracts headings outside fences with line numbers', () => {
    const headings = extractHeadings('# Top\n\n```\n# not a heading\n```\n\n## Real\n');
    expect(headings).toEqual([
      { level: 1, text: 'Top', line: 1 },
      { level: 2, text: 'Real', line: 7 },
    ]);
  });

  it('returns the first paragraph as plain text', () => {
    expect(firstParagraphText('# T\n\nFirst **para** here.\n\nSecond.')).toBe('First para here.');
    expect(firstParagraphText('# Only headings\n')).toBe('');
  });
});

describe('source line helpers', () => {
  it('computes line start offsets', () => {
    expect(lineStartOffset('ab\ncd\nef', 1)).toBe(0);
    expect(lineStartOffset('ab\ncd\nef', 3)).toBe(6);
    expect(lineStartOffset('ab', 9)).toBe(2);
  });

  it('toggles task lines only', () => {
    expect(toggleTaskLine('- [ ] do it\nplain', 1)).toBe('- [x] do it\nplain');
    expect(toggleTaskLine('- [X] done', 1)).toBe('- [ ] done');
    expect(toggleTaskLine('plain', 1)).toBeNull();
    expect(toggleTaskLine('- not a task', 1)).toBeNull();
  });
});

describe('find and replace', () => {
  it('finds literal matches with lines, case-insensitively by default compare', () => {
    const matches = findMatches('One\none ONE\nzzz', 'one', false);
    expect(matches.map((m) => m.line)).toEqual([1, 2, 2]);
    expect(findMatches('One', 'one', true)).toEqual([]);
    expect(findMatches('abc', '', false)).toEqual([]);
  });

  it('replaces one and all without rescanning replacements', () => {
    const text = 'a a a';
    const first = findMatches(text, 'a', true)[0];
    expect(replaceMatch(text, first, 'bb')).toBe('bb a a');
    expect(replaceAllMatches(text, 'a', true, 'aa')).toEqual({ text: 'aa aa aa', count: 3 });
    expect(replaceAllMatches(text, 'zzz', true, 'x')).toEqual({ text, count: 0 });
  });
});
