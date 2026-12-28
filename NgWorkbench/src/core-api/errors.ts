export const ERROR_KINDS = [
  'Validation',
  'NotFound',
  'Conflict',
  'PermissionDenied',
  'Io',
  'Db',
  'Migration',
  'IntegrationUnavailable',
  'Cancelled',
] as const;

export type ErrorKind = (typeof ERROR_KINDS)[number];

export interface AppError {
  kind: ErrorKind;
  message: string;
}

export function isAppError(value: unknown): value is AppError {
  if (typeof value !== 'object' || value === null) return false;
  const candidate = value as { kind?: unknown; message?: unknown };
  return (
    typeof candidate.message === 'string' &&
    ERROR_KINDS.includes(candidate.kind as ErrorKind)
  );
}

export function errorMessage(error: unknown): string {
  if (isAppError(error)) return `${error.kind}: ${error.message}`;
  if (error instanceof Error) return error.message;
  return String(error);
}