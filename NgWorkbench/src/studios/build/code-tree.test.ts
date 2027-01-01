import { describe, expect, it } from 'vitest';

import type { RepoFileEntry } from '../../core-api/types';
import {
  buildFileTabId,
  buildFileTree,
  lineColAt,
  offsetAtLine,
  parseBuildFileTabId,
  treeDirPaths,
  utf8ByteLength,
} from './code-tree';

function entry(path: string): RepoFileEntry {
  return { path, name: path.split('/').pop() ?? path, size_bytes: 1, mtime: 1 };
}

describe('buildFileTree', () => {
  it('nests by path with directories first', () => {
    const tree = buildFileTree([
      entry('src/main.rs'),
      entry('README.md'),
      entry('src/deep/util.rs'),
      entry('a.txt'),
    ]);
    // Directories first, then files alphabetically.
    expect(tree.map((n) => n.name)).toEqual(['src', 'README.md', 'a.txt']);
    const src = tree[0];
    expect(src.kind).toBe('dir');
    expect(src.children.map((c) => c.name)).toEqual(['deep', 'main.rs']);
    expect(src.children[0].children[0].path).toBe('src/deep/util.rs');
    expect(treeDirPaths(tree)).toEqual(['src', 'src/deep']);
  });

  it('handles flat files, empty input, and explicit empty directories', () => {
    expect(buildFileTree([])).toEqual([]);
    const tree = buildFileTree([entry('b.txt'), entry('a.txt')], ['empty', 'src/sub']);
    expect(tree.map((n) => n.name)).toEqual(['empty', 'src', 'a.txt', 'b.txt']);
    expect(tree[0].kind).toBe('dir');
    expect(tree[0].children).toEqual([]);
    expect(tree[1].children.map((n) => n.path)).toEqual(['src/sub']);
  });
});

describe('tab id codec', () => {
  it('round-trips and tolerates :: in paths', () => {
    expect(buildFileTabId('r1', 'src/a.rs')).toBe('r1::src/a.rs');
    expect(parseBuildFileTabId('r1::src/a.rs')).toEqual({ repoId: 'r1', path: 'src/a.rs' });
    expect(parseBuildFileTabId('r1::a::b.txt')).toEqual({ repoId: 'r1', path: 'a::b.txt' });
    expect(parseBuildFileTabId('no-sep')).toBeNull();
    expect(parseBuildFileTabId('::x')).toBeNull();
    expect(parseBuildFileTabId('r::')).toBeNull();
  });
});

describe('position math', () => {
  it('computes line/col and offsets', () => {
    const text = 'ab\ncde\nf';
    expect(lineColAt(text, 0)).toEqual({ line: 1, col: 1 });
    expect(lineColAt(text, 2)).toEqual({ line: 1, col: 3 });
    expect(lineColAt(text, 3)).toEqual({ line: 2, col: 1 });
    expect(lineColAt(text, 6)).toEqual({ line: 2, col: 4 });
    expect(lineColAt(text, 999)).toEqual({ line: 3, col: 2 });
    expect(offsetAtLine(text, 1)).toBe(0);
    expect(offsetAtLine(text, 2)).toBe(3);
    expect(offsetAtLine(text, 3)).toBe(7);
    expect(offsetAtLine(text, 99)).toBe(7);
    expect(offsetAtLine(text, 0)).toBe(0);
  });

  it('counts UTF-8 bytes', () => {
    expect(utf8ByteLength('abc')).toBe(3);
    expect(utf8ByteLength('café')).toBe(5);
    expect(utf8ByteLength('')).toBe(0);
  });
});
