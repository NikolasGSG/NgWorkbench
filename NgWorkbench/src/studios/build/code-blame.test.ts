import { describe, expect, it } from 'vitest';
import {
  formatBlameAuthor,
  formatBlameDate,
  formatBlameGutterLabel,
  formatBlameShortHash,
  formatBlameTooltip,
  indexBlameByLine,
} from './code-blame';

describe('code-blame helpers', () => {
  it('formats short hashes including uncommitted zeros', () => {
    expect(formatBlameShortHash('abcdef1234567890')).toBe('abcdef1');
    expect(formatBlameShortHash('0'.repeat(40))).toBe('uncomm.');
    expect(formatBlameShortHash('')).toBe('uncomm.');
  });

  it('truncates long authors and formats dates in UTC YYYY-MM-DD', () => {
    expect(formatBlameAuthor('Ada Lovelace', 10)).toBe('Ada Lovel…');
    expect(formatBlameAuthor('Not Committed Yet')).toBe('Uncommitted');
    expect(formatBlameAuthor('   ')).toBe('—');
    expect(formatBlameDate(Date.UTC(2026, 11, 31))).toBe('2026-12-31');
    expect(formatBlameDate(0)).toBe('—');
  });

  it('indexes blame lines and formats gutter + tooltip text', () => {
    const entry = {
      line: 4,
      author: 'Grace Hopper',
      author_time: Date.UTC(2026, 0, 5),
      commit_hash: '1234567890abcdef1234567890abcdef12345678',
      summary: 'Fix parser',
      content: 'fn main() {}',
    };
    const map = indexBlameByLine([entry]);
    expect(map.get(4)).toEqual(entry);
    expect(formatBlameGutterLabel(entry)).toBe('1234567 Grace Hop… 2026-01-05');
    expect(formatBlameTooltip(entry)).toBe('1234567 · Grace Hopper (2026-01-05) — Fix parser');
  });
});
