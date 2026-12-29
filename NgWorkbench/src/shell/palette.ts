// Command-palette filtering (Phase 4). Pure substring match over label and
// hint so the same rule serves studios, projects, tasks, notes, and tabs.

export interface PaletteItem {
  id: string;
  label: string;
  hint: string;
}

export function filterPaletteItems<T extends PaletteItem>(items: readonly T[], query: string): T[] {
  const needle = query.trim().toLowerCase();
  if (needle === '') return [...items];
  return items.filter(
    (item) =>
      item.label.toLowerCase().includes(needle) || item.hint.toLowerCase().includes(needle),
  );
}
