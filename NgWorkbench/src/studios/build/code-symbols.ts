/// Pure heuristic symbol extraction for the Build code surface (BN-4, X1).
/// Line-based patterns for common declarations; this is explicitly not an
/// LSP — results are labelled heuristics in the UI.

export type SymbolKind = 'function' | 'class' | 'interface' | 'type' | 'const' | 'method';

export interface CodeSymbol {
  name: string;
  kind: SymbolKind;
  /** 1-based line number. */
  line: number;
}

const KEYWORDS_NOT_METHODS = new Set([
  'if', 'for', 'while', 'switch', 'catch', 'return', 'else', 'do', 'new', 'typeof',
]);

interface Rule {
  re: RegExp;
  kind: SymbolKind;
}

const RULES: Rule[] = [
  { re: /\b(?:async\s+)?function\s+([A-Za-z_$][\w$]*)/, kind: 'function' },
  { re: /\bfn\s+([A-Za-z_$][\w$]*)/, kind: 'function' },
  { re: /\bdef\s+([A-Za-z_$][\w$]*)/, kind: 'function' },
  { re: /\bclass\s+([A-Za-z_$][\w$]*)/, kind: 'class' },
  { re: /\binterface\s+([A-Za-z_$][\w$]*)/, kind: 'interface' },
  { re: /\b(?:type|struct|trait|enum)\s+([A-Za-z_$][\w$]*)/, kind: 'type' },
  { re: /\b(?:const|let|var)\s+([A-Za-z_$][\w$]*)\s*=/, kind: 'const' },
  { re: /\bpub(?:\([^)]*\))?\s+(?:async\s+)?fn\s+([A-Za-z_$][\w$]*)/, kind: 'function' },
];

const METHOD_RE = /^\s*(?:pub\s+|async\s+|static\s+)*([A-Za-z_$][\w$]*)\s*\([^)]*\)\s*(?:->\s*[^{]+)?\{/;

/// Extract symbols in line order (heuristic, deduped by line+name).
export function extractSymbols(text: string): CodeSymbol[] {
  const out: CodeSymbol[] = [];
  const seen = new Set<string>();
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const lineNo = i + 1;
    let matched = false;
    for (const rule of RULES) {
      const m = rule.re.exec(line);
      if (m) {
        const key = `${lineNo}:${m[1]}`;
        if (!seen.has(key)) {
          seen.add(key);
          out.push({ name: m[1], kind: rule.kind, line: lineNo });
        }
        matched = true;
        break;
      }
    }
    if (matched) continue;
    const method = METHOD_RE.exec(line);
    if (method && !KEYWORDS_NOT_METHODS.has(method[1])) {
      const key = `${lineNo}:${method[1]}`;
      if (!seen.has(key)) {
        seen.add(key);
        out.push({ name: method[1], kind: 'method', line: lineNo });
      }
    }
  }
  return out;
}

/// The last symbol at or before a 1-based line (breadcrumb "current symbol").
export function symbolForLine(symbols: readonly CodeSymbol[], line1Based: number): CodeSymbol | null {
  let current: CodeSymbol | null = null;
  for (const s of symbols) {
    if (s.line <= line1Based) current = s;
    else break;
  }
  return current;
}

export const SYMBOL_KIND_LABELS: Record<SymbolKind, string> = {
  function: 'fn',
  class: 'class',
  interface: 'interface',
  type: 'type',
  const: 'const',
  method: 'method',
};
