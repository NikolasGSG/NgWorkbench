/// Pure helpers for the Build code surface (BN-2+): file-tree building,
/// build_file tab-id codec, and editor position math. No React, no IPC.
import type { RepoFileEntry } from '../../core-api/types';

export interface FileTreeNode {
  name: string;
  path: string;
  kind: 'dir' | 'file';
  children: FileTreeNode[];
  entry: RepoFileEntry | null;
}

/// Encode a build_file tab id: `"<repo_id>::<relative_path>"`.
export function buildFileTabId(repoId: string, relativePath: string): string {
  return `${repoId}::${relativePath}`;
}

export function parseBuildFileTabId(tabId: string): { repoId: string; path: string } | null {
  const sep = tabId.indexOf('::');
  if (sep <= 0 || sep + 2 >= tabId.length) return null;
  return { repoId: tabId.slice(0, sep), path: tabId.slice(sep + 2) };
}

function compareNodes(a: FileTreeNode, b: FileTreeNode): number {
  if (a.kind !== b.kind) return a.kind === 'dir' ? -1 : 1;
  if (a.name < b.name) return -1;
  if (a.name > b.name) return 1;
  return 0;
}

/// Build a nested tree from flat repo file entries and optional explicit
/// directories (so newly created empty folders appear). Siblings sort
/// directories-first, then by name.
export function buildFileTree(
  entries: readonly RepoFileEntry[],
  extraDirs: readonly string[] = [],
): FileTreeNode[] {
  const roots: FileTreeNode[] = [];
  const byPath = new Map<string, FileTreeNode>();

  const ensureDir = (path: string): FileTreeNode => {
    const existing = byPath.get(path);
    if (existing) return existing;
    const name = path.split('/').pop() ?? path;
    const node: FileTreeNode = { name, path, kind: 'dir', children: [], entry: null };
    byPath.set(path, node);
    const parentPath = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '';
    if (parentPath) ensureDir(parentPath).children.push(node);
    else roots.push(node);
    return node;
  };

  for (const dir of extraDirs) {
    const clean = dir.split('/').filter((s) => s !== '').join('/');
    if (clean !== '') ensureDir(clean);
  }

  for (const entry of entries) {
    const segments = entry.path.split('/').filter((s) => s !== '');
    if (segments.length === 0) continue;
    const fileName = segments[segments.length - 1];
    const node: FileTreeNode = {
      name: fileName,
      path: entry.path,
      kind: 'file',
      children: [],
      entry,
    };
    if (segments.length === 1) {
      roots.push(node);
    } else {
      ensureDir(segments.slice(0, -1).join('/')).children.push(node);
    }
  }

  const sortDeep = (nodes: FileTreeNode[]) => {
    nodes.sort(compareNodes);
    for (const n of nodes) sortDeep(n.children);
  };
  sortDeep(roots);
  return roots;
}

/// All directory paths in a tree, depth-first (for default expansion).
export function treeDirPaths(nodes: readonly FileTreeNode[]): string[] {
  const out: string[] = [];
  const walk = (list: readonly FileTreeNode[]) => {
    for (const n of list) {
      if (n.kind === 'dir') {
        out.push(n.path);
        walk(n.children);
      }
    }
  };
  walk(nodes);
  return out;
}

/// 1-based line/column for a character offset (offset clamped to text).
export function lineColAt(text: string, offset: number): { line: number; col: number } {
  const clamped = Math.max(0, Math.min(offset, text.length));
  const before = text.slice(0, clamped);
  const lines = before.split('\n');
  return { line: lines.length, col: lines[lines.length - 1].length + 1 };
}

/// Character offset at the start of a 1-based line (clamped to the last line).
export function offsetAtLine(text: string, line1Based: number): number {
  const target = Math.max(1, Math.floor(line1Based));
  let idx = 0;
  for (let line = 1; line < target; line += 1) {
    const next = text.indexOf('\n', idx);
    if (next === -1) return idx; // beyond EOF: start of the last line
    idx = next + 1;
  }
  return idx;
}

/// UTF-8 byte length of a string.
export function utf8ByteLength(text: string): number {
  return new TextEncoder().encode(text).length;
}
