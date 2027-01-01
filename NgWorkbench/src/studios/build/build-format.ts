/// Pure formatting, labels, and validation helpers for the Build studio
/// (Stage D). No React, no IPC. The dev-command tokenizer mirrors the Rust
/// `parse_dev_command` in `core/build.rs` for the consent preview; the Rust
/// parser remains authoritative at save and run time.
import type {
  GitFileStatus,
  GitCommit,
  BuildSnippet,
  ReleaseCheck,
} from '../../core-api/types';

export const SEVERITY_LABELS: Record<string, string> = {
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  critical: 'Critical',
};

export const ISSUE_STATUS_LABELS: Record<string, string> = {
  open: 'Open',
  in_progress: 'In progress',
  resolved: 'Resolved',
  closed: 'Closed',
};

export const ISSUE_STATUSES = ['open', 'in_progress', 'resolved', 'closed'] as const;

export const RELEASE_STATUS_LABELS: Record<string, string> = {
  planned: 'Planned',
  released: 'Released',
  archived: 'Archived',
};

export const MATCH_RULE_LABELS: Record<string, string> = {
  manual: 'Manual links only',
  task_id_in_subject: 'Task id in commit subject (#short-id)',
  title_in_subject: 'Task title in commit subject',
};

export const GIT_CATEGORY_LABELS: Record<string, string> = {
  staged: 'Staged',
  unstaged: 'Unstaged',
  staged_and_unstaged: 'Staged + unstaged',
  untracked: 'Untracked',
  conflicted: 'Conflicted',
};

export interface GitFileCounts {
  staged: number;
  unstaged: number;
  untracked: number;
  conflicted: number;
  total: number;
}

/// Count changed files. A `staged_and_unstaged` file counts in both buckets.
export function summarizeGitFiles(files: readonly GitFileStatus[]): GitFileCounts {
  const counts: GitFileCounts = { staged: 0, unstaged: 0, untracked: 0, conflicted: 0, total: 0 };
  for (const f of files) {
    counts.total += 1;
    switch (f.category) {
      case 'staged':
        counts.staged += 1;
        break;
      case 'unstaged':
        counts.unstaged += 1;
        break;
      case 'staged_and_unstaged':
        counts.staged += 1;
        counts.unstaged += 1;
        break;
      case 'untracked':
        counts.untracked += 1;
        break;
      case 'conflicted':
        counts.conflicted += 1;
        break;
      default:
        break;
    }
  }
  return counts;
}

/// First 8 chars of a commit hash (display shortening).
export function shortId(id: string): string {
  return id.slice(0, 8);
}

/// The `#xxxxxxxx` commit-subject tag for a task: the last 8 chars of its
/// id. The tail is random; the UUIDv7 prefix is a timestamp shared by tasks
/// created in the same minute. Mirrors Rust `short_id` in `core/build.rs`.
export function taskTagId(id: string): string {
  return id.slice(-8);
}

/// One-line display for a changed file: `path` or `orig → path` for renames.
export function gitFileLabel(file: GitFileStatus): string {
  return file.orig_path ? `${file.orig_path} → ${file.path}` : file.path;
}

/// Branch label for the status header, including detached/ahead/behind notes.
export function gitBranchLabel(status: {
  branch: string | null;
  detached: boolean;
  head_short: string | null;
  ahead: number;
  behind: number;
}): string {
  const bits: string[] = [];
  if (status.branch) bits.push(status.branch);
  else if (status.detached) bits.push(`detached${status.head_short ? ` at ${status.head_short}` : ''}`);
  else bits.push('no branch');
  if (status.ahead > 0) bits.push(`ahead ${status.ahead}`);
  if (status.behind > 0) bits.push(`behind ${status.behind}`);
  return bits.join(' · ');
}

/// Validate a title-like field the way the Rust records do (trim, non-empty,
/// ≤120 chars). Returns an error message or null.
export function validateBuildTitle(title: string, field = 'Title'): string | null {
  const trimmed = title.trim();
  if (trimmed === '') return `${field} must not be empty.`;
  if ([...trimmed].length > 120) return `${field} is too long (max 120 characters).`;
  return null;
}

/// Validate a commit hash input (7–40 hex chars). Returns the normalized
/// lowercase hash or null.
export function normalizeCommitHashInput(raw: string): string | null {
  const trimmed = raw.trim().toLowerCase();
  return /^[0-9a-f]{7,40}$/.test(trimmed) ? trimmed : null;
}

/// Format a run duration measured in milliseconds.
export function formatDurationMs(ms: number): string {
  if (!Number.isFinite(ms) || ms < 0) return '—';
  if (ms < 1000) return `${Math.round(ms)} ms`;
  const seconds = ms / 1000;
  if (seconds < 60) return `${seconds.toFixed(1).replace(/\.0$/, '')} s`;
  const minutes = Math.floor(seconds / 60);
  const secs = Math.round(seconds % 60);
  return `${minutes} min ${secs} s`;
}

/// Whether a snippet matches the filter box (title, language, code, source).
export function snippetMatchesFilter(snippet: BuildSnippet, query: string): boolean {
  const needle = query.trim().toLowerCase();
  if (needle === '') return true;
  const haystacks = [snippet.title, snippet.language, snippet.code, snippet.source_ref];
  return haystacks.some((h) => h.toLowerCase().includes(needle));
}

/// Parse a release `checks_json` string for display; invalid input yields [].
export function parseReleaseChecksDisplay(json: string): ReleaseCheck[] {
  try {
    const parsed: unknown = JSON.parse(json);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (c): c is ReleaseCheck =>
        typeof c === 'object' &&
        c !== null &&
        typeof (c as ReleaseCheck).label === 'string' &&
        typeof (c as ReleaseCheck).done === 'boolean',
    );
  } catch {
    return [];
  }
}

/// Count of completed checks out of the total, e.g. `2 of 5 checks done`.
export function releaseChecksSummary(checks: readonly ReleaseCheck[]): string {
  const done = checks.filter((c) => c.done).length;
  return `${done} of ${checks.length} checks done`;
}

export type DevCommandParse =
  | { ok: true; argv: string[] }
  | { ok: false; error: string };

const MAX_COMMAND_CHARS = 2000;
const MAX_COMMAND_TOKENS = 32;
const MAX_TOKEN_CHARS = 512;
const OPERATOR_TOKENS = new Set([';', '&&', '||', '|', '&', '>', '>>', '<', '`']);
const OPERATOR_MESSAGE =
  "Shell operators (';', '&&', '|', '>', '<', backticks, '$(…)') are not allowed — quote them as literal arguments if they are data.";

function fail(error: string): DevCommandParse {
  return { ok: false, error };
}

/// Mirror of the Rust dev-command tokenizer (preview only; Rust re-parses).
export function parseDevCommandPreview(input: string): DevCommandParse {
  if (input.trim() === '') return fail('Command must not be empty.');
  if ([...input].length > MAX_COMMAND_CHARS) {
    return fail(`Command is too long (max ${MAX_COMMAND_CHARS} characters).`);
  }
  if (/[\n\r\0]/.test(input)) return fail('Command must be a single line.');

  const chars = [...input];
  const tokens: string[] = [];
  let current = '';
  let inToken = false;
  let i = 0;
  while (i < chars.length) {
    const c = chars[i];
    if (c === ' ' || c === '\t') {
      if (inToken) {
        tokens.push(current);
        current = '';
        inToken = false;
      }
      i += 1;
    } else if (c === "'") {
      inToken = true;
      i += 1;
      let closed = false;
      while (i < chars.length) {
        if (chars[i] === "'") {
          closed = true;
          i += 1;
          break;
        }
        current += chars[i];
        i += 1;
      }
      if (!closed) return fail('Command has an unterminated single quote.');
    } else if (c === '"') {
      inToken = true;
      i += 1;
      let closed = false;
      while (i < chars.length) {
        const d = chars[i];
        if (d === '"') {
          closed = true;
          i += 1;
          break;
        }
        if (d === '\\' && i + 1 < chars.length && (chars[i + 1] === '"' || chars[i + 1] === '\\')) {
          current += chars[i + 1];
          i += 2;
          continue;
        }
        current += d;
        i += 1;
      }
      if (!closed) return fail('Command has an unterminated double quote.');
    } else if (c === '\\') {
      if (i + 1 >= chars.length) return fail("Command ends with a dangling '\\'.");
      inToken = true;
      current += chars[i + 1];
      i += 2;
    } else if (c === ';' || c === '|' || c === '&' || c === '<' || c === '>' || c === '`') {
      return fail(OPERATOR_MESSAGE);
    } else if (c === '$' && chars[i + 1] === '(') {
      return fail(OPERATOR_MESSAGE);
    } else {
      inToken = true;
      current += c;
      i += 1;
    }
  }
  if (inToken) tokens.push(current);
  if (tokens.length === 0) return fail('Command must not be empty.');
  if (tokens.length > MAX_COMMAND_TOKENS) {
    return fail(`Command has too many arguments (max ${MAX_COMMAND_TOKENS}).`);
  }
  for (const token of tokens) {
    if ([...token].length > MAX_TOKEN_CHARS) {
      return fail(`Command argument is too long (max ${MAX_TOKEN_CHARS} characters).`);
    }
    if (OPERATOR_TOKENS.has(token)) return fail(OPERATOR_MESSAGE);
  }
  return { ok: true, argv: tokens };
}

/// Display a parsed command exactly as it would run: argv joined by spaces,
/// with tokens containing spaces shown quoted (display only).
export function formatArgv(argv: readonly string[]): string {
  return argv
    .map((a) => (a === '' || /[\s"]/.test(a) ? JSON.stringify(a) : a))
    .join(' ');
}

/// The commit hash a link form should store for a picked recent commit.
export function commitHashOf(commit: GitCommit): string {
  return commit.hash;
}
