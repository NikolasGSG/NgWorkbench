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

/// Guard the native window close request (E3). The handler returns true to
/// let the window close or false to keep it open (for example while the
/// shared unsaved-changes dialog is open). Outside Tauri this is a no-op.
export async function onWindowCloseRequested(
  handler: () => boolean | Promise<boolean>,
): Promise<() => void> {
  try {
    const window = getCurrentWindow();
    return await window.onCloseRequested(async (event) => {
      event.preventDefault();
      let close = false;
      try {
        close = await handler();
      } catch {
        close = false;
      }
      if (close) await window.destroy();
    });
  } catch {
    return () => undefined;
  }
}

/// Close (destroy) this window without firing another close-requested guard.
/// Outside Tauri this is a no-op.
export async function closeCurrentWindow(): Promise<void> {
  try {
    await getCurrentWindow().destroy();
  } catch {
    // Outside Tauri there is no window host.
  }
}
