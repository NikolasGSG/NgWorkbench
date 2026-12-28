import { describe, it, expect } from 'vitest';
import { ERROR_KINDS, isAppError, errorMessage } from './errors';

describe('core-api error taxonomy', () => {
  it('exposes the nine approved error kinds (P-11 / D-027)', () => {
    expect([...ERROR_KINDS].sort()).toEqual(
      [
        'Cancelled',
        'Conflict',
        'Db',
        'IntegrationUnavailable',
        'Io',
        'Migration',
        'NotFound',
        'PermissionDenied',
        'Validation',
      ].sort(),
    );
  });

  it('recognises a well-formed AppError', () => {
    expect(isAppError({ kind: 'Conflict', message: 'stale revision' })).toBe(true);
  });

  it('rejects an unknown kind', () => {
    expect(isAppError({ kind: 'Bogus', message: 'x' })).toBe(false);
  });

  it('rejects non-objects and missing fields', () => {
    expect(isAppError(null)).toBe(false);
    expect(isAppError('Conflict')).toBe(false);
    expect(isAppError({ kind: 'Db' })).toBe(false);
    expect(isAppError({ message: 'x' })).toBe(false);
  });

  it('formats an AppError as "Kind: message"', () => {
    expect(errorMessage({ kind: 'NotFound', message: 'project 42' })).toBe(
      'NotFound: project 42',
    );
  });

  it('falls back to Error.message and then String()', () => {
    expect(errorMessage(new Error('boom'))).toBe('boom');
    expect(errorMessage('plain')).toBe('plain');
  });
});