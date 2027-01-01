import { beforeEach, describe, expect, it } from 'vitest';

import {
  clearPendingFileContext,
  setPendingFileContext,
  takePendingFileContext,
} from './code-context';

beforeEach(() => clearPendingFileContext());

describe('pending file context', () => {
  it('is consumed once for the matching path only', () => {
    setPendingFileContext({ kind: 'task', id: 't1', label: 'Fix login', path: 'src/a.rs' });
    expect(takePendingFileContext('src/other.rs')).toBeNull();
    expect(takePendingFileContext('src/a.rs')).toEqual({
      kind: 'task',
      id: 't1',
      label: 'Fix login',
      path: 'src/a.rs',
    });
    expect(takePendingFileContext('src/a.rs')).toBeNull();
  });

  it('clear drops the pending context', () => {
    setPendingFileContext({ kind: 'issue', id: 'i1', label: 'Bug', path: 'x.rs' });
    clearPendingFileContext();
    expect(takePendingFileContext('x.rs')).toBeNull();
  });
});
