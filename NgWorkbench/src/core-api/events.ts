import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/// Broadcast by the Rust core after every mutation so all windows refresh
/// (ARCHITECTURE §6). Payload is null; listeners refetch through commands.
export const WORKSPACE_CHANGED_EVENT = 'workspace-changed';
/// Sent to one window when another window opens its artifact there
/// (clarified D-014): payload is the TabRef to activate.
export const ACTIVATE_ARTIFACT_EVENT = 'activate-artifact';

/// Typed event subscription door. Backend events are consumed only through
/// core-api so payload shapes stay centralized.
export function onEvent<T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}