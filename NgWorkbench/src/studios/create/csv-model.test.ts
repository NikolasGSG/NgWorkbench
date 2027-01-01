import { describe, it, expect } from 'vitest';
import {
  MAX_TSV_CELLS,
  addGridColumn,
  addGridRow,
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
  serializeTsv,
  setGridCell,
} from './csv-model';

function expectRows(text: string): string[][] {
  const result = parseCsv(text);
  if (!result.ok) throw new Error(`expected ok, got line ${result.line}: ${result.error}`);
  return result.rows;
}

describe('parseCsv', () => {
  it('parses the spreadsheet starter', () => {
    expect(expectRows('Item,Notes\n"Flashcards",\n')).toEqual([
      ['Item', 'Notes'],
      ['Flashcards', ''],
    ]);
  });

  it('handles empty text, blank records, and trailing newlines', () => {
    expect(expectRows('')).toEqual([]);
    expect(expectRows('\n')).toEqual([['']]);
    expect(expectRows('a,b\n')).toEqual([['a', 'b']]);
    expect(expectRows('a,b\n\nc')).toEqual([['a', 'b'], [''], ['c']]);
    expect(expectRows('a,,b')).toEqual([['a', '', 'b']]);
    expect(expectRows('a,')).toEqual([['a', '']]);
  });

  it('decodes quoted fields with commas, quotes, and newlines', () => {
    expect(expectRows('"a,b","say ""hi""",plain')).toEqual([['a,b', 'say "hi"', 'plain']]);
    expect(expectRows('"line1\nline2",x\r\nnext')).toEqual([
      ['line1\nline2', 'x'],
      ['next'],
    ]);
    expect(expectRows('""')).toEqual([['']]);
    expect(expectRows('"",x')).toEqual([['', 'x']]);
    // A quote inside an unquoted field is literal text and is kept.
    expect(expectRows('ab"c,d')).toEqual([['ab"c', 'd']]);
  });

  it('refuses unclosed quotes and text after a closing quote', () => {
    const unclosed = parseCsv('a,"unclosed\nstill open');
    expect(unclosed.ok).toBe(false);
    if (!unclosed.ok) {
      expect(unclosed.line).toBe(1);
      expect(unclosed.error).toContain('Unclosed');
    }
    const trailing = parseCsv('"a"b,c');
    expect(trailing.ok).toBe(false);
    if (!trailing.ok) {
      expect(trailing.line).toBe(1);
    }
    const secondRow = parseCsv('ok,row\n"a"x');
    expect(secondRow.ok).toBe(false);
    if (!secondRow.ok) expect(secondRow.line).toBe(2);
  });
});

describe('serializeCsv', () => {
  it('writes plain fields and quotes only where needed', () => {
    expect(serializeCsv([['a', 'b'], ['c', '']])).toBe('a,b\nc,\n');
    expect(serializeCsv([['a,b', 'c"d', 'line\nbreak', 'plain']])).toBe(
      '"a,b","c""d","line\nbreak",plain\n',
    );
    expect(serializeCsv([['  spaced  ', '']])).toBe('  spaced  ,\n');
    expect(serializeCsv([])).toBe('');
  });

  it('round-trips tables through parse and serialize', () => {
    const tables: string[][][] = [
      [['Item', 'Notes'], ['Flashcards', '']],
      [['a,b', 'c"d', 'e\nf'], ['', 'x', 'y']],
      [['trailing space ', ' leading', '-', '0']],
      [['']],
    ];
    for (const table of tables) {
      const text = serializeCsv(table);
      expect(expectRows(text)).toEqual(table);
      expect(serializeCsv(expectRows(text))).toBe(text);
    }
  });
});

describe('grid helpers', () => {
  it('measures columns', () => {
    expect(gridColumns([])).toBe(0);
    expect(gridColumns([['a'], ['b', 'c', 'd'], ['e']])).toBe(3);
  });

  it('sets cells copy-on-write and pads rows and columns as needed', () => {
    const base = [['a', 'b'], ['c']];
    expect(setGridCell(base, 0, 1, 'B')).toEqual([['a', 'B'], ['c']]);
    expect(setGridCell(base, 0, 2, 'z')).toEqual([['a', 'b', 'z'], ['c']]);
    expect(setGridCell(base, 1, 1, 'd')).toEqual([['a', 'b'], ['c', 'd']]);
    expect(setGridCell(base, 2, 1, 'q')).toEqual([['a', 'b'], ['c'], ['', 'q']]);
    expect(base).toEqual([['a', 'b'], ['c']]);
  });

  it('adds and removes rows', () => {
    expect(addGridRow([['a', 'b']])).toEqual([['a', 'b'], ['', '']]);
    expect(addGridRow([])).toEqual([['']]);
    expect(removeGridRow([['a'], ['b'], ['c']], 1)).toEqual([['a'], ['c']]);
    expect(removeGridRow([['a']], 0)).toEqual([]);
  });

  it('adds and removes columns', () => {
    expect(addGridColumn([['a'], ['b', 'c']])).toEqual([['a', ''], ['b', 'c', '']]);
    expect(addGridColumn([])).toEqual([['']]);
    expect(removeGridColumn([['a', 'b'], ['c']], 0)).toEqual([['b'], ['']]);
    expect(removeGridColumn([['a', 'b', 'c']], 2)).toEqual([['a', 'b']]);
  });

  it('builds column labels like a spreadsheet', () => {
    expect(columnLabel(0)).toBe('A');
    expect(columnLabel(1)).toBe('B');
    expect(columnLabel(25)).toBe('Z');
    expect(columnLabel(26)).toBe('AA');
    expect(columnLabel(27)).toBe('AB');
    expect(columnLabel(51)).toBe('AZ');
    expect(columnLabel(52)).toBe('BA');
    expect(columnLabel(701)).toBe('ZZ');
    expect(columnLabel(702)).toBe('AAA');
  });

  it('inserts and removes rows and columns without mutating the source', () => {
    const base = [['a', 'b'], ['c', 'd']];
    expect(insertGridRow(base, 1)).toEqual([['a', 'b'], ['', ''], ['c', 'd']]);
    expect(insertGridRow(base, 99)).toEqual([['a', 'b'], ['c', 'd'], ['', '']]);
    expect(insertGridRow(base, -5)).toEqual([['', ''], ['a', 'b'], ['c', 'd']]);
    expect(insertGridRow([], 0)).toEqual([['']]);
    expect(insertGridColumn(base, 1)).toEqual([['a', '', 'b'], ['c', '', 'd']]);
    expect(insertGridColumn([['a'], ['b', 'c']], 2)).toEqual([['a', '', ''], ['b', 'c', '']]);
    expect(insertGridColumn([], 0)).toEqual([['']]);
    expect(insertGridColumn(base, 99)).toEqual([['a', 'b', ''], ['c', 'd', '']]);
    expect(base).toEqual([['a', 'b'], ['c', 'd']]);
  });
});

describe('selection ranges and summaries', () => {
  it('normalizes anchor/focus in either order and checks membership', () => {
    const range = normalizeRange({ row: 3, col: 2 }, { row: 1, col: 4 });
    expect(range).toEqual({ top: 1, left: 2, bottom: 3, right: 4 });
    expect(normalizeRange({ row: -2, col: -1 }, { row: 0, col: 0 })).toEqual({
      top: 0,
      left: 0,
      bottom: 0,
      right: 0,
    });
    expect(cellInRange(range, 1, 2)).toBe(true);
    expect(cellInRange(range, 3, 4)).toBe(true);
    expect(cellInRange(range, 0, 2)).toBe(false);
    expect(cellInRange(range, 2, 5)).toBe(false);
  });

  it('clamps positions to the current grid', () => {
    const rows = [['a', 'b', 'c'], ['d', 'e', 'f']];
    expect(clampGridPosition(rows, 9, 9)).toEqual({ row: 1, col: 2 });
    expect(clampGridPosition(rows, -3, -2)).toEqual({ row: 0, col: 0 });
    expect(clampGridPosition([], 5, 5)).toEqual({ row: 0, col: 0 });
  });

  it('summarizes numeric cells, formulas, text, blanks, and errors', () => {
    const rows = [
      ['1', 'text', '=A1+2', ''],
      ['4', '=1/0', 'TRUE', '10'],
    ];
    expect(selectionSummary(rows, { top: 0, left: 0, bottom: 1, right: 3 })).toEqual({
      nonEmpty: 7,
      numericCount: 4,
      sum: 18,
      average: 4.5,
      min: 1,
      max: 10,
    });
    expect(selectionSummary(rows, { top: 0, left: 1, bottom: 1, right: 1 })).toEqual({
      nonEmpty: 2,
      numericCount: 0,
      sum: null,
      average: null,
      min: null,
      max: null,
    });
    expect(selectionSummary([], { top: 0, left: 0, bottom: 0, right: 0 })).toEqual({
      nonEmpty: 0,
      numericCount: 0,
      sum: null,
      average: null,
      min: null,
      max: null,
    });
  });
});

describe('clipboard TSV blocks', () => {
  it('round-trips tabs, newlines, quotes, and empty cells', () => {
    const blocks = [
      [['a', 'b'], ['c', 'd']],
      [['a\tb', 'c\nd', 'say "hi"'], ['', 'x', '']],
      [['=SUM(A1:B1)', '']],
    ];
    for (const block of blocks) {
      const text = serializeTsv(block);
      expect(parseTsv(text), text).toEqual({ ok: true, rows: block });
    }
    expect(serializeTsv([['']])).toBe('');
    expect(serializeTsv([['a', 'b'], ['c', 'd']])).toBe('a\tb\nc\td');
    expect(serializeTsv([['a\tb', 'c\nd', 'say "hi"']])).toBe(
      '"a\tb"\t"c\nd"\t"say ""hi"""',
    );
    expect(parseTsv('')).toEqual({ ok: true, rows: [] });
    expect(parseTsv('a\tb\r\n')).toEqual({ ok: true, rows: [['a', 'b']] });
    expect(parseTsv('a\t\tb')).toEqual({ ok: true, rows: [['a', '', 'b']] });
  });

  it('refuses unclosed quotes, trailing text, and oversized blocks', () => {
    const unclosed = parseTsv('a\t"open\nstill');
    expect(unclosed.ok).toBe(false);
    if (!unclosed.ok) {
      expect(unclosed.line).toBe(1);
      expect(unclosed.error).toContain('Unclosed');
    }
    const trailing = parseTsv('"a"b\tc');
    expect(trailing.ok).toBe(false);
    if (!trailing.ok) expect(trailing.line).toBe(1);
    const many = `${'x\t'.repeat(MAX_TSV_CELLS + 2)}x`;
    const tooMany = parseTsv(many);
    expect(tooMany.ok).toBe(false);
    if (!tooMany.ok) expect(tooMany.error).toContain('too large');
  });

  it('copies a rectangle of raw cells and pads short rows', () => {
    const rows = [['a', 'b', 'c'], ['d']];
    expect(copyRangeToTsv(rows, { top: 0, left: 0, bottom: 1, right: 2 })).toBe('a\tb\tc\nd\t\t');
    expect(copyRangeToTsv(rows, { top: 1, left: 1, bottom: 2, right: 2 })).toBe('\t\n\t');
  });

  it('pastes blocks at any position, extending rows and cells without mutation', () => {
    const base = [['a', 'b'], ['c', 'd']];
    expect(pasteTsvBlock(base, 0, 0, [['X']])).toEqual([['X', 'b'], ['c', 'd']]);
    expect(pasteTsvBlock(base, 1, 2, [['X', 'Y'], ['Z']])).toEqual([
      ['a', 'b'],
      ['c', 'd', 'X', 'Y'],
      ['', '', 'Z'],
    ]);
    expect(pasteTsvBlock(base, 3, 1, [['Q']])).toEqual([
      ['a', 'b'],
      ['c', 'd'],
      [],
      ['', 'Q'],
    ]);
    expect(pasteTsvBlock([], 0, 0, [['a', 'b'], ['c', 'd']])).toEqual([
      ['a', 'b'],
      ['c', 'd'],
    ]);
    expect(pasteTsvBlock(base, 0, 0, [])).toBe(base);
    expect(pasteTsvBlock(base, 0, 0, [[]])).toBe(base);
    expect(base).toEqual([['a', 'b'], ['c', 'd']]);
  });
});
