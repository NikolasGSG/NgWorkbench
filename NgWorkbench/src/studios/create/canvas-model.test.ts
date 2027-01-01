import { describe, it, expect } from 'vitest';
import {
  CANVAS_MAX_FIT_ZOOM,
  CANVAS_MAX_ZOOM,
  CANVAS_MIN_ZOOM,
  CANVAS_NODE_HEIGHT,
  CANVAS_NODE_WIDTH,
  addCanvasEdge,
  addCanvasNode,
  addCanvasNodeAt,
  canvasBounds,
  canvasEdgeLine,
  canvasEdgeProblem,
  canvasNodeTitle,
  canvasToScreenPoint,
  clampZoom,
  duplicateCanvasNode,
  fitCanvasView,
  freeCanvasOrigin,
  minimapTransform,
  moveCanvasNode,
  nextCanvasNodePosition,
  panToCanvasCenter,
  parseCanvas,
  removeCanvasEdge,
  removeCanvasNode,
  renameCanvasNode,
  screenToCanvasPoint,
  serializeCanvas,
  snapToGrid,
  updateCanvasEdgeLabel,
  zoomCanvasView,
  type CanvasDoc,
} from './canvas-model';

function expectDoc(text: string): CanvasDoc {
  const result = parseCanvas(text);
  if (!result.ok) throw new Error(`expected ok, got: ${result.error}`);
  return result.doc;
}

const SAMPLE: CanvasDoc = {
  nodes: [
    { id: 'node-1', title: 'Idea', x: 32, y: 32 },
    { id: 'node-2', title: 'Plan', x: 232, y: 32 },
  ],
  edges: [{ id: 'edge-1', from: 'node-1', to: 'node-2', label: 'leads to' }],
};

describe('parseCanvas', () => {
  it('parses the empty starter', () => {
    expect(expectDoc('{"nodes":[],"edges":[]}\n')).toEqual({ nodes: [], edges: [] });
  });

  it('parses a full canvas and defaults a missing label to empty text', () => {
    const text = JSON.stringify({
      nodes: SAMPLE.nodes,
      edges: [{ id: 'edge-1', from: 'node-1', to: 'node-2' }],
    });
    expect(expectDoc(text)).toEqual({
      nodes: SAMPLE.nodes,
      edges: [{ id: 'edge-1', from: 'node-1', to: 'node-2', label: '' }],
    });
    expect(expectDoc(serializeCanvas(SAMPLE))).toEqual(SAMPLE);
  });

  it('refuses invalid JSON and wrong top-level shapes', () => {
    for (const text of ['', 'not json', '{"nodes":'] ) {
      const result = parseCanvas(text);
      expect(result.ok).toBe(false);
    }
    const cases = ['[]', '"x"', 'null', '{"nodes":[]}', '{"edges":[],"nodes":[] ,"extra":1}'];
    for (const text of cases) {
      expect(parseCanvas(text).ok, text).toBe(false);
    }
  });

  it('refuses nodes with unknown fields, wrong types, or duplicate ids', () => {
    const badNodes: unknown[] = [
      [{ id: 'a', title: 'A', x: 0, y: 0, color: 'red' }],
      [{ id: '', title: 'A', x: 0, y: 0 }],
      [{ id: 'a', title: 5, x: 0, y: 0 }],
      [{ id: 'a', title: 'A', x: '1', y: 0 }],
      [{ id: 'a', title: 'A', x: 0, y: null }],
      [{ id: 'a', title: 'A', x: -1, y: 0 }],
      [{ id: 'a', title: 'A', x: 0, y: -5 }],
      ['not an object'],
      [
        { id: 'a', title: 'A', x: 0, y: 0 },
        { id: 'a', title: 'B', x: 10, y: 10 },
      ],
    ];
    for (const nodes of badNodes) {
      const text = JSON.stringify({ nodes, edges: [] });
      expect(parseCanvas(text).ok, text).toBe(false);
    }
  });

  it('refuses links that are malformed, dangling, self-referencing, or repeated', () => {
    const nodes = [
      { id: 'a', title: 'A', x: 0, y: 0 },
      { id: 'b', title: 'B', x: 10, y: 10 },
    ];
    const badEdges: unknown[] = [
      [{ id: 'e', from: 'a', to: 'b', label: 'x', style: 'dashed' }],
      [{ id: '', from: 'a', to: 'b', label: '' }],
      [{ id: 'e', from: 'a', to: 5, label: '' }],
      [{ id: 'e', from: 'a', to: 'b', label: 3 }],
      [{ id: 'e', from: 'a', to: 'missing', label: '' }],
      [{ id: 'e', from: 'a', to: 'a', label: '' }],
      [
        { id: 'e', from: 'a', to: 'b', label: '' },
        { id: 'e', from: 'b', to: 'a', label: '' },
      ],
      ['nope'],
    ];
    for (const edges of badEdges) {
      const text = JSON.stringify({ nodes, edges });
      expect(parseCanvas(text).ok, text).toBe(false);
    }
  });
});

describe('serializeCanvas', () => {
  it('writes pretty JSON with only the documented fields and a final newline', () => {
    const text = serializeCanvas(SAMPLE);
    expect(text.endsWith('\n')).toBe(true);
    expect(text).toContain('\n  "nodes": [');
    const raw = JSON.parse(text) as { nodes: Array<Record<string, unknown>>; edges: Array<Record<string, unknown>> };
    expect(Object.keys(raw.nodes[0])).toEqual(['id', 'title', 'x', 'y']);
    expect(Object.keys(raw.edges[0])).toEqual(['id', 'from', 'to', 'label']);
    expect(raw).toEqual(SAMPLE);
  });
});

describe('canvas model helpers', () => {
  it('adds nodes at grid positions with sequential ids', () => {
    const empty: CanvasDoc = { nodes: [], edges: [] };
    expect(nextCanvasNodePosition(empty)).toEqual({ x: 32, y: 32 });
    const one = addCanvasNode(empty, '  Idea  ');
    expect(one.nodes).toEqual([{ id: 'node-1', title: 'Idea', x: 32, y: 32 }]);
    const two = addCanvasNode(one, 'Plan');
    expect(two.nodes[1]).toEqual({
      id: 'node-2',
      title: 'Plan',
      x: 32 + CANVAS_NODE_WIDTH + 40,
      y: 32,
    });
    expect(empty.nodes).toEqual([]);
  });

  it('does not add a node with a blank title', () => {
    const doc: CanvasDoc = { nodes: [], edges: [] };
    expect(addCanvasNode(doc, '   ')).toBe(doc);
    expect(addCanvasNode(doc, '')).toBe(doc);
  });

  it('fills id gaps and moves to the next row after four nodes', () => {
    const doc: CanvasDoc = {
      nodes: [
        { id: 'node-1', title: 'A', x: 0, y: 0 },
        { id: 'node-3', title: 'C', x: 0, y: 0 },
        { id: 'node-4', title: 'D', x: 0, y: 0 },
        { id: 'node-5', title: 'E', x: 0, y: 0 },
      ],
      edges: [],
    };
    const next = addCanvasNode(doc, 'F');
    expect(next.nodes[4].id).toBe('node-2');
    expect(next.nodes[4].y).toBe(32 + CANVAS_NODE_HEIGHT + 44);
    expect(next.nodes[4].x).toBe(32);
  });

  it('renames and moves nodes immutably, clamping positions', () => {
    const renamed = renameCanvasNode(SAMPLE, 'node-2', 'Plan B');
    expect(renamed.nodes[1].title).toBe('Plan B');
    expect(renamed.nodes[0].title).toBe('Idea');
    expect(SAMPLE.nodes[1].title).toBe('Plan');

    const moved = moveCanvasNode(SAMPLE, 'node-1', 120.4, -9.7);
    expect(moved.nodes[0]).toMatchObject({ x: 120, y: 0 });
    expect(moved.nodes[1]).toEqual(SAMPLE.nodes[1]);
    expect(SAMPLE.nodes[0]).toMatchObject({ x: 32, y: 32 });
    expect(moveCanvasNode(SAMPLE, 'missing', 10, 10)).toEqual(SAMPLE);
  });

  it('removes a node together with its links', () => {
    const doc: CanvasDoc = {
      nodes: [
        { id: 'a', title: 'A', x: 0, y: 0 },
        { id: 'b', title: 'B', x: 0, y: 0 },
        { id: 'c', title: 'C', x: 0, y: 0 },
      ],
      edges: [
        { id: 'e1', from: 'a', to: 'b', label: '' },
        { id: 'e2', from: 'c', to: 'b', label: '' },
        { id: 'e3', from: 'a', to: 'c', label: '' },
      ],
    };
    const withoutB = removeCanvasNode(doc, 'b');
    expect(withoutB.nodes.map((n) => n.id)).toEqual(['a', 'c']);
    expect(withoutB.edges.map((e) => e.id)).toEqual(['e3']);
    expect(doc.nodes).toHaveLength(3);
  });

  it('explains why a link cannot be added', () => {
    expect(canvasEdgeProblem(SAMPLE, '', 'node-2')).toContain('both ends');
    expect(canvasEdgeProblem(SAMPLE, 'node-1', 'node-1')).toContain('different nodes');
    expect(canvasEdgeProblem(SAMPLE, 'node-1', 'ghost')).toContain('existing nodes');
    expect(canvasEdgeProblem(SAMPLE, 'node-1', 'node-2')).toContain('already exists');
    // The opposite direction is a different link and is allowed.
    expect(canvasEdgeProblem(SAMPLE, 'node-2', 'node-1')).toBeNull();
  });

  it('adds, labels, and removes links; refused pairs leave the document unchanged', () => {
    const empty: CanvasDoc = {
      nodes: [
        { id: 'node-1', title: 'A', x: 0, y: 0 },
        { id: 'node-2', title: 'B', x: 0, y: 0 },
      ],
      edges: [],
    };
    const linked = addCanvasEdge(empty, 'node-1', 'node-2', '  leads to  ');
    expect(linked.edges).toEqual([{ id: 'edge-1', from: 'node-1', to: 'node-2', label: 'leads to' }]);
    expect(addCanvasEdge(linked, 'node-1', 'node-2', 'again')).toBe(linked);
    expect(addCanvasEdge(empty, 'node-1', 'node-1', 'self')).toBe(empty);
    expect(addCanvasEdge(empty, 'node-1', 'ghost', 'x')).toBe(empty);

    const both = addCanvasEdge(linked, 'node-2', 'node-1', 'back');
    expect(both.edges.map((e) => e.id)).toEqual(['edge-1', 'edge-2']);
    expect(both.edges[1]).toEqual({ id: 'edge-2', from: 'node-2', to: 'node-1', label: 'back' });
    expect(expectDoc(serializeCanvas(both)).edges).toEqual(both.edges);

    const relabeled = updateCanvasEdgeLabel(linked, 'edge-1', 'blocks');
    expect(relabeled.edges[0].label).toBe('blocks');
    expect(linked.edges[0].label).toBe('leads to');
    expect(removeCanvasEdge(linked, 'edge-1').edges).toEqual([]);
    expect(empty.edges).toEqual([]);
  });

  it('computes border-to-border link geometry with a label above the midpoint', () => {
    // Horizontal link: both boxes share y, so the line touches the right edge
    // of the source and the left edge of the target.
    expect(canvasEdgeLine(SAMPLE, 'node-1', 'node-2')).toEqual({
      x1: 32 + CANVAS_NODE_WIDTH,
      y1: 32 + CANVAS_NODE_HEIGHT / 2,
      x2: 232,
      y2: 32 + CANVAS_NODE_HEIGHT / 2,
      labelX: (32 + CANVAS_NODE_WIDTH + 232) / 2,
      labelY: 32 + CANVAS_NODE_HEIGHT / 2 - 6,
    });
    const diagonal: CanvasDoc = {
      nodes: [
        { id: 'a', title: 'A', x: 0, y: 0 },
        { id: 'b', title: 'B', x: 200, y: 200 },
      ],
      edges: [],
    };
    const line = canvasEdgeLine(diagonal, 'a', 'b');
    expect(line).not.toBeNull();
    if (line !== null) {
      // The source endpoint lies on the source box border (x = 160 or y = 46).
      expect(line.x1 === CANVAS_NODE_WIDTH || line.y1 === CANVAS_NODE_HEIGHT).toBe(true);
      // The target endpoint lies on the target box border.
      expect(
        line.x2 === 200 || line.x2 === 200 + CANVAS_NODE_WIDTH || line.y2 === 200 || line.y2 === 200 + CANVAS_NODE_HEIGHT,
      ).toBe(true);
      expect(line.labelY).toBe((line.y1 + line.y2) / 2 - 6);
    }
    const stacked: CanvasDoc = {
      nodes: [
        { id: 'a', title: 'A', x: 10, y: 10 },
        { id: 'b', title: 'B', x: 10, y: 210 },
      ],
      edges: [],
    };
    const vertical = canvasEdgeLine(stacked, 'a', 'b');
    expect(vertical).toEqual({
      x1: 10 + CANVAS_NODE_WIDTH / 2,
      y1: 10 + CANVAS_NODE_HEIGHT,
      x2: 10 + CANVAS_NODE_WIDTH / 2,
      y2: 210,
      labelX: 10 + CANVAS_NODE_WIDTH / 2,
      labelY: (10 + CANVAS_NODE_HEIGHT + 210) / 2 - 6,
    });
    const overlapping: CanvasDoc = {
      nodes: [
        { id: 'a', title: 'A', x: 0, y: 0 },
        { id: 'b', title: 'B', x: 0, y: 0 },
      ],
      edges: [],
    };
    expect(canvasEdgeLine(overlapping, 'a', 'b')).toEqual({
      x1: CANVAS_NODE_WIDTH / 2,
      y1: CANVAS_NODE_HEIGHT / 2,
      x2: CANVAS_NODE_WIDTH / 2,
      y2: CANVAS_NODE_HEIGHT / 2,
      labelX: CANVAS_NODE_WIDTH / 2,
      labelY: CANVAS_NODE_HEIGHT / 2 - 8,
    });
    expect(canvasEdgeLine(SAMPLE, 'node-1', 'ghost')).toBeNull();
    expect(canvasEdgeLine(SAMPLE, 'ghost', 'node-1')).toBeNull();
  });

  it('gives display titles with fallbacks', () => {
    const doc: CanvasDoc = {
      nodes: [
        { id: 'a', title: 'Alpha', x: 0, y: 0 },
        { id: 'b', title: '   ', x: 0, y: 0 },
      ],
      edges: [],
    };
    expect(canvasNodeTitle(doc, 'a')).toBe('Alpha');
    expect(canvasNodeTitle(doc, 'b')).toBe('Untitled');
    expect(canvasNodeTitle(doc, 'missing')).toBe('missing');
  });

  it('adds nodes at preferred points without overlapping and duplicates near the source', () => {
    const empty: CanvasDoc = { nodes: [], edges: [] };
    const first = addCanvasNodeAt(empty, '  Idea  ', 100.4, 80.6);
    expect(first.nodes).toEqual([{ id: 'node-1', title: 'Idea', x: 100, y: 81 }]);
    const second = addCanvasNodeAt(first, 'Next', 100, 80);
    expect(second.nodes[1].x).toBe(100 + CANVAS_NODE_WIDTH + 16);
    expect(second.nodes[1].y).toBe(80);
    expect(freeCanvasOrigin(first, 100, 81)).toEqual({
      x: 100 + CANVAS_NODE_WIDTH + 16,
      y: 81,
    });
    // A free origin occupied at (0, 0) moves to the next grid-aligned column.
    const atOrigin = addCanvasNodeAt(empty, 'Origin', 0, 0);
    expect(freeCanvasOrigin(atOrigin, 0, 0)).toEqual({ x: 176, y: 0 });
    // On a snapped preferred point, a bumped origin stays on the 16 px grid.
    const snapped = freeCanvasOrigin(first, 96, 96);
    expect(snapped.x % 16).toBe(0);
    expect(snapped.y % 16).toBe(0);
    expect(freeCanvasOrigin(first, 400, 81)).toEqual({ x: 400, y: 81 });
    expect(addCanvasNodeAt(empty, '   ', 0, 0)).toBe(empty);
    expect(addCanvasNodeAt(first, 'Far', -50, -20).nodes[1]).toMatchObject({ x: 0, y: 0 });

    const duplicated = duplicateCanvasNode(SAMPLE, 'node-1');
    expect(duplicated.nodes).toHaveLength(3);
    expect(duplicated.nodes[2]).toEqual({
      id: 'node-3',
      title: 'Idea',
      x: 32 + 32,
      y: 32 + 32,
    });
    expect(duplicateCanvasNode(SAMPLE, 'ghost')).toBe(SAMPLE);
  });
});

describe('canvas viewport helpers', () => {
  it('computes node bounds and handles an empty canvas', () => {
    expect(canvasBounds({ nodes: [], edges: [] })).toEqual({
      minX: 0,
      minY: 0,
      maxX: 0,
      maxY: 0,
      width: 0,
      height: 0,
    });
    expect(canvasBounds(SAMPLE)).toEqual({
      minX: 32,
      minY: 32,
      maxX: 232 + CANVAS_NODE_WIDTH,
      maxY: 32 + CANVAS_NODE_HEIGHT,
      width: 200 + CANVAS_NODE_WIDTH,
      height: CANVAS_NODE_HEIGHT,
    });
  });

  it('clamps zoom and keeps a point fixed while zooming', () => {
    expect(clampZoom(0.1)).toBe(CANVAS_MIN_ZOOM);
    expect(clampZoom(99)).toBe(CANVAS_MAX_ZOOM);
    expect(clampZoom(1.5)).toBe(1.5);
    expect(clampZoom(Number.NaN)).toBe(1);
    const zoomed = zoomCanvasView({ zoom: 1, panX: 0, panY: 0 }, 2, 100, 50);
    expect(zoomed).toEqual({ zoom: 2, panX: -100, panY: -50 });
    expect(screenToCanvasPoint(zoomed, 100, 50)).toEqual({ x: 100, y: 50 });
    expect(zoomCanvasView({ zoom: 1, panX: 10, panY: 20 }, 99, 0, 0)).toEqual({
      zoom: CANVAS_MAX_ZOOM,
      panX: 25,
      panY: 50,
    });
  });

  it('converts between screen and canvas coordinates', () => {
    const view = { zoom: 2, panX: 30, panY: -10 };
    expect(screenToCanvasPoint(view, 130, 90)).toEqual({ x: 50, y: 50 });
    expect(canvasToScreenPoint(view, 50, 50)).toEqual({ x: 130, y: 90 });
  });

  it('fits nodes into a viewport, centers them, and caps zoom-in', () => {
    expect(fitCanvasView({ nodes: [], edges: [] }, 800, 600)).toEqual({
      zoom: 1,
      panX: 0,
      panY: 0,
    });
    const two = fitCanvasView(SAMPLE, 800, 500);
    expect(two.zoom).toBeGreaterThan(0);
    expect(two.zoom).toBeLessThanOrEqual(CANVAS_MAX_FIT_ZOOM);
    const bounds = canvasBounds(SAMPLE);
    const screenMin = canvasToScreenPoint(two, bounds.minX, bounds.minY);
    const screenMax = canvasToScreenPoint(two, bounds.maxX, bounds.maxY);
    expect((screenMin.x + screenMax.x) / 2).toBeCloseTo(400, 6);
    expect((screenMin.y + screenMax.y) / 2).toBeCloseTo(250, 6);
    expect(screenMin.x).toBeGreaterThanOrEqual(64);
    expect(screenMax.x).toBeLessThanOrEqual(800 - 64);
    const single = fitCanvasView({ nodes: [SAMPLE.nodes[0]], edges: [] }, 1000, 700);
    expect(single.zoom).toBe(CANVAS_MAX_FIT_ZOOM);
    const tiny = fitCanvasView(
      {
        nodes: [
          { id: 'a', title: 'A', x: 0, y: 0 },
          { id: 'b', title: 'B', x: 5000, y: 0 },
        ],
        edges: [],
      },
      400,
      300,
    );
    expect(tiny.zoom).toBe(CANVAS_MIN_ZOOM);
  });

  it('snaps coordinates and pans to a world center', () => {
    expect(snapToGrid(0)).toBe(0);
    expect(snapToGrid(7)).toBe(0);
    expect(snapToGrid(8)).toBe(16);
    expect(snapToGrid(23.9)).toBe(16);
    expect(snapToGrid(24.1)).toBe(32);
    expect(snapToGrid(-7)).toBe(0);
    expect(snapToGrid(25, 10)).toBe(30);
    expect(snapToGrid(Number.NaN)).toBe(0);
    expect(snapToGrid(10, 0)).toBe(0);
    const view = { zoom: 2, panX: 0, panY: 0 };
    const centred = panToCanvasCenter(view, 100, 50, 400, 300);
    expect(centred).toEqual({ zoom: 2, panX: 0, panY: 50 });
    expect(screenToCanvasPoint(centred, 200, 150)).toEqual({ x: 100, y: 50 });
  });

  it('projects canvas bounds into a minimap box', () => {
    expect(minimapTransform(canvasBounds({ nodes: [], edges: [] }), 100, 60)).toEqual({
      scale: 1,
      offsetX: 6,
      offsetY: 6,
    });
    const bounds = canvasBounds(SAMPLE);
    const transform = minimapTransform(bounds, 120, 80, 6);
    const left = transform.offsetX + bounds.minX * transform.scale;
    const top = transform.offsetY + bounds.minY * transform.scale;
    const right = transform.offsetX + bounds.maxX * transform.scale;
    const bottom = transform.offsetY + bounds.maxY * transform.scale;
    expect(left).toBeGreaterThanOrEqual(6 - 1e-9);
    expect(top).toBeGreaterThanOrEqual(6 - 1e-9);
    expect(right).toBeLessThanOrEqual(120 - 6 + 1e-9);
    expect(bottom).toBeLessThanOrEqual(80 - 6 + 1e-9);
    expect((left + right) / 2).toBeCloseTo(60, 6);
    expect((top + bottom) / 2).toBeCloseTo(40, 6);
  });
});
