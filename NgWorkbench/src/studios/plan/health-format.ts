/// Pure formatting and validation helpers for the portfolio health view
/// (Stage A). No React, no IPC.
import type { HealthFlag, HealthStatus, ProjectHealth } from '../../core-api/types';

export const HEALTH_STATUS_LABELS: Record<HealthStatus, string> = {
  on_track: 'On track',
  complete: 'Complete',
  stalled: 'Stalled',
  inactive: 'Inactive',
  late: 'Late',
  blocked: 'Blocked',
};

export const HEALTH_FLAG_LABELS: Record<HealthFlag, string> = {
  late: 'Late',
  blocked: 'Blocked',
  stalled: 'Stalled',
  inactive: 'Inactive',
};

export type HealthTone = 'ok' | 'muted' | 'warn' | 'bad';

/// Visual tone for a status badge.
export function healthTone(status: HealthStatus): HealthTone {
  switch (status) {
    case 'on_track':
      return 'ok';
    case 'complete':
      return 'muted';
    case 'stalled':
    case 'inactive':
      return 'warn';
    case 'late':
    case 'blocked':
      return 'bad';
  }
}

const FLAG_ORDER: HealthFlag[] = ['late', 'blocked', 'stalled', 'inactive'];

/// The fired flags in a stable display order (late, blocked, stalled, inactive).
export function orderedHealthFlags(h: ProjectHealth): HealthFlag[] {
  return FLAG_ORDER.filter((flag) => h.flags.includes(flag));
}

function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? '' : 's'}`;
}

function dayWord(days: number): string {
  return `${days} ${days === 1 ? 'day' : 'days'}`;
}

/// One-line reasons for the project's health status, in plain words.
export function describeHealthReasons(h: ProjectHealth): string[] {
  const reasons: string[] = [];
  if (h.overdue_tasks > 0) {
    reasons.push(plural(h.overdue_tasks, 'overdue open task'));
  }
  if (h.blocked_tasks > 0) {
    reasons.push(
      `${plural(h.blocked_tasks, 'open task')} blocked by unfinished ${
        h.blocked_tasks === 1 ? 'dependency' : 'dependencies'
      }`,
    );
  }
  if (h.flags.includes('stalled')) {
    reasons.push(`no task or time activity for more than ${dayWord(h.stalled_days)}`);
  }
  if (h.flags.includes('inactive')) {
    reasons.push(`no activity of any kind for more than ${dayWord(h.inactive_days)}`);
  }
  if (h.status === 'complete') {
    reasons.push('all tasks done or cancelled');
  }
  if (reasons.length === 0) {
    reasons.push(h.open_tasks === 0 ? 'No tasks yet' : 'No health issues');
  }
  return reasons;
}

export const DEFAULT_STALLED_DAYS = 7;
export const DEFAULT_INACTIVE_DAYS = 14;
export const MIN_THRESHOLD_DAYS = 1;
export const MAX_THRESHOLD_DAYS = 365;

/// Parse a threshold input: a whole number of days in 1..=365, else null.
export function parseThresholdInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!/^\d+$/.test(trimmed)) return null;
  const value = Number(trimmed);
  return value >= MIN_THRESHOLD_DAYS && value <= MAX_THRESHOLD_DAYS ? value : null;
}

/// Validate both threshold inputs; returns the first error message or null.
export function validateThresholds(
  stalledRaw: string,
  inactiveRaw: string,
): string | null {
  if (parseThresholdInput(stalledRaw) === null) {
    return `Stalled days must be a whole number from ${MIN_THRESHOLD_DAYS} to ${MAX_THRESHOLD_DAYS}.`;
  }
  if (parseThresholdInput(inactiveRaw) === null) {
    return `Inactive days must be a whole number from ${MIN_THRESHOLD_DAYS} to ${MAX_THRESHOLD_DAYS}.`;
  }
  return null;
}
