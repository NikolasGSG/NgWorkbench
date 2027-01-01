import { describe, it, expect } from 'vitest';
import type { ContainerInfo, ContainerTemplate } from '../../core-api/types';
import {
  CONTAINER_KINDS,
  CONTAINER_KIND_HINTS,
  CONTAINER_KIND_LABELS,
  EDITOR_LABELS,
  EDITOR_SHORTCUTS,
  MAX_CONTAINER_TITLE_CHARS,
  editorLabel,
  fileStatusLabel,
  formatBytes,
  formatMtime,
  isContainerKind,
  kindHint,
  kindLabel,
  lineCount,
  summarizeTemplateItems,
  trashStatusLabel,
  utf8ByteLength,
  validateContainerTitle,
} from './container-format';

function makeContainer(overrides: Partial<ContainerInfo> = {}): ContainerInfo {
  return {
    id: 'c1',
    project_id: 'p1',
    kind: 'document',
    title: 'Brief',
    relative_path: 'documents/brief.md',
    exists: true,
    size_bytes: 42,
    mtime: 1_700_000_000_000,
    created_at: 1_000,
    updated_at: 1_000,
    revision: 0,
    ...overrides,
  };
}

describe('container kinds', () => {
  it('lists all four kinds with labels and starter hints', () => {
    expect(CONTAINER_KINDS).toEqual(['document', 'slides', 'spreadsheet', 'canvas']);
    for (const kind of CONTAINER_KINDS) {
      expect(isContainerKind(kind)).toBe(true);
      expect(CONTAINER_KIND_LABELS[kind].length).toBeGreaterThan(0);
      expect(CONTAINER_KIND_HINTS[kind].length).toBeGreaterThan(0);
      expect(kindHint(kind)).toBe(CONTAINER_KIND_HINTS[kind]);
    }
    expect(CONTAINER_KIND_LABELS).toEqual({
      document: 'Document',
      slides: 'Slides',
      spreadsheet: 'Spreadsheet',
      canvas: 'Canvas',
    });
  });

  it('does not claim unknown kinds', () => {
    expect(isContainerKind('slideshow')).toBe(false);
    expect(isContainerKind('')).toBe(false);
    expect(isContainerKind('Document')).toBe(false);
    expect(kindLabel('slideshow')).toBe('slideshow');
    expect(kindHint('slideshow')).toBe('');
  });
});

describe('validateContainerTitle', () => {
  it('requires a non-empty title of at most 120 characters', () => {
    expect(validateContainerTitle('Brief')).toBeNull();
    expect(validateContainerTitle('  Brief  ')).toBeNull();
    expect(validateContainerTitle('a'.repeat(MAX_CONTAINER_TITLE_CHARS))).toBeNull();
    expect(validateContainerTitle('')).toContain('Enter a title');
    expect(validateContainerTitle('   ')).toContain('Enter a title');
    expect(validateContainerTitle('a'.repeat(MAX_CONTAINER_TITLE_CHARS + 1))).toContain('120');
  });
});

describe('file facts formatting', () => {
  it('formats byte sizes in B, KB, MB, and GB', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(1023)).toBe('1023 B');
    expect(formatBytes(1024)).toBe('1.0 KB');
    expect(formatBytes(1536)).toBe('1.5 KB');
    expect(formatBytes(1024 * 1024)).toBe('1.0 MB');
    expect(formatBytes(5 * 1024 * 1024 * 1024)).toBe('5.0 GB');
    expect(formatBytes(2048 * 1024 * 1024 * 1024)).toBe('2048.0 GB');
    expect(formatBytes(null)).toBe('—');
    expect(formatBytes(-1)).toBe('—');
    expect(formatBytes(Number.NaN)).toBe('—');
  });

  it('formats modification times as local dates and rejects invalid values', () => {
    const ms = new Date(2026, 0, 15, 12, 0, 0).getTime();
    expect(formatMtime(ms)).toBe(
      new Date(ms).toLocaleDateString(undefined, {
        year: 'numeric',
        month: 'short',
        day: 'numeric',
      }),
    );
    expect(formatMtime(ms)).toContain('2026');
    expect(formatMtime(null)).toBe('—');
    expect(formatMtime(Number.NaN)).toBe('—');
  });

  it('labels present and missing files', () => {
    expect(fileStatusLabel(makeContainer())).toBe('File found');
    expect(fileStatusLabel(makeContainer({ exists: false, size_bytes: null, mtime: null }))).toBe(
      'File missing',
    );
  });

  it('labels Trash row status with reasons for unavailable entries', () => {
    expect(trashStatusLabel({ canRestore: true, bytesAvailable: true, reason: null })).toBe(
      'Ready to restore',
    );
    expect(trashStatusLabel({ canRestore: true, bytesAvailable: false, reason: null })).toContain(
      'Record only',
    );
    expect(
      trashStatusLabel({ canRestore: false, bytesAvailable: false, reason: 'Legacy entry' }),
    ).toBe('Legacy entry');
    expect(trashStatusLabel({ canRestore: false, bytesAvailable: false, reason: null })).toBe(
      'Unavailable',
    );
  });
});

describe('summarizeTemplateItems', () => {
  it('counts items by kind in kind order with singular and plural nouns', () => {
    const template: ContainerTemplate = {
      id: 't1',
      name: 'Mix',
      description: 'desc',
      items: [
        { kind: 'canvas', title: 'Board' },
        { kind: 'document', title: 'One' },
        { kind: 'spreadsheet', title: 'Sheet' },
        { kind: 'document', title: 'Two' },
      ],
    };
    expect(summarizeTemplateItems(template)).toBe('2 documents, 1 spreadsheet, 1 canvas');
  });

  it('uses deck/decks for slides and handles empty templates', () => {
    const slidesOnly: ContainerTemplate = {
      id: 't2',
      name: 'Deck',
      description: 'desc',
      items: [{ kind: 'slides', title: 'Overview' }],
    };
    expect(summarizeTemplateItems(slidesOnly)).toBe('1 deck');
    expect(
      summarizeTemplateItems({
        id: 't3',
        name: 'Empty',
        description: 'desc',
        items: [],
      }),
    ).toBe('');
  });
});

describe('editor helpers', () => {
  it('names the editor for each kind and falls back for unknown kinds', () => {
    expect(EDITOR_LABELS).toEqual({
      document: 'Document editor',
      slides: 'Slides editor',
      spreadsheet: 'Spreadsheet editor',
      canvas: 'Canvas editor',
    });
    for (const kind of CONTAINER_KINDS) {
      expect(editorLabel(kind)).toBe(EDITOR_LABELS[kind]);
    }
    expect(editorLabel('slideshow')).toBe('Editor');
  });

  it('counts lines and UTF-8 bytes', () => {
    expect(lineCount('')).toBe(0);
    expect(lineCount('a')).toBe(1);
    expect(lineCount('a\n')).toBe(2);
    expect(lineCount('a\nb\nc')).toBe(3);
    expect(utf8ByteLength('')).toBe(0);
    expect(utf8ByteLength('abc')).toBe(3);
    expect(utf8ByteLength('é')).toBe(2);
    expect(utf8ByteLength('😀')).toBe(4);
    expect(utf8ByteLength('a\nb')).toBe(3);
  });

  it('documents at least one shortcut for each editor kind', () => {
    for (const kind of CONTAINER_KINDS) {
      expect(EDITOR_SHORTCUTS[kind].length).toBeGreaterThan(0);
      for (const shortcut of EDITOR_SHORTCUTS[kind]) {
        expect(shortcut.keys.length).toBeGreaterThan(0);
        expect(shortcut.label.length).toBeGreaterThan(0);
      }
    }
    expect(EDITOR_SHORTCUTS.spreadsheet.some((s) => s.label.includes('Undo'))).toBe(true);
    expect(EDITOR_SHORTCUTS.slides.some((s) => s.label.includes('Presenter'))).toBe(true);
  });
});
