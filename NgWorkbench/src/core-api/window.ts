import { getCurrentWindow } from '@tauri-apps/api/window';

/// Current window label through the core-api door (Phase 4 sessions are
/// keyed by label, D-032). Outside a Tauri webview (tests, plain browser)
/// there is no window host, so the label falls back to 'main'.
export function currentWindowLabel(): string {
  try {
    return getCurrentWindow().label;
  } catch {
    return 'main';
  }
}
