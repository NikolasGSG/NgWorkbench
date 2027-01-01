/// Pure bounded line and word diff for the Create editor History panel (E5,
/// C7). No React, no IPC. CRLF and lone CR become LF before diffing. Common
/// prefix and suffix lines are trimmed first; a middle block above the cell
/// cap or a result above the edit cap returns `tooLarge` with metadata instead
/// of running an unbounded diff.

/// Cell cap for the line LCS table (middle lines product).
export const DIFF_MAX_CELLS = 1_000_000;
/// Cap on added + removed lines before the diff is reported as too large.
export const DIFF_MAX_EDITS = 1000;
/// Unchanged lines kept around each change in the rendered rows.
export const DIFF_CONTEXT_LINES = 2;
const WORD_MAX_CELLS = 40_000;

const WORD_TOKEN = /[A-Za-z0-9_]+|\s+|[^A-Za-z0-9_\s]+/g;

export interface WordSegment {
  kind: 'same' | 'removed' | 'added';
  text: string;
}

export interface DiffRow {
  kind: 'same' | 'removed' | 'added' | 'changed';
  oldLine: number | null;
  newLine: number | null;
  /// Line text for same/removed/added rows; empty for changed rows.
  text: string;
  removedText?: string;
  addedText?: string;
  /// Inline word-level segments for a changed row. Concatenating the `same`
  /// and `removed` segments gives the old line; `same` and `added` gives the
  /// new line.
  words?: WordSegment[];
}

export interface DiffGapRow {
  kind: 'gap';
  count: number;
}

export type DiffViewRow = DiffRow | DiffGapRow;

export interface TextDiff {
  tooLarge: boolean;
  rows: DiffViewRow[];
  /// Lines only in the new text (a changed line counts once).
  added: number;
  /// Lines only in the old text (a changed line counts once).
  removed: number;
  unchanged: number;
  oldLines: number;
  newLines: number;
  edits: number;
}

interface Op {
  kind: 'same' | 'removed' | 'added';
  text: string;
}

/// CRLF and lone CR to LF.
export function normalizeNewlines(text: string): string {
  return text.replace(/\r\n?/g, '\n');
}

function splitLines(text: string): string[] {
  const normalized = normalizeNewlines(text);
  if (normalized === '') return [];
  return normalized.split('\n');
}

/// LCS-based sequence diff with common prefix/suffix trim. Returns null when
/// the trimmed middle product exceeds `maxCells`. Runs of removed/added items
/// keep their original order.
function sequenceOps(a: string[], b: string[], maxCells: number): Op[] | null {
  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start += 1;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA -= 1;
    endB -= 1;
  }
  const midA = a.slice(start, endA);
  const midB = b.slice(start, endB);
  const ops: Op[] = [];
  for (let i = 0; i < start; i += 1) ops.push({ kind: 'same', text: a[i] });
  if (midA.length === 0) {
    for (const text of midB) ops.push({ kind: 'added', text });
  } else if (midB.length === 0) {
    for (const text of midA) ops.push({ kind: 'removed', text });
  } else {
    if (midA.length * midB.length > maxCells) return null;
    const rows = midA.length;
    const cols = midB.length;
    const stride = cols + 1;
    const dp = new Uint32Array((rows + 1) * stride);
    for (let r = rows - 1; r >= 0; r -= 1) {
      for (let c = cols - 1; c >= 0; c -= 1) {
        dp[r * stride + c] =
          midA[r] === midB[c]
            ? dp[(r + 1) * stride + c + 1] + 1
            : Math.max(dp[(r + 1) * stride + c], dp[r * stride + c + 1]);
      }
    }
    let r = 0;
    let c = 0;
    while (r < rows && c < cols) {
      if (midA[r] === midB[c]) {
        ops.push({ kind: 'same', text: midA[r] });
        r += 1;
        c += 1;
      } else if (dp[(r + 1) * stride + c] >= dp[r * stride + c + 1]) {
        ops.push({ kind: 'removed', text: midA[r] });
        r += 1;
      } else {
        ops.push({ kind: 'added', text: midB[c] });
        c += 1;
      }
    }
    while (r < rows) {
      ops.push({ kind: 'removed', text: midA[r] });
      r += 1;
    }
    while (c < cols) {
      ops.push({ kind: 'added', text: midB[c] });
      c += 1;
    }
  }
  for (let i = endA; i < a.length; i += 1) ops.push({ kind: 'same', text: a[i] });
  return ops;
}

function mergeSegments(ops: Op[]): WordSegment[] {
  const segments: WordSegment[] = [];
  for (const op of ops) {
    const last = segments[segments.length - 1];
    if (last !== undefined && last.kind === op.kind) last.text += op.text;
    else segments.push({ kind: op.kind, text: op.text });
  }
  return segments;
}

/// Word-level changes inside one changed line. Falls back to whole-line
/// removed + added segments when the word middle is above the word cell cap.
export function wordDiff(oldLine: string, newLine: string): WordSegment[] {
  const a = oldLine.match(WORD_TOKEN) ?? [];
  const b = newLine.match(WORD_TOKEN) ?? [];
  const ops = sequenceOps(a, b, WORD_MAX_CELLS);
  if (ops === null) {
    return [
      { kind: 'removed', text: oldLine },
      { kind: 'added', text: newLine },
    ];
  }
  return mergeSegments(ops);
}

function collapseRows(rows: DiffRow[], context: number): DiffViewRow[] {
  const keep = new Array<boolean>(rows.length).fill(false);
  rows.forEach((row, idx) => {
    if (row.kind === 'same') return;
    const from = Math.max(0, idx - context);
    const to = Math.min(rows.length - 1, idx + context);
    for (let i = from; i <= to; i += 1) keep[i] = true;
  });
  const out: DiffViewRow[] = [];
  let gap = 0;
  for (let i = 0; i < rows.length; i += 1) {
    if (keep[i]) {
      if (gap > 0) {
        out.push({ kind: 'gap', count: gap });
        gap = 0;
      }
      out.push(rows[i]);
    } else {
      gap += 1;
    }
  }
  if (gap > 0) out.push({ kind: 'gap', count: gap });
  return out;
}

/// Line diff from `oldText` to `newText` with word-level changes inside
/// paired changed lines, plus context-collapsed rows for display.
export function diffText(oldText: string, newText: string): TextDiff {
  const oldLines = splitLines(oldText);
  const newLines = splitLines(newText);
  const ops = sequenceOps(oldLines, newLines, DIFF_MAX_CELLS);
  if (ops === null) {
    return {
      tooLarge: true,
      rows: [],
      added: 0,
      removed: 0,
      unchanged: 0,
      oldLines: oldLines.length,
      newLines: newLines.length,
      edits: 0,
    };
  }
  let added = 0;
  let removed = 0;
  let unchanged = 0;
  for (const op of ops) {
    if (op.kind === 'same') unchanged += 1;
    else if (op.kind === 'removed') removed += 1;
    else added += 1;
  }
  const edits = added + removed;
  if (edits > DIFF_MAX_EDITS) {
    return {
      tooLarge: true,
      rows: [],
      added,
      removed,
      unchanged,
      oldLines: oldLines.length,
      newLines: newLines.length,
      edits,
    };
  }
  if (edits === 0) {
    return {
      tooLarge: false,
      rows: [],
      added: 0,
      removed: 0,
      unchanged,
      oldLines: oldLines.length,
      newLines: newLines.length,
      edits: 0,
    };
  }
  interface LineOp {
    kind: 'same' | 'removed' | 'added';
    text: string;
    oldLine: number | null;
    newLine: number | null;
  }
  const lineOps: LineOp[] = [];
  let oldNo = 1;
  let newNo = 1;
  for (const op of ops) {
    if (op.kind === 'same') {
      lineOps.push({ ...op, oldLine: oldNo, newLine: newNo });
      oldNo += 1;
      newNo += 1;
    } else if (op.kind === 'removed') {
      lineOps.push({ ...op, oldLine: oldNo, newLine: null });
      oldNo += 1;
    } else {
      lineOps.push({ ...op, oldLine: null, newLine: newNo });
      newNo += 1;
    }
  }
  const rows: DiffRow[] = [];
  let i = 0;
  while (i < lineOps.length) {
    const op = lineOps[i];
    if (op.kind === 'same') {
      rows.push({ kind: 'same', oldLine: op.oldLine, newLine: op.newLine, text: op.text });
      i += 1;
      continue;
    }
    const removedRun: LineOp[] = [];
    const addedRun: LineOp[] = [];
    while (i < lineOps.length && lineOps[i].kind !== 'same') {
      const next = lineOps[i];
      if (next.kind === 'removed') removedRun.push(next);
      else addedRun.push(next);
      i += 1;
    }
    const pairs = Math.min(removedRun.length, addedRun.length);
    for (let p = 0; p < pairs; p += 1) {
      rows.push({
        kind: 'changed',
        oldLine: removedRun[p].oldLine,
        newLine: addedRun[p].newLine,
        text: '',
        removedText: removedRun[p].text,
        addedText: addedRun[p].text,
        words: wordDiff(removedRun[p].text, addedRun[p].text),
      });
    }
    for (let p = pairs; p < removedRun.length; p += 1) {
      rows.push({
        kind: 'removed',
        oldLine: removedRun[p].oldLine,
        newLine: null,
        text: removedRun[p].text,
      });
    }
    for (let p = pairs; p < addedRun.length; p += 1) {
      rows.push({
        kind: 'added',
        oldLine: null,
        newLine: addedRun[p].newLine,
        text: addedRun[p].text,
      });
    }
  }
  return {
    tooLarge: false,
    rows: collapseRows(rows, DIFF_CONTEXT_LINES),
    added,
    removed,
    unchanged,
    oldLines: oldLines.length,
    newLines: newLines.length,
    edits,
  };
}
