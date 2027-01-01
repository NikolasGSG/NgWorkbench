import { describe, expect, it } from 'vitest';
import {
  buildSandboxedSrcDoc,
  isSafePreviewHref,
  parseInlineTokens,
  parseMarkdownBlocks,
  previewKindForPath,
} from './code-preview';

describe('code-preview helpers', () => {
  it('detects previewable file extensions', () => {
    expect(previewKindForPath('README.md')).toBe('markdown');
    expect(previewKindForPath('docs/guide.MARKDOWN')).toBe('markdown');
    expect(previewKindForPath('public/index.html')).toBe('html');
    expect(previewKindForPath('assets/logo.svg')).toBe('svg');
    expect(previewKindForPath('src/main.rs')).toBeNull();
  });

  it('builds sandboxed srcDoc for html and svg', () => {
    expect(buildSandboxedSrcDoc('html', '<h1>Hi</h1>')).toBe('<h1>Hi</h1>');
    const svgDoc = buildSandboxedSrcDoc('svg', '<svg><circle r="5"/></svg>');
    expect(svgDoc).toContain('<!doctype html>');
    expect(svgDoc).toContain('<svg><circle r="5"/></svg>');
  });

  it('rejects javascript: and data: links in markdown inline tokens', () => {
    expect(isSafePreviewHref('https://example.com')).toBe(true);
    expect(isSafePreviewHref('./doc.md')).toBe(true);
    expect(isSafePreviewHref('javascript:alert(1)')).toBe(false);
    expect(isSafePreviewHref('data:text/html,hi')).toBe(false);

    const tokens = parseInlineTokens('See **bold**, *em*, `code`, [ok](https://x.test) and [bad](javascript:alert(1))');
    expect(tokens).toContainEqual({ kind: 'strong', text: 'bold' });
    expect(tokens).toContainEqual({ kind: 'em', text: 'em' });
    expect(tokens).toContainEqual({ kind: 'code', text: 'code' });
    expect(tokens).toContainEqual({ kind: 'link', label: 'ok', href: 'https://x.test', safe: true });
    expect(tokens).toContainEqual({ kind: 'link', label: 'bad', href: 'javascript:alert(1)', safe: false });
  });

  it('parses headings, code blocks, lists, blockquotes, hr, and paragraphs', () => {
    const md = [
      '# Title',
      '',
      'Intro paragraph.',
      '',
      '- one',
      '- two',
      '',
      '1. first',
      '2. second',
      '',
      '> a quote',
      '',
      '---',
      '',
      '```ts',
      'const x = 1;',
      '```',
    ].join('\n');
    const blocks = parseMarkdownBlocks(md);
    expect(blocks.map((b) => b.kind)).toEqual(['heading', 'paragraph', 'ul', 'ol', 'blockquote', 'hr', 'code']);
    expect(blocks[0]).toEqual({ kind: 'heading', level: 1, tokens: [{ kind: 'text', text: 'Title' }] });
    expect(blocks[6]).toEqual({ kind: 'code', language: 'ts', code: 'const x = 1;' });
  });
});
