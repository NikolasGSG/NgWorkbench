/// One-shot file-open context (BN-4, X6): a view that opens a repo file as a
/// workspace tab can stash a label ("opened from issue …") that the file
/// surface consumes once and shows as a context chip. Same-window only —
/// cross-window opens simply show no chip (documented in the usage guide).

export type FileContextKind = 'task' | 'commit' | 'issue' | 'diagnostic' | 'snippet' | 'release' | 'reference';

export interface FileContext {
  kind: FileContextKind;
  /** Entity id for kind-specific actions (task id opens the task tab). */
  id: string;
  label: string;
  /** Repo-relative path this context belongs to. */
  path: string;
  /** Optional 1-based line number to jump to once the file loads. */
  line?: number;
}

let pending: FileContext | null = null;

export function setPendingFileContext(ctx: FileContext): void {
  pending = ctx;
}

/// Consume the pending context when it targets `path`; otherwise leave it
/// (another tab may still consume it) and return null.
export function takePendingFileContext(path: string): FileContext | null {
  if (pending === null || pending.path !== path) return null;
  const taken = pending;
  pending = null;
  return taken;
}

export function clearPendingFileContext(): void {
  pending = null;
}
