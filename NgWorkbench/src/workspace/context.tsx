import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useState,
  type ReactNode,
} from 'react';
import { command } from '../core-api/client';
import { errorMessage } from '../core-api/errors';
import {
  ACTIVATE_ARTIFACT_EVENT,
  WORKSPACE_CHANGED_EVENT,
  onEvent,
} from '../core-api/events';
import type { SyncStatus } from '../core-api/types';
import { currentWindowLabel } from '../core-api/window';
import {
  activateTab as activateTabIn,
  closeTab as closeTabIn,
  defaultWindowState,
  openTab as openTabIn,
  parseWindowState,
  tabKey,
  type TabRef,
  type WindowState,
} from './state';

interface WorkspaceContextValue {
  windowState: WindowState;
  label: string;
  hydrated: boolean;
  dbError: string | null;
  syncStatus: SyncStatus | null;
  paletteOpen: boolean;
  conflictsOpen: boolean;
  tabTitles: Record<string, string>;
  activeStudio: string;
  activeProjectId: string | null;
  inspectorOpen: boolean;
  tabs: TabRef[];
  activeTab: TabRef | null;
  setPaletteOpen: (open: boolean) => void;
  setConflictsOpen: (open: boolean) => void;
  setActiveStudio: (id: string) => void;
  setActiveProjectId: (id: string | null) => void;
  toggleInspector: () => void;
  openArtifact: (ref: TabRef, opts?: { newWindow?: boolean }) => Promise<void>;
  closeTab: (ref: TabRef) => void;
  activateTab: (ref: TabRef) => void;
  registerTabTitle: (ref: TabRef, title: string) => void;
  refreshSync: () => Promise<void>;
  newWindow: () => Promise<void>;
}

const WorkspaceContext = createContext<WorkspaceContextValue | null>(null);

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const [windowState, setWindowState] = useState<WindowState>(defaultWindowState);
  const [label, setLabel] = useState('main');
  const [hydrated, setHydrated] = useState(false);
  const [dbError, setDbError] = useState<string | null>(null);
  const [syncStatus, setSyncStatus] = useState<SyncStatus | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [conflictsOpen, setConflictsOpen] = useState(false);
  const [tabTitles, setTabTitles] = useState<Record<string, string>>({});

  const refreshSync = useCallback(async () => {
    try {
      const status = await command<SyncStatus>('sync_status');
      setSyncStatus(status);
    } catch (error) {
      setDbError(errorMessage(error));
    }
  }, []);

  // Hydration (D-032): restore this window's logical session, then subscribe
  // to cross-window activation and workspace-wide mutation broadcasts.
  useEffect(() => {
    let cancelled = false;
    const unsubscribes: Array<() => void> = [];
    void (async () => {
      const currentLabel = currentWindowLabel();
      setLabel(currentLabel);
      try {
        const stored = await command<unknown>('load_window_session', { label: currentLabel });
        if (!cancelled) {
          setWindowState(parseWindowState(stored));
          setHydrated(true);
        }
      } catch (error) {
        if (!cancelled) {
          setDbError(errorMessage(error));
          setWindowState(defaultWindowState());
          setHydrated(true);
        }
      }
      if (cancelled) return;
      try {
        const offActivate = await onEvent<TabRef>(ACTIVATE_ARTIFACT_EVENT, (ref) => {
          setWindowState((s) => openTabIn(s, ref));
        });
        unsubscribes.push(offActivate);
        const offChanged = await onEvent<null>(WORKSPACE_CHANGED_EVENT, () => {
          void refreshSync();
        });
        unsubscribes.push(offChanged);
      } catch {
        // Outside Tauri there is no event bus; the shell still renders.
      }
      void refreshSync();
    })();
    return () => {
      cancelled = true;
      unsubscribes.forEach((off) => off());
    };
  }, [refreshSync]);

  // Debounced session persistence; only after hydration so defaults never
  // overwrite a stored session before it has been read.
  useEffect(() => {
    if (!hydrated) return;
    const timer = setTimeout(() => {
      command<void>('save_window_session', { label, windowState }).catch((error: unknown) =>
        setDbError(errorMessage(error)),
      );
    }, 250);
    return () => clearTimeout(timer);
  }, [hydrated, label, windowState]);

  const setActiveStudio = useCallback((id: string) => {
    setWindowState((s) => ({ ...s, active_studio: id, active_tab: null }));
  }, []);

  const setActiveProjectId = useCallback((id: string | null) => {
    setWindowState((s) => ({ ...s, active_project_id: id }));
  }, []);

  const toggleInspector = useCallback(() => {
    setWindowState((s) => ({ ...s, inspector_open: !s.inspector_open }));
  }, []);

  const registerTabTitle = useCallback((ref: TabRef, title: string) => {
    const key = tabKey(ref);
    setTabTitles((prev) => (prev[key] === title ? prev : { ...prev, [key]: title }));
  }, []);

  const openArtifact = useCallback(
    async (ref: TabRef, opts?: { newWindow?: boolean }) => {
      if (opts?.newWindow) {
        try {
          await command<string>('open_artifact_in_new_window', {
            entityType: ref.entity_type,
            entityId: ref.entity_id,
          });
        } catch (error) {
          setDbError(errorMessage(error));
        }
        return;
      }
      if (windowState.tabs.some((t) => tabKey(t) === tabKey(ref))) {
        setWindowState((s) => activateTabIn(s, ref));
        return;
      }
      try {
        const focused = await command<string | null>('focus_artifact', {
          entityType: ref.entity_type,
          entityId: ref.entity_id,
          excludeLabel: label,
        });
        if (focused !== null) return;
      } catch (error) {
        setDbError(errorMessage(error));
      }
      setWindowState((s) => {
        const next = openTabIn(s, ref);
        return ref.entity_type === 'project'
          ? { ...next, active_project_id: ref.entity_id }
          : next;
      });
    },
    [windowState.tabs, label],
  );

  const closeTab = useCallback((ref: TabRef) => {
    setWindowState((s) => closeTabIn(s, ref));
  }, []);

  const activateTab = useCallback((ref: TabRef) => {
    setWindowState((s) => activateTabIn(s, ref));
  }, []);

  const newWindow = useCallback(async () => {
    try {
      await command<string>('new_workspace_window');
    } catch (error) {
      setDbError(errorMessage(error));
    }
  }, []);

  return (
    <WorkspaceContext.Provider
      value={{
        windowState,
        label,
        hydrated,
        dbError,
        syncStatus,
        paletteOpen,
        conflictsOpen,
        tabTitles,
        activeStudio: windowState.active_studio,
        activeProjectId: windowState.active_project_id,
        inspectorOpen: windowState.inspector_open,
        tabs: windowState.tabs,
        activeTab: windowState.active_tab,
        setPaletteOpen,
        setConflictsOpen,
        setActiveStudio,
        setActiveProjectId,
        toggleInspector,
        openArtifact,
        closeTab,
        activateTab,
        registerTabTitle,
        refreshSync,
        newWindow,
      }}
    >
      {children}
    </WorkspaceContext.Provider>
  );
}

export function useWorkspace(): WorkspaceContextValue {
  const ctx = useContext(WorkspaceContext);
  if (!ctx) throw new Error('useWorkspace must be used within WorkspaceProvider');
  return ctx;
}
