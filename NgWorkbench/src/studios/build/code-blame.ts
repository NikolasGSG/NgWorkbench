import type { BlameLine } from '../../core-api/types';

/// Pure formatting helpers for the X7 Git blame gutter (BN-7).

const ZERO_HASH = '0000000000000000000000000000000000000000';

export function formatBlameShortHash(hash: string): string {
  if (hash === '' || hash === ZERO_HASH) return 'uncomm.';
  return hash.slice(0, 7);
}

export function formatBlameAuthor(author: string, maxLen = 12): string {
  const clean = author.trim();
  if (clean === '') return '—';
  if (clean === 'Not Committed Yet') return 'Uncommitted';
  if (clean.length <= maxLen) return clean;
  return `${clean.slice(0, Math.max(1, maxLen - 1))}…`;
}

export function formatBlameDate(ms: number): string {
  if (!Number.isFinite(ms) || ms <= 0) return '—';
  const d = new Date(ms);
  if (Number.isNaN(d.getTime())) return '—';
  const y = d.getUTCFullYear();
  const m = String(d.getUTCMonth() + 1).padStart(2, '0');
  const day = String(d.getUTCDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

export function indexBlameByLine(lines: BlameLine[]): Map<number, BlameLine> {
  const map = new Map<number, BlameLine>();
  for (const row of lines) {
    map.set(row.line, row);
  }
  return map;
}

export function formatBlameGutterLabel(entry: BlameLine): string {
  return `${formatBlameShortHash(entry.commit_hash)} ${formatBlameAuthor(entry.author, 10)} ${formatBlameDate(entry.author_time)}`;
}

export function formatBlameTooltip(entry: BlameLine): string {
  const hash = formatBlameShortHash(entry.commit_hash);
  const author = entry.author.trim() || 'Unknown';
  const date = formatBlameDate(entry.author_time);
  const summary = entry.summary.trim();
  return summary === '' ? `${hash} · ${author} (${date})` : `${hash} · ${author} (${date}) — ${summary}`;
}
