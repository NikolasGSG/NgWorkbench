import { describe, expect, it } from 'vitest';
import {
  blockStyleAt,
  documentStats,
  findMatches,
  insertBlockSnippet,
  insertCodeBlock,
  insertHorizontalRule,
  insertMarkdownLink,
  insertTableSnippet,
  isSafeLinkUrl,
  markdownOutline,
  nextMatchIndex,
  parseInline,
  parseMarkdown,
  replaceAllMatches,
  replaceMatch,
  toggleLinePrefix,
  wrapInline,
} from './markdown-model';

describe('parseMarkdown blocks', () => {
  it('parses headings, paragraphs, quotes, rules, and code fences with line numbers', () => {
    const text = [
      '# Title',
      '',
      'First line',
      'second line',
      '',
      '> quoted one',
      '> quoted two',
      '',
      '---',
      '',
      '```ts',
      'const x = 1;',
      'console.log(x);',
      '```',
      '',
      '#### Deep heading',
    ].join('\n');
    expect(parseMarkdown(text)).toEqual([
      { type: 'heading', level: 1, text: 'Title', line: 1 },
      { type: 'paragraph', text: 'First line\nsecond line', line: 3 },
      { type: 'quote', text: 'quoted one\nquoted two', line: 6 },
      { type: 'rule', line: 9 },
      { type: 'code', language: 'ts', text: 'const x = 1;\nconsole.log(x);', line: 11 },
      { type: 'heading', level: 4, text: 'Deep heading', line: 16 },
    ]);
    expect(parseMarkdown('')).toEqual([]);
    expect(parseMarkdown('   \n\n')).toEqual([]);
  });

  it('does not treat #hashtag as a heading and accepts empty headings', () => {
    expect(parseMarkdown('#hashtag')).toEqual([
      { type: 'paragraph', text: '#hashtag', line: 1 },
    ]);
    expect(parseMarkdown('##')).toEqual([{ type: 'heading', level: 2, text: '', line: 1 }]);
    expect(parseMarkdown('### Title ###')).toEqual([
      { type: 'heading', level: 3, text: 'Title ###', line: 1 },
    ]);
  });

  it('closes fenced code only with a matching fence, and keeps an unclosed fence as code', () => {
    expect(parseMarkdown('```\na\n~~~\nb\n```\nafter')).toEqual([
      { type: 'code', language: '', text: 'a\n~~~\nb', line: 1 },
      { type: 'paragraph', text: 'after', line: 6 },
    ]);
    expect(parseMarkdown('```py\nprint(1)\n')).toEqual([
      { type: 'code', language: 'py', text: 'print(1)', line: 1 },
    ]);
    expect(parseMarkdown('   ```js\nx\n   ```')).toEqual([
      { type: 'code', language: 'js', text: 'x', line: 1 },
    ]);
  });

  it('parses unordered, ordered, and task lists', () => {
    const text = '- one\n* two\n- [ ] todo\n- [x] done\n\n3. three\n4) four';
    expect(parseMarkdown(text)).toEqual([
      {
        type: 'list',
        ordered: false,
        start: 1,
        line: 1,
        items: [
          { text: 'one', checked: null, line: 1 },
          { text: 'two', checked: null, line: 2 },
          { text: 'todo', checked: false, line: 3 },
          { text: 'done', checked: true, line: 4 },
        ],
      },
      {
        type: 'list',
        ordered: true,
        start: 3,
        line: 6,
        items: [
          { text: 'three', checked: null, line: 6 },
          { text: 'four', checked: null, line: 7 },
        ],
      },
    ]);
  });

  it('parses pipe tables with alignment and escaped pipes', () => {
    const text = [
      '| Item | Notes | Score |',
      '| :--- | :---: | ---: |',
      '| A \\| B | "x" | 10 |',
      '| short |',
    ].join('\n');
    expect(parseMarkdown(text)).toEqual([
      {
        type: 'table',
        line: 1,
        header: ['Item', 'Notes', 'Score'],
        align: ['left', 'center', 'right'],
        rows: [
          ['A | B', '"x"', '10'],
          ['short', '', ''],
        ],
      },
    ]);
    expect(parseMarkdown('a | b\n--- | ---')).toEqual([
      {
        type: 'table',
        line: 1,
        header: ['a', 'b'],
        align: [null, null],
        rows: [],
      },
    ]);
    expect(parseMarkdown('a | b\n--- | ---\n1 | 2')).toEqual([
      {
        type: 'table',
        line: 1,
        header: ['a', 'b'],
        align: [null, null],
        rows: [['1', '2']],
      },
    ]);
  });

  it('stops a paragraph at the next block opener and handles CRLF', () => {
    const blocks = parseMarkdown('para one\r\npara two\r\n- item\r\n# Head\r\nrest');
    expect(blocks.map((b) => b.type)).toEqual(['paragraph', 'list', 'heading', 'paragraph']);
    expect(blocks[0]).toEqual({ type: 'paragraph', text: 'para one\npara two', line: 1 });
    expect(blocks[3]).toEqual({ type: 'paragraph', text: 'rest', line: 5 });
  });
});

describe('inline parsing', () => {
  it('parses bold, italic, strikethrough, code, and links', () => {
    expect(parseInline('a **bold** and *it* and ~~gone~~ and `x*y` and [site](https://x.test)')).toEqual([
      { type: 'text', text: 'a ' },
      { type: 'strong', children: [{ type: 'text', text: 'bold' }] },
      { type: 'text', text: ' and ' },
      { type: 'em', children: [{ type: 'text', text: 'it' }] },
      { type: 'text', text: ' and ' },
      { type: 'del', children: [{ type: 'text', text: 'gone' }] },
      { type: 'text', text: ' and ' },
      { type: 'code', text: 'x*y' },
      { type: 'text', text: ' and ' },
      { type: 'link', text: 'site', url: 'https://x.test' },
    ]);
  });

  it('supports underscores only at word boundaries', () => {
    expect(parseInline('_em_')).toEqual([{ type: 'em', children: [{ type: 'text', text: 'em' }] }]);
    expect(parseInline('__strong__')).toEqual([
      { type: 'strong', children: [{ type: 'text', text: 'strong' }] },
    ]);
    expect(parseInline('snake_case_name')).toEqual([{ type: 'text', text: 'snake_case_name' }]);
    expect(parseInline('a_b_ c')).toEqual([{ type: 'text', text: 'a_b_ c' }]);
  });

  it('keeps unmatched markers, escapes, and raw HTML as literal text', () => {
    expect(parseInline('**open')).toEqual([{ type: 'text', text: '**open' }]);
    expect(parseInline('a * b')).toEqual([{ type: 'text', text: 'a * b' }]);
    expect(parseInline('\\*not italic\\*')).toEqual([{ type: 'text', text: '*not italic*' }]);
    expect(parseInline('<script>alert(1)</script>')).toEqual([
      { type: 'text', text: '<script>alert(1)</script>' },
    ]);
    expect(parseInline('![alt](https://x.test/a.png)')).toEqual([
      { type: 'text', text: '[image: alt]' },
    ]);
    expect(parseInline('[bad](javascript:alert(1))')).toEqual([
      { type: 'link', text: 'bad', url: 'javascript:alert(1)' },
    ]);
    expect(isSafeLinkUrl('https://example.test')).toBe(true);
    expect(isSafeLinkUrl('mailto:a@b.test')).toBe(true);
    expect(isSafeLinkUrl('javascript:alert(1)')).toBe(false);
    expect(isSafeLinkUrl('/relative')).toBe(false);
  });

  it('parses nested emphasis and links inside strong text', () => {
    expect(parseInline('**bold and *italic***')).toEqual([
      {
        type: 'strong',
        children: [
          { type: 'text', text: 'bold and ' },
          { type: 'em', children: [{ type: 'text', text: 'italic' }] },
        ],
      },
    ]);
  });
});

describe('outline and statistics', () => {
  it('lists headings with levels, block indexes, and lines', () => {
    const text = '# One\n\npara\n\n## Two\n### Deep\n';
    expect(markdownOutline(text)).toEqual([
      { level: 1, text: 'One', blockIndex: 0, line: 1 },
      { level: 2, text: 'Two', blockIndex: 2, line: 5 },
      { level: 3, text: 'Deep', blockIndex: 3, line: 6 },
    ]);
    expect(markdownOutline('##')).toEqual([
      { level: 2, text: 'Untitled heading', blockIndex: 0, line: 1 },
    ]);
  });

  it('counts visible words, source characters, lines, headings, and reading time', () => {
    expect(documentStats('')).toEqual({
      words: 0,
      characters: 0,
      lines: 0,
      headings: 0,
      readingMinutes: 0,
    });
    const stats = documentStats('# Title\n\nHello **bright** world.\n\n- one\n- two\n');
    expect(stats.headings).toBe(1);
    expect(stats.words).toBe(6);
    expect(stats.characters).toBe(46);
    expect(stats.lines).toBe(7);
    expect(stats.readingMinutes).toBe(1);
    expect(documentStats('word '.repeat(201)).readingMinutes).toBe(2);
  });
});

describe('formatting transforms', () => {
  it('toggles headings across selected lines and replaces other heading levels', () => {
    const text = 'alpha\nbeta\ngamma';
    expect(toggleLinePrefix(text, 0, 0, 'h1')).toEqual({
      text: '# alpha\nbeta\ngamma',
      selectionStart: 0,
      selectionEnd: 7,
    });
    expect(toggleLinePrefix(text, 0, text.length, 'h2')).toEqual({
      text: '## alpha\n## beta\n## gamma',
      selectionStart: 0,
      selectionEnd: 25,
    });
    const h2 = toggleLinePrefix(text, 0, text.length, 'h2').text;
    expect(toggleLinePrefix(h2, 0, h2.length, 'h2').text).toBe(text);
    const h1 = toggleLinePrefix(text, 6, 6, 'h1').text;
    expect(toggleLinePrefix(h1, 0, h1.length, 'h2').text).toBe('## alpha\n## beta\n## gamma');
    expect(toggleLinePrefix(h1, 0, h1.length, 'h2').text).not.toContain('# #');
  });

  it('keeps empty lines empty when prefixing a block', () => {
    expect(toggleLinePrefix('a\n\nb', 0, 4, 'bullet')).toEqual({
      text: '- a\n\n- b',
      selectionStart: 0,
      selectionEnd: 8,
    });
  });

  it('toggles bullets, task items, numbered lists, and quotes', () => {
    const text = 'one\ntwo\nthree';
    const bullets = toggleLinePrefix(text, 0, text.length, 'bullet').text;
    expect(bullets).toBe('- one\n- two\n- three');
    expect(toggleLinePrefix(bullets, 0, bullets.length, 'bullet').text).toBe(text);
    expect(toggleLinePrefix(bullets, 0, bullets.length, 'task').text).toBe(
      '- [ ] one\n- [ ] two\n- [ ] three',
    );
    const tasks = toggleLinePrefix(bullets, 0, bullets.length, 'task').text;
    expect(toggleLinePrefix(tasks, 0, tasks.length, 'task').text).toBe(text);
    expect(toggleLinePrefix(text, 0, text.length, 'ordered').text).toBe('1. one\n2. two\n3. three');
    const ordered = '1. one\n2. two\n3. three';
    expect(toggleLinePrefix(ordered, 0, ordered.length, 'ordered').text).toBe(text);
    expect(toggleLinePrefix('- one\n\n- two', 0, 12, 'quote').text).toBe('> - one\n\n> - two');
    const quoted = '> one\n> two';
    expect(toggleLinePrefix(quoted, 0, quoted.length, 'quote').text).toBe('one\ntwo');
  });

  it('clamps out-of-range selections', () => {
    expect(toggleLinePrefix('abc', -5, 999, 'h1').text).toBe('# abc');
    expect(toggleLinePrefix('alpha\nbeta', 0, 6, 'bullet').text).toBe('- alpha\nbeta');
    expect(toggleLinePrefix('alpha\nbeta', 0, 5, 'bullet').text).toBe('- alpha\nbeta');
  });

  it('reports the block style at the caret', () => {
    expect(blockStyleAt('plain', 0)).toBe('paragraph');
    expect(blockStyleAt('# one\n## two\n- [ ] task\n- item\n1. ord\n> - quoted', 2)).toBe('h1');
    expect(blockStyleAt('# one\n## two\n- [ ] task\n- item\n1. ord\n> - quoted', 8)).toBe('h2');
    const text = '# one\n## two\n- [ ] task\n- item\n1. ord\n> - quoted';
    expect(blockStyleAt(text, text.indexOf('task'))).toBe('task');
    expect(blockStyleAt(text, text.indexOf('item'))).toBe('bullet');
    expect(blockStyleAt(text, text.indexOf('ord'))).toBe('ordered');
    expect(blockStyleAt(text, text.indexOf('quoted'))).toBe('quote');
    expect(blockStyleAt('### deep', 4)).toBe('h3');
    expect(blockStyleAt('', 0)).toBe('paragraph');
  });
});

describe('inline wraps, links, and snippets', () => {
  it('wraps and unwraps selected text and inserts placeholders', () => {
    expect(wrapInline('hello world', 6, 11, '**')).toEqual({
      text: 'hello **world**',
      selectionStart: 8,
      selectionEnd: 13,
    });
    expect(wrapInline('hello **world**', 8, 13, '**')).toEqual({
      text: 'hello world',
      selectionStart: 6,
      selectionEnd: 11,
    });
    expect(wrapInline('hello', 5, 5, '`')).toEqual({
      text: 'hello`text`',
      selectionStart: 6,
      selectionEnd: 10,
    });
    expect(wrapInline('**x**', 0, 5, '**')).toEqual({
      text: 'x',
      selectionStart: 0,
      selectionEnd: 1,
    });
  });

  it('inserts a link with the URL selected and labels from the selection', () => {
    expect(insertMarkdownLink('see docs', 4, 8)).toEqual({
      text: 'see [docs](https://)',
      selectionStart: 11,
      selectionEnd: 19,
    });
    const empty = insertMarkdownLink('go ', 3, 3);
    expect(empty.text).toBe('go [link text](https://)');
    expect(empty.text.slice(empty.selectionStart, empty.selectionEnd)).toBe('https://');
  });

  it('inserts standalone blocks with blank-line separation', () => {
    expect(insertBlockSnippet('para', 4, 4, '---', 3)).toEqual({
      text: 'para\n\n---',
      selectionStart: 9,
      selectionEnd: 9,
    });
    expect(insertBlockSnippet('', 0, 0, '---', 3)).toEqual({
      text: '---',
      selectionStart: 3,
      selectionEnd: 3,
    });
    expect(insertHorizontalRule('a', 1, 1).text).toBe('a\n\n---');
    expect(insertTableSnippet('', 0, 0).text).toContain('| Column 1 | Column 2 |');
    expect(insertCodeBlock('const x = 1;', 0, 12)).toEqual({
      text: '```\nconst x = 1;\n```',
      selectionStart: 4,
      selectionEnd: 16,
    });
    expect(insertCodeBlock('', 0, 0)).toEqual({
      text: '```\n\n```',
      selectionStart: 4,
      selectionEnd: 4,
    });
  });
});

describe('find and replace', () => {
  it('finds literal, non-overlapping matches with optional case sensitivity', () => {
    expect(findMatches('aaaa', 'aa')).toEqual([
      { start: 0, end: 2 },
      { start: 2, end: 4 },
    ]);
    expect(findMatches('Alpha alpha ALPHA', 'alpha')).toEqual([
      { start: 0, end: 5 },
      { start: 6, end: 11 },
      { start: 12, end: 17 },
    ]);
    expect(findMatches('Alpha alpha ALPHA', 'alpha', { caseSensitive: true })).toEqual([
      { start: 6, end: 11 },
    ]);
    expect(findMatches('a.b aXb', 'a.b')).toEqual([{ start: 0, end: 3 }]);
    expect(findMatches('abc', '')).toEqual([]);
  });

  it('picks the next match with wrap-around', () => {
    const matches = findMatches('one two one', 'one');
    expect(nextMatchIndex(matches, 0)).toBe(0);
    expect(nextMatchIndex(matches, 1)).toBe(1);
    expect(nextMatchIndex(matches, 8)).toBe(1);
    expect(nextMatchIndex(matches, 99)).toBe(0);
    expect(nextMatchIndex([], 0)).toBe(-1);
  });

  it('replaces one match and all matches', () => {
    const matches = findMatches('a cat and a Cat', 'cat');
    const first = replaceMatch('a cat and a Cat', matches[0], 'dog');
    expect(first.text).toBe('a dog and a Cat');
    expect(first.selectionStart).toBe(5);
    const all = replaceAllMatches('a cat and a Cat', 'cat', 'dog');
    expect(all.text).toBe('a dog and a dog');
    expect(all.count).toBe(2);
    expect(all.selectionStart).toBe(all.text.length);
    const sensitive = replaceAllMatches('a cat and a Cat', 'cat', 'dog', { caseSensitive: true });
    expect(sensitive.text).toBe('a dog and a Cat');
    expect(sensitive.count).toBe(1);
    expect(replaceAllMatches('abc', 'zzz', 'x').text).toBe('abc');
    expect(replaceAllMatches('abc', 'zzz', 'x').count).toBe(0);
    expect(replaceAllMatches('aaa', 'a', 'aa').text).toBe('aaaaaa');
  });
});
