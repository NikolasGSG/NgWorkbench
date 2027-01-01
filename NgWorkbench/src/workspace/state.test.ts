import { describe, it, expect } from 'vitest';
import {
  activateTab,
  closeTab,
  defaultWindowState,
  openTab,
  parseWindowState,
  tabKey,
  type TabRef,
} from './state';

const project = (id: string): TabRef => ({ entity_type: 'project', entity_id: id });
const task = (id: string): TabRef => ({ entity_type: 'task', entity_id: id });

describe('window state tabs (O-02.1)', () => {
  it('defaults to Plan studio, no tabs, inspector open', () => {
    expect(defaultWindowState()).toEqual({
      active_project_id: null,
      active_studio: 'plan',
      tabs: [],
      active_tab: null,
      inspector_open: true,
    });
  });

  it('openTab appends and activates a new tab', () => {
    const s = openTab(defaultWindowState(), project('p1'));
    expect(s.tabs).toEqual([project('p1')]);
    expect(s.active_tab).toEqual(project('p1'));
  });

  it('openTab focuses the existing tab instead of duplicating it', () => {
    const s1 = openTab(openTab(defaultWindowState(), project('p1')), task('t1'));
    const s2 = openTab(s1, project('p1'));
    expect(s2.tabs).toEqual([project('p1'), task('t1')]);
    expect(s2.active_tab).toEqual(project('p1'));
  });

  it('closeTab on the active middle tab activates its right neighbour', () => {
    let s = openTab(defaultWindowState(), project('p1'));
    s = openTab(s, task('t1'));
    s = openTab(s, task('t2'));
    s = activateTab(s, task('t1'));
    const closed = closeTab(s, task('t1'));
    expect(closed.tabs).toEqual([project('p1'), task('t2')]);
    expect(closed.active_tab).toEqual(task('t2'));
  });

  it('closeTab on the active last tab activates its left neighbour', () => {
    let s = openTab(defaultWindowState(), project('p1'));
    s = openTab(s, task('t1'));
    const closed = closeTab(s, task('t1'));
    expect(closed.active_tab).toEqual(project('p1'));
  });

  it('closeTab on the only tab leaves no active tab', () => {
    const s = closeTab(openTab(defaultWindowState(), project('p1')), project('p1'));
    expect(s.tabs).toEqual([]);
    expect(s.active_tab).toBeNull();
  });

  it('closeTab on an inactive tab keeps the active tab', () => {
    let s = openTab(defaultWindowState(), project('p1'));
    s = openTab(s, task('t1'));
    const closed = closeTab(s, project('p1'));
    expect(closed.active_tab).toEqual(task('t1'));
  });

  it('tabKey distinguishes entity type and id', () => {
    expect(tabKey(project('x'))).not.toBe(tabKey(task('x')));
    expect(tabKey(project('x'))).toBe(tabKey(project('x')));
  });
});

describe('parseWindowState (O-02.3)', () => {
  it('falls back to defaults for non-objects', () => {
    expect(parseWindowState(null)).toEqual(defaultWindowState());
    expect(parseWindowState('junk')).toEqual(defaultWindowState());
    expect(parseWindowState(undefined)).toEqual(defaultWindowState());
  });

  it('keeps valid fields and drops malformed tabs, deduping by key', () => {
    const parsed = parseWindowState({
      active_project_id: 'p1',
      active_studio: 'create',
      tabs: [project('p1'), { entity_type: 'task' }, project('p1'), task('t1')],
      active_tab: task('t1'),
      inspector_open: false,
    });
    expect(parsed.active_project_id).toBe('p1');
    expect(parsed.active_studio).toBe('create');
    expect(parsed.tabs).toEqual([project('p1'), task('t1')]);
    expect(parsed.active_tab).toEqual(task('t1'));
    expect(parsed.inspector_open).toBe(false);
  });

  it('falls back to the last tab when active_tab is not among tabs', () => {
    const parsed = parseWindowState({
      tabs: [project('p1'), task('t1')],
      active_tab: task('gone'),
    });
    expect(parsed.active_tab).toEqual(task('t1'));
    expect(parsed.active_studio).toBe('plan');
    expect(parsed.inspector_open).toBe(true);
  });

  it('rejects empty studio and non-string active project', () => {
    const parsed = parseWindowState({ active_studio: '', active_project_id: 42, tabs: 'no' });
    expect(parsed.active_studio).toBe('plan');
    expect(parsed.active_project_id).toBeNull();
    expect(parsed.tabs).toEqual([]);
    expect(parsed.active_tab).toBeNull();
  });
});

describe('container tabs (E1)', () => {
  const container = (id: string): TabRef => ({ entity_type: 'container', entity_id: id });

  it('opens, focuses, and closes container tabs like other artifacts', () => {
    let s = openTab(defaultWindowState(), container('c1'));
    s = openTab(s, container('c2'));
    expect(s.active_tab).toEqual(container('c2'));
    s = openTab(s, container('c1'));
    expect(s.tabs).toEqual([container('c1'), container('c2')]);
    expect(s.active_tab).toEqual(container('c1'));
    const closed = closeTab(s, container('c1'));
    expect(closed.tabs).toEqual([container('c2')]);
    expect(closed.active_tab).toEqual(container('c2'));
  });

  it('parseWindowState keeps container tabs and dedupes them by key', () => {
    const parsed = parseWindowState({
      tabs: [container('c1'), { entity_type: 'container', entity_id: 'c1' }, container('c2')],
      active_tab: container('c2'),
    });
    expect(parsed.tabs).toEqual([container('c1'), container('c2')]);
    expect(parsed.active_tab).toEqual(container('c2'));
  });
});
