import { describe, it, expect } from 'vitest';
import type { Task } from '../../core-api/types';
import {
  dateInputToEndOfDayMs,
  describeRecurrence,
  recurrencePayloadFromDraft,
  taskRecurrenceLabel,
  toDateInputValue,
  validateRecurrenceDraft,
} from './recurrence-format';

const fmt = (ms: number) => `D${ms}`;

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

describe('describeRecurrence', () => {
  it('uses singular units for interval 1', () => {
    expect(describeRecurrence('daily', 1, null, fmt)).toBe('Every day');
    expect(describeRecurrence('weekly', 1, null, fmt)).toBe('Every week');
    expect(describeRecurrence('monthly', 1, null, fmt)).toBe('Every month');
  });

  it('uses plural units and the interval for larger intervals', () => {
    expect(describeRecurrence('daily', 3, null, fmt)).toBe('Every 3 days');
    expect(describeRecurrence('weekly', 2, null, fmt)).toBe('Every 2 weeks');
    expect(describeRecurrence('monthly', 6, null, fmt)).toBe('Every 6 months');
  });

  it('treats non-positive intervals as 1', () => {
    expect(describeRecurrence('weekly', 0, null, fmt)).toBe('Every week');
  });

  it('appends the end date when present', () => {
    expect(describeRecurrence('weekly', 2, 5000, fmt)).toBe('Every 2 weeks until D5000');
    expect(describeRecurrence('daily', 1, 5000, fmt)).toBe('Every day until D5000');
  });
});

describe('taskRecurrenceLabel', () => {
  it('returns null for non-recurring tasks', () => {
    expect(taskRecurrenceLabel(makeTask(), fmt)).toBeNull();
  });

  it('describes a recurring task', () => {
    const task = makeTask({
      recurrence_freq: 'monthly',
      recurrence_interval: 2,
      recurrence_until: 9000,
    });
    expect(taskRecurrenceLabel(task, fmt)).toBe('Every 2 months until D9000');
  });
});

describe('validateRecurrenceDraft', () => {
  it('accepts clearing the rule regardless of other values', () => {
    expect(validateRecurrenceDraft({ freq: '', interval: 1, until: '' })).toBeNull();
    expect(validateRecurrenceDraft({ freq: '', interval: 999, until: 'bad' })).toBeNull();
  });

  it('accepts a valid rule', () => {
    expect(
      validateRecurrenceDraft({ freq: 'weekly', interval: 2, until: '2025-03-10' }),
    ).toBeNull();
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 365, until: '' })).toBeNull();
  });

  it('rejects intervals outside 1..365 and non-integers', () => {
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 0, until: '' })).toContain(
      '1 to 365',
    );
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 366, until: '' })).toContain(
      '1 to 365',
    );
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 1.5, until: '' })).toContain(
      'whole number',
    );
    expect(validateRecurrenceDraft({ freq: 'daily', interval: Number.NaN, until: '' })).toContain(
      'whole number',
    );
  });

  it('rejects an invalid end date', () => {
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 1, until: '2025-02-30' })).toBe(
      'End date must be a valid date.',
    );
    expect(validateRecurrenceDraft({ freq: 'daily', interval: 1, until: 'soon' })).toBe(
      'End date must be a valid date.',
    );
  });
});

describe('dateInputToEndOfDayMs', () => {
  it('returns the last millisecond of the local day', () => {
    expect(dateInputToEndOfDayMs('2025-03-10')).toBe(
      new Date(2025, 2, 10, 23, 59, 59, 999).getTime(),
    );
  });

  it('accepts leap days and rejects impossible dates', () => {
    expect(dateInputToEndOfDayMs('2024-02-29')).toBe(
      new Date(2024, 1, 29, 23, 59, 59, 999).getTime(),
    );
    expect(dateInputToEndOfDayMs('2025-02-29')).toBeNull();
    expect(dateInputToEndOfDayMs('2025-13-01')).toBeNull();
  });

  it('returns null for empty or malformed values', () => {
    expect(dateInputToEndOfDayMs('')).toBeNull();
    expect(dateInputToEndOfDayMs('2025-3-1')).toBeNull();
    expect(dateInputToEndOfDayMs('not-a-date')).toBeNull();
  });
});

describe('toDateInputValue', () => {
  it('returns an empty string for null', () => {
    expect(toDateInputValue(null)).toBe('');
  });

  it('round-trips a valid date input', () => {
    const value = '2025-03-10';
    expect(toDateInputValue(dateInputToEndOfDayMs(value))).toBe(value);
  });

  it('pads single-digit months and days', () => {
    expect(toDateInputValue(new Date(2025, 0, 5, 12, 0, 0).getTime())).toBe('2025-01-05');
  });
});

describe('recurrencePayloadFromDraft', () => {
  it('clears with the empty defaults', () => {
    expect(recurrencePayloadFromDraft({ freq: '', interval: 5, until: '2025-03-10' })).toEqual({
      freq: null,
      interval: 1,
      until: null,
    });
  });

  it('maps a rule without an end date', () => {
    expect(recurrencePayloadFromDraft({ freq: 'weekly', interval: 2, until: '' })).toEqual({
      freq: 'weekly',
      interval: 2,
      until: null,
    });
  });

  it('maps a rule with an end date to end of local day', () => {
    expect(recurrencePayloadFromDraft({ freq: 'monthly', interval: 1, until: '2025-03-10' })).toEqual({
      freq: 'monthly',
      interval: 1,
      until: new Date(2025, 2, 10, 23, 59, 59, 999).getTime(),
    });
  });
});
