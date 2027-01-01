import { describe, it, expect } from 'vitest';
import {
  MAX_EDITOR_BYTES,
  applyTrailingSpacePolicy,
  editorByteOverage,
  flattenSingleLine,
  lineColumnAt,
  normalizeNewlines,
  overLimitMessage,
  pasteGuard,
} from './editor-input';

describe('editor input helpers', () => {
  it('normalizes CRLF and bare CR to LF', () => {
    expect(normalizeNewlines('a\r\nb\rc\nd')).toBe('a\nb\nc\nd');
    expect(normalizeNewlines('plain\n')).toBe('plain\n');
    expect(normalizeNewlines('')).toBe('');
  });

  it('applies the trailing-space policy only when enabled', () => {
    expect(applyTrailingSpacePolicy('a  \nb\t\n', true)).toBe('a\nb\n');
    expect(applyTrailingSpacePolicy('a  \nb\t\n', false)).toBe('a  \nb\t\n');
  });

  it('measures UTF-8 bytes over the 2 MiB limit', () => {
    expect(MAX_EDITOR_BYTES).toBe(2 * 1024 * 1024);
    expect(editorByteOverage('abc')).toBe(0);
    expect(editorByteOverage('abcd', 3)).toBe(1);
    expect(editorByteOverage('é', 1)).toBe(1); // two UTF-8 bytes
    expect(editorByteOverage('a'.repeat(10), 4)).toBe(6);
  });

  it('builds a persistent alert with sizes', () => {
    const message = overLimitMessage(2048);
    expect(message).toContain('2.0 KB');
    expect(message).toContain('2.0 MB');
    expect(message).toContain('Autosave is paused');
    expect(message).toContain('Your text stays in the editor.');
    expect(overLimitMessage(0.2)).toContain('1 B');
  });

  it('accepts a paste and normalizes its line endings', () => {
    expect(pasteGuard('ab', 1, 1, 'X\r\nY')).toEqual({ ok: true, text: 'aX\nYb' });
    expect(pasteGuard('hello world', 6, 11, 'there')).toEqual({ ok: true, text: 'hello there' });
    // Reversed offsets still replace the selection between them.
    expect(pasteGuard('abc', 3, 0, 'X')).toEqual({ ok: true, text: 'X' });
    expect(pasteGuard('abc', 99, -4, 'X')).toEqual({ ok: true, text: 'X' });
  });

  it('refuses a paste over the limit with the byte overage', () => {
    const refused = pasteGuard('abc', 3, 3, 'de', 4);
    expect(refused.ok).toBe(false);
    if (!refused.ok) {
      expect(refused.overage).toBe(1);
      expect(refused.message).toContain('Autosave is paused');
    }
    const multibyte = pasteGuard('', 0, 0, 'é', 1);
    expect(multibyte.ok).toBe(false);
    if (!multibyte.ok) expect(multibyte.overage).toBe(1);
    // Replacing a selection frees bytes for the paste.
    expect(pasteGuard('aaaa', 0, 4, 'bb', 2)).toEqual({ ok: true, text: 'bb' });
  });

  it('maps offsets to 1-based line and column', () => {
    expect(lineColumnAt('', 0)).toEqual({ line: 1, column: 1 });
    expect(lineColumnAt('hello\nworld', 6)).toEqual({ line: 2, column: 1 });
    expect(lineColumnAt('a\r\nb', 4)).toEqual({ line: 2, column: 2 });
    expect(lineColumnAt('abc', -5)).toEqual({ line: 1, column: 1 });
    expect(lineColumnAt('abc', 99)).toEqual({ line: 1, column: 4 });
    expect(lineColumnAt('abc', Number.NaN)).toEqual({ line: 1, column: 1 });
  });

  it('flattens text for single-line fields', () => {
    expect(flattenSingleLine('  Hello \n\tworld  ')).toBe('Hello world');
    expect(flattenSingleLine('a\r\nb')).toBe('a b');
    expect(flattenSingleLine('one   two')).toBe('one two');
    expect(flattenSingleLine('')).toBe('');
  });
});
