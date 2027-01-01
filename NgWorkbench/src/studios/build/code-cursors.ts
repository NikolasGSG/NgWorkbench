/// Pure multi-cursor / column-selection edit math for the Build editor
/// (BN-6). The textarea owns one native selection; extra selections are
/// applied right-to-left on the next edit keystroke so offsets stay valid.

export interface SelRange {
  start: number;
  end: number;
}

export interface EditResult {
  text: string;
  /** Collapsed cursor offset per applied selection, in selection order. */
  cursors: number[];
}

function sorted(ranges: readonly SelRange[]): SelRange[] {
  return ranges
    .map((r) => ({ start: Math.min(r.start, r.end), end: Math.max(r.start, r.end) }))
    .sort((a, b) => a.start - b.start || a.end - b.end);
}

/// Replace every selection with `insert`. Mutations apply right-to-left so
/// original offsets stay valid; reported cursors include the net delta of
/// all earlier selections.
export function applyInsert(text: string, selections: readonly SelRange[], insert: string): EditResult {
  const ordered = sorted(selections);
  const deltaBefore: number[] = [];
  let acc = 0;
  for (const r of ordered) {
    deltaBefore.push(acc);
    acc += insert.length - (r.end - r.start);
  }
  let next = text;
  const cursors: number[] = new Array(ordered.length);
  for (let i = ordered.length - 1; i >= 0; i -= 1) {
    const r = ordered[i];
    next = next.slice(0, r.start) + insert + next.slice(r.end);
    cursors[i] = r.start + insert.length + deltaBefore[i];
  }
  return { text: next, cursors };
}

/// Backspace across all selections (delete range, else the char before).
export function applyDeleteBackward(text: string, selections: readonly SelRange[]): EditResult {
  const ordered = sorted(selections);
  const delStarts = ordered.map((r) => (r.start === r.end ? Math.max(0, r.start - 1) : r.start));
  const deltaBefore: number[] = [];
  let acc = 0;
  for (let i = 0; i < ordered.length; i += 1) {
    deltaBefore.push(acc);
    acc -= ordered[i].end - delStarts[i];
  }
  let next = text;
  const cursors: number[] = new Array(ordered.length);
  for (let i = ordered.length - 1; i >= 0; i -= 1) {
    const delStart = delStarts[i];
    next = next.slice(0, delStart) + next.slice(ordered[i].end);
    cursors[i] = delStart + deltaBefore[i];
  }
  return { text: next, cursors };
}

/// Delete key across all selections (delete range, else the char after).
export function applyDeleteForward(text: string, selections: readonly SelRange[]): EditResult {
  const ordered = sorted(selections);
  const delEnds = ordered.map((r) => (r.start === r.end ? Math.min(text.length, r.end + 1) : r.end));
  const deltaBefore: number[] = [];
  let acc = 0;
  for (let i = 0; i < ordered.length; i += 1) {
    deltaBefore.push(acc);
    acc -= delEnds[i] - ordered[i].start;
  }
  let next = text;
  const cursors: number[] = new Array(ordered.length);
  for (let i = ordered.length - 1; i >= 0; i -= 1) {
    next = next.slice(0, ordered[i].start) + next.slice(delEnds[i]);
    cursors[i] = ordered[i].start + deltaBefore[i];
  }
  return { text: next, cursors };
}

/// Next occurrence range of `word` strictly after `afterOffset` (wrapping),
/// skipping ranges already in `existing` (by start offset).
export function nextOccurrenceRange(
  text: string,
  word: string,
  afterOffset: number,
  existing: readonly SelRange[],
): SelRange | null {
  if (word === '') return null;
  const taken = new Set(existing.map((r) => r.start));
  const candidates: SelRange[] = [];
  let from = 0;
  for (;;) {
    const idx = text.indexOf(word, from);
    if (idx === -1) break;
    candidates.push({ start: idx, end: idx + word.length });
    from = idx + Math.max(1, word.length);
  }
  const ordered = [...candidates.filter((c) => c.start > afterOffset), ...candidates.filter((c) => c.start <= afterOffset)];
  return ordered.find((c) => !taken.has(c.start)) ?? null;
}

/// Column (rectangular) selection ranges between two offsets: one range per
/// line between the anchor and focus lines, clamped to each line's length.
export function columnSelections(text: string, anchorOffset: number, focusOffset: number): SelRange[] {
  const lines = text.split('\n');
  const starts: number[] = [];
  let at = 0;
  for (const line of lines) {
    starts.push(at);
    at += line.length + 1;
  }
  const locate = (offset: number): { line: number; col: number } => {
    const clamped = Math.max(0, Math.min(offset, text.length));
    let line = 0;
    while (line + 1 < starts.length && starts[line + 1] <= clamped) line += 1;
    return { line, col: clamped - starts[line] };
  };
  const a = locate(anchorOffset);
  const b = locate(focusOffset);
  const top = Math.min(a.line, b.line);
  const bottom = Math.max(a.line, b.line);
  const left = Math.min(a.col, b.col);
  const right = Math.max(a.col, b.col);
  const ranges: SelRange[] = [];
  for (let line = top; line <= bottom; line += 1) {
    const lineStart = starts[line];
    const lineLen = lines[line].length;
    const s = lineStart + Math.min(left, lineLen);
    const e = lineStart + Math.min(right, lineLen);
    ranges.push({ start: s, end: Math.max(s, e) });
  }
  return ranges;
}
