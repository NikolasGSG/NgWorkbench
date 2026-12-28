import { describe, it, expect } from 'vitest';
import { createStudioRegistry } from './manifest';

describe('studio registry', () => {
  it('lists registered studios ordered by their order field', () => {
    const r = createStudioRegistry();
    r.register({ id: 'create', title: 'Create', navLabel: 'Create', order: 2 });
    r.register({ id: 'plan', title: 'Plan', navLabel: 'Plan', order: 1 });
    expect(r.list().map((s) => s.id)).toEqual(['plan', 'create']);
  });

  it('looks up a studio by id', () => {
    const r = createStudioRegistry();
    r.register({ id: 'plan', title: 'Plan', navLabel: 'Plan', order: 1 });
    expect(r.get('plan')?.title).toBe('Plan');
    expect(r.get('missing')).toBeUndefined();
  });

  it('rejects a duplicate studio id', () => {
    const r = createStudioRegistry();
    r.register({ id: 'plan', title: 'Plan', navLabel: 'Plan', order: 1 });
    expect(() =>
      r.register({ id: 'plan', title: 'Other', navLabel: 'Other', order: 1 }),
    ).toThrow(/duplicate/i);
  });

  it('rejects an empty studio id', () => {
    const r = createStudioRegistry();
    expect(() =>
      r.register({ id: '', title: 'X', navLabel: 'X', order: 1 }),
    ).toThrow(/id/i);
  });
});