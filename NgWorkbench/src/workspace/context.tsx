import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react';
import { command } from '../core-api/client';
import { errorMessage } from '../core-api/errors';
import { ACTIVATE_ARTIFACT_EVENT, onEvent } from '../core-api/events';
import {
  closeCurrentWindow,
  currentWindowLabel,
  onWindowCloseRequested,
} from '../core-api/window';
import {
  guardProceeds,
  shouldAskBeforeLeaving,
  type EditorGuard,
  type GuardChoice,
  type GuardedAction,
  type PendingGuard,
  type SaveResult,
} from './close-guard';
import {
  clearOwnerCommands,
  listWorkspaceCommands,
  setOwnerCommands,
  type OwnerCommandSet,
  type WorkspaceCommand,
} from './commands';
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

/// One-shot search jump (E9): open or focus `tabKey`, then let that tab's
/// container editor resolve the query and match ordinal on its loaded text.
export interface PendingJump {
  tabKey: string;
  query: string;
  matchIndex: number;
  seq: number;
}

interface WorkspaceContextValue {
  windowState: WindowState;
  label: string;
  hydrated: boolean;
  dbError: string | null;
  paletteOpen: boolean;
  tabTitles: Record<string, string>;
  activeStudio: string;
  activeProjectId: string | null;
  inspectorOpen: boolean;
  focusMode: boolean;
  commands: WorkspaceCommand[];
  tabs: TabRef[];
  activeTab: TabRef | null;
  pendingGuard: PendingGuard | null;
  pendingJump: PendingJump | null;
  clearPendingJump: (seq: number) => void;
  setPaletteOpen: (open: boolean) => void;
  setActiveStudio: (id: string) => void;
  setActiveProjectId: (id: string | null) => void;
  toggleInspector: () => void;
  setFocusMode: (on: boolean) => void;
  toggleFocusMode: () => void;
  registerCommands: (owner: string, commands: WorkspaceCommand[]) => () => void;
  openArtifact: (
    ref: TabRef,
    opts?: { newWindow?: boolean; jump?: { query: string; matchIndex: number } },
  ) => Promise<void>;
  closeTab: (ref: TabRef) => void;
  activateTab: (ref: TabRef) => void;
  registerTabTitle: (ref: TabRef, title: string) => void;
  registerEditorGuard: (ref: TabRef, guard: EditorGuard) => () => void;
  resolvePendingGuard: (choice: GuardChoice) => Promise<SaveResult>;
  newWindow: () => Promise<void>;
}

const WorkspaceContext = createContext<WorkspaceContextValue | null>(null);

/// Focus a tab in window state; focusing a project tab also makes it the
/// active project, so a cancelled guard never switches projects early.
function activateRefIn(state: WindowState, ref: TabRef): WindowState {
  const next = activateTabIn(state, ref);
  return ref.entity_type === 'project'
    ? { ...next, active_project_id: ref.entity_id }
    : next;
}

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const [windowState, setWindowState] = useState<WindowState>(defaultWindowState);
  const [label, setLabel] = useState('main');
  const [hydrated, setHydrated] = useState(false);
  const [dbError, setDbError] = useState<string | null>(null);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [focusMode, setFocusModeState] = useState(false);
  const [ownerCommands, setOwnerCommandsState] = useState<OwnerCommandSet[]>([]);
  const [tabTitles, setTabTitles] = useState<Record<string, string>>({});
  const [pendingGuard, setPendingGuard] = useState<PendingGuard | null>(null);
  const [pendingJump, setPendingJump] = useState<PendingJump | null>(null);

  const guardsRef = useRef(new Map<string, EditorGuard>());
  const pendingGuardRef = useRef<PendingGuard | null>(null);
  const jumpSeqRef = useRef(0);
  const openArtifactRef = useRef<(ref: TabRef) => void>(() => undefined);
  const windowStateRef = useRef(windowState);
  windowStateRef.current = windowState;
  const labelRef = useRef(label);
  labelRef.current = label;
  const tabTitlesRef = useRef(tabTitles);
  tabTitlesRef.current = tabTitles;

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
          openArtifactRef.current(ref);
        });
        unsubscribes.push(offActivate);
      } catch {
        // Outside Tauri there is no event bus; the shell still renders.
      }
    })();
    return () => {
      cancelled = true;
      unsubscribes.forEach((off) => off());
    };
  }, []);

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

  const titleFor = useCallback(
    (ref: TabRef) =>
      tabTitlesRef.current[tabKey(ref)] ?? `${ref.entity_type} ${ref.entity_id.slice(0, 8)}`,
    [],
  );

  // Drop a pending guard when its tab is no longer the active one (for
  // example after a session restore or another window's activation), so the
  // dialog never shows over the wrong tab and later actions are not blocked.
  useEffect(() => {
    const pending = pendingGuardRef.current;
    if (pending === null) return;
    const active = windowState.active_tab;
    if (active === null || tabKey(active) !== tabKey(pending.action.ref)) {
      pendingGuardRef.current = null;
      setPendingGuard(null);
    }
  }, [windowState.active_tab]);

  const finishOpen = useCallback(async (ref: TabRef) => {
    if (windowStateRef.current.tabs.some((t) => tabKey(t) === tabKey(ref))) {
      setWindowState((s) => activateRefIn(s, ref));
      return;
    }
    try {
      const focused = await command<string | null>('focus_artifact', {
        entityType: ref.entity_type,
        entityId: ref.entity_id,
        excludeLabel: labelRef.current,
      });
      if (focused !== null) {
        if (ref.entity_type === 'project') {
          setWindowState((s) => ({ ...s, active_project_id: ref.entity_id }));
        }
        setPendingJump(null);
        return;
      }
    } catch (error) {
      setDbError(errorMessage(error));
    }
    setWindowState((s) => {
      const next = openTabIn(s, ref);
      return ref.entity_type === 'project'
        ? { ...next, active_project_id: ref.entity_id }
        : next;
    });
  }, []);

  /// Run `proceed` now, or hold it behind the dirty-tab dialog when `ref` has
  /// an editor guard with unsaved changes (E1).
  const askOr = useCallback(
    (ref: TabRef, action: GuardedAction, proceed: () => void) => {
      if (pendingGuardRef.current !== null) return;
      const guard = guardsRef.current.get(tabKey(ref)) ?? null;
      if (shouldAskBeforeLeaving(guard)) {
        const pending: PendingGuard = { action, title: titleFor(ref) };
        pendingGuardRef.current = pending;
        setPendingGuard(pending);
        return;
      }
      proceed();
    },
    [titleFor],
  );

  const setActiveStudio = useCallback(
    (id: string) => {
      const active = windowStateRef.current.active_tab;
      if (active === null) {
        setWindowState((s) => ({ ...s, active_studio: id, active_tab: null }));
        return;
      }
      askOr(active, { kind: 'studio', ref: active, studioId: id }, () => {
        setWindowState((s) => ({ ...s, active_studio: id, active_tab: null }));
      });
    },
    [askOr],
  );

  const setActiveProjectId = useCallback((id: string | null) => {
    setWindowState((s) => ({ ...s, active_project_id: id }));
  }, []);

  const toggleInspector = useCallback(() => {
    setWindowState((s) => ({ ...s, inspector_open: !s.inspector_open }));
  }, []);

  const setFocusMode = useCallback((on: boolean) => setFocusModeState(on), []);
  const toggleFocusMode = useCallback(() => setFocusModeState((value) => !value), []);
  const clearPendingJump = useCallback((seq: number) => {
    setPendingJump((current) => (current !== null && current.seq === seq ? null : current));
  }, []);

  // The active editor registers its palette commands under one owner name;
  // replacing the owner's set keeps the palette current without duplicates.
  const registerCommands = useCallback((owner: string, commands: WorkspaceCommand[]) => {
    setOwnerCommandsState((current) => setOwnerCommands(current, owner, commands));
    return () => setOwnerCommandsState((current) => clearOwnerCommands(current, owner));
  }, []);
  const commands = useMemo(() => listWorkspaceCommands(ownerCommands), [ownerCommands]);

  const registerTabTitle = useCallback((ref: TabRef, title: string) => {
    const key = tabKey(ref);
    setTabTitles((prev) => (prev[key] === title ? prev : { ...prev, [key]: title }));
  }, []);

  const registerEditorGuard = useCallback((ref: TabRef, guard: EditorGuard) => {
    const key = tabKey(ref);
    guardsRef.current.set(key, guard);
    return () => {
      if (guardsRef.current.get(key) === guard) guardsRef.current.delete(key);
    };
  }, []);

  const activateTab = useCallback(
    (ref: TabRef) => {
      setPendingJump(null);
      const state = windowStateRef.current;
      if (!state.tabs.some((t) => tabKey(t) === tabKey(ref))) return;
      if (state.active_tab === null || tabKey(state.active_tab) === tabKey(ref)) {
        setWindowState((s) => activateRefIn(s, ref));
        return;
      }
      const active = state.active_tab;
      askOr(active, { kind: 'activate', ref: active, target: ref }, () => {
        setWindowState((s) => activateRefIn(s, ref));
      });
    },
    [askOr],
  );

  const closeTab = useCallback(
    (ref: TabRef) => {
      setPendingJump((current) =>
        current !== null && current.tabKey === tabKey(ref) ? null : current,
      );
      askOr(ref, { kind: 'close', ref }, () => {
        setWindowState((s) => closeTabIn(s, ref));
      });
    },
    [askOr],
  );

  const openArtifact = useCallback(
    async (
      ref: TabRef,
      opts?: { newWindow?: boolean; jump?: { query: string; matchIndex: number } },
    ) => {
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
      if (opts?.jump !== undefined) {
        jumpSeqRef.current += 1;
        setPendingJump({
          tabKey: tabKey(ref),
          query: opts.jump.query,
          matchIndex: opts.jump.matchIndex,
          seq: jumpSeqRef.current,
        });
      } else {
        setPendingJump(null);
      }
      const state = windowStateRef.current;
      if (state.tabs.some((t) => tabKey(t) === tabKey(ref))) {
        // Keep the jump set above: focusing an already open tab must not clear it.
        const active = state.active_tab;
        if (active === null || tabKey(active) === tabKey(ref)) {
          setWindowState((s) => activateRefIn(s, ref));
          return;
        }
        askOr(active, { kind: 'activate', ref: active, target: ref }, () => {
          setWindowState((s) => activateRefIn(s, ref));
        });
        return;
      }
      const active = state.active_tab;
      if (active === null) {
        await finishOpen(ref);
        return;
      }
      askOr(active, { kind: 'open', ref: active, target: ref }, () => {
        void finishOpen(ref);
      });
    },
    [askOr, finishOpen],
  );

  openArtifactRef.current = (ref: TabRef) => {
    void openArtifact(ref);
  };

  const resolvePendingGuard = useCallback(
    async (choice: GuardChoice): Promise<SaveResult> => {
      const pending = pendingGuardRef.current;
      if (pending === null) return { ok: true };
      if (choice === 'cancel') {
        pendingGuardRef.current = null;
        setPendingGuard(null);
        setPendingJump(null);
        return { ok: true };
      }
      const guard = guardsRef.current.get(tabKey(pending.action.ref)) ?? null;
      if (choice === 'save') {
        if (guard !== null && guard.isDirty()) {
          let saveResult: SaveResult;
          try {
            saveResult = await guard.save();
          } catch (error) {
            saveResult = { ok: false, error: errorMessage(error) };
          }
          if (pendingGuardRef.current !== pending) return { ok: true };
          if (saveResult.conflict === true) {
            // The editor opened its conflict view; close the guard dialog so
            // only one modal stays on screen and the editor stays open.
            pendingGuardRef.current = null;
            setPendingGuard(null);
            setPendingJump(null);
            return { ok: false, error: null };
          }
          const resolution = guardProceeds('save', saveResult);
          if (!resolution.proceed) {
            return {
              ok: false,
              error:
                resolution.error ??
                'Could not save the changes. Your text is still in the editor.',
            };
          }
        }
      } else if (guard !== null) {
        try {
          await guard.discard();
        } catch {
          // A failed draft cleanup must not block the approved action or close.
        }
      }
      pendingGuardRef.current = null;
      setPendingGuard(null);
      const action = pending.action;
      if (action.kind === 'close' || action.kind === 'studio' || action.kind === 'window') {
        setPendingJump(null);
      }
      switch (action.kind) {
        case 'close':
          setWindowState((s) => closeTabIn(s, action.ref));
          break;
        case 'activate':
          setWindowState((s) => activateRefIn(s, action.target));
          break;
        case 'studio':
          setWindowState((s) => ({ ...s, active_studio: action.studioId, active_tab: null }));
          break;
        case 'open':
          void finishOpen(action.target);
          break;
        case 'window':
          void closeCurrentWindow();
          break;
      }
      return { ok: true };
    },
    [finishOpen],
  );

  // Tauri window close guard (E3): flush the active draft, then ask through
  // the shared Save / Discard / Cancel dialog when the editor is dirty.
  const requestWindowClose = useCallback(async (): Promise<boolean> => {
    if (pendingGuardRef.current !== null) return false;
    const active = windowStateRef.current.active_tab;
    const guard = active !== null ? (guardsRef.current.get(tabKey(active)) ?? null) : null;
    if (active === null || !shouldAskBeforeLeaving(guard)) return true;
    try {
      await guard?.flushDraft?.();
    } catch {
      // A failed draft flush must not block the close dialog.
    }
    if (pendingGuardRef.current !== null) return false;
    const pending: PendingGuard = {
      action: { kind: 'window', ref: active },
      title: titleFor(active),
    };
    pendingGuardRef.current = pending;
    setPendingGuard(pending);
    return false;
  }, [titleFor]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    void onWindowCloseRequested(requestWindowClose).then((off) => {
      if (cancelled) off();
      else unlisten = off;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [requestWindowClose]);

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
        paletteOpen,
        tabTitles,
        activeStudio: windowState.active_studio,
        activeProjectId: windowState.active_project_id,
        inspectorOpen: windowState.inspector_open,
        focusMode,
        commands,
        tabs: windowState.tabs,
        activeTab: windowState.active_tab,
        pendingGuard,
        pendingJump,
        clearPendingJump,
        setPaletteOpen,
        setActiveStudio,
        setActiveProjectId,
        toggleInspector,
        setFocusMode,
        toggleFocusMode,
        registerCommands,
        openArtifact,
        closeTab,
        activateTab,
        registerTabTitle,
        registerEditorGuard,
        resolvePendingGuard,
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
