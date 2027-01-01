/// Pure snippet helpers for the Build code surface (BN-4, X4): VS-Code-style
/// tabstops (`$1`, `${1:default}`, `$0`) and language guessing from paths.

export interface Tabstop {
  start: number;
  end: number;
  /** 1-based stop index; 0 is the final cursor position. */
  index: number;
}

export interface TabstopResult {
  text: string;
  stops: Tabstop[];
}

const TABSTOP_RE = /\$\{(\d+):([^}]*)\}|\$(\d+)/g;

/// Expand tabstops in snippet code: placeholders become their default text
/// (or empty), and the stop ranges (in the expanded text) are returned in
/// tab order — `$1..$9` ascending, `$0` last.
export function applyTabstops(code: string): TabstopResult {
  const stops: Tabstop[] = [];
  let out = '';
  let last = 0;
  let m: RegExpExecArray | null;
  TABSTOP_RE.lastIndex = 0;
  while ((m = TABSTOP_RE.exec(code)) !== null) {
    out += code.slice(last, m.index);
    const index = Number(m[1] ?? m[3]);
    const replacement = m[2] ?? '';
    const start = out.length;
    out += replacement;
    stops.push({ start, end: out.length, index });
    last = m.index + m[0].length;
  }
  out += code.slice(last);
  stops.sort((a, b) => {
    const ai = a.index === 0 ? Number.MAX_SAFE_INTEGER : a.index;
    const bi = b.index === 0 ? Number.MAX_SAFE_INTEGER : b.index;
    return ai - bi || a.start - b.start;
  });
  // A `$0` may be absent; callers fall back to the end of the insertion.
  return { text: out, stops };
}

const EXTENSION_LANGUAGES: Record<string, string> = {
  rs: 'rust',
  ts: 'typescript',
  tsx: 'typescriptreact',
  js: 'javascript',
  jsx: 'javascriptreact',
  py: 'python',
  go: 'go',
  java: 'java',
  c: 'c',
  h: 'c',
  cpp: 'cpp',
  cc: 'cpp',
  cs: 'csharp',
  rb: 'ruby',
  php: 'php',
  sh: 'shell',
  bash: 'shell',
  zsh: 'shell',
  html: 'html',
  css: 'css',
  json: 'json',
  toml: 'toml',
  yaml: 'yaml',
  yml: 'yaml',
  md: 'markdown',
  sql: 'sql',
  swift: 'swift',
  kt: 'kotlin',
  scala: 'scala',
  lua: 'lua',
  vue: 'vue',
};

/// Best-effort language label for a repo file path (snippet defaults).
export function languageForPath(path: string): string {
  const base = path.split('/').pop() ?? path;
  const dot = base.lastIndexOf('.');
  if (dot <= 0) return '';
  return EXTENSION_LANGUAGES[base.slice(dot + 1).toLowerCase()] ?? '';
}

/// Parse a snippet source reference like `src/main.rs:42` into path+line.
export function parseSourceRef(ref: string): { path: string; line: number | null } | null {
  const trimmed = ref.trim();
  if (trimmed === '') return null;
  const m = /^(.*):(\d+)$/.exec(trimmed);
  if (m && m[1].includes('.')) return { path: m[1], line: Number(m[2]) };
  return { path: trimmed, line: null };
}
