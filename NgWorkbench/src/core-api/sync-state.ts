// Sync-state contract (D-018 / ARCHITECTURE §9). Pure derivation; the UI
// surface that consumes it is wired in Phase 4. Precedence: conflict > offline
// > pending > synced — a journaled conflict always demands owner review.

export type SyncState = 'synced' | 'pending' | 'offline' | 'conflict';

export interface SyncInputs {
  reachable: boolean;
  pending: number;
  conflicts: number;
}

export function deriveSyncState({ reachable, pending, conflicts }: SyncInputs): SyncState {
  if (conflicts > 0) return 'conflict';
  if (!reachable) return 'offline';
  if (pending > 0) return 'pending';
  return 'synced';
}