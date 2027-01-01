import { describe, it, expect } from 'vitest';
import type { ContainerDraft } from '../../core-api/types';
import {
  AUTOSAVE_IDLE_MS,
  autosaveIntervalSeconds,
  classifyDrafts,
  conflictActionAvailability,
  conflictSummary,
  draftIsStale,
  draftWindowLabel,
  nextDraftDelayMs,
  orderedDrafts,
  recoveryEffect,
  readOnlyEffect,
  recoveryNeedsConfirm,
} from './editor-session';

function draft(overrides: Partial<ContainerDraft>): ContainerDraft {
  return {
    version: 1,
    containerId: 'c1',
    projectId: 'p1',
    kind: 'document',
    relativePath: 'documents/doc.md',
    windowLabel: 'main',
    baseMtime: 100,
    baseSize: 10,
    savedAt: 1000,
    content: 'draft text',
    stale: false,
    ...overrides,
  };
}

describe('autosave scheduling', () => {
  it('clamps the configured interval to 5–300 s with a 15 s fallback', () => {
    expect(autosaveIntervalSeconds(15)).toBe(15);
    expect(autosaveIntervalSeconds(1)).toBe(5);
    expect(autosaveIntervalSeconds(900)).toBe(300);
    expect(autosaveIntervalSeconds(12.6)).toBe(13);
    expect(autosaveIntervalSeconds(Number.NaN)).toBe(15);
  });

  it('writes 1.5 s after the last edit when the edit is recent', () => {
    expect(
      nextDraftDelayMs({
        now: 10_000,
        firstEditAt: 10_000,
        lastEditAt: 10_000,
        lastDraftAt: null,
        intervalSeconds: 15,
      }),
    ).toBe(AUTOSAVE_IDLE_MS);
    expect(
      nextDraftDelayMs({
        now: 10_500,
        firstEditAt: 10_000,
        lastEditAt: 10_000,
        lastDraftAt: null,
        intervalSeconds: 15,
      }),
    ).toBe(1000);
    expect(
      nextDraftDelayMs({
        now: 12_000,
        firstEditAt: 10_000,
        lastEditAt: 10_000,
        lastDraftAt: null,
        intervalSeconds: 15,
      }),
    ).toBe(0);
  });

  it('bounds continuous typing by the interval before the first draft exists', () => {
    // Typing non-stop since t=0: the idle deadline keeps moving, but the
    // interval deadline anchored at the first edit holds.
    expect(
      nextDraftDelayMs({
        now: 14_000,
        firstEditAt: 0,
        lastEditAt: 14_000,
        lastDraftAt: null,
        intervalSeconds: 15,
      }),
    ).toBe(1000);
    expect(
      nextDraftDelayMs({
        now: 15_000,
        firstEditAt: 0,
        lastEditAt: 15_000,
        lastDraftAt: null,
        intervalSeconds: 15,
      }),
    ).toBe(0);
  });

  it('never waits longer than the configured interval after the last draft', () => {
    // Continuous typing: the idle deadline keeps moving, the interval holds.
    expect(
      nextDraftDelayMs({
        now: 14_000,
        firstEditAt: 0,
        lastEditAt: 14_000,
        lastDraftAt: 0,
        intervalSeconds: 15,
      }),
    ).toBe(1000);
    expect(
      nextDraftDelayMs({
        now: 13_000,
        firstEditAt: 0,
        lastEditAt: 13_000,
        lastDraftAt: 0,
        intervalSeconds: 15,
      }),
    ).toBe(1500);
    expect(
      nextDraftDelayMs({
        now: 16_000,
        firstEditAt: 0,
        lastEditAt: 16_000,
        lastDraftAt: 0,
        intervalSeconds: 15,
      }),
    ).toBe(0);
    // A long pause: the idle delay wins over the interval deadline.
    expect(
      nextDraftDelayMs({
        now: 20_000,
        firstEditAt: 0,
        lastEditAt: 20_000,
        lastDraftAt: 0,
        intervalSeconds: 300,
      }),
    ).toBe(1500);
    // Out-of-range intervals clamp before scheduling.
    expect(
      nextDraftDelayMs({
        now: 6_000,
        firstEditAt: 0,
        lastEditAt: 6_000,
        lastDraftAt: 0,
        intervalSeconds: 1,
      }),
    ).toBe(0);
  });
});

describe('draft recovery choices', () => {
  it('auto-clears drafts equal to disk and orders this window first', () => {
    const same = draft({ windowLabel: 'main', content: 'on disk', savedAt: 5000 });
    const old = draft({ windowLabel: 'workspace-2', content: 'other old', savedAt: 1000 });
    const current = draft({ windowLabel: 'main', content: 'mine', savedAt: 2000 });
    const newestOther = draft({ windowLabel: 'workspace-3', content: 'other new', savedAt: 3000 });
    const view = classifyDrafts([same, old, current, newestOther], 'on disk', 'main');
    expect(view.autoClear.map((d) => d.savedAt)).toEqual([5000]);
    expect(view.current?.content).toBe('mine');
    expect(view.others.map((d) => d.windowLabel)).toEqual(['workspace-3', 'workspace-2']);
    expect(orderedDrafts(view).map((d) => d.windowLabel)).toEqual([
      'main',
      'workspace-3',
      'workspace-2',
    ]);
  });

  it('offers every draft when the file is missing or unreadable', () => {
    const main = draft({ windowLabel: 'main', content: 'mine', savedAt: 2000 });
    const other = draft({ windowLabel: 'workspace-2', content: 'other', savedAt: 3000 });
    const view = classifyDrafts([main, other], null, 'main');
    expect(view.autoClear).toEqual([]);
    expect(view.current).toEqual(main);
    expect(orderedDrafts(view).map((d) => d.windowLabel)).toEqual(['main', 'workspace-2']);
  });

  it('lists only other-window drafts when this window has none', () => {
    const other = draft({ windowLabel: 'workspace-2', content: 'other' });
    const view = classifyDrafts([other], 'disk', 'main');
    expect(view.current).toBeNull();
    expect(orderedDrafts(view)).toEqual([other]);
  });

  it('names the source window in banner text', () => {
    expect(draftWindowLabel('main', 'main')).toBe('this window');
    expect(draftWindowLabel('workspace-2', 'main')).toBe('window workspace-2');
    expect(draftWindowLabel('main', 'workspace-2')).toBe('window main');
  });

  it('detects a stale base the same way as the Rust store', () => {
    const disk = { mtime: 100, sizeBytes: 10 };
    expect(draftIsStale({ baseMtime: 100, baseSize: 10 }, disk)).toBe(false);
    expect(draftIsStale({ baseMtime: 99, baseSize: 10 }, disk)).toBe(true);
    expect(draftIsStale({ baseMtime: 100, baseSize: 11 }, disk)).toBe(true);
    expect(draftIsStale({ baseMtime: 100, baseSize: 10 }, null)).toBe(true);
    // No base means the file was missing when the draft was taken.
    expect(draftIsStale({ baseMtime: null, baseSize: null }, null)).toBe(false);
    expect(draftIsStale({ baseMtime: null, baseSize: null }, disk)).toBe(true);
    expect(draftIsStale({ baseMtime: 100, baseSize: null }, disk)).toBe(true);
  });

  it('maps Recover, Compare, and Discard to their effects', () => {
    expect(recoveryEffect('recover', false)).toEqual({
      loadsText: true,
      keepsDraft: true,
      opensCompare: false,
      removesDraft: false,
      needsConfirm: false,
    });
    expect(recoveryEffect('recover', true).needsConfirm).toBe(true);
    expect(recoveryEffect('compare', true)).toEqual({
      loadsText: false,
      keepsDraft: true,
      opensCompare: true,
      removesDraft: false,
      needsConfirm: false,
    });
    expect(recoveryEffect('discard', true)).toEqual({
      loadsText: false,
      keepsDraft: false,
      opensCompare: false,
      removesDraft: true,
      needsConfirm: false,
    });
    expect(recoveryNeedsConfirm('recover', false)).toBe(false);
    expect(recoveryNeedsConfirm('recover', true)).toBe(true);
    expect(recoveryNeedsConfirm('compare', true)).toBe(false);
    expect(recoveryNeedsConfirm('discard', true)).toBe(false);
  });
});

describe('conflict action availability', () => {
  const base = {
    expectedMtime: 100,
    expectedSize: 10,
  };
  const readableDisk = {
    exists: true,
    mtime: 200,
    sizeBytes: 12,
    content: 'disk text',
    readError: null,
  };
  const missingDisk = {
    exists: false,
    mtime: null,
    sizeBytes: null,
    content: null,
    readError: null,
  };
  const unreadableDisk = {
    exists: true,
    mtime: 200,
    sizeBytes: 12,
    content: null,
    readError: 'not text',
  };
  const oversizedDisk = {
    exists: true,
    mtime: 200,
    sizeBytes: 3 * 1024 * 1024,
    content: null,
    readError: 'too large',
  };

  it('offers Reload and Overwrite only for readable changed disk text', () => {
    const actions = conflictActionAvailability({
      ...base,
      reason: 'changed',
      disk: readableDisk,
    });
    expect(actions).toEqual({
      keepEditing: true,
      reload: true,
      saveCopy: true,
      overwrite: true,
      recreate: false,
    });
    // A defensive unreadable disk even under "changed" disables both.
    const defensive = conflictActionAvailability({
      ...base,
      reason: 'changed',
      disk: unreadableDisk,
    });
    expect(defensive.reload).toBe(false);
    expect(defensive.overwrite).toBe(false);
    expect(defensive.keepEditing).toBe(true);
    expect(defensive.saveCopy).toBe(true);
    expect(defensive.recreate).toBe(false);
  });

  it('offers Recreate only when the file is missing', () => {
    const missing = conflictActionAvailability({
      ...base,
      reason: 'missing',
      disk: missingDisk,
    });
    expect(missing).toEqual({
      keepEditing: true,
      reload: false,
      saveCopy: true,
      overwrite: false,
      recreate: true,
    });
    // A missing reason with a file that now exists cannot recreate it.
    const existsNow = conflictActionAvailability({
      ...base,
      reason: 'missing',
      disk: readableDisk,
    });
    expect(existsNow.recreate).toBe(false);
    expect(existsNow.reload).toBe(true);
  });

  it('keeps Save mine as copy and Keep editing for unreadable and oversized disk', () => {
    for (const [reason, disk] of [
      ['unreadable', unreadableDisk],
      ['too_large', oversizedDisk],
    ] as const) {
      const actions = conflictActionAvailability({ ...base, reason, disk });
      expect(actions).toEqual({
        keepEditing: true,
        reload: false,
        saveCopy: true,
        overwrite: false,
        recreate: false,
      });
    }
  });

  it('describes each conflict reason', () => {
    expect(conflictSummary({ reason: 'changed' })).toContain('changed on disk');
    expect(conflictSummary({ reason: 'missing' })).toContain('deleted or moved');
    expect(conflictSummary({ reason: 'unreadable' })).toContain('not readable');
    expect(conflictSummary({ reason: 'too_large' })).toContain('2 MiB');
  });
});

describe('read-only effect (E6)', () => {
  it('turns edits, Save, drafts, and edit tools off while Read-only is on', () => {
    expect(readOnlyEffect(true)).toEqual({
      editsDisabled: true,
      saveDisabled: true,
      draftsPaused: true,
      editToolsHidden: true,
    });
  });

  it('turns everything back on when Read-only is off', () => {
    expect(readOnlyEffect(false)).toEqual({
      editsDisabled: false,
      saveDisabled: false,
      draftsPaused: false,
      editToolsHidden: false,
    });
  });
});
