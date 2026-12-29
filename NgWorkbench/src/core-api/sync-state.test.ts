import { describe, it, expect } from 'vitest';
import { deriveSyncState } from './sync-state';

describe('deriveSyncState (D-018 sync-state contract)', () => {
  it('is synced when reachable with no pending or conflicts', () => {
    expect(deriveSyncState({ reachable: true, pending: 0, conflicts: 0 })).toBe('synced');
  });

  it('is pending when reachable with queued ops', () => {
    expect(deriveSyncState({ reachable: true, pending: 3, conflicts: 0 })).toBe('pending');
  });

  it('is offline when the host is unreachable', () => {
    expect(deriveSyncState({ reachable: false, pending: 0, conflicts: 0 })).toBe('offline');
  });

  it('is conflict when any conflict is journaled', () => {
    expect(deriveSyncState({ reachable: true, pending: 0, conflicts: 1 })).toBe('conflict');
  });

  it('conflict takes precedence over offline and pending', () => {
    expect(deriveSyncState({ reachable: false, pending: 5, conflicts: 2 })).toBe('conflict');
  });

  it('offline takes precedence over pending', () => {
    expect(deriveSyncState({ reachable: false, pending: 5, conflicts: 0 })).toBe('offline');
  });
});