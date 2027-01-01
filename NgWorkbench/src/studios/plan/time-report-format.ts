/// Pure formatting helpers for the time reports view (Stage A). No React, no
/// I/O — unit testable. Inputs are whole minutes as returned by `get_time_report`.

export type VarianceTone = 'none' | 'even' | 'over' | 'under';

/// Format a minute count as "2h 5m", "45m", "3h", "-1h 30m", or "0m".
/// Null, NaN, and infinite values render as "—".
export function formatMinutes(minutes: number | null): string {
  if (minutes === null || !Number.isFinite(minutes)) return '—';
  const rounded = Math.round(minutes);
  const sign = rounded < 0 ? '-' : '';
  const abs = Math.abs(rounded);
  if (abs < 60) return `${sign}${abs}m`;
  const hours = Math.floor(abs / 60);
  const mins = abs % 60;
  return mins === 0 ? `${sign}${hours}h` : `${sign}${hours}h ${mins}m`;
}

/// Format a variance (actual minus estimate): null renders "—", zero renders
/// "On estimate", and non-zero values render with an explicit sign.
export function formatVariance(varianceMinutes: number | null): string {
  if (varianceMinutes === null || !Number.isFinite(varianceMinutes)) return '—';
  const rounded = Math.round(varianceMinutes);
  if (rounded === 0) return 'On estimate';
  return rounded > 0 ? `+${formatMinutes(rounded)}` : `-${formatMinutes(-rounded)}`;
}

/// Classify a variance for color coding: over estimate, under estimate,
/// exactly on estimate, or no estimate to compare against.
export function varianceTone(varianceMinutes: number | null): VarianceTone {
  if (varianceMinutes === null || !Number.isFinite(varianceMinutes)) return 'none';
  const rounded = Math.round(varianceMinutes);
  if (rounded === 0) return 'even';
  return rounded > 0 ? 'over' : 'under';
}

/// ISO week label such as "2025-W01" (week zero-padded to two digits).
export function formatWeekLabel(year: number, week: number): string {
  return `${year}-W${String(week).padStart(2, '0')}`;
}
