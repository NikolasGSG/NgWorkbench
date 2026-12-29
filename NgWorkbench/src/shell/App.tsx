import { useEffect } from 'react';
import { studios } from '../studios/manifest';
import { useWorkspace } from '../workspace/context';
import { CommandPalette } from './CommandPalette';
import { ConflictReview } from './ConflictReview';
import { Inspector } from './Inspector';
import { resolveShortcut } from './shortcuts';
import { Sidebar } from './Sidebar';
import { WorkArea } from './WorkArea';

/// App shell (Phase 4): sidebar + work area + hideable inspector per window,
/// with the O-02.2 keyboard map (D-032) dispatched from one listener.
export function App() {
  const ws = useWorkspace();

  useEffect(() => {
    const handler = (event: KeyboardEvent) => {
      const target = event.target as HTMLElement | null;
      const inTextField =
        target !== null &&
        (target.tagName === 'INPUT' ||
          target.tagName === 'TEXTAREA' ||
          target.tagName === 'SELECT' ||
          target.isContentEditable);
      const action = resolveShortcut(
        {
          key: event.key,
          metaKey: event.metaKey,
          shiftKey: event.shiftKey,
          altKey: event.altKey,
          inTextField,
        },
        studios.list().length,
      );
      if (action === null) return;
      event.preventDefault();
      switch (action.type) {
        case 'palette':
          ws.setPaletteOpen(!ws.paletteOpen);
          break;
        case 'studio': {
          const studio = studios.list()[action.index];
          if (studio) ws.setActiveStudio(studio.id);
          break;
        }
        case 'close-tab':
          if (ws.activeTab !== null) ws.closeTab(ws.activeTab);
          break;
        case 'toggle-inspector':
          ws.toggleInspector();
          break;
        case 'new-window':
          void ws.newWindow();
          break;
      }
    };
    window.addEventListener('keydown', handler);
    return () => window.removeEventListener('keydown', handler);
  }, [ws]);

  return (
    <div className="shell">
      <Sidebar />
      <WorkArea />
      {ws.inspectorOpen && <Inspector />}
      {ws.paletteOpen && <CommandPalette />}
      {ws.conflictsOpen && <ConflictReview />}
    </div>
  );
}
