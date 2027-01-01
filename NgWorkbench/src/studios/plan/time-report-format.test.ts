import { describe, it, expect } from 'vitest';
import {
  formatMinutes,
  formatVariance,
  formatWeekLabel,
  varianceTone,
} from './time-report-format';

describe('formatMinutes', () => {
  it('renders null as a dash', () => {
    expect(formatMinutes(null)).toBe('—');
  });

  it('renders non-finite values as a dash', () => {
    expect(formatMinutes(Number.NaN)).toBe('—');
    expect(formatMinutes(Number.POSITIVE_INFINITY)).toBe('—');
  });

  it('renders zero as 0m', () => {
    expect(formatMinutes(0)).toBe('0m');
  });

  it('renders minutes below an hour', () => {
    expect(formatMinutes(45)).toBe('45m');
    expect(formatMinutes(59)).toBe('59m');
  });

  it('renders whole hours without a minute part', () => {
    expect(formatMinutes(60)).toBe('1h');
    expect(formatMinutes(120)).toBe('2h');
    expect(formatMinutes(1440)).toBe('24h');
  });

  it('renders hours and minutes together', () => {
    expect(formatMinutes(90)).toBe('1h 30m');
    expect(formatMinutes(125)).toBe('2h 5m');
  });

  it('keeps the sign for negative durations', () => {
    expect(formatMinutes(-30)).toBe('-30m');
    expect(formatMinutes(-90)).toBe('-1h 30m');
  });

  it('rounds fractional minutes', () => {
    expect(formatMinutes(89.6)).toBe('1h 30m');
  });
});

describe('formatVariance', () => {
  it('renders null as a dash', () => {
    expect(formatVariance(null)).toBe('—');
  });

  it('renders zero as On estimate', () => {
    expect(formatVariance(0)).toBe('On estimate');
  });

  it('renders a positive variance with a plus sign', () => {
    expect(formatVariance(60)).toBe('+1h');
    expect(formatVariance(90)).toBe('+1h 30m');
  });

  it('renders a negative variance with a minus sign', () => {
    expect(formatVariance(-45)).toBe('-45m');
    expect(formatVariance(-120)).toBe('-2h');
  });
});

describe('varianceTone', () => {
  it('returns none when there is no estimate', () => {
    expect(varianceTone(null)).toBe('none');
    expect(varianceTone(Number.NaN)).toBe('none');
  });

  it('returns even for zero variance', () => {
    expect(varianceTone(0)).toBe('even');
  });

  it('returns over for positive variance', () => {
    expect(varianceTone(15)).toBe('over');
  });

  it('returns under for negative variance', () => {
    expect(varianceTone(-15)).toBe('under');
  });
});

describe('formatWeekLabel', () => {
  it('pads single-digit weeks', () => {
    expect(formatWeekLabel(2025, 1)).toBe('2025-W01');
  });

  it('keeps two-digit weeks', () => {
    expect(formatWeekLabel(2024, 46)).toBe('2024-W46');
    expect(formatWeekLabel(2026, 12)).toBe('2026-W12');
  });
});
