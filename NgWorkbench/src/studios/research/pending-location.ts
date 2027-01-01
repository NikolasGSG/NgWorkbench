/// One-shot "open this note at line N" hand-off from Research search (U1).
/// Module-local on purpose: TabRef stays the shared `{entity_type,
/// entity_id}` shape, and the editor consumes the entry on load.

const pending = new Map<string, number>();

export function setPendingLine(noteId: string, line: number): void {
  pending.set(noteId, line);
}

export function consumePendingLine(noteId: string): number | null {
  const line = pending.get(noteId);
  if (line === undefined) return null;
  pending.delete(noteId);
  return line;
}
