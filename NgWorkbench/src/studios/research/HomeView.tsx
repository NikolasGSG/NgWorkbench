import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { ResearchChecks, ResearchRef, ResearchSource } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { formatDateTime } from './research-format';

/// Research home (U2): pinned + recent items, continue-reading sources, and
/// attention counts borrowed from the reference checks.
export function HomeView({
  projectId,
  onOpenChecks,
}: {
  projectId: string;
  onOpenChecks: () => void;
}) {
  const { openArtifact } = useWorkspace();
  const [pins, setPins] = useState<ResearchRef[]>([]);
  const [recent, setRecent] = useState<ResearchRef[]>([]);
  const [reading, setReading] = useState<ResearchSource[]>([]);
  const [checks, setChecks] = useState<ResearchChecks | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  const refresh = useCallback(async () => {
    try {
      const [pinned, recents, sources, found] = await Promise.all([
        command<ResearchRef[]>('list_research_pins', { projectId }),
        command<ResearchRef[]>('list_research_recent', { projectId }),
        command<ResearchSource[]>('list_research_sources', { projectId }),
        command<ResearchChecks>('get_research_checks', { projectId }),
      ]);
      setPins(pinned);
      setRecent(recents);
      setReading(sources.filter((s) => s.status === 'reading'));
      setChecks(found);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const open = (ref: ResearchRef) =>
    void openArtifact({ entity_type: ref.entity_type, entity_id: ref.entity_id });

  const attention =
    checks === null
      ? null
      : checks.broken_links.length +
        checks.missing_files.length +
        checks.sources_missing_details.length +
        checks.unlinked_decisions.length +
        checks.orphan_notes.length +
        checks.duplicate_paths.length;

  return (
    <section className="research__view research__home" aria-label="Research home">
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}

      <section aria-label="Pinned">
        <h3 className="research__section-title">Pinned</h3>
        {pins.length === 0 ? (
          <p className="studio__placeholder">Nothing pinned yet. Use Pin on a note or source.</p>
        ) : (
          <ul className="research__home-list">
            {pins.map((pin) => (
              <li key={`${pin.entity_type}:${pin.entity_id}`}>
                <button type="button" onClick={() => open(pin)}>
                  {pin.title}
                </button>{' '}
                <span className="research__hint">
                  ({pin.entity_type === 'note' ? 'Note' : 'Source'})
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-label="Recent">
        <h3 className="research__section-title">Recent</h3>
        {recent.length === 0 ? (
          <p className="studio__placeholder">Open a note or source and it will appear here.</p>
        ) : (
          <ul className="research__home-list">
            {recent.map((ref) => (
              <li key={`${ref.entity_type}:${ref.entity_id}`}>
                <button type="button" onClick={() => open(ref)}>
                  {ref.title}
                </button>{' '}
                <span className="research__hint">
                  opened {formatDateTime(ref.at)} · {ref.open_count}×
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-label="Continue reading">
        <h3 className="research__section-title">Continue reading</h3>
        {reading.length === 0 ? (
          <p className="studio__placeholder">No sources are marked Reading right now.</p>
        ) : (
          <ul className="research__home-list">
            {reading.map((source) => (
              <li key={source.id}>
                <button
                  type="button"
                  onClick={() => void openArtifact({ entity_type: 'research_source', entity_id: source.id })}
                >
                  {source.title}
                </button>{' '}
                <span className="research__hint">
                  {source.authors !== '' ? source.authors : 'unknown author'}
                  {source.year !== null ? `, ${source.year}` : ''}
                </span>
              </li>
            ))}
          </ul>
        )}
      </section>

      <section aria-label="Needs attention">
        <h3 className="research__section-title">Needs attention</h3>
        {attention === null ? (
          <p className="studio__placeholder">Checking…</p>
        ) : attention === 0 ? (
          <p className="studio__placeholder">All clear — no broken links, missing files, or orphans.</p>
        ) : (
          <p role="status">
            {attention} item{attention === 1 ? '' : 's'} to review (broken links, missing files,
            thin sources, unlinked decisions, orphans, duplicate paths).{' '}
            <button type="button" onClick={onOpenChecks}>
              Open Checks
            </button>
          </p>
        )}
      </section>
    </section>
  );
}
