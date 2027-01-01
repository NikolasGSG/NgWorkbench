import { describe, it, expect } from 'vitest';
import type { HealthFlag, HealthStatus, ProjectHealth } from '../../core-api/types';
import {
  DEFAULT_INACTIVE_DAYS,
  DEFAULT_STALLED_DAYS,
  HEALTH_FLAG_LABELS,
  HEALTH_STATUS_LABELS,
  describeHealthReasons,
  healthTone,
  orderedHealthFlags,
  parseThresholdInput,
  validateThresholds,
} from './health-format';

function makeHealth(overrides: Partial<ProjectHealth> = {}): ProjectHealth {
  return {
    project_id: 'p1',
    status: 'on_track',
    flags: [],
    open_tasks: 2,
    done_tasks: 0,
    cancelled_tasks: 0,
    overdue_tasks: 0,
    blocked_tasks: 0,
    last_activity_ms: 1_000,
    days_since_activity: 0,
    stalled_days: 7,
    inactive_days: 14,
    ...overrides,
  };
}

describe('labels and tones', () => {
  it('has a label for every status and flag', () => {
    const statuses: HealthStatus[] = [
      'on_track',
      'complete',
      'stalled',
      'inactive',
      'late',
      'blocked',
    ];
    for (const status of statuses) {
      expect(HEALTH_STATUS_LABELS[status].length).toBeGreaterThan(0);
    }
    const flags: HealthFlag[] = ['late', 'blocked', 'stalled', 'inactive'];
    for (const flag of flags) {
      expect(HEALTH_FLAG_LABELS[flag].length).toBeGreaterThan(0);
    }
    expect(HEALTH_STATUS_LABELS.on_track).toBe('On track');
    expect(HEALTH_FLAG_LABELS.blocked).toBe('Blocked');
  });

  it('maps statuses to badge tones', () => {
    expect(healthTone('on_track')).toBe('ok');
    expect(healthTone('complete')).toBe('muted');
    expect(healthTone('stalled')).toBe('warn');
    expect(healthTone('inactive')).toBe('warn');
    expect(healthTone('late')).toBe('bad');
    expect(healthTone('blocked')).toBe('bad');
  });

  it('orders flags late, blocked, stalled, inactive', () => {
    const h = makeHealth({ flags: ['inactive', 'late', 'blocked'] });
    expect(orderedHealthFlags(h)).toEqual(['late', 'blocked', 'inactive']);
    expect(orderedHealthFlags(makeHealth())).toEqual([]);
  });
});

describe('describeHealthReasons', () => {
  it('says no tasks yet for an empty project and no health issues otherwise', () => {
    expect(describeHealthReasons(makeHealth({ open_tasks: 0, days_since_activity: null }))).toEqual([
      'No tasks yet',
    ]);
    expect(describeHealthReasons(makeHealth())).toEqual(['No health issues']);
  });

  it('describes overdue tasks and singular/plural wording', () => {
    expect(describeHealthReasons(makeHealth({ status: 'late', flags: ['late'], overdue_tasks: 1 }))).toEqual([
      '1 overdue open task',
    ]);
    expect(describeHealthReasons(makeHealth({ status: 'late', flags: ['late'], overdue_tasks: 3 }))).toEqual([
      '3 overdue open tasks',
    ]);
  });

  it('describes blocked tasks with dependency wording', () => {
    expect(
      describeHealthReasons(
        makeHealth({ status: 'blocked', flags: ['blocked'], blocked_tasks: 1 }),
      ),
    ).toEqual(['1 open task blocked by unfinished dependency']);
    expect(
      describeHealthReasons(
        makeHealth({ status: 'blocked', flags: ['blocked'], blocked_tasks: 2, overdue_tasks: 1 }),
      ),
    ).toEqual(['1 overdue open task', '2 open tasks blocked by unfinished dependencies']);
  });

  it('describes stalled and inactive with their thresholds', () => {
    expect(
      describeHealthReasons(
        makeHealth({ status: 'stalled', flags: ['stalled'], stalled_days: 7 }),
      ),
    ).toEqual(['no task or time activity for more than 7 days']);
    expect(
      describeHealthReasons(
        makeHealth({
          status: 'inactive',
          flags: ['stalled', 'inactive'],
          stalled_days: 1,
          inactive_days: 14,
        }),
      ),
    ).toEqual([
      'no task or time activity for more than 1 day',
      'no activity of any kind for more than 14 days',
    ]);
  });

  it('describes a complete project', () => {
    expect(
      describeHealthReasons(
        makeHealth({
          status: 'complete',
          open_tasks: 0,
          done_tasks: 3,
          cancelled_tasks: 1,
          days_since_activity: 4,
        }),
      ),
    ).toEqual(['all tasks done or cancelled']);
  });
});

describe('threshold inputs', () => {
  it('keeps the documented defaults', () => {
    expect(DEFAULT_STALLED_DAYS).toBe(7);
    expect(DEFAULT_INACTIVE_DAYS).toBe(14);
  });

  it('parses whole days within 1..365 and rejects everything else', () => {
    expect(parseThresholdInput('7')).toBe(7);
    expect(parseThresholdInput(' 14 ')).toBe(14);
    expect(parseThresholdInput('1')).toBe(1);
    expect(parseThresholdInput('365')).toBe(365);
    expect(parseThresholdInput('0')).toBeNull();
    expect(parseThresholdInput('366')).toBeNull();
    expect(parseThresholdInput('-1')).toBeNull();
    expect(parseThresholdInput('7.5')).toBeNull();
    expect(parseThresholdInput('7d')).toBeNull();
    expect(parseThresholdInput('')).toBeNull();
  });

  it('validates both inputs with separate messages', () => {
    expect(validateThresholds('7', '14')).toBeNull();
    expect(validateThresholds('1', '365')).toBeNull();
    const stalled = validateThresholds('0', '14');
    expect(stalled).toContain('Stalled days');
    const inactive = validateThresholds('7', '366');
    expect(inactive).toContain('Inactive days');
  });
});
