import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type ClipboardEvent as ReactClipboardEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
} from 'react';
import { EditorProblem } from './EditorProblem';
import { EmptyState } from './EmptyState';
import { formatDisplayNumber, type NumberDisplay } from './editor-settings';
import type { EditorStatus } from './editor-status';
import type { EditorJumpRequest } from './editor-search-location';
import {
  cellInRange,
  clampGridPosition,
  columnLabel,
  copyRangeToTsv,
  gridColumns,
  insertGridColumn,
  insertGridRow,
  normalizeRange,
  parseCsv,
  parseTsv,
  pasteTsvBlock,
  removeGridColumn,
  removeGridRow,
  selectionSummary,
  serializeCsv,
  setGridCell,
  type CellPosition,
  type CellRange,
} from './csv-model';
import { evaluateGrid } from './formula-model';
import {
  canRedoHistory,
  canUndoHistory,
  createHistory,
  pushHistory,
  redoHistory,
  undoHistory,
  type History,
} from './editor-history';

interface SpreadsheetEditorProps {
  initialText: string;
  onChange: (text: string) => void;
  onStatusChange?: (status: EditorStatus) => void;
  /// One-shot search jump from Create search (E9).
  jumpRequest?: EditorJumpRequest | null;
  fontSize?: number;
  numberDisplay?: NumberDisplay;
  freezeHeader?: boolean;
  readOnly?: boolean;
}

interface SheetState {
  rows: string[][] | null;
  problem: string | null;
}

interface EditSession {
  row: number;
  col: number;
  draft: string;
  source: 'cell' | 'formula';
}

type MoveDirection = 'up' | 'down' | 'left' | 'right';

const MOVE_DELTAS: Record<MoveDirection, [number, number]> = {
  up: [-1, 0],
  down: [1, 0],
  left: [0, -1],
  right: [0, 1],
};

function readSheet(text: string): SheetState {
  const parsed = parseCsv(text);
  if (!parsed.ok) {
    return { rows: null, problem: `line ${parsed.line} — ${parsed.error}` };
  }
  return { rows: parsed.rows, problem: null };
}

function rawAt(rows: string[][], row: number, col: number): string {
  return rows[row]?.[col] ?? '';
}

function rangeLabel(range: CellRange): string {
  const start = `${columnLabel(range.left)}${range.top + 1}`;
  if (range.top === range.bottom && range.left === range.right) return start;
  return `${start}:${columnLabel(range.right)}${range.bottom + 1}`;
}

function plural(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

function fallbackCopyText(text: string): boolean {
  try {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.left = '-9999px';
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand('copy');
    document.body.removeChild(area);
    return ok;
  } catch {
    return false;
  }
}

async function writeClipboardText(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fall through to the legacy copy path.
  }
  return fallbackCopyText(text);
}

/// Spreadsheet workbench: keyboard-first grid over RFC 4180 CSV. Formulas
/// (`=SUM(A1:A4)`, …) are evaluated live for display; the CSV keeps the raw
/// cell text. Clipboard uses TSV blocks. Undo/redo covers committed edits;
/// typing in a cell is propagated to the shell immediately so Save always
/// writes what is on screen.
export function SpreadsheetEditor({
  initialText,
  onChange,
  onStatusChange,
  fontSize = 13,
  numberDisplay = 'general',
  freezeHeader = false,
  readOnly = false,
  jumpRequest = null,
}: SpreadsheetEditorProps) {
  const [initial] = useState<SheetState>(() => readSheet(initialText));
  const [history, setHistory] = useState<History<string[][]>>(() =>
    createHistory(initial.rows ?? []),
  );
  const [anchor, setAnchor] = useState<CellPosition>({ row: 0, col: 0 });
  const [focus, setFocus] = useState<CellPosition>({ row: 0, col: 0 });
  const [editing, setEditing] = useState<EditSession | null>(null);
  const [status, setStatus] = useState<string | null>(null);

  const problem = initial.problem;
  const committedRows = history.present;

  const historyRef = useRef(history);
  const editingRef = useRef<EditSession | null>(null);
  const anchorRef = useRef(anchor);
  const focusRef = useRef(focus);
  const draggingRef = useRef(false);
  const gridRef = useRef<HTMLDivElement | null>(null);
  const cellInputRef = useRef<HTMLInputElement | null>(null);
  const editSelectionRef = useRef<{ start: number; end: number } | null>(null);
  const lastJumpRef = useRef(0);

  // The grid view includes the uncommitted draft so formulas recalculate
  // live while typing and Save always sees the text on screen.
  const displayRows = useMemo(() => {
    if (editing === null) return committedRows;
    return setGridCell(committedRows, editing.row, editing.col, editing.draft);
  }, [committedRows, editing]);

  const gridEval = useMemo(() => evaluateGrid(displayRows), [displayRows]);
  const range = normalizeRange(anchor, focus);
  const cols = gridColumns(displayRows);
  const summary = useMemo(
    () =>
      selectionSummary(displayRows, {
        top: range.top,
        left: range.left,
        bottom: range.bottom,
        right: range.right,
      }),
    [displayRows, range.top, range.left, range.bottom, range.right],
  );

  const setSelection = (nextFocus: CellPosition, nextAnchor: CellPosition) => {
    focusRef.current = nextFocus;
    anchorRef.current = nextAnchor;
    setFocus(nextFocus);
    setAnchor(nextAnchor);
  };

  // Search jump (E9): select the cell and scroll it into view.
  useEffect(() => {
    if (jumpRequest === null || jumpRequest.location.kind !== 'cell') return;
    if (lastJumpRef.current === jumpRequest.seq) return;
    lastJumpRef.current = jumpRequest.seq;
    const { row, col, ref } = jumpRequest.location;
    setSelection({ row, col }, { row, col });
    requestAnimationFrame(() => {
      const cell = gridRef.current?.querySelector(`[data-cell="${ref}"]`);
      cell?.scrollIntoView({ block: 'center', inline: 'center' });
      gridRef.current?.focus();
    });
  }, [jumpRequest]);

  const clampSelection = (nextRows: string[][]) => {
    const nextFocus = clampGridPosition(
      nextRows,
      focusRef.current.row,
      focusRef.current.col,
    );
    const nextAnchor = clampGridPosition(
      nextRows,
      anchorRef.current.row,
      anchorRef.current.col,
    );
    setSelection(nextFocus, nextAnchor);
  };

  const selectCell = (row: number, col: number, extend: boolean) => {
    const next = clampGridPosition(historyRef.current.present, row, col);
    setSelection(next, extend ? anchorRef.current : next);
  };

  const applyGrid = (next: string[][], coalesceKey: string | null = null) => {
    if (readOnly) return;
    const previous = historyRef.current;
    if (next === previous.present) return;
    const nextHistory = pushHistory(previous, next, { coalesceKey });
    historyRef.current = nextHistory;
    setHistory(nextHistory);
    onChange(serializeCsv(next));
    setStatus(null);
  };

  const restoreHistory = (next: History<string[][]>) => {
    if (readOnly) return;
    if (next === historyRef.current) return;
    historyRef.current = next;
    setHistory(next);
    onChange(serializeCsv(next.present));
    clampSelection(next.present);
    setStatus(null);
  };

  const resolveMove = (
    row: number,
    col: number,
    deltaRow: number,
    deltaCol: number,
    wrap: boolean,
  ): CellPosition => {
    const rowsNow = historyRef.current.present;
    const maxRow = Math.max(0, rowsNow.length - 1);
    const maxCol = Math.max(0, gridColumns(rowsNow) - 1);
    let nextRow = row + deltaRow;
    let nextCol = col + deltaCol;
    if (wrap && deltaCol === 1 && nextCol > maxCol) {
      nextCol = 0;
      nextRow = row + 1;
    } else if (wrap && deltaCol === -1 && nextCol < 0) {
      nextCol = maxCol;
      nextRow = row - 1;
    }
    return {
      row: Math.max(0, Math.min(nextRow, maxRow)),
      col: Math.max(0, Math.min(nextCol, maxCol)),
    };
  };

  const moveFocus = (
    deltaRow: number,
    deltaCol: number,
    extend = false,
    baseRow: number = focusRef.current.row,
    baseCol: number = focusRef.current.col,
    wrap = false,
  ) => {
    const next = resolveMove(baseRow, baseCol, deltaRow, deltaCol, wrap);
    setSelection(next, extend ? anchorRef.current : next);
  };

  const updateDraft = (draft: string) => {
    if (readOnly) return;
    const current = editingRef.current;
    if (current === null) return;
    const next: EditSession = { ...current, draft };
    editingRef.current = next;
    setEditing(next);
    const base = historyRef.current.present;
    const tentative = setGridCell(base, current.row, current.col, draft);
    onChange(serializeCsv(tentative));
    setStatus(null);
  };

  const beginEdit = (
    row: number,
    col: number,
    draft?: string,
    source: 'cell' | 'formula' = 'cell',
    selectAll = false,
  ) => {
    if (readOnly) return;
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) return;
    const pos = clampGridPosition(rowsNow, row, col);
    const value = draft ?? rawAt(rowsNow, pos.row, pos.col);
    const session: EditSession = { row: pos.row, col: pos.col, draft: value, source };
    editingRef.current = session;
    setEditing(session);
    setSelection(pos, pos);
    editSelectionRef.current = selectAll
      ? { start: 0, end: value.length }
      : { start: value.length, end: value.length };
    // A caller-supplied draft (typing over a cell) is visible immediately, so
    // the shell must hold it at once — Save must never miss the first key.
    if (draft !== undefined && value !== rawAt(rowsNow, pos.row, pos.col)) {
      onChange(serializeCsv(setGridCell(rowsNow, pos.row, pos.col, value)));
    }
    setStatus(null);
  };

  const finishEdit = (
    commit: boolean,
    move: MoveDirection | null = null,
    refocus = false,
  ) => {
    const session = editingRef.current;
    if (session === null) return;
    editingRef.current = null;
    setEditing(null);
    if (readOnly) return;
    const base = historyRef.current.present;
    if (commit) {
      const unchanged = session.draft === rawAt(base, session.row, session.col);
      if (!unchanged) {
        const next = setGridCell(base, session.row, session.col, session.draft);
        const nextHistory = pushHistory(historyRef.current, next);
        historyRef.current = nextHistory;
        setHistory(nextHistory);
        onChange(serializeCsv(next));
        setStatus(null);
      } else {
        onChange(serializeCsv(base));
      }
      if (move !== null) {
        const [dr, dc] = MOVE_DELTAS[move];
        moveFocus(dr, dc, false, session.row, session.col);
      }
    } else {
      // Cancel restores the committed text that the shell should hold.
      onChange(serializeCsv(base));
    }
    if (refocus) {
      requestAnimationFrame(() => gridRef.current?.focus());
    }
  };

  const undo = () => {
    restoreHistory(undoHistory(historyRef.current));
  };

  const redo = () => {
    restoreHistory(redoHistory(historyRef.current));
  };

  const insertRowBelow = () => {
    const rowsNow = historyRef.current.present;
    const insertAt = focusRef.current.row + 1;
    const next = insertGridRow(rowsNow, insertAt);
    applyGrid(next);
    const target = clampGridPosition(next, insertAt, focusRef.current.col);
    setSelection(target, target);
    requestAnimationFrame(() => gridRef.current?.focus());
  };

  const insertColumnRight = () => {
    const rowsNow = historyRef.current.present;
    const insertAt = focusRef.current.col + 1;
    const next = insertGridColumn(rowsNow, insertAt);
    applyGrid(next);
    const target = clampGridPosition(next, focusRef.current.row, insertAt);
    setSelection(target, target);
    requestAnimationFrame(() => gridRef.current?.focus());
  };

  const deleteActiveRow = () => {
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) return;
    const next = removeGridRow(rowsNow, focusRef.current.row);
    applyGrid(next);
    clampSelection(next);
    requestAnimationFrame(() => gridRef.current?.focus());
  };

  const deleteActiveColumn = () => {
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) return;
    const next = removeGridColumn(rowsNow, focusRef.current.col);
    applyGrid(next);
    clampSelection(next);
    requestAnimationFrame(() => gridRef.current?.focus());
  };

  const clearSelectedCells = () => {
    if (readOnly) return;
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) return;
    const rangeNow = normalizeRange(anchorRef.current, focusRef.current);
    const next = rowsNow.map((row) => [...row]);
    let changed = false;
    for (let r = rangeNow.top; r <= rangeNow.bottom; r++) {
      for (let c = rangeNow.left; c <= rangeNow.right; c++) {
        if ((next[r]?.[c] ?? '') !== '') {
          while (next[r].length <= c) next[r].push('');
          next[r][c] = '';
          changed = true;
        }
      }
    }
    if (!changed) return;
    applyGrid(next);
    setStatus(`Cleared ${rangeLabel(rangeNow)}.`);
  };

  const copySelection = async () => {
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) {
      setStatus('There are no cells to copy.');
      return;
    }
    const rangeNow = normalizeRange(anchorRef.current, focusRef.current);
    const text = copyRangeToTsv(rowsNow, rangeNow);
    const ok = await writeClipboardText(text);
    setStatus(
      ok
        ? `Copied ${rangeLabel(rangeNow)} as tab-separated text.`
        : 'Copy failed: the clipboard is not available here.',
    );
    gridRef.current?.focus();
  };

  const startTyping = (character: string) => {
    if (readOnly) return;
    const rowsNow = historyRef.current.present;
    if (rowsNow.length === 0) {
      const next = insertGridRow([], 0);
      applyGrid(next);
      setSelection({ row: 0, col: 0 }, { row: 0, col: 0 });
      beginEdit(0, 0, character, 'cell', false);
      return;
    }
    beginEdit(focusRef.current.row, focusRef.current.col, character, 'cell', false);
  };

  const onGridKeyDown = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.target !== gridRef.current) return;
    if (editingRef.current !== null) return;
    const meta = event.metaKey || event.ctrlKey;
    const key = event.key;
    const lower = key.toLowerCase();

    if (meta && lower === 'c') {
      event.preventDefault();
      void copySelection();
      return;
    }
    if (meta && (lower === 'z' || lower === 'y')) {
      event.preventDefault();
      if (readOnly) return;
      if (lower === 'y' || event.shiftKey) redo();
      else undo();
      return;
    }
    if (meta || event.altKey) return;

    switch (key) {
      case 'ArrowUp':
        event.preventDefault();
        moveFocus(-1, 0, event.shiftKey);
        return;
      case 'ArrowDown':
        event.preventDefault();
        moveFocus(1, 0, event.shiftKey);
        return;
      case 'ArrowLeft':
        event.preventDefault();
        moveFocus(0, -1, event.shiftKey);
        return;
      case 'ArrowRight':
        event.preventDefault();
        moveFocus(0, 1, event.shiftKey);
        return;
      case 'Tab':
        event.preventDefault();
        moveFocus(0, event.shiftKey ? -1 : 1, false, focusRef.current.row, focusRef.current.col, true);
        return;
      case 'Enter':
      case 'F2': {
        if (readOnly) return;
        event.preventDefault();
        if (historyRef.current.present.length === 0) {
          startTyping('');
        } else {
          beginEdit(focusRef.current.row, focusRef.current.col, undefined, 'cell', false);
        }
        return;
      }
      case 'Delete':
      case 'Backspace':
        if (readOnly) return;
        event.preventDefault();
        clearSelectedCells();
        return;
      case 'Escape': {
        const rangeNow = normalizeRange(anchorRef.current, focusRef.current);
        const collapsed =
          rangeNow.top === rangeNow.bottom && rangeNow.left === rangeNow.right;
        // Nothing to cancel: let Escape reach the shell (Focus mode exit).
        if (collapsed && status === null) return;
        event.preventDefault();
        setSelection(focusRef.current, focusRef.current);
        setStatus(null);
        return;
      }
      default:
        if (key.length === 1 && !readOnly) {
          event.preventDefault();
          startTyping(key);
        }
    }
  };

  const onGridPaste = (event: ReactClipboardEvent<HTMLDivElement>) => {
    if (readOnly) return;
    if (event.target !== gridRef.current) return;
    if (editingRef.current !== null) return;
    event.preventDefault();
    const text = event.clipboardData.getData('text/plain');
    if (text === '') {
      setStatus('The clipboard has no text to paste.');
      return;
    }
    const parsed = parseTsv(text);
    if (!parsed.ok) {
      setStatus(`Paste refused at line ${parsed.line}: ${parsed.error}`);
      return;
    }
    const rowsNow = historyRef.current.present;
    const rangeNow = normalizeRange(anchorRef.current, focusRef.current);
    const top = rangeNow.top;
    const left = rangeNow.left;
    const next = pasteTsvBlock(rowsNow, top, left, parsed.rows);
    if (next === rowsNow) {
      setStatus('Nothing to paste.');
      return;
    }
    applyGrid(next);
    const width = parsed.rows.reduce((max, row) => Math.max(max, row.length), 0);
    const end = clampGridPosition(next, top + parsed.rows.length - 1, left + Math.max(0, width - 1));
    setSelection(end, { row: top, col: left });
    setStatus(
      `Pasted ${plural(parsed.rows.length, 'row', 'rows')} at ${columnLabel(left)}${top + 1}.`,
    );
    gridRef.current?.focus();
  };

  const onCellMouseDown = (
    event: ReactMouseEvent<HTMLTableCellElement>,
    row: number,
    col: number,
  ) => {
    const target = event.target as HTMLElement;
    if (target.tagName === 'INPUT') return;
    if (editingRef.current !== null) finishEdit(true, null, false);
    event.preventDefault();
    gridRef.current?.focus();
    if (event.shiftKey) {
      draggingRef.current = false;
      selectCell(row, col, true);
    } else {
      draggingRef.current = true;
      selectCell(row, col, false);
    }
  };

  const onCellMouseEnter = (row: number, col: number) => {
    if (!draggingRef.current) return;
    if (editingRef.current !== null) return;
    selectCell(row, col, true);
  };

  // Focus and select text in the in-cell editor as soon as it opens.
  useEffect(() => {
    if (editing === null || editing.source !== 'cell') return;
    const el = cellInputRef.current;
    if (el === null) return;
    el.focus();
    const sel = editSelectionRef.current;
    if (sel !== null) {
      try {
        el.setSelectionRange(sel.start, sel.end);
      } catch {
        // Some input states (for example number-like values) ignore ranges.
      }
    }
  }, [editing?.row, editing?.col, editing?.source]);

  useEffect(() => {
    const clearDrag = () => {
      draggingRef.current = false;
    };
    window.addEventListener('mouseup', clearDrag);
    return () => window.removeEventListener('mouseup', clearDrag);
  }, []);

  const statusCollapsed = range.top === range.bottom && range.left === range.right;
  const statusCell = `${columnLabel(focus.col)}${focus.row + 1}`;
  useEffect(() => {
    if (onStatusChange === undefined) return;
    if (problem !== null) {
      onStatusChange({ position: null, detail: null });
      return;
    }
    onStatusChange({
      position: {
        kind: 'spreadsheet',
        cell: statusCell,
        range: statusCollapsed ? null : rangeLabel(range),
      },
      detail: `${plural(committedRows.length, 'row', 'rows')} × ${plural(cols, 'column', 'columns')}`,
    });
  }, [
    problem,
    onStatusChange,
    statusCell,
    statusCollapsed,
    range.top,
    range.left,
    range.bottom,
    range.right,
    committedRows.length,
    cols,
  ]);

  if (problem !== null) {
    return (
      <EditorProblem
        problem={`This file is not CSV this editor can rewrite safely: ${problem}`}
      >
        Editing is turned off so no content is lost. Open the file with the system default app
        (Containers tab → Open), fix it there, then use Reload from disk.
      </EditorProblem>
    );
  }

  const formulaValue = editing !== null ? editing.draft : rawAt(committedRows, focus.row, focus.col);
  const cellName = `${columnLabel(focus.col)}${focus.row + 1}`;
  const selectionBoxes = (range.bottom - range.top + 1) * (range.right - range.left + 1);
  const summaryText =
    committedRows.length === 0 || displayRows.length === 0
      ? 'No cells yet'
      : summary.numericCount > 0 && summary.sum !== null && summary.average !== null
        ? `${rangeLabel(range)} · ${plural(selectionBoxes, 'cell', 'cells')} · ${plural(summary.nonEmpty, 'filled cell', 'filled cells')} · Sum ${formatDisplayNumber(summary.sum, numberDisplay)} · Avg ${formatDisplayNumber(summary.average, numberDisplay)}${summary.min !== null && summary.max !== null ? ` · Min ${formatDisplayNumber(summary.min, numberDisplay)} · Max ${formatDisplayNumber(summary.max, numberDisplay)}` : ''}`
        : `${rangeLabel(range)} · ${plural(selectionBoxes, 'cell', 'cells')} · ${plural(summary.nonEmpty, 'filled cell', 'filled cells')} · no numeric values`;

  return (
    <div className="spreadsheet-editor">
      <div className="spreadsheet-editor__toolbar">
        <div className="spreadsheet-editor__group">
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            disabled={readOnly || !canUndoHistory(history)}
            onClick={undo}
            title="Undo the last committed change (⌘/Ctrl+Z)"
          >
            Undo
          </button>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            disabled={readOnly || !canRedoHistory(history)}
            onClick={redo}
            title="Redo the last undone change (⌘/Ctrl+Shift+Z or ⌘/Ctrl+Y)"
          >
            Redo
          </button>
        </div>
        {!readOnly ? (
          <>
            <span className="spreadsheet-editor__sep" aria-hidden="true" />
            <div className="spreadsheet-editor__group">
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            onClick={insertRowBelow}
            title="Insert an empty row below the active cell"
          >
            + Row below
          </button>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small"
            onClick={insertColumnRight}
            disabled={committedRows.length === 0}
            title={
              committedRows.length === 0
                ? 'Add a row first, then insert columns'
                : 'Insert an empty column to the right of the active cell'
            }
          >
            + Column right
          </button>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
            onClick={deleteActiveRow}
            disabled={committedRows.length === 0}
            title="Delete the active row"
          >
            Delete row
          </button>
          <button
            type="button"
            className="create-studio__btn create-studio__btn--small create-studio__btn--danger"
            onClick={deleteActiveColumn}
            disabled={committedRows.length === 0}
            title="Delete the active column"
          >
            Delete column
          </button>
            </div>
          </>
        ) : null}
        <span className="spreadsheet-editor__sep" aria-hidden="true" />
        <button
          type="button"
          className="create-studio__btn create-studio__btn--small"
          onClick={() => void copySelection()}
          disabled={committedRows.length === 0}
          title="Copy the selected cells as tab-separated text (⌘/Ctrl+C)"
        >
          Copy {rangeLabel(range)}
        </button>
        <span className="spreadsheet-editor__meta">
          {plural(committedRows.length, 'row', 'rows')} × {plural(cols, 'column', 'columns')}
        </span>
      </div>

      <div className="spreadsheet-editor__formula-bar">
        <span className="spreadsheet-editor__cell-name" title="Active cell">
          {cellName}
        </span>
        <span className="spreadsheet-editor__fx" aria-hidden="true">
          fx
        </span>
        <input
          className="spreadsheet-editor__formula-input"
          aria-label="Formula bar"
          value={formulaValue}
          placeholder="Value or formula, e.g. =SUM(A1:A4)"
          readOnly={readOnly}
          disabled={committedRows.length === 0}
          spellCheck={false}
          onFocus={() => {
            if (readOnly) return;
            if (editingRef.current === null && historyRef.current.present.length > 0) {
              beginEdit(focusRef.current.row, focusRef.current.col, undefined, 'formula', false);
            }
          }}
          onChange={(e) => {
            if (editingRef.current === null) {
              beginEdit(focusRef.current.row, focusRef.current.col, e.target.value, 'formula', false);
            } else {
              updateDraft(e.target.value);
            }
          }}
          onBlur={() => {
            const current = editingRef.current;
            if (current !== null && current.source === 'formula') {
              finishEdit(true, null, false);
            }
          }}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              finishEdit(true, 'down', true);
            } else if (e.key === 'Tab') {
              e.preventDefault();
              finishEdit(true, e.shiftKey ? 'left' : 'right', true);
            } else if (e.key === 'Escape') {
              e.preventDefault();
              finishEdit(false, null, true);
            }
          }}
        />
      </div>

      {status !== null ? (
        <p className="spreadsheet-editor__status" role="status">
          {status}
        </p>
      ) : null}

      <div
        ref={gridRef}
        className="spreadsheet-editor__wrap"
        role="region"
        aria-label="Spreadsheet grid"
        tabIndex={0}
        onKeyDown={onGridKeyDown}
        onPaste={onGridPaste}
        onMouseDown={(event) => {
          if (event.target !== event.currentTarget) return;
          if (editingRef.current !== null) finishEdit(true, null, false);
          event.preventDefault();
          gridRef.current?.focus();
        }}
      >
        {committedRows.length === 0 ? (
          <div className="spreadsheet-editor__empty">
            <EmptyState
              title="No cells yet"
              action={
                readOnly ? undefined : (
                  <button
                    type="button"
                    className="create-studio__btn create-studio__btn--small"
                    onClick={() => {
                      const next = insertGridRow([], 0);
                      applyGrid(next);
                      setSelection({ row: 0, col: 0 }, { row: 0, col: 0 });
                      requestAnimationFrame(() => gridRef.current?.focus());
                    }}
                  >
                    Add first row
                  </button>
                )
              }
            >
              The table is empty. Add a row, or start typing a value or formula.
            </EmptyState>
          </div>
        ) : (
          <table
            className={
              freezeHeader
                ? 'spreadsheet-editor__grid spreadsheet-editor__grid--frozen'
                : 'spreadsheet-editor__grid'
            }
            style={{ fontSize: `${fontSize}px` }}
            role="grid"
            aria-label="Spreadsheet cells"
          >
            <thead>
              <tr role="row">
                <th
                  scope="col"
                  role="columnheader"
                  aria-label="Row numbers"
                  className="spreadsheet-editor__corner"
                />
                {Array.from({ length: cols }, (_, c) => (
                  <th
                    key={c}
                    scope="col"
                    role="columnheader"
                    className={
                      c === focus.col && range.left === range.right
                        ? 'spreadsheet-editor__col-head spreadsheet-editor__col-head--active'
                        : 'spreadsheet-editor__col-head'
                    }
                  >
                    {columnLabel(c)}
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {committedRows.map((_, r) => (
                <tr key={r} role="row">
                  <th
                    scope="row"
                    role="rowheader"
                    className={
                      r === focus.row && range.top === range.bottom
                        ? 'spreadsheet-editor__row-head spreadsheet-editor__row-head--active'
                        : 'spreadsheet-editor__row-head'
                    }
                  >
                    {r + 1}
                  </th>
                  {Array.from({ length: cols }, (_, c) => {
                    const isActive = r === focus.row && c === focus.col;
                    const inRange = cellInRange(range, r, c);
                    const raw = rawAt(displayRows, r, c);
                    const shownRaw = gridEval.displayAt(r, c);
                    const numericValue = gridEval.numericAt(r, c);
                    const numeric = numericValue !== null;
                    const error = gridEval.errorAt(r, c) !== null;
                    // General keeps the existing display (plain raw text, formula
                    // results formatted); other number modes apply to numeric cells.
                    const shown =
                      numericValue !== null && !error && numberDisplay !== 'general'
                        ? formatDisplayNumber(numericValue, numberDisplay)
                        : shownRaw;
                    const isFormula = raw.startsWith('=');
                    const isEditingCell =
                      editing !== null &&
                      editing.source === 'cell' &&
                      editing.row === r &&
                      editing.col === c;
                    const tdClass = [
                      'spreadsheet-editor__cell-td',
                      inRange ? 'spreadsheet-editor__cell-td--selected' : '',
                      isActive ? 'spreadsheet-editor__cell-td--active' : '',
                      error ? 'spreadsheet-editor__cell-td--error' : '',
                    ]
                      .filter((name) => name !== '')
                      .join(' ');
                    const cellLabel = `Cell ${columnLabel(c)}${r + 1}`;
                    return (
                      <td
                        key={c}
                        role="gridcell"
                        aria-selected={isActive || inRange}
                        data-cell={`${columnLabel(c)}${r + 1}`}
                        className={tdClass}
                        onMouseDown={(event) => onCellMouseDown(event, r, c)}
                        onMouseEnter={() => onCellMouseEnter(r, c)}
                        onDoubleClick={() => beginEdit(r, c, undefined, 'cell', true)}
                      >
                        {isEditingCell ? (
                          <input
                            ref={cellInputRef}
                            className="spreadsheet-editor__cell-input"
                            aria-label={cellLabel}
                            value={editing.draft}
                            readOnly={readOnly}
                            spellCheck={false}
                            onChange={(e) => updateDraft(e.target.value)}
                            onBlur={() => {
                              const current = editingRef.current;
                              if (
                                current !== null &&
                                current.source === 'cell' &&
                                current.row === r &&
                                current.col === c
                              ) {
                                finishEdit(true, null, false);
                              }
                            }}
                            onKeyDown={(e) => {
                              if (e.key === 'Enter') {
                                e.preventDefault();
                                e.stopPropagation();
                                finishEdit(true, 'down', true);
                              } else if (e.key === 'Tab') {
                                e.preventDefault();
                                e.stopPropagation();
                                finishEdit(true, e.shiftKey ? 'left' : 'right', true);
                              } else if (e.key === 'Escape') {
                                e.preventDefault();
                                e.stopPropagation();
                                finishEdit(false, null, true);
                              }
                            }}
                          />
                        ) : (
                          <div
                            className={[
                              'spreadsheet-editor__cell-view',
                              numeric ? 'spreadsheet-editor__cell-view--number' : '',
                              error ? 'spreadsheet-editor__cell-view--error' : '',
                              isFormula ? 'spreadsheet-editor__cell-view--formula' : '',
                            ]
                              .filter((name) => name !== '')
                              .join(' ')}
                            title={isFormula ? raw : undefined}
                          >
                            {shown}
                          </div>
                        )}
                      </td>
                    );
                  })}
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="spreadsheet-editor__statusbar">
        <span className="spreadsheet-editor__summary" role="status">
          {summaryText}
        </span>
        <span className="spreadsheet-editor__keys">
          {readOnly
            ? 'Read-only: arrows move selection · Shift+arrows select · ⌘/Ctrl+C copies'
            : 'Arrows move · Shift+arrows select · Type or Enter edits · Esc cancels · ⌘/Ctrl+C / V clipboard · Delete clears · ⌘/Ctrl+Z undo'}
        </span>
      </div>

      <p className="create-studio__hint">
        Saved as plain CSV. Cells show live formula results, but the file keeps the raw cell text
        (for example “=SUM(A1:A4)”), so formulas survive saving. Formulas use A1 references; adding
        or removing rows/columns does not rewrite references. Clear a cell or change the formula if
        a reference moves. Cells with commas, quotes, or line breaks are quoted and inner quotes
        are doubled.
      </p>
    </div>
  );
}
