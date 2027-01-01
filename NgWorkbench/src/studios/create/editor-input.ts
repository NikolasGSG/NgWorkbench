/// Pure editor input helpers (E3, plan §6.1): CRLF/CR→LF, trailing-space
/// policy, 2 MiB byte overage and paste guard, line/column helper, and
/// single-line flattening. No React, no IPC.
import { formatBytes, utf8ByteLength } from './container-format';
import { trimTrailingLineSpaces } from './editor-settings';

export const MAX_EDITOR_BYTES = 2 * 1024 * 1024;

/// CRLF and bare CR line endings become LF; LF text is unchanged.
export function normalizeNewlines(text: string): string {
  return text.replace(/\r\n?/g, '\n');
}

/// Trailing-space policy shared by saves: trim line ends only when enabled.
export function applyTrailingSpacePolicy(text: string, trimTrailingSpaces: boolean): string {
  return trimTrailingSpaces ? trimTrailingLineSpaces(text) : text;
}

/// UTF-8 bytes above the editor limit (0 when the text fits).
export function editorByteOverage(text: string, limit = MAX_EDITOR_BYTES): number {
  return Math.max(0, utf8ByteLength(text) - limit);
}

/// Persistent alert text for text over the 2 MiB editor limit.
export function overLimitMessage(overage: number, limit = MAX_EDITOR_BYTES): string {
  const safeOverage = Math.max(1, Math.ceil(overage));
  return `This text is ${formatBytes(safeOverage)} over the ${formatBytes(limit)} editor limit. Autosave is paused and saving will fail until you shorten it. Your text stays in the editor.`;
}

export type PasteGuardResult =
  | { ok: true; text: string }
  | { ok: false; overage: number; message: string };

/// Accept or refuse a paste before insertion. Line endings normalize to LF;
/// a paste that would take the text over the limit is refused with the byte
/// overage. Offsets are clamped and swapped when reversed.
export function pasteGuard(
  text: string,
  selectionStart: number,
  selectionEnd: number,
  pasted: string,
  limit = MAX_EDITOR_BYTES,
): PasteGuardResult {
  const length = text.length;
  const clamp = (value: number): number =>
    Number.isFinite(value) ? Math.min(Math.max(Math.floor(value), 0), length) : length;
  const start = Math.min(clamp(selectionStart), clamp(selectionEnd));
  const end = Math.max(clamp(selectionStart), clamp(selectionEnd));
  const next = text.slice(0, start) + normalizeNewlines(pasted) + text.slice(end);
  const overage = editorByteOverage(next, limit);
  if (overage > 0) {
    return { ok: false, overage, message: overLimitMessage(overage, limit) };
  }
  return { ok: true, text: next };
}

/// Line (1-based) and column (1-based) at a UTF-16 offset, clamped to the
/// text. Non-finite offsets map to line 1, column 1. CRLF advances by its LF.
export function lineColumnAt(text: string, offset: number): { line: number; column: number } {
  const limit = Number.isFinite(offset)
    ? Math.min(Math.max(Math.floor(offset), 0), text.length)
    : 0;
  let line = 1;
  let lineStart = 0;
  for (let index = 0; index < limit; index += 1) {
    if (text.charCodeAt(index) === 10) {
      line += 1;
      lineStart = index + 1;
    }
  }
  return { line, column: limit - lineStart + 1 };
}

/// Flatten text for a single-line field: line breaks and tabs become single
/// spaces, repeated whitespace collapses, and the ends are trimmed.
export function flattenSingleLine(text: string): string {
  return text
    .replace(/[\r\n\t]+/g, ' ')
    .replace(/ {2,}/g, ' ')
    .trim();
}
