import type { TextRange } from './code-tokenize';

/// Pure heuristic diagnostics parsers (BN-8, N6 + X10): turn dev-command
/// output into clickable `path:line:col` problems for rustc/cargo, tsc,
/// pytest/Python tracebacks, and a generic `path:line` fallback.
/// Labelled as heuristics — unknown lines remain plain output; no LSP claim.

export type DiagnosticSeverity = 'error' | 'warning' | 'info';
export type DiagnosticSource = 'rustc' | 'tsc' | 'pytest' | 'generic';

export interface DiagnosticItem {
  path: string;
  line: number;
  col: number | null;
  severity: DiagnosticSeverity;
  message: string;
  source: DiagnosticSource;
}

/// Alias used by the CodeMirror 6 config layer (BI-3).
export type CodeDiagnostic = DiagnosticItem;

export const MAX_DIAGNOSTICS = 500;

export function normalizeDiagnosticPath(rawPath: string, workingDir = ''): string {
  const cleaned = rawPath.trim().replace(/\\/g, '/').replace(/^\.\//, '');
  if (cleaned === '') return '';
  const dir = workingDir.trim().replace(/\\/g, '/').replace(/^\/+|\/+$/g, '');
  if (dir === '' || cleaned.startsWith('/') || cleaned.startsWith(`${dir}/`)) {
    return cleaned;
  }
  return `${dir}/${cleaned}`;
}

function classifySeverity(text: string): DiagnosticSeverity {
  const lower = text.toLowerCase();
  if (/\b(error|failed|exception|fatal)\b|[a-z0-9_]+(?:error|exception)\b/.test(lower)) {
    return 'error';
  }
  if (/\b(warn|warning|deprecated)\b|[a-z0-9_]+warning\b/.test(lower)) {
    return 'warning';
  }
  return 'info';
}

function looksLikePath(candidate: string): boolean {
  if (candidate === '' || candidate.includes('://') || candidate.startsWith('http')) return false;
  if (/^\d+$/.test(candidate)) return false;
  // Require either a path separator or a file extension (e.g. foo.rs, Makefile not matched unless path-like).
  return candidate.includes('/') || /\.[a-zA-Z0-9]{1,8}$/.test(candidate);
}

/// Parse dev-command stdout/stderr into deduplicated, capped diagnostics.
export function parseDiagnostics(output: string, workingDir = ''): DiagnosticItem[] {
  const lines = output.replace(/\r\n?/g, '\n').split('\n');
  const results: DiagnosticItem[] = [];
  const seen = new Set<string>();

  const push = (item: DiagnosticItem) => {
    if (results.length >= MAX_DIAGNOSTICS) return;
    const normPath = normalizeDiagnosticPath(item.path, workingDir);
    if (normPath === '' || !Number.isInteger(item.line) || item.line < 1) return;
    const cleanMsg = item.message.trim() || 'Diagnostic';
    const key = `${normPath}:${item.line}:${item.col ?? ''}:${item.severity}:${cleanMsg}`;
    if (seen.has(key)) return;
    seen.add(key);
    results.push({ ...item, path: normPath, message: cleanMsg });
  };

  let pendingRust: { severity: DiagnosticSeverity; message: string } | null = null;

  for (let i = 0; i < lines.length; i += 1) {
    if (results.length >= MAX_DIAGNOSTICS) break;
    const raw = lines[i];
    const trimmed = raw.trim();

    // 1. rustc / cargo header: `error[E0308]: ...` or `warning: ...`
    const rustHeader = trimmed.match(/^(error|warning)(?:\[[^\]]+\])?:\s+(.+)$/);
    if (rustHeader && !trimmed.includes('could not compile') && !trimmed.includes('generated ')) {
      pendingRust = {
        severity: rustHeader[1] === 'error' ? 'error' : 'warning',
        message: rustHeader[2],
      };
      continue;
    }
    const rustLoc = trimmed.match(/^-->\s+(.+):(\d+):(\d+)$/);
    if (rustLoc) {
      const path = rustLoc[1].trim();
      const line = Number(rustLoc[2]);
      const col = Number(rustLoc[3]);
      push({
        path,
        line,
        col,
        severity: pendingRust?.severity ?? 'error',
        message: pendingRust?.message ?? 'Compiler diagnostic',
        source: 'rustc',
      });
      pendingRust = null;
      continue;
    }
    if (trimmed === '') {
      pendingRust = null;
    }

    // 2. tsc default format: `src/app.ts(12,5): error TS2322: ...`
    const tscParen = trimmed.match(/^(.+?)\((\d+),(\d+)\):\s+(error|warning)\s+(TS\d+:\s*.+)$/);
    if (tscParen && looksLikePath(tscParen[1])) {
      push({
        path: tscParen[1],
        line: Number(tscParen[2]),
        col: Number(tscParen[3]),
        severity: tscParen[4] === 'error' ? 'error' : 'warning',
        message: tscParen[5],
        source: 'tsc',
      });
      continue;
    }

    // 3. tsc --pretty format: `src/app.ts:12:5 - error TS2322: ...`
    const tscPretty = trimmed.match(/^(.+?):(\d+):(\d+)\s+-\s+(error|warning)\s+(TS\d+:\s*.+)$/);
    if (tscPretty && looksLikePath(tscPretty[1])) {
      push({
        path: tscPretty[1],
        line: Number(tscPretty[2]),
        col: Number(tscPretty[3]),
        severity: tscPretty[4] === 'error' ? 'error' : 'warning',
        message: tscPretty[5],
        source: 'tsc',
      });
      continue;
    }

    // 4. Python / pytest traceback: `File "tests/test_a.py", line 19, in test_fn`
    const pyTrace = trimmed.match(/^File "([^"]+)", line (\d+)(?:, in (.+))?$/);
    if (pyTrace && looksLikePath(pyTrace[1])) {
      let msg = pyTrace[3] ? `in ${pyTrace[3]}` : 'Python traceback';
      // Look ahead 1-2 lines for an exception summary (e.g. `AssertionError: ...`).
      for (let k = i + 1; k <= Math.min(i + 2, lines.length - 1); k += 1) {
        const next = lines[k].trim();
        if (/^[A-Za-z_][A-Za-z0-9_.]*(?:Error|Exception|Warning)(?::.*)?$/.test(next)) {
          msg = next;
          break;
        }
      }
      push({
        path: pyTrace[1],
        line: Number(pyTrace[2]),
        col: null,
        severity: classifySeverity(msg) === 'info' ? 'error' : classifySeverity(msg),
        message: msg,
        source: 'pytest',
      });
      continue;
    }

    // 5. Generic `path:line(:col)?: message` fallback (also covers pytest --tb=line).
    const generic = trimmed.match(/^([^\s:()]+):(\d+)(?::(\d+))?:\s+(.+)$/);
    if (generic && looksLikePath(generic[1])) {
      const path = generic[1];
      const line = Number(generic[2]);
      const col = generic[3] ? Number(generic[3]) : null;
      const msg = generic[4];
      const isPytest = path.endsWith('.py') && /(Error|AssertionError|FAILED)/.test(msg);
      push({
        path,
        line,
        col,
        severity: classifySeverity(msg),
        message: msg,
        source: isPytest ? 'pytest' : 'generic',
      });
    }
  }

  return results;
}

export function diagnosticsForFile(diagnostics: DiagnosticItem[], relativePath: string): DiagnosticItem[] {
  const target = normalizeDiagnosticPath(relativePath);
  return diagnostics.filter((d) => {
    const p = normalizeDiagnosticPath(d.path);
    return p === target || (p.endsWith(`/${target}`) && !target.startsWith('/'));
  });
}

/// Map 1-based line numbers to highest severity ('error' wins over 'warning' > 'info').
export function diagnosticSeverityByLine(diagnostics: DiagnosticItem[]): Map<number, DiagnosticSeverity> {
  const rank: Record<DiagnosticSeverity, number> = { error: 3, warning: 2, info: 1 };
  const map = new Map<number, DiagnosticSeverity>();
  for (const d of diagnostics) {
    const existing = map.get(d.line);
    if (!existing || rank[d.severity] > rank[existing]) {
      map.set(d.line, d.severity);
    }
  }
  return map;
}

/// Compute non-whitespace line character ranges in `text` for diagnostics so
/// the highlight overlay can render squiggle underlines (X10).
export function diagnosticTextRanges(text: string, diagnostics: DiagnosticItem[]): TextRange[] {
  if (diagnostics.length === 0 || text === '') return [];
  const wantedLines = new Set<number>(diagnostics.map((d) => d.line));
  const ranges: TextRange[] = [];
  let lineNum = 1;
  let lineStart = 0;
  for (let i = 0; i <= text.length; i += 1) {
    if (i === text.length || text[i] === '\n') {
      if (wantedLines.has(lineNum)) {
        const lineStr = text.slice(lineStart, i);
        const leading = lineStr.search(/\S/);
        if (leading >= 0) {
          const endTrim = lineStr.trimEnd().length;
          ranges.push({ start: lineStart + leading, end: lineStart + endTrim });
        }
      }
      lineNum += 1;
      lineStart = i + 1;
    }
  }
  return ranges;
}

// ---------- Same-window reactive diagnostics store per repo ----------

export interface RepoDiagnosticsSnapshot {
  repoId: string;
  commandName: string;
  updatedAt: number;
  items: DiagnosticItem[];
}

const repoDiagnostics = new Map<string, RepoDiagnosticsSnapshot>();
const listeners = new Set<(repoId: string) => void>();

export function setRepoDiagnostics(repoId: string, commandName: string, items: DiagnosticItem[]): void {
  repoDiagnostics.set(repoId, {
    repoId,
    commandName,
    updatedAt: Date.now(),
    items,
  });
  for (const fn of listeners) fn(repoId);
}

export function getRepoDiagnostics(repoId: string): RepoDiagnosticsSnapshot | null {
  return repoDiagnostics.get(repoId) ?? null;
}

export function clearRepoDiagnostics(repoId: string): void {
  repoDiagnostics.delete(repoId);
  for (const fn of listeners) fn(repoId);
}

export function subscribeRepoDiagnostics(
  repoId: string,
  onChange: (snap: RepoDiagnosticsSnapshot | null) => void,
): () => void {
  const handler = (changedRepoId: string) => {
    if (changedRepoId === repoId) onChange(getRepoDiagnostics(repoId));
  };
  listeners.add(handler);
  return () => {
    listeners.delete(handler);
  };
}
