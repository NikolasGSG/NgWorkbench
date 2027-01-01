import { describe, it, expect } from 'vitest';
import { filterPaletteItems } from './palette';

const items = [
  { id: 'a', label: 'Go to Plan studio', hint: 'studio' },
  { id: 'b', label: 'Open project Alpha', hint: 'project' },
  { id: 'c', label: 'Open task Beta', hint: 'task' },
];

describe('filterPaletteItems', () => {
  it('returns all items for an empty query', () => {
    expect(filterPaletteItems(items, '')).toEqual(items);
    expect(filterPaletteItems(items, '   ')).toEqual(items);
  });

  it('matches label and hint case-insensitively', () => {
    expect(filterPaletteItems(items, 'ALPHA').map((i) => i.id)).toEqual(['b']);
    expect(filterPaletteItems(items, 'task').map((i) => i.id)).toEqual(['c']);
  });

  it('returns nothing when nothing matches', () => {
    expect(filterPaletteItems(items, 'zzz')).toEqual([]);
  });

  it('matches edit command keys as well as label and hint', () => {
    const withKeys = [
      { id: 'save', label: 'Save changes', hint: 'Editor', keys: '⌘/Ctrl+S' },
      { id: 'find', label: 'Find in file', hint: 'Editor', keys: '⌘/Ctrl+F' },
    ];
    expect(filterPaletteItems(withKeys, 'ctrl+f').map((i) => i.id)).toEqual(['find']);
  });
});
