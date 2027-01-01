import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
} from 'react';
import { EditorProblem } from './EditorProblem';
import { EmptyState } from './EmptyState';
import type { EditorStatus } from './editor-status';
import type { EditorJumpRequest } from './editor-search-location';
import {
  CANVAS_GRID_SIZE,
  CANVAS_NODE_HEIGHT,
  CANVAS_NODE_WIDTH,
  addCanvasEdge,
  addCanvasNodeAt,
  canvasBounds,
  canvasEdgeLine,
  canvasEdgeProblem,
  canvasNodeTitle,
  duplicateCanvasNode,
  fitCanvasView,
  minimapTransform,
  moveCanvasNode,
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
  type CanvasBounds,
  type CanvasDoc,
  type CanvasNode,
  type CanvasView,
} from './canvas-model';
import {
  canRedoHistory,
  canUndoHistory,
  commitHistoryChange,
  createHistory,
  previewHistory,
  pushHistory,
  redoHistory,
  undoHistory,
  type History,
} from './editor-history';

interface CanvasEditorProps {
  initialText: string;
  onChange: (text: string) => void;
  onStatusChange?: (status: EditorStatus) => void;
  /// One-shot search jump from Create search (E9).
  jumpRequest?: EditorJumpRequest | null;
  snapDefault?: boolean;
  readOnly?: boolean;
}

interface CanvasInitialState {
  history: History<CanvasDoc>;
  problem: string | null;
}

interface NodeDragState {
  id: string;
  pointerId: number;
  startX: number;
  startY: number;
  originX: number;
  originY: number;
  before: CanvasDoc;
}

interface PanDragState {
  pointerId: number;
  startX: number;
  startY: number;
  originX: number;
  originY: number;
}

interface ConnectState {
  fromId: string;
  pointerId: number;
  x2: number;
  y2: number;
  hoverId: string | null;
}

const MINIMAP_WIDTH = 160;
const MINIMAP_HEIGHT = 100;

function readCanvas(text: string): CanvasInitialState {
  const parsed = parseCanvas(text);
  if (!parsed.ok) {
    return { history: createHistory({ nodes: [], edges: [] }), problem: parsed.error };
  }
  return { history: createHistory(parsed.doc), problem: null };
}

/// Canvas studio: zoomable/pannable workspace with a dot grid, minimap,
/// snap-to-grid, border-to-border labelled arrows, drag-to-connect handles,
/// precise node inspector, keyboard nudging, and coalesced undo/redo. The
/// saved file is still exactly `{ nodes, edges }` JSON; view state is never
/// written to disk.
export function CanvasEditor({
  initialText,
  onChange,
  onStatusChange,
  snapDefault = true,
  readOnly = false,
  jumpRequest = null,
}: CanvasEditorProps) {
  const [initial] = useState<CanvasInitialState>(() => readCanvas(initialText));
  const [history, setHistory] = useState<History<CanvasDoc>>(() => initial.history);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [focusedEdgeId, setFocusedEdgeId] = useState<string | null>(null);
  const [newNodeTitle, setNewNodeTitle] = useState('');
  const [nodeError, setNodeError] = useState<string | null>(null);
  const [edgeFrom, setEdgeFrom] = useState('');
  const [edgeTo, setEdgeTo] = useState('');
  const [edgeLabel, setEdgeLabel] = useState('');
  const [status, setStatus] = useState<string | null>(null);
  const [view, setView] = useState<CanvasView>({ zoom: 1, panX: 0, panY: 0 });
  const [snapEnabled, setSnapEnabled] = useState(snapDefault);
  const [viewportSize, setViewportSize] = useState({ width: 800, height: 540 });
  const [draggingNodeId, setDraggingNodeId] = useState<string | null>(null);
  const [panning, setPanning] = useState(false);
  const [connect, setConnect] = useState<ConnectState | null>(null);

  const problem = initial.problem;
  const doc = history.present;

  // Search jump (E9): select and centre a node, or highlight and centre an edge.
  useEffect(() => {
    if (jumpRequest === null) return;
    if (lastJumpRef.current === jumpRequest.seq) return;
    const location = jumpRequest.location;
    lastJumpRef.current = jumpRequest.seq;
    if (location.kind === 'node') {
      const node = doc.nodes.find((n) => n.id === location.id);
      if (node === undefined) return;
      setFocusedEdgeId(null);
      setSelectedId(node.id);
      setView((prev) =>
        panToCanvasCenter(
          prev,
          node.x + CANVAS_NODE_WIDTH / 2,
          node.y + CANVAS_NODE_HEIGHT / 2,
          viewportSize.width,
          viewportSize.height,
        ),
      );
    } else if (location.kind === 'edge') {
      const edge = doc.edges.find((e) => e.id === location.id);
      if (edge === undefined) return;
      const from = doc.nodes.find((n) => n.id === edge.from);
      const to = doc.nodes.find((n) => n.id === edge.to);
      if (from === undefined || to === undefined) return;
      setSelectedId(null);
      setFocusedEdgeId(edge.id);
      setView((prev) =>
        panToCanvasCenter(
          prev,
          (from.x + to.x) / 2 + CANVAS_NODE_WIDTH / 2,
          (from.y + to.y) / 2 + CANVAS_NODE_HEIGHT / 2,
          viewportSize.width,
          viewportSize.height,
        ),
      );
    }
    requestAnimationFrame(() => viewportRef.current?.focus());
  }, [jumpRequest, doc, viewportSize.width, viewportSize.height]);
  const arrowMarkerId = `canvas-arrow-${useId().replace(/[^a-zA-Z0-9_-]/g, '')}`;

  const historyRef = useRef(history);
  const viewRef = useRef(view);
  const snapRef = useRef(snapEnabled);
  const viewportRef = useRef<HTMLDivElement | null>(null);
  const dragRef = useRef<NodeDragState | null>(null);
  const panRef = useRef<PanDragState | null>(null);
  const lastJumpRef = useRef(0);
  const connectRef = useRef<ConnectState | null>(null);
  const initialFitRef = useRef(false);

  historyRef.current = history;
  viewRef.current = view;
  snapRef.current = snapEnabled;

  // The Settings "Snap to grid by default" value sets the starting snap state
  // when it loads or changes; the toolbar toggle still controls this session.
  useEffect(() => {
    setSnapEnabled(snapDefault);
  }, [snapDefault]);

  // Measure the viewport and fit existing nodes once on first open.
  useEffect(() => {
    const el = viewportRef.current;
    if (el === null) return;
    const measure = () => {
      const width = Math.max(1, el.clientWidth);
      const height = Math.max(1, el.clientHeight);
      setViewportSize({ width, height });
      if (!initialFitRef.current) {
        initialFitRef.current = true;
        const current = historyRef.current.present;
        if (current.nodes.length > 0) {
          setView((prev) => ({ ...prev, ...fitCanvasView(current, width, height) }));
        }
      }
    };
    measure();
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== 'undefined') {
      observer = new ResizeObserver(measure);
      observer.observe(el);
    }
    window.addEventListener('resize', measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener('resize', measure);
    };
  }, []);

  // Wheel is attached natively with passive: false so panning and zooming
  // can stop the page/WebView from scrolling instead of moving the canvas.
  useEffect(() => {
    const el = viewportRef.current;
    if (el === null) return;
    const handler = (event: WheelEvent) => {
      event.preventDefault();
      const rect = el.getBoundingClientRect();
      if (event.ctrlKey || event.metaKey) {
        const factor = event.deltaY < 0 ? 1.12 : 1 / 1.12;
        setView((prev) =>
          zoomCanvasView(
            prev,
            prev.zoom * factor,
            event.clientX - rect.left,
            event.clientY - rect.top,
          ),
        );
      } else {
        setView((prev) => ({
          ...prev,
          panX: prev.panX - event.deltaX,
          panY: prev.panY - event.deltaY,
        }));
      }
      setStatus(null);
    };
    el.addEventListener('wheel', handler, { passive: false });
    return () => el.removeEventListener('wheel', handler);
  }, []);

  // Drop selection or link-form endpoints that no longer exist after undo,
  // redo, delete, or a reload from disk.
  useEffect(() => {
    if (selectedId !== null && !doc.nodes.some((n) => n.id === selectedId)) {
      setSelectedId(null);
    }
  }, [doc, selectedId]);

  useEffect(() => {
    if (selectedId !== null) setFocusedEdgeId(null);
  }, [selectedId]);

  useEffect(() => {
    if (edgeFrom !== '' && !doc.nodes.some((n) => n.id === edgeFrom)) setEdgeFrom('');
    if (edgeTo !== '' && !doc.nodes.some((n) => n.id === edgeTo)) setEdgeTo('');
  }, [doc, edgeFrom, edgeTo]);

  useEffect(() => {
    if (onStatusChange === undefined) return;
    if (problem !== null) {
      onStatusChange({ position: null, detail: null });
      return;
    }
    onStatusChange({
      position: {
        kind: 'canvas',
        selected: selectedId !== null ? 1 : 0,
        nodes: doc.nodes.length,
        edges: doc.edges.length,
      },
      detail: `Zoom ${Math.round(view.zoom * 100)}%`,
    });
  }, [problem, onStatusChange, selectedId, doc.nodes.length, doc.edges.length, view.zoom]);

  if (problem !== null) {
    return (
      <EditorProblem
        problem={`This file is not a canvas this editor can rewrite safely: ${problem}`}
      >
        Editing is turned off so no content is lost. Open the file with the system default app
        (Containers tab → Open), fix it there, then use Reload from disk. A canvas is JSON with
        “nodes” (id, title, x, y) and “edges” (id, from, to, label); positions are zero or more.
      </EditorProblem>
    );
  }

  const selected = doc.nodes.find((n) => n.id === selectedId) ?? null;
  const edgeProblem = canvasEdgeProblem(doc, edgeFrom, edgeTo);
  const bounds = canvasBounds(doc);
  const worldWidth = Math.max(1600, bounds.maxX + 400);
  const worldHeight = Math.max(1000, bounds.maxY + 400);
  const connectFrom =
    connect === null ? null : (doc.nodes.find((n) => n.id === connect.fromId) ?? null);
  const connectValid =
    connect !== null &&
    connect.hoverId !== null &&
    connect.hoverId !== connect.fromId &&
    canvasEdgeProblem(doc, connect.fromId, connect.hoverId) === null;

  const setHistoryBoth = (next: History<CanvasDoc>) => {
    historyRef.current = next;
    setHistory(next);
  };

  const apply = (next: CanvasDoc, coalesceKey: string | null = null) => {
    if (readOnly) return;
    const previous = historyRef.current;
    if (next === previous.present) return;
    const nextHistory = pushHistory(previous, next, { coalesceKey });
    setHistoryBoth(nextHistory);
    onChange(serializeCanvas(next));
    setStatus(null);
  };

  const preview = (next: CanvasDoc) => {
    if (readOnly) return;
    const previous = historyRef.current;
    if (next === previous.present) return;
    const nextHistory = previewHistory(previous, next);
    setHistoryBoth(nextHistory);
    onChange(serializeCanvas(next));
    setStatus(null);
  };

  const undo = () => {
    if (readOnly) return;
    const current = historyRef.current;
    const next = undoHistory(current);
    if (next === current) return;
    setHistoryBoth(next);
    onChange(serializeCanvas(next.present));
    setStatus(null);
  };

  const redo = () => {
    if (readOnly) return;
    const current = historyRef.current;
    const next = redoHistory(current);
    if (next === current) return;
    setHistoryBoth(next);
    onChange(serializeCanvas(next.present));
    setStatus(null);
  };

  const currentViewportSize = () => {
    const el = viewportRef.current;
    return {
      width: el?.clientWidth ?? viewportSize.width,
      height: el?.clientHeight ?? viewportSize.height,
    };
  };

  const zoomBy = (factor: number) => {
    const size = currentViewportSize();
    setView((prev) =>
      zoomCanvasView(prev, prev.zoom * factor, size.width / 2, size.height / 2),
    );
    setStatus(null);
  };

  const fitView = () => {
    const size = currentViewportSize();
    setView(fitCanvasView(historyRef.current.present, size.width, size.height));
    setStatus(null);
  };

  const submitNode = () => {
    if (readOnly) return;
    const clean = newNodeTitle.trim();
    if (clean === '') {
      setNodeError('Enter a title for the new node.');
      return;
    }
    setNodeError(null);
    const size = currentViewportSize();
    const centre = screenToCanvasPoint(viewRef.current, size.width / 2, size.height / 2);
    let x = centre.x - CANVAS_NODE_WIDTH / 2;
    let y = centre.y - CANVAS_NODE_HEIGHT / 2;
    if (snapRef.current) {
      x = snapToGrid(x);
      y = snapToGrid(y);
    }
    const previous = historyRef.current.present;
    const next = addCanvasNodeAt(previous, clean, x, y);
    if (next === previous) return;
    apply(next);
    const added = next.nodes[next.nodes.length - 1];
    setSelectedId(added.id);
    setNewNodeTitle('');
    setStatus(`Added node “${added.title}”.`);
  };

  const submitEdge = () => {
    if (readOnly) return;
    const previous = historyRef.current.present;
    if (canvasEdgeProblem(previous, edgeFrom, edgeTo) !== null) return;
    const next = addCanvasEdge(previous, edgeFrom, edgeTo, edgeLabel);
    if (next === previous) return;
    apply(next);
    setStatus(
      `Added link ${canvasNodeTitle(next, edgeFrom)} → ${canvasNodeTitle(next, edgeTo)}.`,
    );
    setEdgeFrom('');
    setEdgeTo('');
    setEdgeLabel('');
  };

  const duplicateSelected = () => {
    if (readOnly || selected === null) return;
    const previous = historyRef.current.present;
    let next = duplicateCanvasNode(previous, selected.id);
    if (next === previous) return;
    const added = next.nodes[next.nodes.length - 1];
    if (snapRef.current) {
      next = moveCanvasNode(next, added.id, snapToGrid(added.x), snapToGrid(added.y));
    }
    apply(next);
    setSelectedId(added.id);
    setStatus(`Duplicated “${canvasNodeTitle(previous, selected.id)}”.`);
    requestAnimationFrame(() => viewportRef.current?.focus());
  };

  const deleteSelected = () => {
    if (readOnly || selected === null) return;
    const previous = historyRef.current.present;
    const name = canvasNodeTitle(previous, selected.id);
    const next = removeCanvasNode(previous, selected.id);
    if (next === previous) return;
    apply(next);
    setSelectedId(null);
    setStatus(`Removed “${name}” and its links.`);
    requestAnimationFrame(() => viewportRef.current?.focus());
  };

  // ----- node drag ---------------------------------------------------------

  const onNodePointerDown = (event: ReactPointerEvent<HTMLDivElement>, node: CanvasNode) => {
    if (event.button !== 0) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('[data-canvas-handle]')) return;
    event.preventDefault();
    event.stopPropagation();
    if (readOnly) {
      setSelectedId(node.id);
      setStatus(null);
      return;
    }
    event.currentTarget.setPointerCapture(event.pointerId);
    setSelectedId(node.id);
    setStatus(null);
    dragRef.current = {
      id: node.id,
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: node.x,
      originY: node.y,
      before: historyRef.current.present,
    };
    setDraggingNodeId(node.id);
    viewportRef.current?.focus();
  };

  const onNodePointerMove = (event: ReactPointerEvent<HTMLDivElement>, node: CanvasNode) => {
    const drag = dragRef.current;
    if (drag === null || drag.id !== node.id || drag.pointerId !== event.pointerId) return;
    const zoom = viewRef.current.zoom;
    const dx = (event.clientX - drag.startX) / zoom;
    const dy = (event.clientY - drag.startY) / zoom;
    let x = drag.originX + dx;
    let y = drag.originY + dy;
    if (snapRef.current) {
      x = snapToGrid(x);
      y = snapToGrid(y);
    } else {
      x = Math.round(x);
      y = Math.round(y);
    }
    preview(moveCanvasNode(historyRef.current.present, node.id, x, y));
  };

  const endNodeDrag = (event: ReactPointerEvent<HTMLDivElement>) => {
    const drag = dragRef.current;
    if (drag === null || drag.pointerId !== event.pointerId) return;
    dragRef.current = null;
    setDraggingNodeId(null);
    if (readOnly) return;
    const committed = commitHistoryChange(historyRef.current, drag.before);
    setHistoryBoth(committed);
    onChange(serializeCanvas(committed.present));
    try {
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Pointer capture may already be released by the browser.
    }
  };

  // ----- drag-to-connect handle -------------------------------------------

  const onHandlePointerDown = (
    event: ReactPointerEvent<HTMLButtonElement>,
    node: CanvasNode,
  ) => {
    if (readOnly || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    event.currentTarget.setPointerCapture(event.pointerId);
    const start: ConnectState = {
      fromId: node.id,
      pointerId: event.pointerId,
      x2: node.x + CANVAS_NODE_WIDTH,
      y2: node.y + CANVAS_NODE_HEIGHT / 2,
      hoverId: null,
    };
    connectRef.current = start;
    setConnect(start);
    setSelectedId(node.id);
    setStatus(null);
  };

  const onHandlePointerMove = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const current = connectRef.current;
    if (current === null || current.pointerId !== event.pointerId) return;
    const rect = viewportRef.current?.getBoundingClientRect();
    if (rect === undefined) return;
    const world = screenToCanvasPoint(
      viewRef.current,
      event.clientX - rect.left,
      event.clientY - rect.top,
    );
    const under = document.elementFromPoint(event.clientX, event.clientY) as HTMLElement | null;
    const targetEl = under?.closest('[data-node-id]') as HTMLElement | null;
    const hoverId = targetEl?.dataset.nodeId ?? null;
    const next: ConnectState = { ...current, x2: world.x, y2: world.y, hoverId };
    connectRef.current = next;
    setConnect(next);
  };

  const onHandlePointerUp = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const current = connectRef.current;
    if (current === null || current.pointerId !== event.pointerId) return;
    connectRef.current = null;
    setConnect(null);
    try {
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Pointer capture may already be released by the browser.
    }
    const under = document.elementFromPoint(event.clientX, event.clientY) as HTMLElement | null;
    const targetEl = under?.closest('[data-node-id]') as HTMLElement | null;
    const targetId = targetEl?.dataset.nodeId ?? '';
    if (targetId === '') return;
    const previous = historyRef.current.present;
    const reason = canvasEdgeProblem(previous, current.fromId, targetId);
    if (reason !== null) {
      setStatus(`Link not added: ${reason}`);
      return;
    }
    const next = addCanvasEdge(previous, current.fromId, targetId, '');
    if (next === previous) return;
    apply(next);
    setStatus(
      `Added link ${canvasNodeTitle(next, current.fromId)} → ${canvasNodeTitle(next, targetId)}.`,
    );
    viewportRef.current?.focus();
  };

  const onHandlePointerCancel = (event: ReactPointerEvent<HTMLButtonElement>) => {
    const current = connectRef.current;
    if (current !== null && current.pointerId === event.pointerId) {
      connectRef.current = null;
      setConnect(null);
    }
  };

  // ----- viewport pan, zoom, and minimap ----------------------------------

  const onViewportPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0 && event.button !== 1) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest('[data-node-id], [data-canvas-handle], .canvas-editor__minimap')) return;
    event.preventDefault();
    event.currentTarget.setPointerCapture(event.pointerId);
    panRef.current = {
      pointerId: event.pointerId,
      startX: event.clientX,
      startY: event.clientY,
      originX: viewRef.current.panX,
      originY: viewRef.current.panY,
    };
    setPanning(true);
    setSelectedId(null);
    setStatus(null);
    viewportRef.current?.focus();
  };

  const onViewportPointerMove = (event: ReactPointerEvent<HTMLDivElement>) => {
    const pan = panRef.current;
    if (pan === null || pan.pointerId !== event.pointerId) return;
    setView((prev) => ({
      ...prev,
      panX: pan.originX + (event.clientX - pan.startX),
      panY: pan.originY + (event.clientY - pan.startY),
    }));
  };

  const endViewportPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const pan = panRef.current;
    if (pan === null || pan.pointerId !== event.pointerId) return;
    panRef.current = null;
    setPanning(false);
    try {
      if (event.currentTarget.hasPointerCapture(event.pointerId)) {
        event.currentTarget.releasePointerCapture(event.pointerId);
      }
    } catch {
      // Pointer capture may already be released by the browser.
    }
  };

  const viewTL = screenToCanvasPoint(view, 0, 0);
  const viewBR = screenToCanvasPoint(view, viewportSize.width, viewportSize.height);
  const miniMinX = Math.min(bounds.minX, viewTL.x);
  const miniMinY = Math.min(bounds.minY, viewTL.y);
  const miniMaxX = Math.max(bounds.maxX, viewBR.x);
  const miniMaxY = Math.max(bounds.maxY, viewBR.y);
  const miniBounds: CanvasBounds = {
    minX: miniMinX,
    minY: miniMinY,
    maxX: miniMaxX,
    maxY: miniMaxY,
    width: miniMaxX - miniMinX,
    height: miniMaxY - miniMinY,
  };
  const minimap = minimapTransform(miniBounds, MINIMAP_WIDTH, MINIMAP_HEIGHT);

  const onMinimapPointerDown = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault();
    event.stopPropagation();
    const rect = event.currentTarget.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const mx = ((event.clientX - rect.left) / rect.width) * MINIMAP_WIDTH;
    const my = ((event.clientY - rect.top) / rect.height) * MINIMAP_HEIGHT;
    const worldX = (mx - minimap.offsetX) / minimap.scale;
    const worldY = (my - minimap.offsetY) / minimap.scale;
    const size = currentViewportSize();
    setView((prev) => panToCanvasCenter(prev, worldX, worldY, size.width, size.height));
    setStatus(null);
    viewportRef.current?.focus();
  };

  // ----- keyboard editing --------------------------------------------------

  const onViewportKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.target !== viewportRef.current) return;
    const meta = event.metaKey || event.ctrlKey;
    const key = event.key;
    const lower = key.toLowerCase();

    if (readOnly) {
      if (key === 'Escape') {
        if (selected === null && status === null) return;
        event.preventDefault();
        setSelectedId(null);
        setStatus(null);
      } else if (meta) {
        event.preventDefault();
      }
      return;
    }

    if (meta && (lower === 'z' || lower === 'y')) {
      event.preventDefault();
      if (lower === 'y' || event.shiftKey) redo();
      else undo();
      return;
    }
    if (meta && lower === 'd') {
      if (selected !== null) {
        event.preventDefault();
        duplicateSelected();
      }
      return;
    }
    if (meta || event.altKey) return;

    if (key === 'Delete' || key === 'Backspace') {
      if (selected !== null) {
        event.preventDefault();
        deleteSelected();
      }
      return;
    }
    if (key === 'Escape') {
      // Nothing to cancel: let Escape reach the shell (Focus mode exit).
      if (selected === null && status === null) return;
      event.preventDefault();
      setSelectedId(null);
      setStatus(null);
      return;
    }
    const deltas: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    };
    const delta = deltas[key];
    if (delta !== undefined && selected !== null) {
      event.preventDefault();
      const docNow = historyRef.current.present;
      const node = docNow.nodes.find((n) => n.id === selected.id);
      if (!node) return;
      const step = event.shiftKey || snapRef.current ? CANVAS_GRID_SIZE : 1;
      const next = moveCanvasNode(
        docNow,
        selected.id,
        node.x + delta[0] * step,
        node.y + delta[1] * step,
      );
      apply(next, `nudge:${selected.id}`);
    }
  };

  const zoomPercent = Math.round(view.zoom * 100);

  return (
    <div className="canvas-editor">
      <div className="canvas-editor__toolbar">
        {!readOnly ? (
          <>
        <div className="canvas-editor__add-row">
          <label className="create-studio__field create-studio__field--grow">
            New node title
            <input
              className="create-studio__input"
              value={newNodeTitle}
              placeholder="e.g. Research (added at the view centre)"
              onChange={(e) => {
                setNewNodeTitle(e.target.value);
                setNodeError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === 'Enter') {
                  e.preventDefault();
                  submitNode();
                }
              }}
            />
          </label>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            onClick={submitNode}
          >
            + Add node
          </button>
        </div>
        {nodeError !== null ? (
          <p role="alert" className="error-text canvas-editor__error">
            {nodeError}
          </p>
        ) : null}
          </>
        ) : null}

        <div className="canvas-editor__view-row">
          <div className="canvas-editor__group">
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small"
              onClick={undo}
              disabled={readOnly || !canUndoHistory(history)}
              title="Undo the last canvas change (⌘/Ctrl+Z)"
            >
              Undo
            </button>
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small"
              onClick={redo}
              disabled={readOnly || !canRedoHistory(history)}
              title="Redo the last undone change (⌘/Ctrl+Shift+Z or ⌘/Ctrl+Y)"
            >
              Redo
            </button>
          </div>
          <span className="canvas-editor__sep" aria-hidden="true" />
          <div className="canvas-editor__group">
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small"
              onClick={() => zoomBy(1 / 1.2)}
              disabled={view.zoom <= 0.4}
              title="Zoom out"
              aria-label="Zoom out"
            >
              −
            </button>
            <span className="canvas-editor__zoom" role="status" aria-label="Zoom level">
              {zoomPercent}%
            </span>
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small"
              onClick={() => zoomBy(1.2)}
              disabled={view.zoom >= 2.5}
              title="Zoom in"
              aria-label="Zoom in"
            >
              +
            </button>
            <button
              type="button"
              className="create-studio__btn create-studio__btn--small"
              onClick={fitView}
              title="Fit every node in the view"
            >
              Fit
            </button>
          </div>
          <label className="canvas-editor__check" title="Snap dragged and added nodes to a 16 px grid">
            <input
              type="checkbox"
              checked={snapEnabled}
              onChange={(e) => setSnapEnabled(e.target.checked)}
            />
            Snap 16 px
          </label>
          <span className="canvas-editor__meta">
            {doc.nodes.length} {doc.nodes.length === 1 ? 'node' : 'nodes'} · {doc.edges.length}{' '}
            {doc.edges.length === 1 ? 'link' : 'links'}
          </span>
        </div>
      </div>

      {status !== null ? (
        <p className="canvas-editor__status" role="status">
          {status}
        </p>
      ) : null}

      <div className="canvas-editor__workspace">
        <div
          ref={viewportRef}
          className={[
            'canvas-editor__viewport',
            panning ? 'canvas-editor__viewport--panning' : '',
          ]
            .filter((name) => name !== '')
            .join(' ')}
          role="region"
          aria-label="Canvas workspace"
          tabIndex={0}
          style={{
            backgroundSize: `${CANVAS_GRID_SIZE * view.zoom}px ${CANVAS_GRID_SIZE * view.zoom}px`,
            backgroundPosition: `${view.panX}px ${view.panY}px`,
          }}
          onPointerDown={onViewportPointerDown}
          onPointerMove={onViewportPointerMove}
          onPointerUp={endViewportPan}
          onPointerCancel={endViewportPan}
          onKeyDown={onViewportKeyDown}
        >
          <div
            className="canvas-editor__world"
            style={{
              width: worldWidth,
              height: worldHeight,
              transform: `translate(${view.panX}px, ${view.panY}px) scale(${view.zoom})`,
            }}
          >
            <svg
              className="canvas-editor__edges"
              width={worldWidth}
              height={worldHeight}
              aria-hidden="true"
            >
              <defs>
                <marker
                  id={arrowMarkerId}
                  viewBox="0 0 10 10"
                  refX="9"
                  refY="5"
                  markerWidth="7"
                  markerHeight="7"
                  orient="auto-start-reverse"
                >
                  <path className="canvas-editor__arrow" d="M 0 0 L 10 5 L 0 10 z" />
                </marker>
              </defs>
              {doc.edges.map((edge) => {
                const line = canvasEdgeLine(doc, edge.from, edge.to);
                if (line === null) return null;
                return (
                  <g key={edge.id}>
                    <line
                      className={
                        focusedEdgeId === edge.id
                          ? 'canvas-editor__edge canvas-editor__edge--focused'
                          : 'canvas-editor__edge'
                      }
                      x1={line.x1}
                      y1={line.y1}
                      x2={line.x2}
                      y2={line.y2}
                      markerEnd={`url(#${arrowMarkerId})`}
                    />
                    {edge.label !== '' ? (
                      <text
                        className="canvas-editor__edge-label"
                        x={line.labelX}
                        y={line.labelY}
                        textAnchor="middle"
                      >
                        {edge.label}
                      </text>
                    ) : null}
                  </g>
                );
              })}
              {connect !== null && connectFrom !== null ? (
                <line
                  className={
                    connectValid
                      ? 'canvas-editor__ghost canvas-editor__ghost--valid'
                      : 'canvas-editor__ghost'
                  }
                  x1={connectFrom.x + CANVAS_NODE_WIDTH}
                  y1={connectFrom.y + CANVAS_NODE_HEIGHT / 2}
                  x2={connect.x2}
                  y2={connect.y2}
                />
              ) : null}
            </svg>

            {doc.nodes.map((node) => {
              const isSelected = selectedId === node.id;
              const isConnectTarget =
                connect !== null && connect.hoverId === node.id && connect.hoverId !== connect.fromId;
              const classes = [
                'canvas-editor__node',
                isSelected ? 'canvas-editor__node--selected' : '',
                isConnectTarget ? 'canvas-editor__node--connect-target' : '',
                draggingNodeId === node.id ? 'canvas-editor__node--dragging' : '',
              ]
                .filter((name) => name !== '')
                .join(' ');
              return (
                <div
                  key={node.id}
                  data-node-id={node.id}
                  className={classes}
                  style={{
                    left: node.x,
                    top: node.y,
                    width: CANVAS_NODE_WIDTH,
                    height: CANVAS_NODE_HEIGHT,
                  }}
                  onPointerDown={(e) => onNodePointerDown(e, node)}
                  onPointerMove={(e) => onNodePointerMove(e, node)}
                  onPointerUp={endNodeDrag}
                  onPointerCancel={endNodeDrag}
                  title={readOnly ? 'Read-only: click to select' : 'Drag to move; click to select'}
                >
                  <span className="canvas-editor__node-title">{canvasNodeTitle(doc, node.id)}</span>
                  {isSelected && !readOnly ? (
                    <button
                      type="button"
                      className="canvas-editor__handle"
                      data-canvas-handle="true"
                      aria-label={`Drag to link from ${canvasNodeTitle(doc, node.id)} to another node`}
                      title="Drag this handle onto another node to create a link"
                      onPointerDown={(e) => onHandlePointerDown(e, node)}
                      onPointerMove={onHandlePointerMove}
                      onPointerUp={onHandlePointerUp}
                      onPointerCancel={onHandlePointerCancel}
                    />
                  ) : null}
                </div>
              );
            })}
          </div>

          {doc.nodes.length === 0 ? (
            <div className="canvas-editor__empty">
              <EmptyState title="Empty canvas">
                The canvas is empty. Add a node from the toolbar above to start.
              </EmptyState>
            </div>
          ) : null}

          {doc.nodes.length > 0 ? (
            <div
              className="canvas-editor__minimap"
              title="Minimap — click to move the view"
              onPointerDown={onMinimapPointerDown}
            >
              <svg
                width={MINIMAP_WIDTH}
                height={MINIMAP_HEIGHT}
                viewBox={`0 0 ${MINIMAP_WIDTH} ${MINIMAP_HEIGHT}`}
                aria-hidden="true"
              >
                {doc.edges.map((edge) => {
                  const a = doc.nodes.find((n) => n.id === edge.from);
                  const b = doc.nodes.find((n) => n.id === edge.to);
                  if (!a || !b) return null;
                  return (
                    <line
                      key={edge.id}
                      className="canvas-editor__minimap-edge"
                      x1={minimap.offsetX + (a.x + CANVAS_NODE_WIDTH / 2) * minimap.scale}
                      y1={minimap.offsetY + (a.y + CANVAS_NODE_HEIGHT / 2) * minimap.scale}
                      x2={minimap.offsetX + (b.x + CANVAS_NODE_WIDTH / 2) * minimap.scale}
                      y2={minimap.offsetY + (b.y + CANVAS_NODE_HEIGHT / 2) * minimap.scale}
                    />
                  );
                })}
                {doc.nodes.map((node) => (
                  <rect
                    key={node.id}
                    className={
                      node.id === selectedId
                        ? 'canvas-editor__minimap-node canvas-editor__minimap-node--selected'
                        : 'canvas-editor__minimap-node'
                    }
                    x={minimap.offsetX + node.x * minimap.scale}
                    y={minimap.offsetY + node.y * minimap.scale}
                    width={CANVAS_NODE_WIDTH * minimap.scale}
                    height={CANVAS_NODE_HEIGHT * minimap.scale}
                    rx={2}
                  />
                ))}
                <rect
                  className="canvas-editor__minimap-view"
                  x={minimap.offsetX + viewTL.x * minimap.scale}
                  y={minimap.offsetY + viewTL.y * minimap.scale}
                  width={(viewBR.x - viewTL.x) * minimap.scale}
                  height={(viewBR.y - viewTL.y) * minimap.scale}
                />
              </svg>
            </div>
          ) : null}
        </div>

        <aside className="canvas-editor__panel" aria-label="Canvas inspector">
          <div className="canvas-editor__panel-section">
            <div className="canvas-editor__panel-head">
              <span>Selected node</span>
              {selected !== null ? (
                <span className="canvas-editor__panel-id">{selected.id}</span>
              ) : null}
            </div>
            {selected === null ? (
              <p className="create-studio__hint">
                Select a node to rename it, position it precisely, duplicate it, or drag its round
                handle onto another node to make a link. Drag empty canvas to pan; use the wheel to
                pan, or ⌘/Ctrl+wheel to zoom.
              </p>
            ) : (
              <>
                <label className="create-studio__field">
                  Node title
                  <input
                    className="create-studio__input"
                    value={selected.title}
                    readOnly={readOnly}
                    placeholder="Node title"
                    onChange={(e) =>
                      apply(
                        renameCanvasNode(historyRef.current.present, selected.id, e.target.value),
                        `node-title:${selected.id}`,
                      )
                    }
                  />
                </label>
                <div className="canvas-editor__xy">
                  <label className="create-studio__field">
                    X
                    <input
                      className="create-studio__input"
                      type="number"
                      min={0}
                      step={1}
                      value={selected.x}
                      readOnly={readOnly}
                      onFocus={(e) => e.currentTarget.select()}
                      onChange={(e) =>
                        apply(
                          moveCanvasNode(
                            historyRef.current.present,
                            selected.id,
                            Number(e.target.value),
                            selected.y,
                          ),
                          `node-pos:${selected.id}`,
                        )
                      }
                    />
                  </label>
                  <label className="create-studio__field">
                    Y
                    <input
                      className="create-studio__input"
                      type="number"
                      min={0}
                      step={1}
                      value={selected.y}
                      readOnly={readOnly}
                      onFocus={(e) => e.currentTarget.select()}
                      onChange={(e) =>
                        apply(
                          moveCanvasNode(
                            historyRef.current.present,
                            selected.id,
                            selected.x,
                            Number(e.target.value),
                          ),
                          `node-pos:${selected.id}`,
                        )
                      }
                    />
                  </label>
                </div>
                {!readOnly ? (
                  <div className="editor-frame__actions">
                    <button
                      type="button"
                      className="create-studio__btn create-studio__btn--small"
                      onClick={duplicateSelected}
                      title="Duplicate this node near itself (⌘/Ctrl+D)"
                    >
                      Duplicate (⌘D)
                    </button>
                    <button
                      type="button"
                      className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
                      onClick={deleteSelected}
                      title="Remove the node and every link that touches it (Delete)"
                    >
                      Delete node
                    </button>
                  </div>
                ) : null}
              </>
            )}
          </div>

          <div className="canvas-editor__panel-section">
            <div className="canvas-editor__panel-head">
              <span>Links</span>
              <span className="canvas-editor__panel-id">{doc.edges.length}</span>
            </div>
            {doc.nodes.length < 2 ? (
              <p className="create-studio__hint">Add at least two nodes to link them.</p>
            ) : (
              <>
                {!readOnly ? (
                <div className="canvas-editor__link-form">
                  <label className="create-studio__field">
                    From
                    <select
                      className="create-studio__select"
                      value={edgeFrom}
                      onChange={(e) => setEdgeFrom(e.target.value)}
                    >
                      <option value="">— select —</option>
                      {doc.nodes.map((n) => (
                        <option key={n.id} value={n.id}>
                          {canvasNodeTitle(doc, n.id)}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="create-studio__field">
                    To
                    <select
                      className="create-studio__select"
                      value={edgeTo}
                      onChange={(e) => setEdgeTo(e.target.value)}
                    >
                      <option value="">— select —</option>
                      {doc.nodes.map((n) => (
                        <option key={n.id} value={n.id}>
                          {canvasNodeTitle(doc, n.id)}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="create-studio__field canvas-editor__link-label">
                    Label
                    <input
                      className="create-studio__input"
                      value={edgeLabel}
                      placeholder="Optional"
                      onChange={(e) => setEdgeLabel(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === 'Enter') {
                          e.preventDefault();
                          submitEdge();
                        }
                      }}
                    />
                  </label>
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--small"
                    onClick={submitEdge}
                    disabled={edgeProblem !== null}
                    title={edgeProblem ?? 'Add the link'}
                  >
                    Add link
                  </button>
                </div>
                ) : null}
                {!readOnly && edgeFrom !== '' && edgeTo !== '' && edgeProblem !== null ? (
                  <p className="create-studio__hint">{edgeProblem}</p>
                ) : null}
              </>
            )}

            {doc.edges.length === 0 ? (
              <p className="create-studio__hint">No links yet.</p>
            ) : (
              <ul className="canvas-editor__edge-list">
                {doc.edges.map((edge) => (
                  <li key={edge.id} className="canvas-editor__edge-item">
                    <span className="canvas-editor__edge-name">
                      {canvasNodeTitle(doc, edge.from)} → {canvasNodeTitle(doc, edge.to)}
                    </span>
                    <div className="canvas-editor__edge-controls">
                      <input
                        className="create-studio__input canvas-editor__edge-input"
                        aria-label={`Label for link from ${canvasNodeTitle(doc, edge.from)} to ${canvasNodeTitle(doc, edge.to)}`}
                        value={edge.label}
                        readOnly={readOnly}
                        placeholder="Label (optional)"
                        onChange={(e) =>
                          apply(
                            updateCanvasEdgeLabel(historyRef.current.present, edge.id, e.target.value),
                            `edge-label:${edge.id}`,
                          )
                        }
                      />
                      {!readOnly ? (
                        <button
                          type="button"
                          className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
                          aria-label={`Remove link from ${canvasNodeTitle(doc, edge.from)} to ${canvasNodeTitle(doc, edge.to)}`}
                          onClick={() => {
                            const previous = historyRef.current.present;
                            apply(removeCanvasEdge(previous, edge.id));
                            setStatus('Removed link.');
                          }}
                        >
                          Remove
                        </button>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ul>
            )}
          </div>
        </aside>
      </div>

      <p className="create-studio__hint">
        Saved as JSON with only “nodes” (id, title, x, y) and “edges” (id, from, to, label).
        Deleting a node also removes every link that touches it. A link between the same two nodes
        in the same direction can exist once; the reverse link is separate. Zoom, pan, snap,
        minimap, and selection are view state and are never written to the file. Keyboard: arrows
        nudge a selected node (Shift or snap moves 16 px), Delete removes it, ⌘/Ctrl+D duplicates,
        and ⌘/Ctrl+Z undoes.
      </p>
    </div>
  );
}
