/// Small date helpers for the Plan studio (Stage A). due_date is stored as
/// unix-ms UTC; today/overdue are evaluated in local day boundaries.

export function todayStartMs(): number {
  const now = new Date();
  return new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
}

export function isDueToday(dueDateMs: number | null): boolean {
  if (dueDateMs === null) return false;
  const start = todayStartMs();
  return dueDateMs >= start && dueDateMs < start + 86_400_000;
}

export function isOverdue(dueDateMs: number | null): boolean {
  if (dueDateMs === null) return false;
  return dueDateMs < todayStartMs();
}

export function formatDueDate(dueDateMs: number | null): string {
  if (dueDateMs === null) return "—";
  const d = new Date(dueDateMs);
  return d.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
  });
}

/// Local UTC offset in minutes east of UTC for `date` (UTC+2 → 120,
/// UTC−8 → −480). Matches the `tz_offset_minutes` argument of get_time_report.
export function utcOffsetMinutes(date: Date = new Date()): number {
  return -date.getTimezoneOffset();
}
