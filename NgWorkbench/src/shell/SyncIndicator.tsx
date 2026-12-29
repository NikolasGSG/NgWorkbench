import { deriveSyncState, type SyncState } from '../core-api/sync-state';
import { useWorkspace } from '../workspace/context';

const GLYPHS: Record<SyncState, string> = {
  synced: '●',
  pending: '◐',
  offline: '○',
  conflict: '▲',
};

const LABELS: Record<SyncState, string> = {
  synced: 'Synced',
  pending: 'Pending sync',
  offline: 'Offline — host unreachable',
  conflict: 'Sync conflict — review needed',
};

/// Visible sync state (D-018): shape + text, never colour alone. The counts
/// come from the real cache/outbox; reachability stays false until S3.
export function SyncIndicator() {
  const { syncStatus, refreshSync, setConflictsOpen } = useWorkspace();
  const state: SyncState = syncStatus
    ? deriveSyncState({
        reachable: syncStatus.reachable,
        pending: syncStatus.pending,
        conflicts: syncStatus.conflicts,
      })
    : 'offline';

  return (
    <div className="sync-indicator" aria-live="polite">
      <span className="sync-indicator__state">
        <span aria-hidden="true">{GLYPHS[state]}</span> {LABELS[state]}
        {syncStatus && syncStatus.pending > 0 ? ` (${syncStatus.pending} pending)` : ''}
      </span>
      <span className="sync-indicator__actions">
        <button type="button" onClick={() => void refreshSync()}>
          Refresh
        </button>
        {syncStatus && syncStatus.conflicts > 0 ? (
          <button type="button" onClick={() => setConflictsOpen(true)}>
            Review conflicts ({syncStatus.conflicts})
          </button>
        ) : null}
      </span>
    </div>
  );
}
