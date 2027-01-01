import { useEffect, useMemo, useState } from 'react';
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
import { layoutGraph, type GraphNodeInput } from './graph-layout';

const TYPE_LABELS: Record<string, string> = {
  project: 'Project',
  note: 'Note',
  research_source: 'Source',
  task: 'Task',
  milestone: 'Milestone',
  decision_log: 'Decision',
  container: 'Container',
};

function truncate(text: string, max: number): string {
  return text.length > max ? `${text.slice(0, max - 1)}…` : text;
}

/// Visual knowledge graph for the active project (U5): SVG nodes on type
/// rings sized by degree, click to open, type filters, zoom controls, and
/// an accessible button list mirroring the same nodes.
export function KnowledgeGraphView({ projectId }: { projectId: string }) {
  const { openArtifact } = useWorkspace();
  const [nodes, setNodes] = useState<GraphNodeInput[]>([]);
  const [links, setLinks] = useState<ArtifactLink[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [reloadKey, setReloadKey] = useState(0);
  const [hiddenTypes, setHiddenTypes] = useState<ReadonlySet<string>>(new Set());
  const [zoom, setZoom] = useState(1);

  useEffect(() => {
    let cancelled = false;
    void (async () => {
      try {
        const [project, notes, sources, tasks, milestones, decisions, projectLinks] =
          await Promise.all([
            command<Project | null>('get_project', { id: projectId }),
            command<NoteInfo[]>('list_note_infos', { projectId }),
            command<ResearchSource[]>('list_research_sources', { projectId }),
            command<Task[]>('list_tasks', { projectId }),
            command<Milestone[]>('list_milestones', { projectId }),
            command<Decision[]>('list_decisions', { projectId }),
            command<ArtifactLink[]>('list_project_links', { projectId }),
          ]);
        if (cancelled) return;
        const built: GraphNodeInput[] = [];
        if (project !== null) built.push({ id: project.id, type: 'project', title: project.name });
        for (const n of notes) built.push({ id: n.id, type: 'note', title: n.title });
        for (const s of sources) built.push({ id: s.id, type: 'research_source', title: s.title });
        for (const t of tasks) built.push({ id: t.id, type: 'task', title: t.title });
        for (const m of milestones) built.push({ id: m.id, type: 'milestone', title: m.name });
        for (const d of decisions) built.push({ id: d.id, type: 'decision_log', title: d.title });
        setNodes(built);
        setLinks(projectLinks);
        setError(null);
      } catch (e) {
        if (!cancelled) setError(errorMessage(e));
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [projectId, reloadKey]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onEvent<null>(WORKSPACE_CHANGED_EVENT, () => setReloadKey((k) => k + 1))
      .then((off) => {
        unlisten = off;
      })
      .catch(() => undefined);
    return () => unlisten?.();
  }, []);

  const presentTypes = useMemo(
    () => [...new Set(nodes.map((n) => n.type))],
    [nodes],
  );

  const layout = useMemo(() => {
    const visibleNodes = nodes.filter((n) => !hiddenTypes.has(n.type));
    const visibleIds = new Set(visibleNodes.map((n) => n.id));
    const visibleEdges = links
      .filter((l) => visibleIds.has(l.source_id) && visibleIds.has(l.target_id))
      .map((l) => ({ from: l.source_id, to: l.target_id, relation: l.relation }));
    return layoutGraph(visibleNodes, visibleEdges);
  }, [nodes, links, hiddenTypes]);

  const toggleType = (type: string) =>
    setHiddenTypes((current) => {
      const next = new Set(current);
      if (next.has(type)) next.delete(type);
      else next.add(type);
      return next;
    });

  if (error !== null) {
    return (
      <p role="alert" className="error-text">
        {error}
      </p>
    );
  }

  return (
    <section className="research__view" aria-label="Knowledge graph">
      <div className="research__graph-controls">
        {presentTypes.map((type) => (
          <label key={type}>
            <input
              type="checkbox"
              checked={!hiddenTypes.has(type)}
              onChange={() => toggleType(type)}
            />{' '}
            {TYPE_LABELS[type] ?? type}
          </label>
        ))}
        <span>
          <button
            type="button"
            aria-label="Zoom out"
            onClick={() => setZoom((z) => Math.max(0.4, Math.round((z - 0.2) * 10) / 10))}
          >
            −
          </button>{' '}
          <button type="button" onClick={() => setZoom(1)}>
            Reset zoom ({Math.round(zoom * 100)}%)
          </button>{' '}
          <button
            type="button"
            aria-label="Zoom in"
            onClick={() => setZoom((z) => Math.min(2.5, Math.round((z + 0.2) * 10) / 10))}
          >
            +
          </button>
        </span>
      </div>

      {nodes.length === 0 ? (
        <p className="studio__placeholder">
          This project has no notes, sources, tasks, milestones, or decisions to graph yet.
        </p>
      ) : (
        <>
          <p role="status" className="research__hint">
            {layout.nodes.length} node(s), {layout.edges.length} link(s). Click a node to open it.
            {layout.truncated > 0
              ? ` ${layout.truncated} least-connected node(s) hidden by the display cap.`
              : ''}
          </p>
          <svg
            className="research__graph"
            viewBox="-420 -320 840 640"
            role="img"
            aria-label="Knowledge graph visualization"
          >
            <g transform={`scale(${zoom})`}>
              {layout.edges.map((edge, idx) => (
                <line
                  key={idx}
                  x1={edge.x1}
                  y1={edge.y1}
                  x2={edge.x2}
                  y2={edge.y2}
                  className="research__graph-edge"
                >
                  <title>{edge.relation}</title>
                </line>
              ))}
              {layout.nodes.map((node) => (
                <g
                  key={`${node.type}:${node.id}`}
                  className="research__graph-node"
                  transform={`translate(${node.x},${node.y})`}
                  onClick={() => void openArtifact({ entity_type: node.type, entity_id: node.id })}
                >
                  <title>{`${TYPE_LABELS[node.type] ?? node.type}: ${node.title}`}</title>
                  <circle r={node.r} className={`research__graph-node--${node.type}`} />
                  <text textAnchor="middle" dy={node.r + 14} className="research__graph-label">
                    {truncate(node.title, 22)}
                  </text>
                </g>
              ))}
            </g>
          </svg>
          <h3 className="research__section-title">All nodes</h3>
          <ul className="research__home-list">
            {layout.nodes.map((node) => (
              <li key={`${node.type}:${node.id}`}>
                <button
                  type="button"
                  onClick={() => void openArtifact({ entity_type: node.type, entity_id: node.id })}
                >
                  {truncate(node.title, 60)}
                </button>{' '}
                <span className="research__hint">
                  ({TYPE_LABELS[node.type] ?? node.type} · {node.degree} link
                  {node.degree === 1 ? '' : 's'})
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
    </section>
  );
}
