/// Bounded undo/redo history for structured editor models. Pure, no React,
/// no IPC. Coalescing lets continuous typing in one field undo as one step,
/// and preview/commit lets a pointer drag update the view every move while
/// creating a single undo entry when the drag ends.

export const DEFAULT_HISTORY_LIMIT = 100;

export interface History<T> {
  past: T[];
  present: T;
  future: T[];
  lastKey: string | null;
  limit: number;
}

export interface PushHistoryOptions {
  /// Consecutive pushes with the same non-null key replace the present
  /// without adding another past entry (one undo step per editing burst).
  coalesceKey?: string | null;
}

export function createHistory<T>(
  present: T,
  limit: number = DEFAULT_HISTORY_LIMIT,
): History<T> {
  const safeLimit =
    Number.isFinite(limit) && limit >= 1 ? Math.floor(limit) : DEFAULT_HISTORY_LIMIT;
  return { past: [], present, future: [], lastKey: null, limit: safeLimit };
}

function trimPast<T>(past: T[], limit: number): T[] {
  if (past.length <= limit) return past;
  return past.slice(past.length - limit);
}

/// Record a new present value as one undo step. Returns the same history
/// object for a no-op (same reference). A new edit clears the redo future.
export function pushHistory<T>(
  history: History<T>,
  next: T,
  options: PushHistoryOptions = {},
): History<T> {
  if (Object.is(history.present, next)) return history;
  const key = options.coalesceKey ?? null;
  if (key !== null && history.lastKey === key) {
    return { ...history, present: next, future: [] };
  }
  return {
    past: trimPast([...history.past, history.present], history.limit),
    present: next,
    future: [],
    lastKey: key,
    limit: history.limit,
  };
}

/// Update the present value without recording an undo step (live preview
/// during a drag). Use `commitHistoryChange` with the before value when the
/// gesture ends.
export function previewHistory<T>(history: History<T>, next: T): History<T> {
  if (Object.is(history.present, next)) return history;
  return { ...history, present: next };
}

/// Turn a previewed change into one undo step. `before` is the present value
/// captured when the gesture started. A gesture that changed nothing keeps
/// the history unchanged.
export function commitHistoryChange<T>(
  history: History<T>,
  before: T,
): History<T> {
  if (Object.is(history.present, before)) return history;
  return {
    past: trimPast([...history.past, before], history.limit),
    present: history.present,
    future: [],
    lastKey: null,
    limit: history.limit,
  };
}

export function canUndoHistory<T>(history: History<T>): boolean {
  return history.past.length > 0;
}

export function canRedoHistory<T>(history: History<T>): boolean {
  return history.future.length > 0;
}

export function undoHistory<T>(history: History<T>): History<T> {
  if (history.past.length === 0) return history;
  const previous = history.past[history.past.length - 1];
  return {
    past: history.past.slice(0, -1),
    present: previous,
    future: [history.present, ...history.future],
    lastKey: null,
    limit: history.limit,
  };
}

export function redoHistory<T>(history: History<T>): History<T> {
  if (history.future.length === 0) return history;
  const next = history.future[0];
  return {
    past: trimPast([...history.past, history.present], history.limit),
    present: next,
    future: history.future.slice(1),
    lastKey: null,
    limit: history.limit,
  };
}
