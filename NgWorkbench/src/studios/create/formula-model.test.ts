import { describe, expect, it } from 'vitest';
import {
  MAX_FORMULA_LENGTH,
  evaluateGrid,
  formatFormulaNumber,
  type FormulaResult,
} from './formula-model';

function formula(rows: string[][], row: number, col: number): FormulaResult {
  const result = evaluateGrid(rows).formulaAt(row, col);
  if (result === null) throw new Error(`cell ${row},${col} is not a formula`);
  return result;
}

function display(rows: string[][], row: number, col: number): string {
  return evaluateGrid(rows).displayAt(row, col);
}

describe('formula formatting and plain cells', () => {
  it('formats finite numbers without floating noise and rejects non-finite values', () => {
    expect(formatFormulaNumber(0.1 + 0.2)).toBe('0.3');
    expect(formatFormulaNumber(1 / 3)).toBe('0.333333333333');
    expect(formatFormulaNumber(42)).toBe('42');
    expect(formatFormulaNumber(-0)).toBe('0');
    expect(formatFormulaNumber(1e13)).toBe('10000000000000');
    expect(formatFormulaNumber(Number.NaN)).toBe('#NUM!');
    expect(formatFormulaNumber(Number.POSITIVE_INFINITY)).toBe('#NUM!');
  });

  it('shows plain cells exactly as typed and exposes numeric values', () => {
    const rows = [['001', ' 2.5 ', 'text', 'TRUE', '']];
    const grid = evaluateGrid(rows);
    expect(grid.displayAt(0, 0)).toBe('001');
    expect(grid.numericAt(0, 0)).toBe(1);
    expect(grid.numericAt(0, 1)).toBe(2.5);
    expect(grid.numericAt(0, 2)).toBeNull();
    expect(grid.displayAt(0, 3)).toBe('TRUE');
    expect(grid.numericAt(0, 3)).toBeNull();
    expect(grid.displayAt(0, 4)).toBe('');
    expect(grid.numericAt(0, 4)).toBeNull();
    expect(grid.formulaAt(0, 0)).toBeNull();
    expect(grid.displayAt(9, 9)).toBe('');
    expect(grid.numericAt(-1, 0)).toBeNull();
  });
});

describe('formula arithmetic and references', () => {
  const rows = [
    ['1', '2', '=A1+B1', '=A1+B1*3', '=(A1+B1)*3'],
    ['4', '6', '=SUM(A1:B2)', '=AVERAGE(A1:B2)', '=MIN(A1:B2)'],
    ['8', '10', '=MAX(A1:B2)', '=COUNT(A1:B2)', '=COUNTA(A1:B2)'],
  ];

  it('evaluates cell references and arithmetic precedence', () => {
    expect(display(rows, 0, 2)).toBe('3');
    expect(display(rows, 0, 3)).toBe('7');
    expect(display(rows, 0, 4)).toBe('9');
    expect(formula(rows, 0, 2)).toEqual({ ok: true, value: 3 });
    expect(evaluateGrid(rows).numericAt(0, 2)).toBe(3);
  });

  it('evaluates ranges in aggregate functions and ignores text and blanks', () => {
    expect(display(rows, 1, 2)).toBe('13');
    expect(display(rows, 1, 3)).toBe('3.25');
    expect(display(rows, 1, 4)).toBe('1');
    expect(display(rows, 2, 2)).toBe('6');
    expect(display(rows, 2, 3)).toBe('4');
    expect(display(rows, 2, 4)).toBe('4');
    const mixed = [['a', '', '2', '3', '=SUM(A1:D1)', '=COUNT(A1:D1)', '=COUNTA(A1:D1)']];
    expect(display(mixed, 0, 4)).toBe('5');
    expect(display(mixed, 0, 5)).toBe('2');
    expect(display(mixed, 0, 6)).toBe('3');
  });

  it('handles unary signs, powers, parentheses, and string joins', () => {
    const grid = [
      ['=1+2*3', '=(1+2)*3', '=2^3^2', '=-2^2', '=10/4', '=0.1+0.2', '=2*-3'],
      ['="a"&"b"', '="n="&(1+2)', '=1+2&"x"', '=--3', '=+5'],
    ];
    expect(display(grid, 0, 0)).toBe('7');
    expect(display(grid, 0, 1)).toBe('9');
    expect(display(grid, 0, 2)).toBe('512');
    expect(display(grid, 0, 3)).toBe('-4');
    expect(display(grid, 0, 4)).toBe('2.5');
    expect(display(grid, 0, 5)).toBe('0.3');
    expect(display(grid, 0, 6)).toBe('-6');
    expect(display(grid, 1, 0)).toBe('ab');
    expect(display(grid, 1, 1)).toBe('n=3');
    expect(display(grid, 1, 2)).toBe('3x');
    expect(display(grid, 1, 3)).toBe('3');
    expect(display(grid, 1, 4)).toBe('5');
  });

  it('follows range corners in either direction and handles reversed ranges', () => {
    const rows = [['1', '2', '3'], ['4', '5', '6'], ['=SUM(C1:A2)', '=SUM(B2:B1)', '=A1']];
    expect(display(rows, 2, 0)).toBe('21');
    expect(display(rows, 2, 1)).toBe('7');
    expect(display(rows, 2, 2)).toBe('1');
  });
});

describe('formula functions', () => {
  it('evaluates IF lazily with true, false, and omitted else branches', () => {
    const grid = [
      ['=IF(TRUE,1,1/0)', '=IF(FALSE,1/0,2)', '=IF(1=2,"yes")', '=IF(1=1,"yes","no")'],
      ['=IF(0,"a","b")', '=IF("TRUE",3,4)', '=IF("nope",1,2)', '=IF(TRUE,1)'],
    ];
    expect(display(grid, 0, 0)).toBe('1');
    expect(display(grid, 0, 1)).toBe('2');
    expect(formula(grid, 0, 2)).toEqual({ ok: true, value: false });
    expect(display(grid, 0, 3)).toBe('yes');
    expect(display(grid, 1, 0)).toBe('b');
    expect(display(grid, 1, 1)).toBe('3');
    expect(display(grid, 1, 2)).toBe('#VALUE!');
    expect(display(grid, 1, 3)).toBe('1');
  });

  it('evaluates ROUND, ABS, LEN, UPPER, LOWER, and CONCAT', () => {
    const grid = [
      ['=ROUND(2.345,2)', '=ROUND(2.5,0)', '=ROUND(-2.5,0)', '=ROUND(125,-1)', '=ROUND(1.234)'],
      ['=ABS(-7)', '=LEN("hello")', '=UPPER("Ab c")', '=LOWER("Ab C")', '=CONCAT("a",1,TRUE)'],
    ];
    expect(display(grid, 0, 0)).toBe('2.35');
    expect(display(grid, 0, 1)).toBe('3');
    expect(display(grid, 0, 2)).toBe('-3');
    expect(display(grid, 0, 3)).toBe('130');
    expect(display(grid, 0, 4)).toBe('1');
    expect(display(grid, 1, 0)).toBe('7');
    expect(display(grid, 1, 1)).toBe('5');
    expect(display(grid, 1, 2)).toBe('AB C');
    expect(display(grid, 1, 3)).toBe('ab c');
    expect(display(grid, 1, 4)).toBe('a1TRUE');
  });

  it('evaluates CONCAT and aggregates across ranges and mixed direct arguments', () => {
    const rows = [
      ['x', 'y', '', '=CONCAT(A1:C1)', '=SUM(A2:B2)', '=SUM(1,"2",TRUE)', '=COUNT(1,"2",TRUE)'],
      ['1', '2', '3', '=COUNTA(A1:C2)', '=SUM(A1:C1)', '=MIN(5,2,9)', '=MAX(5,2,9)'],
    ];
    expect(display(rows, 0, 3)).toBe('xy');
    expect(display(rows, 0, 4)).toBe('3');
    expect(display(rows, 0, 5)).toBe('4');
    expect(display(rows, 0, 6)).toBe('3');
    expect(display(rows, 1, 3)).toBe('5');
    expect(display(rows, 1, 4)).toBe('0');
    expect(display(rows, 1, 5)).toBe('2');
    expect(display(rows, 1, 6)).toBe('9');
  });

  it('evaluates AND, OR, and NOT including ranges', () => {
    const rows = [
      ['TRUE', 'FALSE', '=AND(TRUE,1)', '=AND(TRUE,FALSE)', '=OR(FALSE,0)', '=OR(FALSE,1)'],
      ['1', '1', '=AND(A2:B2)', '=NOT(FALSE)', '=NOT(0)', '=NOT(2)'],
    ];
    expect(display(rows, 0, 2)).toBe('TRUE');
    expect(display(rows, 0, 3)).toBe('FALSE');
    expect(display(rows, 0, 4)).toBe('FALSE');
    expect(display(rows, 0, 5)).toBe('TRUE');
    expect(display(rows, 1, 2)).toBe('TRUE');
    expect(display(rows, 1, 3)).toBe('TRUE');
    expect(display(rows, 1, 4)).toBe('TRUE');
    expect(display(rows, 1, 5)).toBe('FALSE');
  });

  it('compares numbers, booleans, blanks, and strings', () => {
    const rows = [
      ['=1=1', '=1<>2', '=2>1', '=2<=2', '=1<2', '=2>=3', '="a"="A"', '="a"<"b"'],
      ['=A3=0', '=A3=""', '=TRUE=1', '="1"=1', '', ''],
    ];
    expect(display(rows, 0, 0)).toBe('TRUE');
    expect(display(rows, 0, 1)).toBe('TRUE');
    expect(display(rows, 0, 2)).toBe('TRUE');
    expect(display(rows, 0, 3)).toBe('TRUE');
    expect(display(rows, 0, 4)).toBe('TRUE');
    expect(display(rows, 0, 5)).toBe('FALSE');
    expect(display(rows, 0, 6)).toBe('TRUE');
    expect(display(rows, 0, 7)).toBe('TRUE');
    // A4 and B4 are blank cells.
    expect(display(rows, 1, 0)).toBe('TRUE');
    expect(display(rows, 1, 1)).toBe('TRUE');
    expect(display(rows, 1, 2)).toBe('TRUE');
    expect(display(rows, 1, 3)).toBe('FALSE');
  });
});

describe('formula errors and cycles', () => {
  it('reports transparent errors for bad syntax, names, arguments, and values', () => {
    const rows = [
      [
        '=1/0',
        '=1+"a"',
        '=NOPE(1)',
        '=NOPE',
        '=1+',
        '=SUM()',
        '=ROUND()',
        '=ROUND(1,2,3)',
        '=IF(1)',
        '=A0',
        '=SUM(A1:B)',
        '=',
      ],
      ['=AVERAGE(A3:B3)', '=SUM(A3:B3)', '=CONCAT("a",1/0)', '=NOT("maybe")', '=LEN()', '=A1+1', ''],
    ];
    const expected = [
      '#DIV/0!',
      '#VALUE!',
      '#NAME?',
      '#NAME?',
      '#ERROR!',
      '#VALUE!',
      '#VALUE!',
      '#VALUE!',
      '#VALUE!',
      '#NAME?',
      '#REF!',
      '#ERROR!',
    ];
    expected.forEach((code, col) => {
      expect(display(rows, 0, col), `col ${col}`).toBe(code);
      expect(evaluateGrid(rows).errorAt(0, col)).toBe(code);
      expect(formula(rows, 0, col).ok).toBe(false);
    });
    expect(display(rows, 1, 0)).toBe('#DIV/0!');
    expect(display(rows, 1, 1)).toBe('0');
    expect(display(rows, 1, 2)).toBe('#DIV/0!');
    expect(display(rows, 1, 3)).toBe('#VALUE!');
    expect(display(rows, 1, 4)).toBe('#VALUE!');
    expect(display(rows, 1, 5)).toBe('#DIV/0!');
    expect(evaluateGrid(rows).numericAt(0, 0)).toBeNull();
    expect(evaluateGrid(rows).formulaAt(0, 0)?.ok).toBe(false);
  });

  it('detects direct, indirect, and self cycles and propagates them', () => {
    const rows = [
      ['=A1', '=C1', '=B1', '=A1+1', '=IF(TRUE,1,A5)'],
      ['=SUM(A1:A1)'],
    ];
    const grid = evaluateGrid(rows);
    expect(grid.displayAt(0, 0)).toBe('#CYCLE!');
    expect(grid.displayAt(0, 1)).toBe('#CYCLE!');
    expect(grid.displayAt(0, 2)).toBe('#CYCLE!');
    expect(grid.displayAt(0, 3)).toBe('#CYCLE!');
    expect(grid.displayAt(0, 4)).toBe('1');
    expect(grid.displayAt(1, 0)).toBe('#CYCLE!');
    expect(grid.displayAt(0, 99)).toBe('');
  });

  it('rejects ranges that are too large and formulas that are too long', () => {
    expect(display([['=SUM(A1:ZZZ9999)']], 0, 0)).toBe('#REF!');
    const long = `=${'1+'.repeat(Math.ceil(MAX_FORMULA_LENGTH / 2))}1`;
    expect(long.length).toBeGreaterThan(MAX_FORMULA_LENGTH);
    expect(display([[long]], 0, 0)).toBe('#ERROR!');
    expect(display([['=1+2']], 0, 0)).toBe('3');
  });

  it('caches results and handles non-finite arithmetic results', () => {
    const rows = [['=0^-1', '=10^400', '=1/3']];
    const grid = evaluateGrid(rows);
    expect(grid.displayAt(0, 0)).toBe('#NUM!');
    expect(grid.displayAt(0, 1)).toBe('#NUM!');
    expect(grid.displayAt(0, 2)).toBe('0.333333333333');
    expect(grid.formulaAt(0, 2)).toEqual({ ok: true, value: 1 / 3 });
  });
});
