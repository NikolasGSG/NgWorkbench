import { invoke } from '@tauri-apps/api/core';

/// Single IPC door (P-02 / D-027): no component calls invoke directly.
/// Every backend command goes through core-api so the wire contract and
/// error taxonomy stay centralized.
export function command<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(cmd, args);
}