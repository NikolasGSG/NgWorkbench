/// Pure helpers for recurring tasks in the Plan studio (Stage A). No React,
/// no IPC. Mirrors the Rust repeat rule: frequency daily | weekly | monthly,
/// interval 1..=365, optional inclusive end date.
import type { RecurrenceFreq, Task } from '../../core-api/types';

export const RECURRENCE_OPTIONS: RecurrenceFreq[] = ['daily', 'weekly', 'monthly'];
export const RECURRENCE_FREQ_LABELS: Record<RecurrenceFreq, string> = {
  daily: 'Daily',
  weekly: 'Weekly',
  monthly: 'Monthly',
};
export const MAX_RECURRENCE_INTERVAL = 365;

export interface RecurrenceDraft {
  freq: RecurrenceFreq | '';
  interval: number;
  /** Local date as YYYY-MM-DD, or '' for no end date. */
  until: string;
}

/// Validate a form draft. Returns a message, or null when valid. Clearing the
/// rule (`freq === ''`) needs no other values.
export function validateRecurrenceDraft(draft: RecurrenceDraft): string | null {
  if (draft.freq === '') return null;
  if (
    !Number.isInteger(draft.interval) ||
    draft.interval < 1 ||
    draft.interval > MAX_RECURRENCE_INTERVAL
  ) {
    return `Interval must be a whole number from 1 to ${MAX_RECURRENCE_INTERVAL}.`;
  }
  if (draft.until !== '' && dateInputToEndOfDayMs(draft.until) === null) {
    return 'End date must be a valid date.';
  }
  return null;
}

/// Plain-language repeat rule, e.g. "Every day", "Every 2 weeks until Mar 5".
export function describeRecurrence(
  freq: RecurrenceFreq,
  interval: number,
  untilMs: number | null,
  formatDate: (ms: number) => string,
): string {
  const singular = interval <= 1;
  const every = singular ? 'Every' : `Every ${interval}`;
  const unit = singular
    ? { daily: 'day', weekly: 'week', monthly: 'month' }[freq]
    : { daily: 'days', weekly: 'weeks', monthly: 'months' }[freq];
  const base = `${every} ${unit}`;
  return untilMs === null ? base : `${base} until ${formatDate(untilMs)}`;
}

/// Repeat label for a task, or null when the task does not repeat.
export function taskRecurrenceLabel(
  task: Task,
  formatDate: (ms: number) => string,
): string | null {
  if (task.recurrence_freq === null) return null;
  return describeRecurrence(
    task.recurrence_freq,
    task.recurrence_interval,
    task.recurrence_until,
    formatDate,
  );
}

/// Parse a local date input value (YYYY-MM-DD) into the end of that local day
/// (23:59:59.999). Returns null for empty or invalid dates.
export function dateInputToEndOfDayMs(value: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!match) return null;
  const year = Number(match[1]);
  const month = Number(match[2]);
  const day = Number(match[3]);
  const date = new Date(year, month - 1, day, 23, 59, 59, 999);
  if (
    date.getFullYear() !== year ||
    date.getMonth() !== month - 1 ||
    date.getDate() !== day
  ) {
    return null;
  }
  return date.getTime();
}

/// Format a timestamp as a local date input value (YYYY-MM-DD), or '' for null.
export function toDateInputValue(ms: number | null): string {
  if (ms === null) return '';
  const date = new Date(ms);
  const y = String(date.getFullYear()).padStart(4, '0');
  const m = String(date.getMonth() + 1).padStart(2, '0');
  const d = String(date.getDate()).padStart(2, '0');
  return `${y}-${m}-${d}`;
}

/// Convert a valid draft to the `set_task_recurrence` payload. Clearing the
/// rule sends freq null with the empty defaults (interval 1, until null).
export function recurrencePayloadFromDraft(draft: RecurrenceDraft): {
  freq: RecurrenceFreq | null;
  interval: number;
  until: number | null;
} {
  if (draft.freq === '') return { freq: null, interval: 1, until: null };
  return {
    freq: draft.freq,
    interval: draft.interval,
    until: draft.until === '' ? null : dateInputToEndOfDayMs(draft.until),
  };
}
