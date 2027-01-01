/// Pure library ordering, grouping, and quick-open helpers for the Create
/// studio Pinned/Recent groups and the shell palette (E8, C15). No React, no
/// IPC.
import type { ContainerLibraryEntry } from '../../core-api/types';
import { kindLabel } from './container-format';

/// Recent entries shown in the Create studio Recent group (mirror
/// editor_library.rs; the database keeps up to 50).
export const RECENT_SHOWN = 10;

// Lowercase code-point compare (same rule as Rust `editor_library::sort_key`),
// so the rendered order never drifts from the backend order across locales.
function compareText(a: string, b: string): number {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

function compareTitle(a: ContainerLibraryEntry, b: ContainerLibraryEntry): number {
  const byTitle = compareText(
    a.container.title.toLowerCase(),
    b.container.title.toLowerCase(),
  );
  if (byTitle !== 0) return byTitle;
  return compareText(a.container.id, b.container.id);
}

/// Quick-open order: pinned first (newest pin first, then title), then
/// recently opened (newest open first, then title), then the rest by title.
export function orderLibraryEntries(
  entries: readonly ContainerLibraryEntry[],
): ContainerLibraryEntry[] {
  return [...entries].sort((a, b) => {
    if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
    if (a.pinned && b.pinned) {
      const byTime = (b.pinnedAt ?? 0) - (a.pinnedAt ?? 0);
      return byTime !== 0 ? byTime : compareTitle(a, b);
    }
    const aOpened = a.lastOpenedAt;
    const bOpened = b.lastOpenedAt;
    if (aOpened !== null && bOpened !== null) {
      const byTime = bOpened - aOpened;
      return byTime !== 0 ? byTime : compareTitle(a, b);
    }
    if (aOpened !== null) return -1;
    if (bOpened !== null) return 1;
    return compareTitle(a, b);
  });
}

export interface LibraryGroups {
  pinned: ContainerLibraryEntry[];
  recent: ContainerLibraryEntry[];
}

/// Create studio groups: every pinned entry, plus the most recently opened
/// non-pinned entries (newest first, at most `limit`). Pinned entries are not
/// repeated in Recent.
export function partitionLibrary(
  entries: readonly ContainerLibraryEntry[],
  limit: number = RECENT_SHOWN,
): LibraryGroups {
  const ordered = orderLibraryEntries(entries);
  const pinned = ordered.filter((entry) => entry.pinned);
  const recent = ordered
    .filter((entry) => !entry.pinned && entry.lastOpenedAt !== null)
    .slice(0, Math.max(0, limit));
  return { pinned, recent };
}

/// One quick-open palette entry: label carries the title, hint carries pin or
/// recent state plus the kind.
export function quickOpenEntry(entry: ContainerLibraryEntry): {
  id: string;
  label: string;
  hint: string;
} {
  const role = entry.pinned ? 'Pinned' : entry.lastOpenedAt !== null ? 'Recent' : 'Container';
  return {
    id: `container:${entry.container.id}`,
    label: `Open container ${entry.container.title}`,
    hint: `${role} · ${kindLabel(entry.container.kind)}`,
  };
}

/// Short local date and time for a Recent row; null or invalid values show an
/// em dash.
export function formatLibraryOpened(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '—';
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString(undefined, {
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}
