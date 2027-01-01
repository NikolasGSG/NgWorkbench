import { useEffect, useState } from 'react';
import { command } from '../core-api/client';
import type { ArtifactLink } from '../core-api/types';
import { useWorkspace } from '../workspace/context';
import { tabKey, type TabRef } from '../workspace/state';

interface InspectorData {
  title: string;
  outgoing: ArtifactLink[];
  backlinks: ArtifactLink[];
  brokenCount: number;
}

/// Context details for the current selection (active tab, else active
/// project): record title plus outgoing/backlink navigation (D-016).
export function Inspector() {
  const { toggleInspector, activeTab, activeProjectId, tabTitles, openArtifact, label } =
    useWorkspace();
  const [data, setData] = useState<InspectorData | null>(null);

  const selection: TabRef | null =
    activeTab ??
    (activeProjectId !== null ? { entity_type: 'project', entity_id: activeProjectId } : null);
  const selectionKey = selection ? tabKey(selection) : null;

  useEffect(() => {
    if (selection === null) {
      setData(null);
      return;
    }
    let cancelled = false;
    void (async () => {
      try {
        const record =
          selection.entity_type === 'project'
            ? await command<{ name: string } | null>('get_project', { id: selection.entity_id })
            : selection.entity_type === 'task'
              ? await command<{ title: string } | null>('get_task', { id: selection.entity_id })
              : selection.entity_type === 'note'
                ? await command<{ title: string } | null>('get_note', { id: selection.entity_id })
                : selection.entity_type === 'research_source'
                  ? await command<{ title: string } | null>('get_research_source', {
                      id: selection.entity_id,
                    }).catch(() => null)
                  : selection.entity_type === 'decision_log'
                    ? await command<{ title: string } | null>('get_decision', {
                        id: selection.entity_id,
                      }).catch(() => null)
                : selection.entity_type === 'container'
                  ? await command<{ title: string } | null>('get_container', {
                      id: selection.entity_id,
                    }).catch(() => null)
                  : selection.entity_type === 'build_file'
                    ? await command<{ name: string } | null>('get_repo_file_info', {
                        repoId: selection.entity_id.split('::')[0] ?? '',
                        relativePath: selection.entity_id.split('::').slice(1).join('::'),
                      }).catch(() => null)
                    : null;
        const title =
          record !== null && 'name' in record
            ? record.name
            : record !== null && 'title' in record
              ? record.title
              : (tabTitles[tabKey(selection)] ?? `${selection.entity_type} ${selection.entity_id.slice(0, 8)}`);
        const [outgoing, backlinks, broken] = await Promise.all([
          command<ArtifactLink[]>('list_outgoing', {
            sourceId: selection.entity_id,
            sourceType: selection.entity_type,
          }),
          command<ArtifactLink[]>('list_backlinks', {
            targetId: selection.entity_id,
            targetType: selection.entity_type,
          }),
          command<ArtifactLink[]>('list_broken_links'),
        ]);
        if (!cancelled) setData({ title, outgoing, backlinks, brokenCount: broken.length });
      } catch {
        if (!cancelled) setData(null);
      }
    })();
    return () => {
      cancelled = true;
    };
    // selectionKey captures the selection identity; selection object is rebuilt per render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectionKey, tabTitles]);

  return (
    <aside className="inspector" aria-label="Inspector">
      <header className="inspector__header">
        <span>Inspector</span>
        <button type="button" onClick={toggleInspector} aria-label="Hide inspector">
          ×
        </button>
      </header>
      <p className="inspector__window">Window {label}</p>
      {selection === null || data === null ? (
        <p className="inspector__placeholder">
          Select a project or open an artifact to see its details and links here.
        </p>
      ) : (
        <>
          <h3 className="inspector__title">{data.title}</h3>
          <p className="inspector__hint">
            {selection.entity_type} · {selection.entity_id.slice(0, 8)}
          </p>
          <h4>Links out</h4>
          {data.outgoing.length === 0 ? (
            <p className="inspector__placeholder">No outgoing links.</p>
          ) : (
            <ul className="inspector__links">
              {data.outgoing.map((link) => (
                <li key={link.id}>
                  <button
                    type="button"
                    onClick={() =>
                      void openArtifact({ entity_type: link.target_type, entity_id: link.target_id })
                    }
                  >
                    {link.relation} → {link.target_type} {link.target_id.slice(0, 8)}
                  </button>
                </li>
              ))}
            </ul>
          )}
          <h4>Linked from</h4>
          {data.backlinks.length === 0 ? (
            <p className="inspector__placeholder">No backlinks.</p>
          ) : (
            <ul className="inspector__links">
              {data.backlinks.map((link) => (
                <li key={link.id}>
                  <button
                    type="button"
                    onClick={() =>
                      void openArtifact({ entity_type: link.source_type, entity_id: link.source_id })
                    }
                  >
                    {link.source_type} {link.source_id.slice(0, 8)} ({link.relation})
                  </button>
                </li>
              ))}
            </ul>
          )}
          {data.brokenCount > 0 ? (
            <p className="inspector__hint">Broken links in workspace: {data.brokenCount}</p>
          ) : null}
        </>
      )}
    </aside>
  );
}
