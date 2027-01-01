// Command-palette filtering (Phase 4, extended in E6). One rule serves
// studios, projects, tasks, notes, tabs, and editor commands: pure
// case-insensitive substring match over label, hint, and keys.
import { filterEditorCommands } from '../studios/create/editor-commands';

export interface PaletteItem {
  id: string;
  label: string;
  hint: string;
  keys?: string;
}

export function filterPaletteItems<T extends PaletteItem>(items: readonly T[], query: string): T[] {
  return filterEditorCommands(items, query);
}
