import { useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { ResearchRef } from '../../core-api/types';

/// Pin/unpin toggle for a note or source (U2). Reads the project pin list to
/// learn the current state; refreshes on workspace changes.
export function PinButton({
  entityType,
  entityId,
  projectId,
}: {
  entityType: string;
  entityId: string;
  projectId: string;
}) {
  const [pinned, setPinned] = useState(false);
  const [reloadKey, setReloadKey] = useState(0);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    command<ResearchRef[]>('list_research_pins', { projectId })
      .then((pins) => {
        if (!cancelled) {
          setPinned(pins.some((p) => p.entity_type === entityType && p.entity_id === entityId));
        }
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [entityType, entityId, projectId, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const toggle = () => {
    setError(null);
    void command<void>('set_research_pinned', {
      entityType,
      entityId,
      pinned: !pinned,
    })
      .then(() => setPinned((v) => !v))
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  return (
    <span className="research__pin">
      <button type="button" aria-pressed={pinned} onClick={toggle}>
        {pinned ? 'Pinned' : 'Pin'}
      </button>
      {error !== null ? (
        <span role="alert" className="error-text">
          {error}
        </span>
      ) : null}
    </span>
  );
}
