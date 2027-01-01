import { describe, it, expect } from 'vitest';
import {
  ACTIVITY_LIMIT,
  HISTORY_LIMIT,
  HISTORY_MAX_BYTES,
  activityActorLabel,
  activityCapNotice,
  activityKindLabel,
  displayActivityDetail,
  formatActivityTime,
  formatVersionTime,
  historyCapHint,
  historyCapNotice,
  restoreConfirmMessage,
  versionEntryLabel,
  versionSourceLabel,
  versionTitle,
} from './editor-versions';

describe('version formatting', () => {
  it('labels sources and revisions', () => {
    expect(versionSourceLabel('save')).toBe('Saved');
    expect(versionSourceLabel('restore')).toBe('Restored');
    expect(versionSourceLabel('duplicate')).toBe('Copied');
    expect(versionSourceLabel('other')).toBe('other');
    expect(versionTitle({ revision: 3, source: 'restore' })).toBe('Revision 3 · Restored');
  });

  it('formats timestamps and shows a dash for invalid values', () => {
    expect(formatVersionTime(null)).toBe('—');
    expect(formatVersionTime(Number.NaN)).toBe('—');
    expect(formatVersionTime(0)).not.toBe('—');
    expect(formatVersionTime(1_700_000_000_000)).toBe(formatActivityTime(1_700_000_000_000));
  });

  it('labels a version entry with size and an unreadable warning', () => {
    const base = {
      savedAt: 1_700_000_000_000,
      revision: 2,
      source: 'save' as const,
      sizeBytes: 2048,
    };
    const label = versionEntryLabel({ ...base, error: null });
    expect(label).toContain('Revision 2 · Saved');
    expect(label).toContain('2.0 KB');
    expect(label).not.toContain('Unreadable');
    expect(versionEntryLabel({ ...base, error: 'bad' })).toContain('Unreadable');
  });
});

describe('activity formatting', () => {
  it('labels activity kinds and actors', () => {
    expect(activityKindLabel('backup_created')).toBe('Backup created');
    expect(activityKindLabel('restored_version')).toBe('Restored version');
    expect(activityKindLabel('saved')).toBe('Saved');
    expect(activityKindLabel('draft_discarded')).toBe('Draft discarded');
    expect(activityKindLabel('duplicated')).toBe('Duplicated');
    expect(activityKindLabel('renamed')).toBe('Renamed');
    expect(activityKindLabel('moved')).toBe('Moved');
    expect(activityKindLabel('trashed')).toBe('Moved to Trash');
    expect(activityKindLabel('restored')).toBe('Restored from Trash');
    expect(activityKindLabel('future_thing')).toBe('future thing');
    expect(activityActorLabel('app')).toBe('NgWorkbench');
    expect(activityActorLabel('external')).toBe('Outside the app');
    expect(activityActorLabel('system')).toBe('System');
    expect(activityActorLabel('other')).toBe('other');
  });

  it('strips the internal disk marker from displayed detail', () => {
    expect(
      displayActivityDetail('Saved documents/a.md (revision 2, 12 bytes) [disk:mtime=10,size=12]'),
    ).toBe('Saved documents/a.md (revision 2, 12 bytes)');
    expect(displayActivityDetail('File missing on disk: documents/a.md [disk:missing]')).toBe(
      'File missing on disk: documents/a.md',
    );
    expect(displayActivityDetail('Plain detail')).toBe('Plain detail');
  });
});

describe('caps and confirmations', () => {
  it('shows history cap notices at and over the caps', () => {
    const version = (sizeBytes: number) => ({ sizeBytes, error: null });
    expect(historyCapNotice([version(10), version(10)], 50, 1000)).toBeNull();
    const atCap = Array.from({ length: HISTORY_LIMIT }, () => version(1));
    expect(historyCapNotice(atCap, HISTORY_LIMIT, HISTORY_MAX_BYTES)).toContain(
      `${HISTORY_LIMIT}-version cap`,
    );
    expect(historyCapNotice([version(600), version(600)], 50, 1000)).toContain(
      'over the 1000 B cap',
    );
    expect(historyCapHint()).toContain(`newest ${HISTORY_LIMIT} versions`);
    expect(historyCapHint()).toContain('32.0 MB');
  });

  it('shows the activity cap note only at the limit', () => {
    expect(activityCapNotice(ACTIVITY_LIMIT - 1)).toBeNull();
    expect(activityCapNotice(ACTIVITY_LIMIT)).toContain(`newest ${ACTIVITY_LIMIT} events`);
    expect(activityCapNotice(ACTIVITY_LIMIT + 5)).not.toBeNull();
  });

  it('asks for confirmation and warns when the editor is dirty', () => {
    const version = { revision: 2, source: 'save' as const, savedAt: 1_700_000_000_000 };
    const clean = restoreConfirmMessage(version, false);
    expect(clean).toContain('Restore revision 2 (saved)');
    expect(clean).toContain('safe save path');
    expect(clean).not.toContain('unsaved');
    const dirty = restoreConfirmMessage(version, true);
    expect(dirty).toContain('unsaved changes');
    expect(dirty).toContain("window's draft");
  });
});
