import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { NoteInfo, ResearchChecks } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { missingSourceReasons, validateTagName } from './research-format';

function Group({
  title,
  emptyText,
  children,
}: {
  title: string;
  emptyText: string;
  children: ReactNode;
}) {
  const hasChildren = Array.isArray(children) ? children.length > 0 : true;
  return (
    <section className="research__check-group" aria-label={title}>
      <h3 className="research__section-title">{title}</h3>
      {hasChildren ? <ul className="research__check-list">{children}</ul> : <p className="studio__placeholder">{emptyText}</p>}
    </section>
  );
}

/// Reference checks for the active project (Stage C R5): broken links,
/// missing note files, duplicate paths, thin sources, unlinked decisions,
/// and orphan notes — every finding jumps to its artifact.
export function ChecksView({ projectId }: { projectId: string }) {
  const { openArtifact } = useWorkspace();
  const [checks, setChecks] = useState<ResearchChecks | null>(null);
  const [notes, setNotes] = useState<NoteInfo[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [actionError, setActionError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [linkChoices, setLinkChoices] = useState<Record<string, string>>({});
  const [tagInputs, setTagInputs] = useState<Record<string, string>>({});
  const [reloadKey, setReloadKey] = useState(0);

  const refresh = useCallback(async () => {
    try {
      const [found, loadedNotes] = await Promise.all([
        command<ResearchChecks>('get_research_checks', { projectId }),
        command<NoteInfo[]>('list_note_infos', { projectId }),
      ]);
      setChecks(found);
      setNotes(loadedNotes);
      setError(null);
    } catch (e) {
      setError(errorMessage(e));
    }
  }, [projectId]);

  const act = (run: () => Promise<unknown>, doneMessage: string) => {
    setActionError(null);
    setNotice(null);
    void run()
      .then(() => {
        setNotice(doneMessage);
        setReloadKey((k) => k + 1);
      })
      .catch((e: unknown) => setActionError(errorMessage(e)));
  };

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

  if (error !== null) {
    return (
      <p role="alert" className="error-text">
        {error}
      </p>
    );
  }
  if (checks === null) {
    return (
      <p role="status" className="studio__placeholder">
        Loading reference checks…
      </p>
    );
  }

  const open = (entityType: string, entityId: string) =>
    void openArtifact({ entity_type: entityType, entity_id: entityId });

  return (
    <section className="research__view" aria-label="Reference checks">
      {actionError !== null ? (
        <p role="alert" className="error-text">
          {actionError}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="research__notice">
          {notice}
        </p>
      ) : null}
      <Group title="Broken links" emptyText="No broken links in this project.">
        {checks.broken_links.map((link) => (
          <li key={link.id}>
            <button type="button" onClick={() => open(link.source_type, link.source_id)}>
              {link.source_type} {link.source_id.slice(0, 8)} —{link.relation}→ {link.target_type}{' '}
              {link.target_id.slice(0, 8)} (target missing)
            </button>{' '}
            <button
              type="button"
              aria-label={`Remove broken link ${link.relation}`}
              onClick={() =>
                act(() => command<void>('delete_link', { id: link.id }), 'Removed the broken link.')
              }
            >
              Remove link
            </button>
          </li>
        ))}
      </Group>

      <Group title="Notes with missing files" emptyText="Every note file is on disk.">
        {checks.missing_files.map((note) => (
          <li key={note.id}>
            <button type="button" onClick={() => open('note', note.id)}>
              {note.title} — {note.relative_path} (missing)
            </button>{' '}
            <button
              type="button"
              aria-label={`Create file for ${note.title}`}
              onClick={() =>
                act(
                  () => command('create_note_file', { id: note.id, content: null }),
                  `Created ${note.relative_path}.`,
                )
              }
            >
              Create file
            </button>
          </li>
        ))}
      </Group>

      <Group title="Duplicate note paths" emptyText="No two notes share a file path.">
        {checks.duplicate_paths.map((group) => (
          <li key={group.relative_path}>
            {group.relative_path}:{' '}
            {group.notes.map((note) => (
              <button key={note.id} type="button" onClick={() => open('note', note.id)}>
                {note.title}
              </button>
            ))}
          </li>
        ))}
      </Group>

      <Group title="Sources missing details" emptyText="Every source has authors, a year, and a URL or DOI.">
        {checks.sources_missing_details.map((source) => (
          <li key={source.id}>
            <button type="button" onClick={() => open('research_source', source.id)}>
              {source.title} ({missingSourceReasons(source).join(', ')})
            </button>
          </li>
        ))}
      </Group>

      <Group title="Unlinked decisions" emptyText="Every decision is linked to something.">
        {checks.unlinked_decisions.map((decision) => (
          <li key={decision.id}>
            <button type="button" onClick={() => open('decision_log', decision.id)}>
              {decision.title}
            </button>{' '}
            <select
              aria-label={`Note to link decision ${decision.title} to`}
              value={linkChoices[decision.id] ?? ''}
              onChange={(e) =>
                setLinkChoices((current) => ({ ...current, [decision.id]: e.target.value }))
              }
            >
              <option value="">Choose a note…</option>
              {notes.map((note) => (
                <option key={note.id} value={note.id}>
                  {note.title}
                </option>
              ))}
            </select>{' '}
            <button
              type="button"
              disabled={(linkChoices[decision.id] ?? '') === ''}
              onClick={() =>
                act(
                  () =>
                    command('create_link', {
                      sourceId: decision.id,
                      sourceType: 'decision_log',
                      targetId: linkChoices[decision.id],
                      targetType: 'note',
                      relation: 'supported-by',
                    }),
                  `Linked decision ${decision.title}.`,
                )
              }
            >
              Link decision
            </button>
          </li>
        ))}
      </Group>

      <Group title="Orphan notes (no links, no tags)" emptyText="No orphan notes.">
        {checks.orphan_notes.map((note) => (
          <li key={note.id}>
            <button type="button" onClick={() => open('note', note.id)}>
              {note.title} — {note.relative_path}
            </button>{' '}
            <input
              aria-label={`Tag to add to ${note.title}`}
              placeholder="tag name"
              value={tagInputs[note.id] ?? ''}
              onChange={(e) =>
                setTagInputs((current) => ({ ...current, [note.id]: e.target.value }))
              }
            />{' '}
            <button
              type="button"
              disabled={(tagInputs[note.id] ?? '').trim() === ''}
              onClick={() => {
                const name = (tagInputs[note.id] ?? '').trim();
                const problem = validateTagName(name);
                if (problem !== null) {
                  setActionError(problem);
                  return;
                }
                act(
                  () =>
                    command('set_entity_tags', {
                      entityType: 'note',
                      entityId: note.id,
                      tags: [name],
                    }),
                  `Tagged ${note.title} with ${name}.`,
                );
              }}
            >
              Add tag
            </button>
          </li>
        ))}
      </Group>
    </section>
  );
}
