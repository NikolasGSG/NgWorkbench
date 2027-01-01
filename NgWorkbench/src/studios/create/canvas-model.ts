/// Pure canvas model for the Create studio canvas editor (Stage B).
/// The file format is the documented JSON skeleton:
///   { "nodes": [{ "id", "title", "x", "y" }],
///     "edges": [{ "id", "from", "to", "label" }] }
/// Unknown fields, wrong types, duplicate ids, links to missing nodes, and
/// links from a node to itself make the file unreadable by this editor: it
/// refuses such files instead of rewriting them and losing content.
/// No React, no IPC.

/// On-screen size of a node box (used for placement and link endpoints).
export const CANVAS_NODE_WIDTH = 160;
export const CANVAS_NODE_HEIGHT = 46;

/// Viewport constants for pan/zoom/snap (view state, never stored in the file).
export const CANVAS_GRID_SIZE = 16;
export const CANVAS_MIN_ZOOM = 0.4;
export const CANVAS_MAX_ZOOM = 2.5;
export const CANVAS_MAX_FIT_ZOOM = 1.25;
export const CANVAS_DUPLICATE_OFFSET = 32;

export interface CanvasNode {
  id: string;
  title: string;
  x: number;
  y: number;
}

export interface CanvasEdge {
  id: string;
  from: string;
  to: string;
  label: string;
}

export interface CanvasDoc {
  nodes: CanvasNode[];
  edges: CanvasEdge[];
}

export type CanvasParseResult =
  | { ok: true; doc: CanvasDoc }
  | { ok: false; error: string };

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function unknownField(obj: Record<string, unknown>, allowed: string[], what: string): string | null {
  for (const key of Object.keys(obj)) {
    if (!allowed.includes(key)) {
      return `${what} has an unsupported field “${key}”.`;
    }
  }
  return null;
}

export function parseCanvas(text: string): CanvasParseResult {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return { ok: false, error: 'The file is not valid JSON.' };
  }
  if (!isRecord(raw)) {
    return { ok: false, error: 'The canvas must be a JSON object with "nodes" and "edges".' };
  }
  const topLevel = unknownField(raw, ['nodes', 'edges'], 'The canvas');
  if (topLevel !== null) return { ok: false, error: topLevel };
  if (!Array.isArray(raw.nodes) || !Array.isArray(raw.edges)) {
    return { ok: false, error: 'The canvas needs "nodes" and "edges" arrays.' };
  }

  const nodes: CanvasNode[] = [];
  const nodeIds = new Set<string>();
  for (let i = 0; i < raw.nodes.length; i++) {
    const item: unknown = raw.nodes[i];
    const what = `Node ${i + 1}`;
    if (!isRecord(item)) return { ok: false, error: `${what} is not an object.` };
    const fieldError = unknownField(item, ['id', 'title', 'x', 'y'], what);
    if (fieldError !== null) return { ok: false, error: fieldError };
    const { id, title, x, y } = item;
    if (typeof id !== 'string' || id === '') {
      return { ok: false, error: `${what} needs a non-empty text "id".` };
    }
    if (typeof title !== 'string') {
      return { ok: false, error: `${what} needs a text "title".` };
    }
    if (
      typeof x !== 'number' ||
      !Number.isFinite(x) ||
      typeof y !== 'number' ||
      !Number.isFinite(y)
    ) {
      return { ok: false, error: `${what} needs number "x" and "y" positions.` };
    }
    if (x < 0 || y < 0) {
      return { ok: false, error: `${what} has a negative position; x and y must be zero or more.` };
    }
    if (nodeIds.has(id)) {
      return { ok: false, error: `${what} repeats the id “${id}”.` };
    }
    nodeIds.add(id);
    nodes.push({ id, title, x, y });
  }

  const edges: CanvasEdge[] = [];
  const edgeIds = new Set<string>();
  for (let i = 0; i < raw.edges.length; i++) {
    const item: unknown = raw.edges[i];
    const what = `Link ${i + 1}`;
    if (!isRecord(item)) return { ok: false, error: `${what} is not an object.` };
    const fieldError = unknownField(item, ['id', 'from', 'to', 'label'], what);
    if (fieldError !== null) return { ok: false, error: fieldError };
    const { id, from, to } = item;
    const label: unknown = item.label === undefined ? '' : item.label;
    if (typeof id !== 'string' || id === '') {
      return { ok: false, error: `${what} needs a non-empty text "id".` };
    }
    if (typeof from !== 'string' || typeof to !== 'string') {
      return { ok: false, error: `${what} needs text "from" and "to" ids.` };
    }
    if (typeof label !== 'string') {
      return { ok: false, error: `${what} needs a text "label".` };
    }
    if (!nodeIds.has(from) || !nodeIds.has(to)) {
      return { ok: false, error: `${what} points to a node that does not exist.` };
    }
    if (from === to) {
      return { ok: false, error: `${what} links a node to itself.` };
    }
    if (edgeIds.has(id)) {
      return { ok: false, error: `${what} repeats the id “${id}”.` };
    }
    edgeIds.add(id);
    edges.push({ id, from, to, label });
  }
  return { ok: true, doc: { nodes, edges } };
}

/// Serialize a canvas as pretty-printed JSON with a final newline. Only the
/// documented fields are written (id, title, x, y for nodes; id, from, to,
/// label for links).
export function serializeCanvas(doc: CanvasDoc): string {
  const clean = {
    nodes: doc.nodes.map((n) => ({ id: n.id, title: n.title, x: n.x, y: n.y })),
    edges: doc.edges.map((e) => ({ id: e.id, from: e.from, to: e.to, label: e.label })),
  };
  return `${JSON.stringify(clean, null, 2)}\n`;
}

function nextId(existing: string[], prefix: string): string {
  const taken = new Set(existing);
  let n = 1;
  while (taken.has(`${prefix}-${n}`)) n += 1;
  return `${prefix}-${n}`;
}

/// Position for the next added node: a row of four boxes, then the next row.
export function nextCanvasNodePosition(doc: CanvasDoc): { x: number; y: number } {
  const index = doc.nodes.length;
  return {
    x: 32 + (index % 4) * (CANVAS_NODE_WIDTH + 40),
    y: 32 + Math.floor(index / 4) * (CANVAS_NODE_HEIGHT + 44),
  };
}

/// Add a node with the given title at the next free grid position. A blank
/// title adds nothing (the same document is returned).
export function addCanvasNode(doc: CanvasDoc, title: string): CanvasDoc {
  const clean = title.trim();
  if (clean === '') return doc;
  const { x, y } = nextCanvasNodePosition(doc);
  const id = nextId(
    doc.nodes.map((n) => n.id),
    'node',
  );
  return { ...doc, nodes: [...doc.nodes, { id, title: clean, x, y }] };
}

export interface CanvasPoint {
  x: number;
  y: number;
}

function nodesOverlap(a: CanvasPoint, b: CanvasPoint): boolean {
  const gap = 16;
  return (
    a.x < b.x + CANVAS_NODE_WIDTH + gap &&
    b.x < a.x + CANVAS_NODE_WIDTH + gap &&
    a.y < b.y + CANVAS_NODE_HEIGHT + gap &&
    b.y < a.y + CANVAS_NODE_HEIGHT + gap
  );
}

/// Find a free top-left position near a preferred point: try the point, then
/// step right by 176 px and wrap to a new row after four columns (112 px
/// down). Both steps are multiples of the 16 px snap grid, so a snapped
/// preferred point keeps a snapped result. Positions are rounded and clamped
/// to zero or more.
export function freeCanvasOrigin(doc: CanvasDoc, preferredX: number, preferredY: number): CanvasPoint {
  const baseX = Math.max(0, Math.round(preferredX));
  const baseY = Math.max(0, Math.round(preferredY));
  let x = baseX;
  let y = baseY;
  for (let step = 0; step < 100; step++) {
    if (!doc.nodes.some((node) => nodesOverlap(node, { x, y }))) return { x, y };
    x += CANVAS_NODE_WIDTH + CANVAS_GRID_SIZE;
    if ((step + 1) % 4 === 0) {
      x = baseX;
      y += CANVAS_NODE_HEIGHT + 24;
    }
  }
  return { x, y };
}

/// Add a node at (or as near as possible to) a preferred point, avoiding
/// overlap with existing nodes. A blank title adds nothing.
export function addCanvasNodeAt(
  doc: CanvasDoc,
  title: string,
  preferredX: number,
  preferredY: number,
): CanvasDoc {
  const clean = title.trim();
  if (clean === '') return doc;
  const { x, y } = freeCanvasOrigin(doc, preferredX, preferredY);
  const id = nextId(
    doc.nodes.map((n) => n.id),
    'node',
  );
  return { ...doc, nodes: [...doc.nodes, { id, title: clean, x, y }] };
}

/// Duplicate a node near itself (offset down/right by 32 px), with a fresh
/// id and the same title. Links are not copied. A missing id returns the
/// same document.
export function duplicateCanvasNode(doc: CanvasDoc, id: string): CanvasDoc {
  const source = doc.nodes.find((n) => n.id === id);
  if (!source) return doc;
  const newId = nextId(
    doc.nodes.map((n) => n.id),
    'node',
  );
  return {
    ...doc,
    nodes: [
      ...doc.nodes,
      {
        ...source,
        id: newId,
        x: source.x + CANVAS_DUPLICATE_OFFSET,
        y: source.y + CANVAS_DUPLICATE_OFFSET,
      },
    ],
  };
}

export function renameCanvasNode(doc: CanvasDoc, id: string, title: string): CanvasDoc {
  return {
    ...doc,
    nodes: doc.nodes.map((n) => (n.id === id ? { ...n, title } : n)),
  };
}

/// Move a node; positions are rounded and clamped to zero or more.
export function moveCanvasNode(doc: CanvasDoc, id: string, x: number, y: number): CanvasDoc {
  const nx = Math.max(0, Math.round(x));
  const ny = Math.max(0, Math.round(y));
  return {
    ...doc,
    nodes: doc.nodes.map((n) => (n.id === id ? { ...n, x: nx, y: ny } : n)),
  };
}

/// Remove a node together with every link that touches it.
export function removeCanvasNode(doc: CanvasDoc, id: string): CanvasDoc {
  return {
    nodes: doc.nodes.filter((n) => n.id !== id),
    edges: doc.edges.filter((e) => e.from !== id && e.to !== id),
  };
}

/// Why a link between `from` and `to` cannot be added, or null when it can.
export function canvasEdgeProblem(doc: CanvasDoc, from: string, to: string): string | null {
  if (from === '' || to === '') return 'Pick both ends of the link.';
  if (from === to) return 'A link needs two different nodes.';
  const ids = new Set(doc.nodes.map((n) => n.id));
  if (!ids.has(from) || !ids.has(to)) return 'Pick two existing nodes.';
  const exists = doc.edges.some((e) => e.from === from && e.to === to);
  if (exists) return 'This link already exists.';
  return null;
}

/// Add a link between two nodes; returns the same document when the pair is
/// not allowed (see `canvasEdgeProblem`).
export function addCanvasEdge(doc: CanvasDoc, from: string, to: string, label: string): CanvasDoc {
  if (canvasEdgeProblem(doc, from, to) !== null) return doc;
  const id = nextId(
    doc.edges.map((e) => e.id),
    'edge',
  );
  return { ...doc, edges: [...doc.edges, { id, from, to, label: label.trim() }] };
}

export function removeCanvasEdge(doc: CanvasDoc, id: string): CanvasDoc {
  return { ...doc, edges: doc.edges.filter((e) => e.id !== id) };
}

export function updateCanvasEdgeLabel(doc: CanvasDoc, id: string, label: string): CanvasDoc {
  return {
    ...doc,
    edges: doc.edges.map((e) => (e.id === id ? { ...e, label } : e)),
  };
}

export interface CanvasEdgeLine {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  labelX: number;
  labelY: number;
}

/// Screen geometry of a link between two node borders: the line starts on
/// the source box edge, ends on the target box edge, and its label sits just
/// above the midpoint. Null when either node is missing.
export function canvasEdgeLine(
  doc: CanvasDoc,
  fromId: string,
  toId: string,
): CanvasEdgeLine | null {
  const a = doc.nodes.find((n) => n.id === fromId);
  const b = doc.nodes.find((n) => n.id === toId);
  if (!a || !b) return null;
  const acx = a.x + CANVAS_NODE_WIDTH / 2;
  const acy = a.y + CANVAS_NODE_HEIGHT / 2;
  const bcx = b.x + CANVAS_NODE_WIDTH / 2;
  const bcy = b.y + CANVAS_NODE_HEIGHT / 2;
  const dx = bcx - acx;
  const dy = bcy - acy;
  const halfW = CANVAS_NODE_WIDTH / 2;
  const halfH = CANVAS_NODE_HEIGHT / 2;
  const denom = Math.max(Math.abs(dx) / halfW, Math.abs(dy) / halfH);
  if (denom === 0) {
    return { x1: acx, y1: acy, x2: bcx, y2: bcy, labelX: acx, labelY: acy - 8 };
  }
  const t = 1 / denom;
  const x1 = acx + dx * t;
  const y1 = acy + dy * t;
  const x2 = bcx - dx * t;
  const y2 = bcy - dy * t;
  return {
    x1,
    y1,
    x2,
    y2,
    labelX: (x1 + x2) / 2,
    labelY: (y1 + y2) / 2 - 6,
  };
}

// ---------------------------------------------------------------------------
// Viewport math (pan/zoom/fit/minimap; never written to the canvas file)
// ---------------------------------------------------------------------------

export interface CanvasView {
  zoom: number;
  panX: number;
  panY: number;
}

export interface CanvasBounds {
  minX: number;
  minY: number;
  maxX: number;
  maxY: number;
  width: number;
  height: number;
}

export function canvasBounds(doc: CanvasDoc): CanvasBounds {
  if (doc.nodes.length === 0) {
    return { minX: 0, minY: 0, maxX: 0, maxY: 0, width: 0, height: 0 };
  }
  let minX = Number.POSITIVE_INFINITY;
  let minY = Number.POSITIVE_INFINITY;
  let maxX = Number.NEGATIVE_INFINITY;
  let maxY = Number.NEGATIVE_INFINITY;
  for (const node of doc.nodes) {
    minX = Math.min(minX, node.x);
    minY = Math.min(minY, node.y);
    maxX = Math.max(maxX, node.x + CANVAS_NODE_WIDTH);
    maxY = Math.max(maxY, node.y + CANVAS_NODE_HEIGHT);
  }
  return { minX, minY, maxX, maxY, width: maxX - minX, height: maxY - minY };
}

export function clampZoom(zoom: number): number {
  if (!Number.isFinite(zoom)) return 1;
  return Math.max(CANVAS_MIN_ZOOM, Math.min(CANVAS_MAX_ZOOM, zoom));
}

/// Change zoom while keeping the world point under (centerX, centerY) fixed
/// on screen. `centerX`/`centerY` are viewport coordinates (from its top-left).
export function zoomCanvasView(
  view: CanvasView,
  nextZoom: number,
  centerX: number,
  centerY: number,
): CanvasView {
  const zoom = clampZoom(nextZoom);
  const worldX = (centerX - view.panX) / view.zoom;
  const worldY = (centerY - view.panY) / view.zoom;
  return {
    zoom,
    panX: centerX - worldX * zoom,
    panY: centerY - worldY * zoom,
  };
}

/// Fit all nodes in the viewport with padding, centering the content. The
/// zoom is capped at 1.25 so a single node does not fill the whole screen.
export function fitCanvasView(
  doc: CanvasDoc,
  viewportWidth: number,
  viewportHeight: number,
  padding: number = 64,
): CanvasView {
  const width = Math.max(1, viewportWidth);
  const height = Math.max(1, viewportHeight);
  if (doc.nodes.length === 0) return { zoom: 1, panX: 0, panY: 0 };
  const bounds = canvasBounds(doc);
  const usableW = Math.max(1, width - padding * 2);
  const usableH = Math.max(1, height - padding * 2);
  const fit = Math.min(usableW / bounds.width, usableH / bounds.height);
  const zoom = Math.max(CANVAS_MIN_ZOOM, Math.min(CANVAS_MAX_FIT_ZOOM, fit));
  return {
    zoom,
    panX: (width - bounds.width * zoom) / 2 - bounds.minX * zoom,
    panY: (height - bounds.height * zoom) / 2 - bounds.minY * zoom,
  };
}

export function screenToCanvasPoint(view: CanvasView, screenX: number, screenY: number): CanvasPoint {
  return {
    x: (screenX - view.panX) / view.zoom,
    y: (screenY - view.panY) / view.zoom,
  };
}

export function canvasToScreenPoint(view: CanvasView, worldX: number, worldY: number): CanvasPoint {
  return {
    x: worldX * view.zoom + view.panX,
    y: worldY * view.zoom + view.panY,
  };
}

/// Snap one coordinate to the nearest grid line (16 px by default).
export function snapToGrid(value: number, grid: number = CANVAS_GRID_SIZE): number {
  if (!Number.isFinite(value) || !Number.isFinite(grid) || grid <= 0) return 0;
  const snapped = Math.round(value / grid) * grid;
  return Object.is(snapped, -0) ? 0 : snapped;
}

/// Move the view so a world point sits at the viewport centre (used by
/// minimap clicks and centring on a node).
export function panToCanvasCenter(
  view: CanvasView,
  worldX: number,
  worldY: number,
  viewportWidth: number,
  viewportHeight: number,
): CanvasView {
  return {
    zoom: view.zoom,
    panX: viewportWidth / 2 - worldX * view.zoom,
    panY: viewportHeight / 2 - worldY * view.zoom,
  };
}

export interface MinimapTransform {
  scale: number;
  offsetX: number;
  offsetY: number;
}

/// Projection from canvas world coordinates into a minimap box, preserving
/// aspect ratio and centering the canvas bounds inside the minimap padding.
export function minimapTransform(
  bounds: CanvasBounds,
  width: number,
  height: number,
  padding: number = 6,
): MinimapTransform {
  const boxW = Math.max(1, width);
  const boxH = Math.max(1, height);
  if (bounds.width <= 0 || bounds.height <= 0) {
    return { scale: 1, offsetX: padding, offsetY: padding };
  }
  const usableW = Math.max(1, boxW - padding * 2);
  const usableH = Math.max(1, boxH - padding * 2);
  const scale = Math.min(usableW / bounds.width, usableH / bounds.height);
  return {
    scale,
    offsetX: padding + (usableW - bounds.width * scale) / 2 - bounds.minX * scale,
    offsetY: padding + (usableH - bounds.height * scale) / 2 - bounds.minY * scale,
  };
}

/// Display title for a node: its title, "Untitled" when blank, or the id
/// itself when the node is missing.
export function canvasNodeTitle(doc: CanvasDoc, id: string): string {
  const node = doc.nodes.find((n) => n.id === id);
  if (!node) return id;
  return node.title.trim() === '' ? 'Untitled' : node.title;
}
