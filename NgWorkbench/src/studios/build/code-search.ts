/// Pure subsequence fuzzy scoring for the quick-open file finder (BN-4, X3)
/// and whole-word search helpers reused by find-references (BN-7, X9).
import type { RepoFileEntry } from '../../core-api/types';

/// Score `candidate` against `query` as a case-insensitive subsequence.
/// Returns null when not all query characters match in order. Bonuses for
/// consecutive matches and segment/camelCase boundaries favour paths like
/// `src/main.rs` for the query `main`.
export function fuzzyScore(query: string, candidate: string): number | null {
  const q = query.trim().toLowerCase();
  if (q === '') return 0;
  const c = candidate.toLowerCase();
  let score = 0;
  let qi = 0;
  let prevMatched = false;
  let prevIndex = -1;
  for (let i = 0; i < c.length && qi < q.length; i += 1) {
    if (c[i] === q[qi]) {
      score += 1;
      if (prevMatched) score += 3;
      if (prevIndex >= 0) score -= i - prevIndex - 1; // gap penalty
      const prev = i > 0 ? candidate[i - 1] : '';
      const cur = candidate[i];
      if (i === 0 || prev === '/' || prev === '_' || prev === '-' || prev === '.' ||
          (prev >= 'a' && prev <= 'z' && cur >= 'A' && cur <= 'Z')) {
        score += 5;
      }
      qi += 1;
      prevMatched = true;
      prevIndex = i;
    } else {
      prevMatched = false;
    }
  }
  if (qi < q.length) return null;
  if (c.startsWith(q)) score += 10;
  // Slight length preference breaks ties toward the shorter path
  // (`src/main.rs` over `docs/maintenance.md` for query `main`).
  return score - candidate.length * 0.05;
}

export interface FuzzyHit {
  entry: RepoFileEntry;
  score: number;
}

/// Rank files for a quick-open query (best first, path order breaks ties).
export function fuzzyFilterFiles(
  entries: readonly RepoFileEntry[],
  query: string,
  limit = 50,
): FuzzyHit[] {
  const hits: FuzzyHit[] = [];
  for (const entry of entries) {
    const score = fuzzyScore(query, entry.path);
    if (score !== null) hits.push({ entry, score });
  }
  hits.sort((a, b) => b.score - a.score || (a.entry.path < b.entry.path ? -1 : 1));
  return hits.slice(0, limit);
}
