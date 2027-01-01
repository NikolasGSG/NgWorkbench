/// Pure knowledge-graph layout (U5): deterministic type rings plus a
/// bounded relaxation pass. No React, no randomness — same input, same
/// output (stable ordering by input order).

export interface GraphNodeInput {
  id: string;
  type: string;
  title: string;
}

export interface GraphEdgeInput {
  from: string;
  to: string;
  relation: string;
}

export interface LaidOutNode extends GraphNodeInput {
  x: number;
  y: number;
  r: number;
  degree: number;
}

export interface LaidOutEdge {
  from: string;
  to: string;
  relation: string;
  x1: number;
  y1: number;
  x2: number;
  y2: number;
}

export interface GraphLayout {
  nodes: LaidOutNode[];
  edges: LaidOutEdge[];
  truncated: number;
}

export const MAX_GRAPH_NODES = 300;
const TYPE_RING: Record<string, number> = {
  project: 0,
  note: 1,
  research_source: 2,
  task: 3,
  milestone: 4,
  decision_log: 5,
  container: 6,
};

function ringOf(type: string): number {
  return TYPE_RING[type] ?? 7;
}

/**
 * Lay out nodes on type rings (project at center), sized by link degree,
 * then relax edges toward a target length with pairwise separation.
 * Coordinates are centered on (0,0); the SVG viewBox handles scaling.
 * Nodes beyond MAX_GRAPH_NODES (lowest degree last) are reported truncated.
 */
export function layoutGraph(
  inputs: readonly GraphNodeInput[],
  edges: readonly GraphEdgeInput[],
): GraphLayout {
  const inputIds = new Set(inputs.map((n) => n.id));
  const degree = new Map<string, number>();
  for (const e of edges) {
    if (!inputIds.has(e.from) || !inputIds.has(e.to)) continue;
    degree.set(e.from, (degree.get(e.from) ?? 0) + 1);
    degree.set(e.to, (degree.get(e.to) ?? 0) + 1);
  }
  const sorted = [...inputs].sort((a, b) => {
    const byDegree = (degree.get(b.id) ?? 0) - (degree.get(a.id) ?? 0);
    if (byDegree !== 0) return byDegree;
    return ringOf(a.type) - ringOf(b.type);
  });
  const kept = sorted.slice(0, MAX_GRAPH_NODES);
  const truncated = inputs.length - kept.length;
  const keptIds = new Set(kept.map((n) => n.id));

  // Ring placement: group by ring in kept order, spread evenly by angle.
  const byRing = new Map<number, GraphNodeInput[]>();
  for (const node of kept) {
    const ring = ringOf(node.type);
    const group = byRing.get(ring) ?? [];
    group.push(node);
    byRing.set(ring, group);
  }
  const positions = new Map<string, { x: number; y: number }>();
  for (const [ring, group] of byRing) {
    const radius = ring === 0 ? 0 : 110 + ring * 75;
    group.forEach((node, idx) => {
      if (ring === 0) {
        positions.set(node.id, { x: 0, y: 0 });
      } else {
        const angle = (idx / Math.max(1, group.length)) * Math.PI * 2 + ring * 0.7;
        positions.set(node.id, {
          x: Math.cos(angle) * radius,
          y: Math.sin(angle) * radius,
        });
      }
    });
  }

  const nodes: LaidOutNode[] = kept.map((node) => ({
    ...node,
    x: positions.get(node.id)?.x ?? 0,
    y: positions.get(node.id)?.y ?? 0,
    r: 12 + Math.min(16, (degree.get(node.id) ?? 0) * 2),
    degree: degree.get(node.id) ?? 0,
  }));
  const byId = new Map(nodes.map((n) => [n.id, n]));
  const liveEdges = edges.filter((e) => keptIds.has(e.from) && keptIds.has(e.to));

  // Bounded relaxation: pull linked nodes toward target length, push
  // overlapping pairs apart. Deterministic fixed iteration count.
  const TARGET = 150;
  for (let iter = 0; iter < 40; iter += 1) {
    for (const e of liveEdges) {
      const a = byId.get(e.from);
      const b = byId.get(e.to);
      if (!a || !b) continue;
      const dx = b.x - a.x;
      const dy = b.y - a.y;
      const dist = Math.hypot(dx, dy) || 1;
      const diff = (dist - TARGET) / dist;
      const move = 0.06 * diff;
      a.x += dx * move * 0.5;
      a.y += dy * move * 0.5;
      b.x -= dx * move * 0.5;
      b.y -= dy * move * 0.5;
    }
    for (let i = 0; i < nodes.length; i += 1) {
      for (let j = i + 1; j < nodes.length; j += 1) {
        const a = nodes[i];
        const b = nodes[j];
        const dx = b.x - a.x;
        const dy = b.y - a.y;
        const dist = Math.hypot(dx, dy);
        const minDist = a.r + b.r + 14;
        if (dist > 0 && dist < minDist) {
          const push = ((minDist - dist) / dist) * 0.25;
          a.x -= dx * push;
          a.y -= dy * push;
          b.x += dx * push;
          b.y += dy * push;
        }
      }
    }
  }
  for (const node of nodes) {
    node.x = Math.round(node.x * 10) / 10;
    node.y = Math.round(node.y * 10) / 10;
  }

  const laidEdges: LaidOutEdge[] = liveEdges.map((e) => {
    const a = byId.get(e.from)!;
    const b = byId.get(e.to)!;
    return { ...e, x1: a.x, y1: a.y, x2: b.x, y2: b.y };
  });
  return { nodes, edges: laidEdges, truncated };
}
