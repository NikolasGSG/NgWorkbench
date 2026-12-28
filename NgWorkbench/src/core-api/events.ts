import { listen, type UnlistenFn } from '@tauri-apps/api/event';

/// Typed event subscription door. Backend events are consumed only through
/// core-api so payload shapes stay centralized.
export function onEvent<T>(
  name: string,
  handler: (payload: T) => void,
): Promise<UnlistenFn> {
  return listen<T>(name, (event) => handler(event.payload));
}