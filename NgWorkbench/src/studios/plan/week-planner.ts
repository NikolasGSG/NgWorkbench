/// Pure week logic for the Plan studio weekly planner (Stage A). Weeks run
/// Monday 00:00 to Sunday 23:59 local time. No React, no IPC.
import type { Task, TimeEntry } from '../../core-api/types';

export const DAY_MS = 86_400_000;
export const WEEKDAY_LABELS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

/// Local midnight (00:00:00.000) of the day that contains `ms`.
export function startOfLocalDay(ms: number): number {
  const d = new Date(ms);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
}

/// Calendar-day shift that keeps the local time of day (DST-safe).
export function addLocalDays(ms: number, days: number): number {
  const d = new Date(ms);
  return new Date(
    d.getFullYear(),
    d.getMonth(),
    d.getDate() + days,
    d.getHours(),
    d.getMinutes(),
    d.getSeconds(),
    d.getMilliseconds(),
  ).getTime();
}

/// Local midnight of the Monday that starts the week containing `ms`.
export function weekStartMs(ms: number): number {
  const d = new Date(ms);
  const dow = (d.getDay() + 6) % 7; // 0 = Monday .. 6 = Sunday
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() - dow).getTime();
}

/// The seven local midnights (Monday..Sunday) of the week starting at `weekStart`.
export function weekDays(weekStart: number): number[] {
  const d = new Date(weekStart);
  return Array.from({ length: 7 }, (_, i) =>
    new Date(d.getFullYear(), d.getMonth(), d.getDate() + i).getTime(),
  );
}

/// Index 0..6 of the local day of `ms` in the week starting at `weekStart`, or -1
/// when the day is outside that week.
export function dayIndexInWeek(ms: number, weekStart: number): number {
  const monday = startOfLocalDay(weekStart);
  const index = Math.round((startOfLocalDay(ms) - monday) / DAY_MS);
  return index >= 0 && index <= 6 ? index : -1;
}

/// Format `ms` as a local YYYY-MM-DD date string.
export function localDateIso(ms: number): string {
  const d = new Date(ms);
  const y = String(d.getFullYear()).padStart(4, '0');
  const m = String(d.getMonth() + 1).padStart(2, '0');
  const day = String(d.getDate()).padStart(2, '0');
  return `${y}-${m}-${day}`;
}

/// Parse a YYYY-MM-DD local date and HH:MM local time into a timestamp.
/// Returns null for impossible dates or malformed times.
export function localDateTimeToMs(
  dateValue: string,
  timeValue: string,
): number | null {
  const dm = /^(\d{4})-(\d{2})-(\d{2})$/.exec(dateValue);
  const tm = /^(\d{2}):(\d{2})$/.exec(timeValue);
  if (!dm || !tm) return null;
  const year = Number(dm[1]);
  const month = Number(dm[2]);
  const day = Number(dm[3]);
  const hour = Number(tm[1]);
  const minute = Number(tm[2]);
  if (hour > 23 || minute > 59) return null;
  const date = new Date(year, month - 1, day, hour, minute, 0, 0);
  if (
    date.getFullYear() !== year ||
    date.getMonth() !== month - 1 ||
    date.getDate() !== day
  ) {
    return null;
  }
  return date.getTime();
}

/// Whole tracked minutes per day (Monday..Sunday) from time entries whose
/// start falls in the week. Running entries count up to `nowMs`; durations
/// accumulate in milliseconds and round down once per day.
export function trackedMinutesByDay(
  entries: TimeEntry[],
  weekStart: number,
  nowMs: number,
): number[] {
  const ms = [0, 0, 0, 0, 0, 0, 0];
  for (const entry of entries) {
    const idx = dayIndexInWeek(entry.start_ts, weekStart);
    if (idx < 0) continue;
    const end = entry.end_ts ?? nowMs;
    ms[idx] += Math.max(0, end - entry.start_ts);
  }
  return ms.map((total) => Math.floor(total / 60_000));
}

/// Tasks due on each day (Monday..Sunday) of the week, skipping cancelled
/// tasks and tasks without a due date. Each day's list is sorted by due time
/// and then title.
export function dueTasksByDay(tasks: Task[], weekStart: number): Task[][] {
  const days: Task[][] = [[], [], [], [], [], [], []];
  for (const task of tasks) {
    if (task.due_date === null || task.status === 'cancelled') continue;
    const idx = dayIndexInWeek(task.due_date, weekStart);
    if (idx < 0) continue;
    days[idx].push(task);
  }
  for (const day of days) {
    day.sort(
      (a, b) => (a.due_date ?? 0) - (b.due_date ?? 0) || a.title.localeCompare(b.title),
    );
  }
  return days;
}

/// Sum of estimates (minutes) for a list of tasks; tasks without an estimate
/// count as zero.
export function estimateMinutes(tasks: Task[]): number {
  return tasks.reduce((sum, task) => sum + (task.estimate_minutes ?? 0), 0);
}
