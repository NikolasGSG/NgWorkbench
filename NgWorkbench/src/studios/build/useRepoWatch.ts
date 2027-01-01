import { useEffect, useRef } from 'react';
import { command } from '../../core-api/client';
import {
  BUILD_REPO_CHANGED_EVENT,
  onEvent,
  type BuildRepoChangedPayload,
} from '../../core-api/events';

/// Reference-counted filesystem watcher hook for one linked repository (BI-2).
/// Registers a watcher in Rust via `watch_build_repo`, filters incoming events
/// to `repoId`, and releases its ref via `unwatch_build_repo` on cleanup.
export function useRepoWatch(
  repoId: string,
  onChanged: (payload: BuildRepoChangedPayload) => void,
): void {
  const cbRef = useRef(onChanged);
  cbRef.current = onChanged;

  useEffect(() => {
    if (repoId === '') return;
    let cancelled = false;
    let watched = false;
    let unlisten: (() => void) | null = null;

    void command<void>('watch_build_repo', { repoId })
      .then(() => {
        if (cancelled) {
          void command<void>('unwatch_build_repo', { repoId }).catch(() => undefined);
        } else {
          watched = true;
        }
      })
      .catch(() => undefined);

    void onEvent<BuildRepoChangedPayload>(BUILD_REPO_CHANGED_EVENT, (payload) => {
      if (payload.repo_id === repoId) {
        cbRef.current(payload);
      }
    })
      .then((off) => {
        if (cancelled) off();
        else unlisten = off;
      })
      .catch(() => undefined);

    return () => {
      cancelled = true;
      if (unlisten !== null) unlisten();
      if (watched) {
        void command<void>('unwatch_build_repo', { repoId }).catch(() => undefined);
      }
    };
  }, [repoId]);
}
