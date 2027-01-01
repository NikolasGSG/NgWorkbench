import { describe, it, expect } from 'vitest';
import type { ContainerInfo, ContainerLibraryEntry } from '../../core-api/types';
import { filterPaletteItems } from '../../shell/palette';
import {
  RECENT_SHOWN,
  formatLibraryOpened,
  orderLibraryEntries,
  partitionLibrary,
  quickOpenEntry,
} from './editor-library';

function makeEntry(
  id: string,
  title: string,
  overrides: Partial<ContainerLibraryEntry> = {},
): ContainerLibraryEntry {
  const container: ContainerInfo = {
    id,
    project_id: 'p1',
    kind: 'document',
    title,
    relative_path: `documents/${id}.md`,
    exists: true,
    size_bytes: 10,
    mtime: 1_700_000_000_000,
    created_at: 1_000,
    updated_at: 1_000,
    revision: 0,
  };
  return {
    container,
    pinned: false,
    pinnedAt: null,
    lastOpenedAt: null,
    openCount: 0,
    ...overrides,
  };
}

function titles(entries: ContainerLibraryEntry[]): string[] {
  return entries.map((e) => e.container.title);
}

describe('library ordering', () => {
  it('puts pins first by newest pin, then recents by newest open, then titles', () => {
    const entries = [
      makeEntry('z', 'Zeta'),
      makeEntry('b', 'Beta', { pinned: true, pinnedAt: 100 }),
      makeEntry('a', 'Alpha'),
      makeEntry('c', 'Charlie', { lastOpenedAt: 500, openCount: 2 }),
      makeEntry('p', 'Papa', { pinned: true, pinnedAt: 300 }),
      makeEntry('d', 'Delta', { lastOpenedAt: 900, openCount: 1 }),
    ];
    const ordered = orderLibraryEntries(entries);
    expect(titles(ordered)).toEqual(['Papa', 'Beta', 'Delta', 'Charlie', 'Alpha', 'Zeta']);
    // The input array is not changed.
    expect(titles(entries)[0]).toBe('Zeta');
  });

  it('breaks ties by case-insensitive title and then id', () => {
    const entries = [
      makeEntry('2', 'beta'),
      makeEntry('1', 'Beta'),
      makeEntry('3', 'Alpha'),
    ];
    expect(titles(orderLibraryEntries(entries))).toEqual(['Alpha', 'Beta', 'beta']);
    const byId = orderLibraryEntries([
      makeEntry('b', 'Same'),
      makeEntry('a', 'Same'),
    ]);
    expect(byId.map((e) => e.container.id)).toEqual(['a', 'b']);
  });
});

describe('library groups', () => {
  it('separates pinned entries from recent non-pinned entries', () => {
    const entries = [
      makeEntry('a', 'Alpha', { pinned: true, pinnedAt: 10, lastOpenedAt: 999 }),
      makeEntry('b', 'Beta', { lastOpenedAt: 200 }),
      makeEntry('c', 'Charlie'),
      makeEntry('d', 'Delta', { lastOpenedAt: 300 }),
    ];
    const groups = partitionLibrary(entries);
    expect(titles(groups.pinned)).toEqual(['Alpha']);
    expect(titles(groups.recent)).toEqual(['Delta', 'Beta']);
  });

  it('limits Recent to 10 shown entries by default', () => {
    const entries = Array.from({ length: 14 }, (_, i) =>
      makeEntry(`c${i}`, `Doc ${String(i).padStart(2, '0')}`, { lastOpenedAt: 1000 + i }),
    );
    const groups = partitionLibrary(entries);
    expect(RECENT_SHOWN).toBe(10);
    expect(groups.recent).toHaveLength(10);
    expect(titles(groups.recent)[0]).toBe('Doc 13');
    expect(titles(groups.recent)[9]).toBe('Doc 04');
    expect(partitionLibrary(entries, 3).recent).toHaveLength(3);
    expect(partitionLibrary(entries, 0).recent).toHaveLength(0);
  });
});

describe('quick open entries', () => {
  it('builds labels and hints for pinned, recent, and plain containers', () => {
    expect(quickOpenEntry(makeEntry('a', 'Brief', { pinned: true, pinnedAt: 5 }))).toEqual({
      id: 'container:a',
      label: 'Open container Brief',
      hint: 'Pinned · Document',
    });
    expect(quickOpenEntry(makeEntry('b', 'Deck', { lastOpenedAt: 5 }))).toEqual({
      id: 'container:b',
      label: 'Open container Deck',
      hint: 'Recent · Document',
    });
    expect(quickOpenEntry(makeEntry('c', 'Board'))).toEqual({
      id: 'container:c',
      label: 'Open container Board',
      hint: 'Container · Document',
    });
  });

  it('filters with the shared palette filter over label and hint', () => {
    const items = [
      quickOpenEntry(makeEntry('a', 'Project Brief', { pinned: true, pinnedAt: 5 })),
      quickOpenEntry(makeEntry('b', 'Pitch Deck', { lastOpenedAt: 5 })),
    ];
    expect(filterPaletteItems(items, 'brief').map((i) => i.id)).toEqual(['container:a']);
    expect(filterPaletteItems(items, 'pinned').map((i) => i.id)).toEqual(['container:a']);
    expect(filterPaletteItems(items, 'deck').map((i) => i.id)).toEqual(['container:b']);
    expect(filterPaletteItems(items, 'zzz')).toEqual([]);
  });

  it('formats opened times and shows a dash for invalid values', () => {
    expect(formatLibraryOpened(null)).toBe('—');
    expect(formatLibraryOpened(Number.NaN)).toBe('—');
    const shown = formatLibraryOpened(1_700_000_000_000);
    expect(typeof shown).toBe('string');
    expect(shown.length).toBeGreaterThan(0);
    expect(shown).not.toBe('—');
  });
});
