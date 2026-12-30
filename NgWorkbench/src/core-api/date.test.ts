import { describe, it, expect } from 'vitest';
import { todayStartMs, isDueToday, isOverdue, formatDueDate } from './date';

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
});
