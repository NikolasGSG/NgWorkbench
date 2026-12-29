import { useEffect, useState } from 'react';
import { command } from '../core-api/client';
import { errorMessage } from '../core-api/errors';
import type { ConflictRecord } from '../core-api/types';
import { useWorkspace } from '../workspace/context';

/// Conflict-review surface (Phase 4): shows BOTH journaled versions for
/// owner review. Applying a resolution is deliberately not offered yet —
/// keep-local / take-host semantics need an explicit owner decision.
export function ConflictReview() {
  const { setConflictsOpen } = useWorkspace();
  const [records, setRecords] = useState<ConflictRecord[]>([]);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    command<ConflictRecord[]>('list_conflicts')
      .then((list) => setRecords(list))
      .catch((e: unknown) => setError(errorMessage(e)));
  }, []);

  return (
    <div
      className="overlay"
      role="presentation"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) setConflictsOpen(false);
      }}
    >
      <div className="conflict-review" role="dialog" aria-modal="true" aria-label="Sync conflicts">
        <header className="conflict-review__header">
          <h2>Sync conflicts</h2>
          <button type="button" onClick={() => setConflictsOpen(false)} aria-label="Close conflict review">
            ×
          </button>
        </header>
        {error !== null ? (
          <p role="alert" className="error-text">
            {error}
          </p>
        ) : records.length === 0 ? (
          <p>No unresolved conflicts.</p>
        ) : (
          records.map((record) => (
            <section key={record.id} className="conflict-review__record">
              <h3>
                {record.entity_type} {record.entity_id.slice(0, 8)}
              </h3>
              <p className="inspector__hint">
                Base revision {record.base_revision} · host revision {record.remote_revision} ·{' '}
                {new Date(record.created_at).toISOString()}
              </p>
              <h4>Your version (local)</h4>
              <pre>{JSON.stringify(record.local_payload, null, 2)}</pre>
              <h4>Host version</h4>
              <pre>{JSON.stringify(record.remote_payload, null, 2)}</pre>
            </section>
          ))
        )}
        <p className="inspector__hint">
          Both versions are kept in the conflict journal. Resolution actions arrive with the host
          sync workstream (S3).
        </p>
      </div>
    </div>
  );
}
