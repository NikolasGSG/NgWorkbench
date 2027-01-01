import { describe, expect, it } from 'vitest';

import type { RepoFileEntry } from '../../core-api/types';
import { fuzzyFilterFiles, fuzzyScore } from './code-search';

function entry(path: string): RepoFileEntry {
  return { path, name: path.split('/').pop() ?? path, size_bytes: 1, mtime: 1 };
}

describe('fuzzyScore', () => {
  it('matches subsequences and rejects non-matches', () => {
    expect(fuzzyScore('main', 'src/main.rs')).not.toBeNull();
    expect(fuzzyScore('zzz', 'src/main.rs')).toBeNull();
    expect(fuzzyScore('MAIN', 'src/main.rs')).not.toBeNull();
    expect(fuzzyScore('', 'anything')).toBe(0);
  });

  it('rewards segment starts and consecutive runs', () => {
    const exact = fuzzyScore('main', 'src/main.rs') ?? -1;
    const scattered = fuzzyScore('main', 'markdown/inside.rs') ?? -1;
    expect(exact).toBeGreaterThan(scattered);
    const prefix = fuzzyScore('sr/m', 'src/main.rs') ?? -1;
    expect(prefix).toBeGreaterThan(0);
  });
});

describe('fuzzyFilterFiles', () => {
  const files = [
    entry('src/main.rs'),
    entry('src/domain.rs'),
    entry('docs/maintenance.md'),
    entry('src/components/MainButton.tsx'),
    entry('README.md'),
  ];

  it('ranks the best path first and respects the limit', () => {
    const hits = fuzzyFilterFiles(files, 'main');
    expect(hits.length).toBeGreaterThanOrEqual(2);
    expect(hits[0].entry.path).toBe('src/main.rs');
    expect(fuzzyFilterFiles(files, 'main', 1)).toHaveLength(1);
  });

  it('empty query returns path order', () => {
    const hits = fuzzyFilterFiles(files, '');
    expect(hits.map((h) => h.entry.path)).toEqual([...files.map((f) => f.path)].sort());
  });
});
