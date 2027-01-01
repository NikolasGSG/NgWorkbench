/// Pure spreadsheet formula engine for the Create studio CSV editor.
/// Formulas are ordinary cell text that starts with `=` (for example
/// `=SUM(A1:A4)`); the CSV file keeps that raw text unchanged. This module
/// only derives displayed values from the grid. No React, no IPC.
///
/// Supported syntax: numbers, quoted strings ("" escapes a quote), TRUE and
/// FALSE, cell references (A1, BC12), ranges (A1:B4), parentheses, unary +/−,
/// + − * / ^, & (text join), comparisons (= <> < <= > >=), and the functions
/// SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, IF, ROUND, ABS, LEN, UPPER, LOWER,
/// CONCAT, AND, OR, NOT. Errors are transparent values: #DIV/0!, #VALUE!,
/// #NAME?, #REF!, #CYCLE!, #NUM!, #ERROR!.

export const MAX_FORMULA_LENGTH = 4096;
export const MAX_RANGE_CELLS = 20_000;
const MAX_TOKENS = 1000;
const MAX_PARSE_DEPTH = 64;
const MAX_EVAL_DEPTH = 128;

export type FormulaErrorCode =
  | '#DIV/0!'
  | '#VALUE!'
  | '#NAME?'
  | '#REF!'
  | '#CYCLE!'
  | '#NUM!'
  | '#ERROR!';

export type FormulaScalar = number | string | boolean;

export type FormulaResult =
  | { ok: true; value: FormulaScalar }
  | { ok: false; error: FormulaErrorCode };

export interface GridEvaluation {
  /// Result for a cell whose raw text starts with `=`; null for plain cells.
  formulaAt(row: number, col: number): FormulaResult | null;
  /// Text shown in the grid: plain cells show their raw text unchanged;
  /// formula cells show the computed value or an error code.
  displayAt(row: number, col: number): string;
  /// Numeric value for plain numeric cells and numeric formula results;
  /// null for text, booleans, blanks, and errors.
  numericAt(row: number, col: number): number | null;
  /// Error code for a failing formula cell, otherwise null.
  errorAt(row: number, col: number): FormulaErrorCode | null;
}

const PLAIN_NUMBER_RE = /^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/;
const CELL_REF_RE = /^([A-Za-z]{1,3})([1-9][0-9]*)$/;

/// Format a finite result for display: trim floating-point noise (12
/// significant digits) without scientific notation for ordinary values.
export function formatFormulaNumber(value: number): string {
  if (!Number.isFinite(value)) return '#NUM!';
  const clean = Object.is(value, -0) ? 0 : value;
  const rounded = Math.abs(clean) < 1e12 ? Number(clean.toPrecision(12)) : clean;
  return String(rounded);
}

function parsePlainNumber(text: string): number | null {
  const clean = text.trim();
  if (clean === '' || !PLAIN_NUMBER_RE.test(clean)) return null;
  const value = Number(clean);
  return Number.isFinite(value) ? value : null;
}

function columnIndex(letters: string): number {
  let n = 0;
  const upper = letters.toUpperCase();
  for (let i = 0; i < upper.length; i++) {
    n = n * 26 + (upper.charCodeAt(i) - 64);
  }
  return n - 1;
}

interface CellRef {
  row: number;
  col: number;
}

function parseCellRefText(text: string): CellRef | null {
  const m = CELL_REF_RE.exec(text);
  if (m === null) return null;
  return { row: Number.parseInt(m[2], 10) - 1, col: columnIndex(m[1]) };
}

// ---------------------------------------------------------------------------
// Tokenizer
// ---------------------------------------------------------------------------

type TokenKind =
  | 'number'
  | 'string'
  | 'ident'
  | 'op'
  | 'lparen'
  | 'rparen'
  | 'comma'
  | 'colon'
  | 'eof';

interface Token {
  kind: TokenKind;
  text: string;
  pos: number;
  numberValue?: number;
  stringValue?: string;
}

class FormulaSyntaxError {
  readonly code: FormulaErrorCode;
  constructor(code: FormulaErrorCode) {
    this.code = code;
  }
}

function fail(code: FormulaErrorCode): never {
  throw new FormulaSyntaxError(code);
}

function tokenize(source: string): Token[] {
  const tokens: Token[] = [];
  let i = 0;
  while (i < source.length) {
    const ch = source[i];
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (tokens.length >= MAX_TOKENS) fail('#ERROR!');
    const pos = i;

    if (ch === '"') {
      let out = '';
      i += 1;
      let closed = false;
      while (i < source.length) {
        if (source[i] === '"') {
          if (source[i + 1] === '"') {
            out += '"';
            i += 2;
            continue;
          }
          i += 1;
          closed = true;
          break;
        }
        out += source[i];
        i += 1;
      }
      if (!closed) fail('#ERROR!');
      tokens.push({ kind: 'string', text: out, pos, stringValue: out });
      continue;
    }

    const rest = source.slice(i);
    const numberMatch = /^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/.exec(rest);
    if (numberMatch !== null) {
      const text = numberMatch[0];
      const value = Number(text);
      if (!Number.isFinite(value)) fail('#NUM!');
      tokens.push({ kind: 'number', text, pos, numberValue: value });
      i += text.length;
      continue;
    }

    const identMatch = /^[A-Za-z_][A-Za-z0-9_.]*/.exec(rest);
    if (identMatch !== null) {
      const text = identMatch[0];
      tokens.push({ kind: 'ident', text, pos });
      i += text.length;
      continue;
    }

    if (ch === '(') {
      tokens.push({ kind: 'lparen', text: ch, pos });
      i += 1;
      continue;
    }
    if (ch === ')') {
      tokens.push({ kind: 'rparen', text: ch, pos });
      i += 1;
      continue;
    }
    if (ch === ',') {
      tokens.push({ kind: 'comma', text: ch, pos });
      i += 1;
      continue;
    }
    if (ch === ':') {
      tokens.push({ kind: 'colon', text: ch, pos });
      i += 1;
      continue;
    }
    const two = source.slice(i, i + 2);
    if (two === '<=' || two === '>=' || two === '<>') {
      tokens.push({ kind: 'op', text: two, pos });
      i += 2;
      continue;
    }
    if ('+-*/^&=<>'.includes(ch)) {
      tokens.push({ kind: 'op', text: ch, pos });
      i += 1;
      continue;
    }
    fail('#ERROR!');
  }
  if (tokens.length >= MAX_TOKENS) fail('#ERROR!');
  tokens.push({ kind: 'eof', text: '', pos: source.length });
  return tokens;
}

// ---------------------------------------------------------------------------
// Parser (AST)
// ---------------------------------------------------------------------------

type AstNode =
  | { kind: 'number'; value: number }
  | { kind: 'string'; value: string }
  | { kind: 'boolean'; value: boolean }
  | { kind: 'ref'; ref: CellRef }
  | { kind: 'range'; from: CellRef; to: CellRef }
  | { kind: 'unary'; op: '+' | '-'; operand: AstNode }
  | { kind: 'binary'; op: string; left: AstNode; right: AstNode }
  | { kind: 'call'; name: string; args: AstNode[] };

class Parser {
  private tokens: Token[];
  private index = 0;
  private depth = 0;

  constructor(tokens: Token[]) {
    this.tokens = tokens;
  }

  private peek(): Token {
    return this.tokens[this.index];
  }

  private next(): Token {
    const token = this.tokens[this.index];
    this.index += 1;
    return token;
  }

  private matchOp(...ops: string[]): Token | null {
    const token = this.peek();
    if (token.kind === 'op' && ops.includes(token.text)) {
      this.index += 1;
      return token;
    }
    return null;
  }

  private expect(kind: TokenKind): Token {
    const token = this.peek();
    if (token.kind !== kind) fail('#ERROR!');
    this.index += 1;
    return token;
  }

  parse(): AstNode {
    const node = this.parseComparison();
    if (this.peek().kind !== 'eof') fail('#ERROR!');
    return node;
  }

  private enter(): void {
    this.depth += 1;
    if (this.depth > MAX_PARSE_DEPTH) fail('#ERROR!');
  }

  private leave(): void {
    this.depth -= 1;
  }

  private parseComparison(): AstNode {
    let left = this.parseConcat();
    for (;;) {
      const op = this.matchOp('=', '<>', '<', '<=', '>', '>=');
      if (op === null) return left;
      const right = this.parseConcat();
      left = { kind: 'binary', op: op.text, left, right };
    }
  }

  private parseConcat(): AstNode {
    let left = this.parseAdditive();
    while (this.matchOp('&') !== null) {
      const right = this.parseAdditive();
      left = { kind: 'binary', op: '&', left, right };
    }
    return left;
  }

  private parseAdditive(): AstNode {
    let left = this.parseMultiplicative();
    for (;;) {
      const op = this.matchOp('+', '-');
      if (op === null) return left;
      const right = this.parseMultiplicative();
      left = { kind: 'binary', op: op.text, left, right };
    }
  }

  private parseMultiplicative(): AstNode {
    let left = this.parseUnary();
    for (;;) {
      const op = this.matchOp('*', '/');
      if (op === null) return left;
      const right = this.parseUnary();
      left = { kind: 'binary', op: op.text, left, right };
    }
  }

  private parseUnary(): AstNode {
    const op = this.matchOp('+', '-');
    if (op !== null) {
      this.enter();
      const operand = this.parseUnary();
      this.leave();
      return { kind: 'unary', op: op.text as '+' | '-', operand };
    }
    return this.parsePower();
  }

  private parsePower(): AstNode {
    const base = this.parsePrimary();
    if (this.matchOp('^') !== null) {
      this.enter();
      const exponent = this.parseUnary();
      this.leave();
      return { kind: 'binary', op: '^', left: base, right: exponent };
    }
    return base;
  }

  private parsePrimary(): AstNode {
    const token = this.peek();

    if (token.kind === 'number') {
      this.next();
      return { kind: 'number', value: token.numberValue ?? 0 };
    }
    if (token.kind === 'string') {
      this.next();
      return { kind: 'string', value: token.stringValue ?? '' };
    }
    if (token.kind === 'lparen') {
      this.next();
      this.enter();
      const node = this.parseComparison();
      this.leave();
      this.expect('rparen');
      return node;
    }
    if (token.kind === 'ident') {
      this.next();
      const upper = token.text.toUpperCase();
      if (this.peek().kind === 'lparen') {
        this.next();
        this.enter();
        const args: AstNode[] = [];
        if (this.peek().kind !== 'rparen') {
          for (;;) {
            args.push(this.parseComparison());
            if (this.peek().kind !== 'comma') break;
            this.next();
            if (args.length >= 255) fail('#ERROR!');
          }
        }
        this.expect('rparen');
        this.leave();
        return { kind: 'call', name: upper, args };
      }
      if (upper === 'TRUE') return { kind: 'boolean', value: true };
      if (upper === 'FALSE') return { kind: 'boolean', value: false };
      const ref = parseCellRefText(token.text);
      if (ref !== null) {
        if (this.peek().kind === 'colon') {
          this.next();
          const endToken = this.expect('ident');
          const endRef = parseCellRefText(endToken.text);
          if (endRef === null) fail('#REF!');
          const from: CellRef = {
            row: Math.min(ref.row, endRef.row),
            col: Math.min(ref.col, endRef.col),
          };
          const to: CellRef = {
            row: Math.max(ref.row, endRef.row),
            col: Math.max(ref.col, endRef.col),
          };
          const cells = (to.row - from.row + 1) * (to.col - from.col + 1);
          if (!Number.isFinite(cells) || cells > MAX_RANGE_CELLS) fail('#REF!');
          return { kind: 'range', from, to };
        }
        return { kind: 'ref', ref };
      }
      fail('#NAME?');
    }
    fail('#ERROR!');
  }
}

// ---------------------------------------------------------------------------
// Evaluator
// ---------------------------------------------------------------------------

type CellValue =
  | { kind: 'blank' }
  | { kind: 'value'; value: FormulaScalar }
  | { kind: 'error'; error: FormulaErrorCode };

type EvalValue =
  | { kind: 'value'; value: FormulaScalar | null }
  | { kind: 'error'; error: FormulaErrorCode }
  | { kind: 'range'; from: CellRef; to: CellRef };

interface EvalContext {
  readCell(row: number, col: number): CellValue;
}

function errorValue(error: FormulaErrorCode): { kind: 'error'; error: FormulaErrorCode } {
  return { kind: 'error', error };
}

function scalarValue(value: FormulaScalar | null): { kind: 'value'; value: FormulaScalar | null } {
  return { kind: 'value', value };
}

function toNumber(value: FormulaScalar | null): number | FormulaErrorCode {
  if (value === null) return 0;
  if (typeof value === 'number') return Number.isFinite(value) ? value : '#NUM!';
  if (typeof value === 'boolean') return value ? 1 : 0;
  const parsed = parsePlainNumber(value);
  return parsed === null ? '#VALUE!' : parsed;
}

function toText(value: FormulaScalar | null): string {
  if (value === null) return '';
  if (typeof value === 'string') return value;
  if (typeof value === 'boolean') return value ? 'TRUE' : 'FALSE';
  return formatFormulaNumber(value);
}

function toBoolean(value: FormulaScalar | null): boolean | FormulaErrorCode {
  if (value === null) return false;
  if (typeof value === 'boolean') return value;
  if (typeof value === 'number') return value !== 0;
  const upper = value.trim().toUpperCase();
  if (upper === 'TRUE') return true;
  if (upper === 'FALSE') return false;
  return '#VALUE!';
}

function compareValues(a: FormulaScalar | null, b: FormulaScalar | null): -1 | 0 | 1 {
  // A blank cell compares equal to an empty string (as in "=A1=\"\"").
  if ((a === null && b === '') || (a === '' && b === null)) return 0;
  if (typeof a === 'string' && typeof b === 'string') {
    const as = a.toLowerCase();
    const bs = b.toLowerCase();
    if (as === bs) return 0;
    return as < bs ? -1 : 1;
  }
  // Text never equals a number or boolean; text sorts after numbers.
  if (typeof a === 'string') return 1;
  if (typeof b === 'string') return -1;
  const an = a === null ? 0 : typeof a === 'boolean' ? (a ? 1 : 0) : a;
  const bn = b === null ? 0 : typeof b === 'boolean' ? (b ? 1 : 0) : b;
  const tolerance = 1e-12 * Math.max(1, Math.abs(an), Math.abs(bn));
  if (Math.abs(an - bn) <= tolerance) return 0;
  return an < bn ? -1 : 1;
}

function roundHalfAway(value: number, digits: number): number {
  const sign = value < 0 ? -1 : 1;
  const abs = Math.abs(value);
  const shifted = Number(`${abs}e${digits}`);
  if (!Number.isFinite(shifted)) return Number.NaN;
  const rounded = Math.round(shifted);
  const result = sign * Number(`${rounded}e${-digits}`);
  return Number.isFinite(result) ? result : Number.NaN;
}

function rangeCells(from: CellRef, to: CellRef): CellRef[] {
  const cells: CellRef[] = [];
  for (let r = from.row; r <= to.row; r++) {
    for (let c = from.col; c <= to.col; c++) cells.push({ row: r, col: c });
  }
  return cells;
}

function evalNode(node: AstNode, ctx: EvalContext, depth: number): EvalValue {
  if (depth > MAX_EVAL_DEPTH) return errorValue('#ERROR!');

  switch (node.kind) {
    case 'number':
      return scalarValue(node.value);
    case 'string':
      return scalarValue(node.value);
    case 'boolean':
      return scalarValue(node.value);
    case 'ref': {
      const cell = ctx.readCell(node.ref.row, node.ref.col);
      if (cell.kind === 'blank') return scalarValue(null);
      if (cell.kind === 'error') return errorValue(cell.error);
      return scalarValue(cell.value);
    }
    case 'range':
      return { kind: 'range', from: node.from, to: node.to };
    case 'unary': {
      const operand = evalScalar(node.operand, ctx, depth + 1);
      if (operand.kind === 'error') return operand;
      const n = toNumber(operand.value);
      if (typeof n === 'string') return errorValue(n);
      const result = node.op === '-' ? -n : n;
      return Number.isFinite(result) ? scalarValue(result) : errorValue('#NUM!');
    }
    case 'binary': {
      const left = evalScalar(node.left, ctx, depth + 1);
      if (left.kind === 'error') return left;
      const right = evalScalar(node.right, ctx, depth + 1);
      if (right.kind === 'error') return right;
      const op = node.op;
      if (op === '&') {
        return scalarValue(toText(left.value) + toText(right.value));
      }
      if (op === '=' || op === '<>' || op === '<' || op === '<=' || op === '>' || op === '>=') {
        const cmp = compareValues(left.value, right.value);
        if (op === '=') return scalarValue(cmp === 0);
        if (op === '<>') return scalarValue(cmp !== 0);
        if (op === '<') return scalarValue(cmp < 0);
        if (op === '<=') return scalarValue(cmp <= 0);
        if (op === '>') return scalarValue(cmp > 0);
        return scalarValue(cmp >= 0);
      }
      const a = toNumber(left.value);
      if (typeof a === 'string') return errorValue(a);
      const b = toNumber(right.value);
      if (typeof b === 'string') return errorValue(b);
      let result: number;
      switch (op) {
        case '+':
          result = a + b;
          break;
        case '-':
          result = a - b;
          break;
        case '*':
          result = a * b;
          break;
        case '/':
          if (b === 0) return errorValue('#DIV/0!');
          result = a / b;
          break;
        case '^':
          result = Math.pow(a, b);
          break;
        default:
          return errorValue('#ERROR!');
      }
      return Number.isFinite(result) ? scalarValue(result) : errorValue('#NUM!');
    }
    case 'call':
      return evalCall(node.name, node.args, ctx, depth + 1);
  }
}

function evalScalar(node: AstNode, ctx: EvalContext, depth: number): Exclude<EvalValue, { kind: 'range' }> {
  const value = evalNode(node, ctx, depth);
  if (value.kind === 'range') return errorValue('#VALUE!');
  return value;
}

type CollectResult = { ok: true; values: number[] } | { ok: false; error: FormulaErrorCode };

/// Collect numeric arguments for SUM/AVERAGE/MIN/MAX/COUNT. Range cells ignore
/// text and blanks; direct arguments accept numbers, booleans, numeric text,
/// and reject other text with #VALUE!.
function collectNumbers(args: AstNode[], ctx: EvalContext, depth: number): CollectResult {
  const values: number[] = [];
  for (const arg of args) {
    if (arg.kind === 'range') {
      for (const cell of rangeCells(arg.from, arg.to)) {
        const value = ctx.readCell(cell.row, cell.col);
        if (value.kind === 'error') return { ok: false, error: value.error };
        if (value.kind === 'value' && typeof value.value === 'number') {
          values.push(value.value);
        }
      }
      continue;
    }
    const evaluated = evalScalar(arg, ctx, depth + 1);
    if (evaluated.kind === 'error') return { ok: false, error: evaluated.error };
    if (evaluated.kind !== 'value' || evaluated.value === null) continue;
    if (typeof evaluated.value === 'number') {
      values.push(evaluated.value);
    } else if (typeof evaluated.value === 'boolean') {
      values.push(evaluated.value ? 1 : 0);
    } else {
      const parsed = parsePlainNumber(evaluated.value);
      if (parsed === null) return { ok: false, error: '#VALUE!' };
      values.push(parsed);
    }
  }
  return { ok: true, values };
}

function evalCall(
  name: string,
  args: AstNode[],
  ctx: EvalContext,
  depth: number,
): EvalValue {
  switch (name) {
    case 'IF': {
      if (args.length < 2 || args.length > 3) return errorValue('#VALUE!');
      const condition = evalScalar(args[0], ctx, depth + 1);
      if (condition.kind === 'error') return condition;
      const truthy = toBoolean(condition.value);
      if (typeof truthy === 'string') return errorValue(truthy);
      if (truthy) return evalScalar(args[1], ctx, depth + 1);
      if (args.length === 2) return scalarValue(false);
      return evalScalar(args[2], ctx, depth + 1);
    }
    case 'SUM':
    case 'AVERAGE':
    case 'MIN':
    case 'MAX':
    case 'COUNT': {
      if (args.length === 0) return errorValue('#VALUE!');
      const collected = collectNumbers(args, ctx, depth);
      if (!collected.ok) return errorValue(collected.error);
      const values = collected.values;
      if (name === 'COUNT') return scalarValue(values.length);
      if (name === 'SUM') {
        const total = values.reduce((sum, n) => sum + n, 0);
        return Number.isFinite(total) ? scalarValue(total) : errorValue('#NUM!');
      }
      if (name === 'AVERAGE') {
        if (values.length === 0) return errorValue('#DIV/0!');
        const total = values.reduce((sum, n) => sum + n, 0);
        return Number.isFinite(total) ? scalarValue(total / values.length) : errorValue('#NUM!');
      }
      if (values.length === 0) return scalarValue(0);
      const result = name === 'MIN' ? Math.min(...values) : Math.max(...values);
      return Number.isFinite(result) ? scalarValue(result) : errorValue('#NUM!');
    }
    case 'COUNTA': {
      if (args.length === 0) return errorValue('#VALUE!');
      let count = 0;
      for (const arg of args) {
        if (arg.kind === 'range') {
          for (const cell of rangeCells(arg.from, arg.to)) {
            const value = ctx.readCell(cell.row, cell.col);
            if (value.kind === 'error') return errorValue(value.error);
            if (value.kind === 'value') count += 1;
          }
        } else {
          const value = evalScalar(arg, ctx, depth + 1);
          if (value.kind === 'error') return value;
          if (value.kind === 'value' && value.value !== null) count += 1;
        }
      }
      return scalarValue(count);
    }
    case 'CONCAT': {
      if (args.length === 0) return errorValue('#VALUE!');
      let out = '';
      for (const arg of args) {
        if (arg.kind === 'range') {
          for (const cell of rangeCells(arg.from, arg.to)) {
            const value = ctx.readCell(cell.row, cell.col);
            if (value.kind === 'error') return errorValue(value.error);
            if (value.kind === 'value') out += toText(value.value);
          }
        } else {
          const value = evalScalar(arg, ctx, depth + 1);
          if (value.kind === 'error') return value;
          if (value.kind === 'value') out += toText(value.value);
        }
      }
      return scalarValue(out);
    }
    case 'AND':
    case 'OR': {
      if (args.length === 0) return errorValue('#VALUE!');
      const booleans: boolean[] = [];
      for (const arg of args) {
        if (arg.kind === 'range') {
          for (const cell of rangeCells(arg.from, arg.to)) {
            const value = ctx.readCell(cell.row, cell.col);
            if (value.kind === 'error') return errorValue(value.error);
            if (value.kind === 'value') {
              const b = toBoolean(value.value);
              if (typeof b === 'string') return errorValue(b);
              booleans.push(b);
            }
          }
        } else {
          const value = evalScalar(arg, ctx, depth + 1);
          if (value.kind === 'error') return value;
          if (value.kind === 'value' && value.value === null) continue;
          const b = toBoolean(value.kind === 'value' ? value.value : null);
          if (typeof b === 'string') return errorValue(b);
          booleans.push(b);
        }
      }
      if (booleans.length === 0) return errorValue('#VALUE!');
      return scalarValue(name === 'AND' ? booleans.every(Boolean) : booleans.some(Boolean));
    }
    case 'NOT': {
      if (args.length !== 1) return errorValue('#VALUE!');
      const value = evalScalar(args[0], ctx, depth + 1);
      if (value.kind === 'error') return value;
      const b = toBoolean(value.kind === 'value' ? value.value : null);
      if (typeof b === 'string') return errorValue(b);
      return scalarValue(!b);
    }
    case 'ROUND': {
      if (args.length < 1 || args.length > 2) return errorValue('#VALUE!');
      const numValue = evalScalar(args[0], ctx, depth + 1);
      if (numValue.kind === 'error') return numValue;
      const n = toNumber(numValue.kind === 'value' ? numValue.value : null);
      if (typeof n === 'string') return errorValue(n);
      let digits = 0;
      if (args.length === 2) {
        const digitsValue = evalScalar(args[1], ctx, depth + 1);
        if (digitsValue.kind === 'error') return digitsValue;
        const d = toNumber(digitsValue.kind === 'value' ? digitsValue.value : null);
        if (typeof d === 'string') return errorValue(d);
        digits = Math.trunc(d);
        if (digits < -15 || digits > 15) return errorValue('#NUM!');
      }
      const result = roundHalfAway(n, digits);
      return Number.isFinite(result) ? scalarValue(result) : errorValue('#NUM!');
    }
    case 'ABS': {
      if (args.length !== 1) return errorValue('#VALUE!');
      const value = evalScalar(args[0], ctx, depth + 1);
      if (value.kind === 'error') return value;
      const n = toNumber(value.kind === 'value' ? value.value : null);
      if (typeof n === 'string') return errorValue(n);
      return scalarValue(Math.abs(n));
    }
    case 'LEN':
    case 'UPPER':
    case 'LOWER': {
      if (args.length !== 1) return errorValue('#VALUE!');
      const value = evalScalar(args[0], ctx, depth + 1);
      if (value.kind === 'error') return value;
      const text = toText(value.kind === 'value' ? value.value : null);
      if (name === 'LEN') return scalarValue(text.length);
      return scalarValue(name === 'UPPER' ? text.toUpperCase() : text.toLowerCase());
    }
    default:
      return errorValue('#NAME?');
  }
}

// ---------------------------------------------------------------------------
// Grid evaluation
// ---------------------------------------------------------------------------

/// Evaluate every formula cell in a grid on demand, with caching and cycle
/// detection. Plain cells keep their raw text for display. Deleting or adding
/// rows/columns does not rewrite formulas: references stay exactly as typed.
export function evaluateGrid(rows: string[][]): GridEvaluation {
  const cache = new Map<string, FormulaResult>();
  const visiting = new Set<string>();

  const keyOf = (row: number, col: number) => `${row}:${col}`;

  const rawAt = (row: number, col: number): string => {
    if (!Number.isInteger(row) || !Number.isInteger(col) || row < 0 || col < 0) return '';
    return rows[row]?.[col] ?? '';
  };

  const readCell = (row: number, col: number): CellValue => {
    const raw = rawAt(row, col);
    if (raw === '') return { kind: 'blank' };
    if (!raw.startsWith('=')) {
      const numeric = parsePlainNumber(raw);
      return { kind: 'value', value: numeric !== null ? numeric : raw };
    }
    const result = evaluateFormulaCell(row, col);
    if (!result.ok) return { kind: 'error', error: result.error };
    return { kind: 'value', value: result.value };
  };

  const ctx: EvalContext = { readCell };

  const evaluateFormulaCell = (row: number, col: number): FormulaResult => {
    const cacheKey = keyOf(row, col);
    const cached = cache.get(cacheKey);
    if (cached !== undefined) return cached;
    if (visiting.has(cacheKey)) return { ok: false, error: '#CYCLE!' };

    visiting.add(cacheKey);
    let result: FormulaResult;
    try {
      const raw = rawAt(row, col);
      const source = raw.slice(1);
      if (source.trim() === '' || raw.length > MAX_FORMULA_LENGTH) {
        result = { ok: false, error: '#ERROR!' };
      } else {
        try {
          const ast = new Parser(tokenize(source)).parse();
          const evaluated = evalNode(ast, ctx, 0);
          if (evaluated.kind === 'error') {
            result = { ok: false, error: evaluated.error };
          } else if (evaluated.kind === 'range') {
            result = { ok: false, error: '#VALUE!' };
          } else {
            const value = evaluated.value === null ? 0 : evaluated.value;
            if (typeof value === 'number' && !Number.isFinite(value)) {
              result = { ok: false, error: '#NUM!' };
            } else {
              result = { ok: true, value };
            }
          }
        } catch (err: unknown) {
          result =
            err instanceof FormulaSyntaxError
              ? { ok: false, error: err.code }
              : { ok: false, error: '#ERROR!' };
        }
      }
    } finally {
      visiting.delete(cacheKey);
    }
    cache.set(cacheKey, result);
    return result;
  };

  return {
    formulaAt(row, col) {
      if (!rawAt(row, col).startsWith('=')) return null;
      return evaluateFormulaCell(row, col);
    },
    displayAt(row, col) {
      const raw = rawAt(row, col);
      if (!raw.startsWith('=')) return raw;
      const result = evaluateFormulaCell(row, col);
      if (!result.ok) return result.error;
      return typeof result.value === 'number'
        ? formatFormulaNumber(result.value)
        : typeof result.value === 'boolean'
          ? result.value
            ? 'TRUE'
            : 'FALSE'
          : result.value;
    },
    numericAt(row, col) {
      const cell = readCell(row, col);
      return cell.kind === 'value' && typeof cell.value === 'number' ? cell.value : null;
    },
    errorAt(row, col) {
      if (!rawAt(row, col).startsWith('=')) return null;
      const result = evaluateFormulaCell(row, col);
      return result.ok ? null : result.error;
    },
  };
}
