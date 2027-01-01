import { describe, it, expect } from 'vitest';
import {
  guardProceeds,
  guardPrompt,
  guardTargetsTab,
  shouldAskBeforeLeaving,
  type EditorGuard,
  type GuardedAction,
} from './close-guard';
import type { TabRef } from './state';

const container = (id: string): TabRef => ({ entity_type: 'container', entity_id: id });

function guard(dirty: boolean): EditorGuard {
  return {
    isDirty: () => dirty,
    save: async () => ({ ok: true }),
    discard: () => undefined,
  };
}

describe('dirty-close decisions', () => {
  it('asks only when a guard exists and reports dirty', () => {
    expect(shouldAskBeforeLeaving(null)).toBe(false);
    expect(shouldAskBeforeLeaving(undefined)).toBe(false);
    expect(shouldAskBeforeLeaving(guard(false))).toBe(false);
    expect(shouldAskBeforeLeaving(guard(true))).toBe(true);
  });

  it('matches a guarded action to the tab it would unload', () => {
    const close: GuardedAction = { kind: 'close', ref: container('c1') };
    expect(guardTargetsTab(close, container('c1'))).toBe(true);
    expect(guardTargetsTab(close, container('c2'))).toBe(false);
    expect(guardTargetsTab(close, { entity_type: 'task', entity_id: 'c1' })).toBe(false);
  });

  it('describes closing differently from leaving and falls back for empty titles', () => {
    const close: GuardedAction = { kind: 'close', ref: container('c1') };
    expect(guardPrompt(close, 'Roadmap')).toEqual({
      title: 'Unsaved changes',
      message: 'Save changes to “Roadmap” before closing the tab?',
    });
    expect(
      guardPrompt({ kind: 'activate', ref: container('c1'), target: container('c2') }, 'Roadmap'),
    ).toEqual({
      title: 'Unsaved changes',
      message: 'Save changes to “Roadmap” before leaving it?',
    });
    expect(guardPrompt({ kind: 'studio', ref: container('c1'), studioId: 'plan' }, '  ')).toEqual({
      title: 'Unsaved changes',
      message: 'Save changes to this tab before leaving it?',
    });
    expect(guardPrompt({ kind: 'window', ref: container('c1') }, 'Roadmap')).toEqual({
      title: 'Unsaved changes',
      message: 'Save changes to “Roadmap” before closing the window?',
    });
    expect(
      guardPrompt({ kind: 'open', ref: container('c1'), target: container('c2') }, 'Brief')
        .message,
    ).toBe('Save changes to “Brief” before leaving it?');
  });

  it('lets Cancel stay and Discard proceed', () => {
    expect(guardProceeds('cancel', null)).toEqual({ proceed: false, error: null });
    expect(guardProceeds('cancel', { ok: true })).toEqual({ proceed: false, error: null });
    expect(guardProceeds('discard', null)).toEqual({ proceed: true, error: null });
    expect(guardProceeds('discard', { ok: false, error: 'ignored' })).toEqual({
      proceed: true,
      error: null,
    });
  });

  it('lets Save proceed only on success and keeps the error otherwise', () => {
    expect(guardProceeds('save', { ok: true })).toEqual({ proceed: true, error: null });
    expect(guardProceeds('save', { ok: false, error: 'Conflict: file changed' })).toEqual({
      proceed: false,
      error: 'Conflict: file changed',
    });
    expect(guardProceeds('save', null)).toEqual({ proceed: false, error: null });
  });
});
