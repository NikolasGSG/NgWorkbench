import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type {
  ArtifactLink,
  Decision,
  Milestone,
  NoteInfo,
  Project,
  ResearchSource,
  Task,
} from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';

interface LinksPanelProps {
  entityType: string;
  entityId: string;
  projectId: string;
}

type LinkTargetType = 'project' | 'task' | 'milestone' | 'note' | 'research_source' | 'decision_log';

const TARGET_TYPES: ReadonlyArray<{ value: LinkTargetType; label: string }> = [
  { value: 'task', label: 'Task' },
  { value: 'milestone', label: 'Milestone' },
  { value: 'note', label: 'Note' },
  { value: 'research_source', label: 'Source' },
  { value: 'decision_log', label: 'Decision' },
  { value: 'project', label: 'Project' },
];

async function resolveTitle(
  type: string,
  id: string,
  projectId: string,
): Promise<string> {
  const fallback = `${type} ${id.slice(0, 8)}`;
  try {
    if (type === 'project') {
      const row = await command<Project | null>('get_project', { id });
      return row?.name ?? fallback;
    }
    if (type === 'task') {
      const row = await command<Task | null>('get_task', { id });
      return row?.title ?? fallback;
    }
    if (type === 'note') {
      const row = await command<{ title: string } | null>('get_note', { id });
      return row?.title ?? fallback;
    }
    if (type === 'research_source') {
      const row = await command<ResearchSource | null>('get_research_source', { id });
      return row?.title ?? fallback;
    }
    if (type === 'milestone') {
      const row = await command<Milestone | null>('get_milestone', { id });
      return row?.name ?? fallback;
    }
    if (type === 'decision_log') {
      const rows = await command<Decision[]>('list_decisions', { projectId });
      return rows.find((d) => d.id === id)?.title ?? fallback;
    }
    if (type === 'container') {
      const row = await command<{ title: string } | null>('get_container', { id });
      return row?.title ?? fallback;
    }
  } catch {
    return fallback;
  }
  return fallback;
}

/// Outgoing/backlink lists plus an add-link form for one note or source.
/// Uses the shared artifact graph commands (D-016); no new backend needed.
export function LinksPanel({ entityType, entityId, projectId }: LinksPanelProps) {
  const { openArtifact } = useWorkspace();
  const [outgoing, setOutgoing] = useState<ArtifactLink[]>([]);
  const [backlinks, setBacklinks] = useState<ArtifactLink[]>([]);
  const [titles, setTitles] = useState<Record<string, string>>({});
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);

  const [targetType, setTargetType] = useState<LinkTargetType>('task');
  const [targetId, setTargetId] = useState('');
  const [relation, setRelation] = useState('references');
  const [options, setOptions] = useState<ReadonlyArray<{ id: string; label: string }>>([]);

  const refresh = useCallback(async () => {
    try {
      const [out, back] = await Promise.all([
        command<ArtifactLink[]>('list_outgoing', { sourceId: entityId, sourceType: entityType }),
        command<ArtifactLink[]>('list_backlinks', { targetId: entityId, targetType: entityType }),
      ]);
      setOutgoing(out);
      setBacklinks(back);
      setError(null);
      const wanted = new Set<string>();
      for (const link of [...out, ...back]) {
        wanted.add(`${link.source_type}:${link.source_id}`);
        wanted.add(`${link.target_type}:${link.target_id}`);
      }
      const resolved: Record<string, string> = {};
      await Promise.all(
        [...wanted].map(async (key) => {
          const sep = key.indexOf(':');
          const type = key.slice(0, sep);
          const id = key.slice(sep + 1);
          resolved[key] = await resolveTitle(type, id, projectId);
        }),
      );
      setTitles(resolved);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [entityId, entityType, projectId]);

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

  // Target options for the add-link form, per selected type.
  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        let found: Array<{ id: string; label: string }> = [];
        if (targetType === 'project') {
          found = [{ id: projectId, label: 'This project' }];
        } else if (targetType === 'task') {
          const rows = await command<Task[]>('list_tasks', { projectId });
          found = rows.map((t) => ({ id: t.id, label: t.title }));
        } else if (targetType === 'milestone') {
          const rows = await command<Milestone[]>('list_milestones', { projectId });
          found = rows.map((m) => ({ id: m.id, label: m.name }));
        } else if (targetType === 'note') {
          const rows = await command<NoteInfo[]>('list_note_infos', { projectId });
          found = rows.map((n) => ({ id: n.id, label: n.title }));
        } else if (targetType === 'research_source') {
          const rows = await command<ResearchSource[]>('list_research_sources', { projectId });
          found = rows.map((s) => ({ id: s.id, label: s.title }));
        } else if (targetType === 'decision_log') {
          const rows = await command<Decision[]>('list_decisions', { projectId });
          found = rows.map((d) => ({ id: d.id, label: d.title }));
        }
        if (!cancelled) {
          setOptions(found);
          setTargetId((current) =>
            found.some((o) => o.id === current) ? current : (found[0]?.id ?? ''),
          );
        }
      } catch {
        if (!cancelled) setOptions([]);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [targetType, projectId]);

  const titleFor = (type: string, id: string) => titles[`${type}:${id}`] ?? `${type} ${id.slice(0, 8)}`;

  const addLink = () => {
    if (targetId === '') {
      setError('Choose a target to link to.');
      return;
    }
    if (targetType === entityType && targetId === entityId) {
      setError('An item cannot link to itself.');
      return;
    }
    if (relation.trim() === '') {
      setError('A relation label is required (for example: references, supports).');
      return;
    }
    setError(null);
    void command<ArtifactLink>('create_link', {
      sourceId: entityId,
      sourceType: entityType,
      targetId,
      targetType,
      relation: relation.trim(),
    })
      .then(() => setReloadKey((k) => k + 1))
      .catch((e: unknown) => setError(errorMessage(e)));
  };

  return (
    <section className="research__links" aria-label="Links">
      <h3 className="research__section-title">Links</h3>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      <h4>Links out</h4>
      {outgoing.length === 0 ? (
        <p className="studio__placeholder">No outgoing links.</p>
      ) : (
        <ul className="research__link-list">
          {outgoing.map((link) => (
            <li key={link.id}>
              <button
                type="button"
                onClick={() => void openArtifact({ entity_type: link.target_type, entity_id: link.target_id })}
              >
                {link.relation} → {titleFor(link.target_type, link.target_id)}
              </button>{' '}
              <button
                type="button"
                aria-label={`Remove link ${link.relation} to ${titleFor(link.target_type, link.target_id)}`}
                onClick={() =>
                  void command<void>('delete_link', { id: link.id })
                    .then(() => setReloadKey((k) => k + 1))
                    .catch((e: unknown) => setError(errorMessage(e)))
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <h4>Linked from</h4>
      {backlinks.length === 0 ? (
        <p className="studio__placeholder">No backlinks.</p>
      ) : (
        <ul className="research__link-list">
          {backlinks.map((link) => (
            <li key={link.id}>
              <button
                type="button"
                onClick={() => void openArtifact({ entity_type: link.source_type, entity_id: link.source_id })}
              >
                {titleFor(link.source_type, link.source_id)} ({link.relation})
              </button>{' '}
              <button
                type="button"
                aria-label={`Remove link from ${titleFor(link.source_type, link.source_id)}`}
                onClick={() =>
                  void command<void>('delete_link', { id: link.id })
                    .then(() => setReloadKey((k) => k + 1))
                    .catch((e: unknown) => setError(errorMessage(e)))
                }
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      )}
      <form
        className="research__link-form"
        onSubmit={(e) => {
          e.preventDefault();
          addLink();
        }}
      >
        <label>
          Link to
          <select
            aria-label="Link target type"
            value={targetType}
            onChange={(e) => setTargetType(e.target.value as LinkTargetType)}
          >
            {TARGET_TYPES.map((t) => (
              <option key={t.value} value={t.value}>
                {t.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Target
          <select
            aria-label="Link target"
            value={targetId}
            onChange={(e) => setTargetId(e.target.value)}
            disabled={options.length === 0}
          >
            {options.length === 0 ? <option value="">No targets available</option> : null}
            {options.map((o) => (
              <option key={o.id} value={o.id}>
                {o.label}
              </option>
            ))}
          </select>
        </label>
        <label>
          Relation
          <input
            aria-label="Link relation"
            value={relation}
            onChange={(e) => setRelation(e.target.value)}
            placeholder="references"
          />
        </label>
        <button type="submit" disabled={targetId === ''}>
          Add link
        </button>
      </form>
    </section>
  );
}
