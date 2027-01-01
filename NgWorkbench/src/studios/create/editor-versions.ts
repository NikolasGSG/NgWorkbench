/// Pure formatting helpers for the Create editor History and Activity panels
/// (E5, C7/C16). No React, no IPC.
import type { ContainerVersionInfo } from '../../core-api/types';
import { formatBytes } from './container-format';

/// Caps shown as hints in the History panel (mirror editor_plan.rs §6.4).
export const HISTORY_LIMIT = 50;
export const HISTORY_MAX_BYTES = 32 * 1024 * 1024;
/// Activity rows kept per container (mirror repositories.rs).
export const ACTIVITY_LIMIT = 500;

const ACTIVITY_LABELS: Record<string, string> = {
  saved: 'Saved',
  backup_created: 'Backup created',
  restored_version: 'Restored version',
  external_change: 'Change detected outside the app',
  file_missing: 'File missing',
  file_reappeared: 'File appeared',
  draft_recovered: 'Draft recovered',
  draft_discarded: 'Draft discarded',
  created: 'Created',
  duplicated: 'Duplicated',
  renamed: 'Renamed',
  moved: 'Moved',
  trashed: 'Moved to Trash',
  restored: 'Restored from Trash',
  exported: 'Exported',
  references_synced: 'References synced',
};

/// Human label for a snapshot source (`save`/`restore`/`duplicate`).
export function versionSourceLabel(source: string): string {
  switch (source) {
    case 'save':
      return 'Saved';
    case 'restore':
      return 'Restored';
    case 'duplicate':
      return 'Copied';
    default:
      return source;
  }
}

/// Revision line for a saved version, for example `Revision 3 · Restored`.
export function versionTitle(version: Pick<ContainerVersionInfo, 'revision' | 'source'>): string {
  return `Revision ${version.revision} · ${versionSourceLabel(version.source)}`;
}

/// Full local date and time for history and activity rows; invalid values
/// show an em dash.
export function formatTimestamp(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return '—';
  const date = new Date(ms);
  if (Number.isNaN(date.getTime())) return '—';
  return date.toLocaleString(undefined, {
    year: 'numeric',
    month: 'short',
    day: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  });
}

export function formatVersionTime(ms: number | null): string {
  return formatTimestamp(ms);
}

export function formatActivityTime(ms: number | null): string {
  return formatTimestamp(ms);
}

/// One-line history entry: time · revision and source · size (plus a warning
/// when the snapshot cannot be restored).
export function versionEntryLabel(
  version: Pick<ContainerVersionInfo, 'savedAt' | 'revision' | 'source' | 'sizeBytes' | 'error'>,
): string {
  const base = `${formatVersionTime(version.savedAt)} · ${versionTitle(version)} · ${formatBytes(version.sizeBytes)}`;
  return version.error !== null ? `${base} · Unreadable` : base;
}

/// Human label for a `container_activity.kind`; unknown kinds fall back to
/// the raw kind with underscores replaced by spaces.
export function activityKindLabel(kind: string): string {
  return ACTIVITY_LABELS[kind] ?? kind.replace(/_/g, ' ');
}

/// Human label for a `container_activity.actor`.
export function activityActorLabel(actor: string): string {
  switch (actor) {
    case 'app':
      return 'NgWorkbench';
    case 'external':
      return 'Outside the app';
    case 'system':
      return 'System';
    default:
      return actor;
  }
}

/// Activity detail as shown to the user: the internal trailing
/// `[disk:mtime=...,size=...]` or `[disk:missing]` marker used for detection
/// is removed.
export function displayActivityDetail(detail: string): string {
  return detail.replace(/\s*\[disk:[^\]]*\]\s*$/, '').trim();
}

/// History cap notice: shown when history is at the version cap or over the
/// byte cap (for example because old versions could not be removed).
export function historyCapNotice(
  versions: Pick<ContainerVersionInfo, 'sizeBytes' | 'error'>[],
  limit: number = HISTORY_LIMIT,
  maxBytes: number = HISTORY_MAX_BYTES,
): string | null {
  const total = versions.reduce(
    (sum, version) =>
      sum + (Number.isFinite(version.sizeBytes) && version.sizeBytes > 0 ? version.sizeBytes : 0),
    0,
  );
  if (total > maxBytes) {
    return `History is over the ${formatBytes(maxBytes)} cap; the oldest versions could not be removed.`;
  }
  if (versions.length >= limit) {
    return `History is at the ${limit}-version cap. The next save removes the oldest version.`;
  }
  return null;
}

/// Standing hint shown under the version list.
export function historyCapHint(
  limit: number = HISTORY_LIMIT,
  maxBytes: number = HISTORY_MAX_BYTES,
): string {
  return `Keeps the newest ${limit} versions (${formatBytes(maxBytes)}). The oldest versions are removed after a save.`;
}

/// Note shown when the activity list reaches the per-container row cap.
export function activityCapNotice(count: number, limit: number = ACTIVITY_LIMIT): string | null {
  return count >= limit ? `Showing the newest ${limit} events. Older events are removed.` : null;
}

/// Confirmation text before restoring a version. When the editor is dirty the
/// text warns that unsaved text and this window's draft are replaced.
export function restoreConfirmMessage(
  version: Pick<ContainerVersionInfo, 'revision' | 'source' | 'savedAt'>,
  dirty: boolean,
): string {
  const base = `Restore revision ${version.revision} (${versionSourceLabel(version.source).toLowerCase()}) from ${formatVersionTime(version.savedAt)}? The file on disk is replaced through the safe save path, a backup of the current bytes is kept, and the restored text becomes a new version.`;
  return dirty
    ? `${base} Your unsaved changes in this editor and this window's draft will be discarded.`
    : base;
}

