/// Pure CSV model for the Create studio spreadsheet editor (Stage B).
/// RFC 4180-style quoting: fields with commas, quotes, CR, or LF are quoted
/// and inner quotes double. The parser keeps field text exactly; files with
/// unclosed quotes or text after a closing quote are refused instead of
/// guessed. Clipboard TSV and grid helpers build on the same conservative
/// rules. No React, no IPC.
import { evaluateGrid } from './formula-model';

export type CsvParseResult =
  | { ok: true; rows: string[][] }
  | { ok: false; error: string; line: number };

export function parseCsv(text: string): CsvParseResult {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let inQuotes = false;
  let afterQuote = false;
  let fieldTouched = false;
  let quoteStartLine = 1;
  let line = 1;
  let i = 0;

  const endField = () => {
    row.push(field);
    field = '';
    fieldTouched = false;
    afterQuote = false;
  };
  const endRow = () => {
    endField();
    rows.push(row);
    row = [];
  };

  while (i < text.length) {
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        inQuotes = false;
        afterQuote = true;
        i += 1;
        continue;
      }
      if (ch === '\n') line += 1;
      field += ch;
      i += 1;
      continue;
    }
    if (afterQuote) {
      if (ch === ',') {
        endField();
        i += 1;
        continue;
      }
      if (ch === '\r' || ch === '\n') {
        if (ch === '\r' && text[i + 1] === '\n') i += 1;
        endRow();
        line += 1;
        i += 1;
        continue;
      }
      return { ok: false, error: 'Unexpected character after a closing quote.', line };
    }
    if (ch === '"' && !fieldTouched) {
      inQuotes = true;
      fieldTouched = true;
      quoteStartLine = line;
      i += 1;
      continue;
    }
    if (ch === ',') {
      endField();
      i += 1;
      continue;
    }
    if (ch === '\r' || ch === '\n') {
      if (ch === '\r' && text[i + 1] === '\n') i += 1;
      endRow();
      line += 1;
      i += 1;
      continue;
    }
    field += ch;
    fieldTouched = true;
    i += 1;
  }
  if (inQuotes) {
    return { ok: false, error: 'Unclosed quoted field.', line: quoteStartLine };
  }
  // Emit the last record only when the text does not end at a record boundary.
  if (field !== '' || fieldTouched || afterQuote || row.length > 0) {
    endRow();
  }
  return { ok: true, rows };
}

function quoteCell(value: string): string {
  if (/[",\r\n]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

/// Serialize rows to CSV text: comma-separated fields, one record per line,
/// LF line endings, quoting only where needed, and a final newline. An empty
/// row list produces empty text.
export function serializeCsv(rows: string[][]): string {
  if (rows.length === 0) return '';
  return `${rows.map((row) => row.map(quoteCell).join(',')).join('\n')}\n`;
}

/// Widest row length; zero for an empty table.
export function gridColumns(rows: string[][]): number {
  return rows.reduce((max, row) => Math.max(max, row.length), 0);
}

/// Copy-on-write cell update; missing rows and short rows are padded with
/// empty cells as needed.
export function setGridCell(
  rows: string[][],
  rowIndex: number,
  colIndex: number,
  value: string,
): string[][] {
  const next = rows.map((row) => [...row]);
  while (next.length <= rowIndex) next.push([]);
  const target = next[rowIndex];
  while (target.length <= colIndex) target.push('');
  target[colIndex] = value;
  return next;
}

/// Append an empty row as wide as the current table (at least one cell).
export function addGridRow(rows: string[][]): string[][] {
  const cols = Math.max(1, gridColumns(rows));
  return [...rows, Array.from({ length: cols }, () => '')];
}

/// Remove one row by index; removing the last row leaves an empty table.
export function removeGridRow(rows: string[][], index: number): string[][] {
  return rows.filter((_, i) => i !== index);
}

/// Append an empty cell to every row; an empty table starts with one cell.
export function addGridColumn(rows: string[][]): string[][] {
  if (rows.length === 0) return [['']];
  return rows.map((row) => [...row, '']);
}

/// Remove one column by index from every row. A row that would lose all its
/// cells keeps one empty cell so every record still has a field.
export function removeGridColumn(rows: string[][], index: number): string[][] {
  return rows.map((row) => {
    const next = row.filter((_, i) => i !== index);
    return next.length === 0 ? [''] : next;
  });
}

/// Spreadsheet column label: 0 → A, 25 → Z, 26 → AA, 701 → ZZ, 702 → AAA.
export function columnLabel(index: number): string {
  let n = index;
  let out = '';
  while (n >= 0) {
    out = String.fromCharCode(65 + (n % 26)) + out;
    n = Math.floor(n / 26) - 1;
  }
  return out;
}

// ---------------------------------------------------------------------------
// Selection, row/column insertion, and clipboard TSV blocks
// ---------------------------------------------------------------------------

export interface CellPosition {
  row: number;
  col: number;
}

export interface CellRange {
  top: number;
  left: number;
  bottom: number;
  right: number;
}

export const MAX_TSV_CELLS = 50_000;

/// Normalize an anchor and focus cell (in either order) into a rectangle.
export function normalizeRange(anchor: CellPosition, focus: CellPosition): CellRange {
  const ar = Math.max(0, anchor.row);
  const ac = Math.max(0, anchor.col);
  const fr = Math.max(0, focus.row);
  const fc = Math.max(0, focus.col);
  return {
    top: Math.min(ar, fr),
    left: Math.min(ac, fc),
    bottom: Math.max(ar, fr),
    right: Math.max(ac, fc),
  };
}

export function cellInRange(range: CellRange, row: number, col: number): boolean {
  return row >= range.top && row <= range.bottom && col >= range.left && col <= range.right;
}

/// Keep a cell position inside the current grid; an empty grid clamps to 0,0.
export function clampGridPosition(rows: string[][], row: number, col: number): CellPosition {
  const maxRow = Math.max(0, rows.length - 1);
  const maxCol = Math.max(0, gridColumns(rows) - 1);
  return {
    row: Math.max(0, Math.min(Math.floor(row), maxRow)),
    col: Math.max(0, Math.min(Math.floor(col), maxCol)),
  };
}

/// Insert one empty row at `index` (clamped to 0..rows.length), as wide as
/// the current table (at least one cell).
export function insertGridRow(rows: string[][], index: number): string[][] {
  const at = Math.max(0, Math.min(Math.floor(index), rows.length));
  const cols = Math.max(1, gridColumns(rows));
  const empty = Array.from({ length: cols }, () => '');
  return [...rows.slice(0, at), empty, ...rows.slice(at)];
}

/// Insert one empty column at `index` (clamped to 0..gridColumns) in every
/// row. An empty table becomes a one-cell table.
export function insertGridColumn(rows: string[][], index: number): string[][] {
  if (rows.length === 0) return [['']];
  const cols = gridColumns(rows);
  const at = Math.max(0, Math.min(Math.floor(index), cols));
  return rows.map((row) => {
    const next = [...row];
    while (next.length < at) next.push('');
    next.splice(at, 0, '');
    return next;
  });
}

function quoteTsvCell(value: string): string {
  if (/[\t\r\n"]/.test(value)) {
    return `"${value.replace(/"/g, '""')}"`;
  }
  return value;
}

/// Serialize a rectangular block as TSV for the clipboard. Fields with tabs,
/// line breaks, or quotes are quoted and inner quotes double; records are
/// separated by LF.
export function serializeTsv(rows: string[][]): string {
  return rows.map((row) => row.map(quoteTsvCell).join('\t')).join('\n');
}

export type TsvParseResult =
  | { ok: true; rows: string[][] }
  | { ok: false; error: string; line: number };

/// Parse clipboard TSV (tab-separated, optional quoting for tabs/newlines/
/// quotes, CRLF or LF record ends). Unclosed quotes and text after a closing
/// quote are refused with the line number, never guessed. More than
/// MAX_TSV_CELLS cells is refused to keep a huge clipboard payload bounded.
export function parseTsv(text: string): TsvParseResult {
  const rows: string[][] = [];
  let row: string[] = [];
  let field = '';
  let inQuotes = false;
  let afterQuote = false;
  let fieldTouched = false;
  let quoteLine = 1;
  let line = 1;
  let cells = 0;
  let i = 0;

  const endField = () => {
    row.push(field);
    field = '';
    fieldTouched = false;
    afterQuote = false;
    cells += 1;
  };
  const endRow = () => {
    endField();
    rows.push(row);
    row = [];
  };

  while (i < text.length) {
    if (cells > MAX_TSV_CELLS) {
      return {
        ok: false,
        error: `Pasted block is too large (limit ${MAX_TSV_CELLS} cells).`,
        line,
      };
    }
    const ch = text[i];
    if (inQuotes) {
      if (ch === '"') {
        if (text[i + 1] === '"') {
          field += '"';
          i += 2;
          continue;
        }
        inQuotes = false;
        afterQuote = true;
        i += 1;
        continue;
      }
      if (ch === '\n') line += 1;
      field += ch;
      i += 1;
      continue;
    }
    if (afterQuote) {
      if (ch === '\t') {
        endField();
        i += 1;
        continue;
      }
      if (ch === '\r' || ch === '\n') {
        if (ch === '\r' && text[i + 1] === '\n') i += 1;
        endRow();
        line += 1;
        i += 1;
        continue;
      }
      return { ok: false, error: 'Unexpected character after a closing quote.', line };
    }
    if (ch === '"' && !fieldTouched) {
      inQuotes = true;
      fieldTouched = true;
      quoteLine = line;
      i += 1;
      continue;
    }
    if (ch === '\t') {
      endField();
      i += 1;
      continue;
    }
    if (ch === '\r' || ch === '\n') {
      if (ch === '\r' && text[i + 1] === '\n') i += 1;
      endRow();
      line += 1;
      i += 1;
      continue;
    }
    field += ch;
    fieldTouched = true;
    i += 1;
  }
  if (inQuotes) return { ok: false, error: 'Unclosed quoted field.', line: quoteLine };
  if (field !== '' || fieldTouched || afterQuote || row.length > 0) {
    endRow();
  }
  if (cells > MAX_TSV_CELLS) {
    return {
      ok: false,
      error: `Pasted block is too large (limit ${MAX_TSV_CELLS} cells).`,
      line,
    };
  }
  return { ok: true, rows };
}

/// Copy a rectangle of raw cell text (formulas stay as typed) for clipboard
/// use. Rows shorter than the rectangle are padded with empty cells.
export function copyRangeToTsv(rows: string[][], range: CellRange): string {
  const block: string[][] = [];
  for (let r = range.top; r <= range.bottom; r++) {
    const line: string[] = [];
    for (let c = range.left; c <= range.right; c++) {
      line.push(rows[r]?.[c] ?? '');
    }
    block.push(line);
  }
  return serializeTsv(block);
}

/// Paste a text block starting at (top, left), extending rows and padding
/// cells with empty text as needed. Existing cells outside the block stay
/// untouched; the input rows are not mutated.
export function pasteTsvBlock(
  rows: string[][],
  top: number,
  left: number,
  block: string[][],
): string[][] {
  if (block.length === 0) return rows;
  const startRow = Math.max(0, Math.floor(top));
  const startCol = Math.max(0, Math.floor(left));
  const width = block.reduce((max, row) => Math.max(max, row.length), 0);
  if (width === 0) return rows;
  const neededRows = startRow + block.length;
  const next = rows.map((row) => [...row]);
  while (next.length < neededRows) next.push([]);
  block.forEach((blockRow, r) => {
    const target = next[startRow + r];
    while (target.length < startCol + blockRow.length) target.push('');
    blockRow.forEach((value, c) => {
      target[startCol + c] = value;
    });
  });
  return next;
}

export interface SelectionSummary {
  /// Non-empty raw cells in the rectangle.
  nonEmpty: number;
  /// Plain numeric cells plus numeric formula results.
  numericCount: number;
  sum: number | null;
  average: number | null;
  min: number | null;
  max: number | null;
}

/// Summarize a selected rectangle using the formula engine's numeric values.
/// Text, blanks, booleans, and formula errors are not numeric and do not
/// contribute to sum/average/min/max.
export function selectionSummary(rows: string[][], range: CellRange): SelectionSummary {
  const grid = evaluateGrid(rows);
  let nonEmpty = 0;
  let numericCount = 0;
  let sum = 0;
  let min = Number.POSITIVE_INFINITY;
  let max = Number.NEGATIVE_INFINITY;
  for (let r = range.top; r <= range.bottom; r++) {
    for (let c = range.left; c <= range.right; c++) {
      const raw = rows[r]?.[c] ?? '';
      if (raw !== '') nonEmpty += 1;
      const value = grid.numericAt(r, c);
      if (value === null) continue;
      numericCount += 1;
      sum += value;
      if (value < min) min = value;
      if (value > max) max = value;
    }
  }
  if (numericCount === 0) {
    return { nonEmpty, numericCount, sum: null, average: null, min: null, max: null };
  }
  return {
    nonEmpty,
    numericCount,
    sum,
    average: sum / numericCount,
    min: Number.isFinite(min) ? min : null,
    max: Number.isFinite(max) ? max : null,
  };
}
