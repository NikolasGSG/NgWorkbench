import { describe, it, expect } from 'vitest';
import type { Task, TimeEntry } from '../../core-api/types';
import {
  addLocalDays,
  dayIndexInWeek,
  dueTasksByDay,
  estimateMinutes,
  localDateIso,
  localDateTimeToMs,
  startOfLocalDay,
  trackedMinutesByDay,
  weekDays,
  weekStartMs,
} from './week-planner';

// Wednesday 12 March 2025, 15:30 local time.
const WED = new Date(2025, 2, 12, 15, 30, 0).getTime();
// Monday 10 March 2025, 00:00 local time.
const MON = new Date(2025, 2, 10, 0, 0, 0).getTime();

function makeTask(overrides: Partial<Task> = {}): Task {
  return {
    id: 't1',
    project_id: 'p1',
    parent_task_id: null,
    title: 'Task',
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

function makeEntry(id: string, start: number, end: number | null): TimeEntry {
  return {
    id,
    project_id: 'p1',
    task_id: null,
    start_ts: start,
    end_ts: end,
    comment: '',
    created_at: start,
    updated_at: start,
    deleted_at: null,
    revision: 0,
  };
}

describe('startOfLocalDay and addLocalDays', () => {
  it('returns local midnight of the same day', () => {
    expect(startOfLocalDay(WED)).toBe(new Date(2025, 2, 12).getTime());
  });

  it('shifts calendar days and keeps the local time of day', () => {
    const shifted = addLocalDays(WED, -7);
    const d = new Date(shifted);
    expect([d.getFullYear(), d.getMonth(), d.getDate(), d.getHours(), d.getMinutes()]).toEqual([
      2025, 2, 5, 15, 30,
    ]);
  });
});

describe('weekStartMs and weekDays', () => {
  it('finds the Monday of the week containing the timestamp', () => {
    expect(weekStartMs(WED)).toBe(MON);
    expect(weekStartMs(MON)).toBe(MON);
    // Sunday 16 March 2025 23:00 still belongs to the week starting 10 March.
    expect(weekStartMs(new Date(2025, 2, 16, 23, 0, 0).getTime())).toBe(MON);
    // Monday 17 March 2025 00:00 starts the next week.
    expect(weekStartMs(new Date(2025, 2, 17, 0, 0, 0).getTime())).toBe(
      new Date(2025, 2, 17).getTime(),
    );
  });

  it('lists seven consecutive local midnights from Monday to Sunday', () => {
    const days = weekDays(MON);
    expect(days).toHaveLength(7);
    expect(days[0]).toBe(MON);
    expect(days.map((d) => new Date(d).getDay())).toEqual([1, 2, 3, 4, 5, 6, 0]);
    expect(new Date(days[6]).getDate()).toBe(16);
  });

  it('crosses a month boundary', () => {
    const monday = weekStartMs(new Date(2025, 2, 31, 12, 0, 0).getTime()); // Mon 31 Mar
    const days = weekDays(monday);
    expect(localDateIso(days[0])).toBe('2025-03-31');
    expect(localDateIso(days[6])).toBe('2025-04-06');
  });
});

describe('dayIndexInWeek', () => {
  it('maps Monday..Sunday to 0..6', () => {
    expect(dayIndexInWeek(MON, MON)).toBe(0);
    expect(dayIndexInWeek(WED, MON)).toBe(2);
    expect(dayIndexInWeek(new Date(2025, 2, 16, 23, 59, 0).getTime(), MON)).toBe(6);
  });

  it('returns -1 outside the week', () => {
    expect(dayIndexInWeek(new Date(2025, 2, 9, 23, 59, 0).getTime(), MON)).toBe(-1);
    expect(dayIndexInWeek(new Date(2025, 2, 17, 0, 0, 0).getTime(), MON)).toBe(-1);
  });
});

describe('localDateIso and localDateTimeToMs', () => {
  it('formats local dates with zero padding', () => {
    expect(localDateIso(new Date(2025, 0, 5, 12, 0, 0).getTime())).toBe('2025-01-05');
    expect(localDateIso(WED)).toBe('2025-03-12');
  });

  it('parses a local date and time', () => {
    expect(localDateTimeToMs('2025-03-12', '09:30')).toBe(
      new Date(2025, 2, 12, 9, 30, 0, 0).getTime(),
    );
    expect(localDateTimeToMs('2025-03-12', '00:00')).toBe(new Date(2025, 2, 12, 0, 0, 0, 0).getTime());
    expect(localDateTimeToMs('2025-03-12', '23:59')).toBe(
      new Date(2025, 2, 12, 23, 59, 0, 0).getTime(),
    );
  });

  it('rejects impossible dates and malformed times', () => {
    expect(localDateTimeToMs('2025-02-30', '09:00')).toBeNull();
    expect(localDateTimeToMs('2025-03-12', '24:00')).toBeNull();
    expect(localDateTimeToMs('2025-03-12', '09:60')).toBeNull();
    expect(localDateTimeToMs('2025-03-12', '9:5')).toBeNull();
    expect(localDateTimeToMs('2025-3-12', '09:00')).toBeNull();
    expect(localDateTimeToMs('', '')).toBeNull();
  });
});

describe('trackedMinutesByDay', () => {
  it('groups entries by local start day and clamps running entries to now', () => {
    const entries = [
      makeEntry('e1', new Date(2025, 2, 10, 9, 0).getTime(), new Date(2025, 2, 10, 10, 30).getTime()),
      makeEntry('e2', new Date(2025, 2, 11, 10, 0).getTime(), null), // running
      makeEntry('e3', new Date(2025, 2, 3, 9, 0).getTime(), new Date(2025, 2, 3, 12, 0).getTime()), // previous week
      makeEntry('e4', new Date(2025, 2, 16, 23, 0).getTime(), new Date(2025, 2, 16, 23, 30).getTime()),
    ];
    const now = new Date(2025, 2, 11, 10, 45).getTime();
    expect(trackedMinutesByDay(entries, MON, now)).toEqual([90, 45, 0, 0, 0, 0, 30]);
  });

  it('accumulates milliseconds before rounding down per day', () => {
    const entries = [
      makeEntry('e1', new Date(2025, 2, 12, 9, 0, 0).getTime(), new Date(2025, 2, 12, 9, 0, 50).getTime()),
      makeEntry('e2', new Date(2025, 2, 12, 10, 0, 0).getTime(), new Date(2025, 2, 12, 10, 0, 50).getTime()),
    ];
    const now = new Date(2025, 2, 12, 12, 0, 0).getTime();
    const result = trackedMinutesByDay(entries, MON, now);
    expect(result[2]).toBe(1); // 100 s → 1 min
    expect(result[0]).toBe(0);
  });

  it('ignores entries that end before they start and assigns multi-day entries to the start day', () => {
    const entries = [
      makeEntry('bad', new Date(2025, 2, 10, 9, 0).getTime(), new Date(2025, 2, 10, 8, 0).getTime()),
      makeEntry('overnight', new Date(2025, 2, 10, 22, 0).getTime(), new Date(2025, 2, 11, 2, 0).getTime()),
    ];
    const now = new Date(2025, 2, 12, 0, 0).getTime();
    expect(trackedMinutesByDay(entries, MON, now)).toEqual([240, 0, 0, 0, 0, 0, 0]);
  });
});

describe('dueTasksByDay and estimateMinutes', () => {
  it('groups tasks by local due day, skipping cancelled and undated tasks', () => {
    const monday9 = new Date(2025, 2, 10, 9, 0).getTime();
    const monday8 = new Date(2025, 2, 10, 8, 0).getTime();
    const tuesday = new Date(2025, 2, 11, 12, 0).getTime();
    const sunday = new Date(2025, 2, 16, 18, 0).getTime();
    const nextWeek = new Date(2025, 2, 17, 9, 0).getTime();
    const tasks = [
      makeTask({ id: 'a', title: 'Monday late', due_date: monday9 }),
      makeTask({ id: 'b', title: 'Monday early', due_date: monday8 }),
      makeTask({ id: 'c', title: 'Tuesday', due_date: tuesday }),
      makeTask({ id: 'd', title: 'Cancelled', due_date: monday9, status: 'cancelled' }),
      makeTask({ id: 'e', title: 'Undated', due_date: null }),
      makeTask({ id: 'f', title: 'Next week', due_date: nextWeek }),
      makeTask({ id: 'g', title: 'Sunday', due_date: sunday, status: 'done' }),
    ];
    const days = dueTasksByDay(tasks, MON);
    expect(days[0].map((t) => t.id)).toEqual(['b', 'a']);
    expect(days[1].map((t) => t.id)).toEqual(['c']);
    expect(days[6].map((t) => t.id)).toEqual(['g']);
    expect(days[2]).toEqual([]);
  });

  it('sums estimates and treats missing estimates as zero', () => {
    expect(
      estimateMinutes([
        makeTask({ estimate_minutes: 30 }),
        makeTask({ estimate_minutes: null }),
        makeTask({ estimate_minutes: 45 }),
      ]),
    ).toBe(75);
    expect(estimateMinutes([])).toBe(0);
  });
});
