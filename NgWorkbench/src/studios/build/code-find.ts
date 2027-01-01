/// Pure find/replace matching for the Build editor (BN-6): literal or
/// regex search with case sensitivity, replacement application.

export interface FindOptions {
  caseSensitive: boolean;
  useRegex: boolean;
}

export interface FindMatch {
  start: number;
  end: number;
}

export type FindResult = { ok: true; matches: FindMatch[] } | { ok: false; error: string };

function escapeRegExp(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
}

/// All non-overlapping matches of `query` in `text`. Empty query → none.
/// Invalid regex → typed error result (shown in the find bar).
export function findMatches(text: string, query: string, options: FindOptions): FindResult {
  if (query === '') return { ok: true, matches: [] };
  let re: RegExp;
  try {
    re = new RegExp(options.useRegex ? query : escapeRegExp(query), options.caseSensitive ? 'g' : 'gi');
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
  const matches: FindMatch[] = [];
  let m: RegExpExecArray | null;
  let guard = 0;
  while ((m = re.exec(text)) !== null && guard < 10000) {
    guard += 1;
    if (m.index === re.lastIndex) {
      // Zero-width match: nudge forward to avoid an infinite loop.
      re.lastIndex += 1;
      continue;
    }
    matches.push({ start: m.index, end: m.index + m[0].length });
    if (matches.length >= 5000) break;
  }
  return { ok: true, matches };
}

/// Index of the match to select next/previous from `offset` (wrapping).
export function nextMatchIndex(matches: readonly FindMatch[], offset: number, direction: 1 | -1): number {
  if (matches.length === 0) return -1;
  if (direction === 1) {
    const idx = matches.findIndex((m) => m.start >= offset);
    return idx === -1 ? 0 : idx;
  }
  let idx = -1;
  for (let i = 0; i < matches.length; i += 1) {
    if (matches[i].start < offset) idx = i;
  }
  return idx === -1 ? matches.length - 1 : idx;
}

/// Replace the given ranges with `replacement`, right-to-left.
export function applyReplacements(text: string, ranges: readonly FindMatch[], replacement: string): string {
  let next = text;
  const ordered = [...ranges].sort((a, b) => b.start - a.start);
  for (const r of ordered) {
    next = next.slice(0, r.start) + replacement + next.slice(r.end);
  }
  return next;
}
