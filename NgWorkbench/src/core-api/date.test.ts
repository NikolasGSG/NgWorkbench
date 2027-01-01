import { describe, it, expect } from 'vitest';
import {
  todayStartMs,
  isDueToday,
  isOverdue,
  formatDueDate,
  utcOffsetMinutes,
} from './date';

describe('date helpers', () => {
  it('todayStartMs returns midnight of today', () => {
    const now = Date.now();
    const start = todayStartMs();
    expect(start).toBeLessThanOrEqual(now);
    expect(now - start).toBeLessThan(86_400_000);
  });

  it('isDueToday is false for null and true for today', () => {
    expect(isDueToday(null)).toBe(false);
    const start = todayStartMs();
    expect(isDueToday(start + 10_000)).toBe(true);
    expect(isDueToday(start - 1)).toBe(false);
    expect(isDueToday(start + 86_400_000)).toBe(false);
  });

  it('isOverdue is false for null and true for dates before today', () => {
    expect(isOverdue(null)).toBe(false);
    const start = todayStartMs();
    expect(isOverdue(start - 1)).toBe(true);
    expect(isOverdue(start)).toBe(false);
    expect(isOverdue(start + 1)).toBe(false);
  });

  it('formatDueDate returns dash for null', () => {
    expect(formatDueDate(null)).toBe('—');
  });

  it('utcOffsetMinutes returns minutes east of UTC', () => {
    const west = { getTimezoneOffset: () => 480 } as Date;
    expect(utcOffsetMinutes(west)).toBe(-480);
    const east = { getTimezoneOffset: () => -120 } as Date;
    expect(utcOffsetMinutes(east)).toBe(120);
    const real = new Date(2025, 0, 15, 12, 0, 0);
    expect(utcOffsetMinutes(real)).toBe(-real.getTimezoneOffset());
  });
});
