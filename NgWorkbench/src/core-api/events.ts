import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { LspDiagnostic } from './types';

/// Broadcast by the Rust core after every mutation so all windows refresh
/// (ARCHITECTURE §6). Payload is null; listeners refetch through commands.
export const WORKSPACE_CHANGED_EVENT = 'workspace-changed';
/// Sent to one window when another window opens its artifact there
/// (clarified D-014): payload is the TabRef to activate.
export const ACTIVATE_ARTIFACT_EVENT = 'activate-artifact';
/// Emitted by the Build Studio debounced filesystem watcher when files or Git
/// metadata change in a watched linked repository (BI-2).
export const BUILD_REPO_CHANGED_EVENT = 'build-repo-changed';
/// Emitted by the Build Studio LSP client when a language server publishes
/// diagnostics for a document in a watched repository (BI-4).
export const BUILD_LSP_DIAGNOSTICS_EVENT = 'build-lsp-diagnostics';

export interface BuildRepoChangedPayload {
  repo_id: string;
  paths: string[];
  git_changed: boolean;
}

/// Payload for `build-lsp-diagnostics` events (BI-4).
export interface BuildLspDiagnosticsPayload {
  repo_id: string;
  diagnostics: LspDiagnostic[];
}

/// Typed event subscription door. Backend events are consumed only through
/// core-api so payload shapes stay centralized.
export function onEvent<T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}