import { describe, expect, it } from 'vitest';

import type { BuildSnippet, GitFileStatus } from '../../core-api/types';
import {
  formatArgv,
  formatDurationMs,
  gitBranchLabel,
  gitFileLabel,
  normalizeCommitHashInput,
  parseDevCommandPreview,
  parseReleaseChecksDisplay,
  releaseChecksSummary,
  shortId,
  taskTagId,
  snippetMatchesFilter,
  summarizeGitFiles,
  validateBuildTitle,
} from './build-format';

function file(category: GitFileStatus['category'], path = 'a.txt'): GitFileStatus {
  return { path, orig_path: null, x: ' ', y: ' ', category };
}

const snippet: BuildSnippet = {
  id: 's1',
  project_id: 'p1',
  repo_id: null,
  title: 'Retry helper',
  language: 'rust',
  code: 'fn retry() {}',
  source_ref: 'src/retry.rs:10',
  created_at: 1,
  updated_at: 1,
  deleted_at: null,
  revision: 0,
};

describe('summarizeGitFiles', () => {
  it('counts staged_and_unstaged in both buckets', () => {
    const counts = summarizeGitFiles([
      file('staged'),
      file('unstaged'),
      file('staged_and_unstaged'),
      file('untracked'),
      file('conflicted'),
    ]);
    expect(counts).toEqual({ staged: 2, unstaged: 2, untracked: 1, conflicted: 1, total: 5 });
  });

  it('handles no files', () => {
    expect(summarizeGitFiles([]).total).toBe(0);
  });
});

describe('git labels', () => {
  it('formats renames and branch summaries', () => {
    expect(gitFileLabel({ ...file('staged', 'new.txt'), orig_path: 'old.txt' })).toBe('old.txt → new.txt');
    expect(gitFileLabel(file('staged', 'x.txt'))).toBe('x.txt');
    expect(
      gitBranchLabel({ branch: 'main', detached: false, head_short: null, ahead: 2, behind: 1 }),
    ).toBe('main · ahead 2 · behind 1');
    expect(
      gitBranchLabel({ branch: null, detached: true, head_short: 'abc1234', ahead: 0, behind: 0 }),
    ).toBe('detached at abc1234');
    expect(
      gitBranchLabel({ branch: 'dev', detached: false, head_short: null, ahead: 0, behind: 0 }),
    ).toBe('dev');
  });
});

describe('ids and hashes', () => {
  it('shortens ids to 8 chars', () => {
    expect(shortId('12345678-aaaa')).toBe('12345678');
    expect(shortId('ab')).toBe('ab');
  });

  it('taskTagId takes the last 8 chars (random UUIDv7 tail, not the shared timestamp prefix)', () => {
    expect(taskTagId('01a2cb76-9692-711b-9144-7d2d2ae5dafb')).toBe('2ae5dafb');
    expect(taskTagId('short')).toBe('short');
  });

  it('normalizes commit hash input and rejects bad hashes', () => {
    expect(normalizeCommitHashInput(' ABCDEF12 ')).toBe('abcdef12');
    expect(normalizeCommitHashInput('abc')).toBeNull();
    expect(normalizeCommitHashInput('zzzzzzz')).toBeNull();
    expect(normalizeCommitHashInput('a'.repeat(41))).toBeNull();
  });
});

describe('validateBuildTitle', () => {
  it('mirrors the Rust title rules', () => {
    expect(validateBuildTitle('Ok')).toBeNull();
    expect(validateBuildTitle('  ')).toBe('Title must not be empty.');
    expect(validateBuildTitle('x'.repeat(121))).toContain('too long');
    expect(validateBuildTitle('x'.repeat(120))).toBeNull();
  });
});

describe('formatDurationMs', () => {
  it('formats ms, seconds, and minutes', () => {
    expect(formatDurationMs(0)).toBe('0 ms');
    expect(formatDurationMs(850)).toBe('850 ms');
    expect(formatDurationMs(1000)).toBe('1 s');
    expect(formatDurationMs(1500)).toBe('1.5 s');
    expect(formatDurationMs(125000)).toBe('2 min 5 s');
    expect(formatDurationMs(-1)).toBe('—');
  });
});

describe('snippetMatchesFilter', () => {
  it('matches title, language, code, and source_ref case-insensitively', () => {
    expect(snippetMatchesFilter(snippet, '')).toBe(true);
    expect(snippetMatchesFilter(snippet, 'retry')).toBe(true);
    expect(snippetMatchesFilter(snippet, 'RUST')).toBe(true);
    expect(snippetMatchesFilter(snippet, 'src/retry')).toBe(true);
    expect(snippetMatchesFilter(snippet, 'missing')).toBe(false);
  });
});

describe('release checks display', () => {
  it('parses valid checks and tolerates invalid JSON', () => {
    const checks = parseReleaseChecksDisplay('[{"label":"Tests","done":true},{"label":"Notes","done":false}]');
    expect(checks).toHaveLength(2);
    expect(releaseChecksSummary(checks)).toBe('1 of 2 checks done');
    expect(parseReleaseChecksDisplay('nope')).toEqual([]);
    expect(parseReleaseChecksDisplay('[{"label":1}]')).toEqual([]);
  });
});

describe('parseDevCommandPreview mirrors the Rust tokenizer', () => {
  it('tokenizes plain and quoted commands', () => {
    expect(parseDevCommandPreview('cargo test --lib')).toEqual({
      ok: true,
      argv: ['cargo', 'test', '--lib'],
    });
    expect(parseDevCommandPreview('echo "hello world" \'x y\'')).toEqual({
      ok: true,
      argv: ['echo', 'hello world', 'x y'],
    });
    expect(parseDevCommandPreview('echo "a;b | c"')).toEqual({
      ok: true,
      argv: ['echo', 'a;b | c'],
    });
  });

  it('refuses shell operators and bad shapes', () => {
    for (const bad of [
      'npm test && npm run lint',
      'npm test; echo done',
      'cat f | grep x',
      'echo hi > out',
      'echo `id`',
      'echo $(id)',
      'echo "open',
      "echo 'open",
      '',
      '   ',
      'a b\nc',
    ]) {
      const result = parseDevCommandPreview(bad);
      expect(result.ok, bad).toBe(false);
    }
    expect(parseDevCommandPreview('x '.repeat(33)).ok).toBe(false);
  });
});

describe('formatArgv', () => {
  it('quotes tokens containing spaces for display', () => {
    expect(formatArgv(['echo', 'hello world', 'plain'])).toBe('echo "hello world" plain');
    expect(formatArgv(['cargo', 'test'])).toBe('cargo test');
  });
});
