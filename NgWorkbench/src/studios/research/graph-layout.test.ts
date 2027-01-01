import { describe, expect, it } from 'vitest';
import { layoutGraph, MAX_GRAPH_NODES } from './graph-layout';

const nodes = [
  { id: 'p1', type: 'project', title: 'Proj' },
  { id: 'n1', type: 'note', title: 'Note One' },
  { id: 'n2', type: 'note', title: 'Note Two' },
  { id: 's1', type: 'research_source', title: 'Source' },
  { id: 't1', type: 'task', title: 'Task' },
];
const edges = [
  { from: 'n1', to: 's1', relation: 'cites' },
  { from: 'n2', to: 'n1', relation: 'references' },
  { from: 't1', to: 'n1', relation: 'uses' },
  { from: 'ghost', to: 'n1', relation: 'dangling' },
];

describe('layoutGraph', () => {
  it('is deterministic and drops edges to unknown nodes', () => {
    const first = layoutGraph(nodes, edges);
    const second = layoutGraph(nodes, edges);
    expect(first).toEqual(second);
    expect(first.nodes).toHaveLength(5);
    expect(first.edges).toHaveLength(3);
    expect(first.truncated).toBe(0);
  });

  it('places the project at the center and sizes by degree', () => {
    const layout = layoutGraph(nodes, edges);
    const project = layout.nodes.find((n) => n.id === 'p1')!;
    expect(project.x).toBe(0);
    expect(project.y).toBe(0);
    const hub = layout.nodes.find((n) => n.id === 'n1')!;
    const leaf = layout.nodes.find((n) => n.id === 's1')!;
    expect(hub.degree).toBe(3);
    expect(hub.r).toBeGreaterThan(leaf.r);
  });

  it('keeps coordinates finite', () => {
    const layout = layoutGraph(nodes, edges);
    for (const node of layout.nodes) {
      expect(Number.isFinite(node.x)).toBe(true);
      expect(Number.isFinite(node.y)).toBe(true);
    }
  });

  it('truncates beyond the node cap', () => {
    const many = Array.from({ length: MAX_GRAPH_NODES + 25 }, (_, i) => ({
      id: `n${i}`,
      type: 'note',
      title: `Note ${i}`,
    }));
    const layout = layoutGraph(many, []);
    expect(layout.nodes).toHaveLength(MAX_GRAPH_NODES);
    expect(layout.truncated).toBe(25);
  });
});
