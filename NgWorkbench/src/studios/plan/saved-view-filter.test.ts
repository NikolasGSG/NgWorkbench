import { describe, it, expect } from 'vitest';
import { applySavedViewFilter, describeFilter } from './saved-view-filter';
import type { Task, SavedViewFilter } from '../../core-api/types';

function makeTask(overrides: Partial<Task> = {}): Task {
  return {
    id: 't1',
    project_id: 'p1',
    parent_task_id: null,
    title: 'Test task',
    status: 'todo',
    priority: 'medium',
    estimate_minutes: null,
    position: 0,
    start_date: null,
    due_date: null,
    recurrence_freq: null,
    recurrence_interval: 1,
    recurrence_until: null,
    created_at: 1000,
    updated_at: 1000,
    deleted_at: null,
    revision: 0,
    ...overrides,
  };
}

describe('applySavedViewFilter', () => {
  it('returns all tasks when filter is null', () => {
    const tasks = [makeTask(), makeTask({ id: 't2' })];
    expect(applySavedViewFilter(tasks, null)).toEqual(tasks);
  });

  it('returns all tasks when filter is undefined', () => {
    const tasks = [makeTask()];
    expect(applySavedViewFilter(tasks, undefined)).toEqual(tasks);
  });

  it('filters by status', () => {
    const tasks = [
      makeTask({ id: 't1', status: 'todo' }),
      makeTask({ id: 't2', status: 'done' }),
      makeTask({ id: 't3', status: 'todo' }),
    ];
    const result = applySavedViewFilter(tasks, { status: 'todo' });
    expect(result).toHaveLength(2);
    expect(result.map((t) => t.id)).toEqual(['t1', 't3']);
  });

  it('filters by priority', () => {
    const tasks = [
      makeTask({ id: 't1', priority: 'high' }),
      makeTask({ id: 't2', priority: 'low' }),
      makeTask({ id: 't3', priority: 'high' }),
    ];
    const result = applySavedViewFilter(tasks, { priority: 'high' });
    expect(result).toHaveLength(2);
    expect(result.map((t) => t.id)).toEqual(['t1', 't3']);
  });

  it('filters by status and priority together', () => {
    const tasks = [
      makeTask({ id: 't1', status: 'todo', priority: 'high' }),
      makeTask({ id: 't2', status: 'done', priority: 'high' }),
      makeTask({ id: 't3', status: 'todo', priority: 'low' }),
    ];
    const result = applySavedViewFilter(tasks, { status: 'todo', priority: 'high' });
    expect(result).toHaveLength(1);
    expect(result[0].id).toBe('t1');
  });

  it('sorts by due_date ascending (nulls last)', () => {
    const tasks = [
      makeTask({ id: 't1', due_date: 3000 }),
      makeTask({ id: 't2', due_date: null }),
      makeTask({ id: 't3', due_date: 1000 }),
    ];
    const result = applySavedViewFilter(tasks, { sort_by: 'due_date', sort_order: 'asc' });
    expect(result.map((t) => t.id)).toEqual(['t3', 't1', 't2']);
  });

  it('sorts by due_date descending (nulls first)', () => {
    const tasks = [
      makeTask({ id: 't1', due_date: 3000 }),
      makeTask({ id: 't2', due_date: null }),
      makeTask({ id: 't3', due_date: 1000 }),
    ];
    const result = applySavedViewFilter(tasks, { sort_by: 'due_date', sort_order: 'desc' });
    expect(result.map((t) => t.id)).toEqual(['t2', 't1', 't3']);
  });

  it('sorts by priority (urgent first)', () => {
    const tasks = [
      makeTask({ id: 't1', priority: 'low' }),
      makeTask({ id: 't2', priority: 'urgent' }),
      makeTask({ id: 't3', priority: 'medium' }),
    ];
    const result = applySavedViewFilter(tasks, { sort_by: 'priority', sort_order: 'asc' });
    expect(result.map((t) => t.id)).toEqual(['t2', 't3', 't1']);
  });

  it('sorts by created_at', () => {
    const tasks = [
      makeTask({ id: 't1', created_at: 3000 }),
      makeTask({ id: 't2', created_at: 1000 }),
      makeTask({ id: 't3', created_at: 2000 }),
    ];
    const result = applySavedViewFilter(tasks, { sort_by: 'created_at', sort_order: 'asc' });
    expect(result.map((t) => t.id)).toEqual(['t2', 't3', 't1']);
  });

  it('sorts by title alphabetically', () => {
    const tasks = [
      makeTask({ id: 't1', title: 'Zebra' }),
      makeTask({ id: 't2', title: 'Apple' }),
      makeTask({ id: 't3', title: 'Mango' }),
    ];
    const result = applySavedViewFilter(tasks, { sort_by: 'title', sort_order: 'asc' });
    expect(result.map((t) => t.id)).toEqual(['t2', 't3', 't1']);
  });

  it('does not mutate the original array', () => {
    const tasks = [
      makeTask({ id: 't1', title: 'B' }),
      makeTask({ id: 't2', title: 'A' }),
    ];
    const original = [...tasks];
    applySavedViewFilter(tasks, { sort_by: 'title' });
    expect(tasks).toEqual(original);
  });

  it('returns empty array when no tasks match', () => {
    const tasks = [makeTask({ status: 'done' })];
    const result = applySavedViewFilter(tasks, { status: 'todo' });
    expect(result).toHaveLength(0);
  });
});

describe('describeFilter', () => {
  it('describes empty filter as All tasks', () => {
    expect(describeFilter({})).toBe('All tasks');
  });

  it('describes status filter', () => {
    expect(describeFilter({ status: 'todo' })).toBe('status: todo');
  });

  it('describes priority filter', () => {
    expect(describeFilter({ priority: 'high' })).toBe('priority: high');
  });

  it('describes sort filter', () => {
    expect(describeFilter({ sort_by: 'due_date', sort_order: 'desc' })).toBe('sort: due_date desc');
  });

  it('describes combined filter', () => {
    const filter: SavedViewFilter = { status: 'todo', priority: 'high', sort_by: 'due_date', sort_order: 'asc' };
    expect(describeFilter(filter)).toBe('status: todo, priority: high, sort: due_date asc');
  });

  it('defaults sort_order to asc when not specified', () => {
    expect(describeFilter({ sort_by: 'title' })).toBe('sort: title asc');
  });
});