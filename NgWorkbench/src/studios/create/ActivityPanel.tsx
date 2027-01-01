import { useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { ContainerActivity } from '../../core-api/types';
import { EditorDialog } from './EditorDialog';
import { EmptyState } from './EmptyState';
import {
  activityActorLabel,
  activityCapNotice,
  activityKindLabel,
  displayActivityDetail,
  formatActivityTime,
} from './editor-versions';

interface ActivityPanelProps {
  containerId: string;
  onClose: () => void;
}

/// Activity panel for one container (E5, C16): newest-first rows with time,
/// actor, action, and detail from `container_activity`.
export function ActivityPanel({ containerId, onClose }: ActivityPanelProps) {
  const [rows, setRows] = useState<ContainerActivity[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [reloadKey, setReloadKey] = useState(0);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    command<ContainerActivity[]>('list_container_activity', { containerId })
      .then((loaded) => {
        if (!cancelled) setRows(loaded);
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setRows(null);
          setError(errorMessage(err));
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [containerId, reloadKey]);

  const cap = rows === null ? null : activityCapNotice(rows.length);

  return (
    <EditorDialog title="Activity" onClose={onClose}>
      {error !== null ? (
        <div role="alert" className="editor-activity__error">
          <p>{error}</p>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            onClick={() => setReloadKey((key) => key + 1)}
          >
            Try again
          </button>
        </div>
      ) : loading && rows === null ? (
        <p role="status">Loading activity…</p>
      ) : rows !== null && rows.length === 0 ? (
        <>
          <EmptyState title="No activity yet">
            Saves, backups, outside changes, draft events, and version restores for this file show
            here.
          </EmptyState>
          <div className="editor-dialog__actions">
            <button type="button" className="create-studio__btn" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      ) : rows !== null ? (
        <>
          {cap !== null ? (
            <p role="status" className="editor-activity__cap">
              {cap}
            </p>
          ) : null}
          <ol className="editor-activity__list" aria-label="Activity events">
            {rows.map((row) => {
              const detail = displayActivityDetail(row.detail);
              return (
                <li key={row.id} className="editor-activity__item">
                  <p className="editor-activity__line">
                    <span className="editor-activity__time">
                      {formatActivityTime(row.createdAt)}
                    </span>
                    <span className="editor-activity__action">{activityKindLabel(row.kind)}</span>
                    <span className="editor-activity__actor">{activityActorLabel(row.actor)}</span>
                  </p>
                  {detail !== '' ? <p className="editor-activity__detail">{detail}</p> : null}
                </li>
              );
            })}
          </ol>
          <div className="editor-dialog__actions">
            <button
              type="button"
              className="create-studio__btn"
              disabled={loading}
              onClick={() => setReloadKey((key) => key + 1)}
            >
              {loading ? 'Refreshing…' : 'Refresh'}
            </button>
            <button type="button" className="create-studio__btn" onClick={onClose}>
              Close
            </button>
          </div>
        </>
      ) : null}
    </EditorDialog>
  );
}
