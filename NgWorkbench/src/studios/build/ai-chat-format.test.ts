import { describe, expect, it } from 'vitest';
import {
  buildExplainSelectionPrompt,
  buildFixDiagnosticsPrompt,
  buildRewriteSelectionPrompt,
  extractCodeBlocks,
  formatAttachmentChipLabel,
  formatDiagnosticsAttachment,
  parseMessageAttachmentsJson,
  totalAttachmentChars,
} from './ai-chat-format';

describe('ai-chat-format helpers (BN-9)', () => {
  it('extracts fenced code blocks cleanly and ignores empty fences', () => {
    const reply = [
      'Here is the fix:',
      '```ts',
      'export const x = 42;',
      '```',
      'And an empty block:',
      '```',
      '   ',
      '```',
      '```rust',
      'fn ok() -> bool { true }',
      '```',
    ].join('\n');
    expect(extractCodeBlocks(reply)).toEqual([
      { language: 'ts', code: 'export const x = 42;' },
      { language: 'rust', code: 'fn ok() -> bool { true }' },
    ]);
  });

  it('formats attachment chip labels, totals, and JSON parsing', () => {
    const atts = [
      { label: 'src/a.ts:1-5', content: 'const a = 1;' },
      { label: 'src/b.ts', content: '12345' },
    ];
    expect(formatAttachmentChipLabel(atts[0])).toBe('src/a.ts:1-5 (12 chars)');
    expect(totalAttachmentChars(atts)).toBe(17);
    expect(parseMessageAttachmentsJson('["a","b",3]')).toEqual(['a', 'b']);
    expect(parseMessageAttachmentsJson('not-json')).toEqual([]);
  });

  it('formats diagnostics attachment and prompt builders', () => {
    const att = formatDiagnosticsAttachment('src/app.ts', [
      { path: 'src/app.ts', line: 10, col: 4, severity: 'error', message: 'bad type', source: 'tsc' },
    ]);
    expect(att.label).toBe('diagnostics (src/app.ts, 1)');
    expect(att.content).toBe('src/app.ts:10:4 [error] bad type');
    expect(buildExplainSelectionPrompt('src/app.ts')).toContain('src/app.ts');
    expect(buildFixDiagnosticsPrompt('src/app.ts')).toContain('fenced code block');
    expect(buildRewriteSelectionPrompt('src/app.ts')).toContain('replacement code');
  });
});
