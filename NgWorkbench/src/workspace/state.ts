// Per-window workspace state (D-014 / D-032): ordered artifact tabs plus the
// logical session restored on launch. Pure functions only — the provider in
// context.tsx owns effects and IPC; storage sanitisation against the DB
// lives in the Rust core (core/workspace.rs).

export interface TabRef {
  entity_type: string;
  entity_id: string;
}

export interface WindowState {
  active_project_id: string | null;
  active_studio: string;
  tabs: TabRef[];
  active_tab: TabRef | null;
  inspector_open: boolean;
}

export function tabKey(ref: TabRef): string {
  return `${ref.entity_type}:${ref.entity_id}`;
}

export function defaultWindowState(): WindowState {
  return {
    active_project_id: null,
    active_studio: 'plan',
    tabs: [],
    active_tab: null,
    inspector_open: true,
  };
}

/** Open a tab, or focus it if already open in this window (D-014). */
export function openTab(state: WindowState, ref: TabRef): WindowState {
  if (state.tabs.some((t) => tabKey(t) === tabKey(ref))) {
    return { ...state, active_tab: ref };
  }
  return { ...state, tabs: [...state.tabs, ref], active_tab: ref };
}

/** Activate a tab that is open; unknown tabs leave the state unchanged. */
export function activateTab(state: WindowState, ref: TabRef): WindowState {
  if (!state.tabs.some((t) => tabKey(t) === tabKey(ref))) return state;
  return { ...state, active_tab: ref };
}

/**
 * Close a tab. Closing the active tab activates its right neighbour, else
 * its left neighbour, else no tab. Closing an inactive tab keeps the
 * active tab (D-032).
 */
export function closeTab(state: WindowState, closing: TabRef): WindowState {
  const index = state.tabs.findIndex((t) => tabKey(t) === tabKey(closing));
  if (index === -1) return state;
  const tabs = state.tabs.filter((_, i) => i !== index);
  const wasActive = state.active_tab !== null && tabKey(state.active_tab) === tabKey(closing);
  if (!wasActive) return { ...state, tabs };
  const active_tab = tabs[index] ?? tabs[index - 1] ?? null;
  return { ...state, tabs, active_tab };
}

function isTabRef(value: unknown): value is TabRef {
  if (typeof value !== 'object' || value === null) return false;
  const candidate = value as { entity_type?: unknown; entity_id?: unknown };
  return (
    typeof candidate.entity_type === 'string' &&
    candidate.entity_type.trim() !== '' &&
    typeof candidate.entity_id === 'string' &&
    candidate.entity_id.trim() !== ''
  );
}

/**
 * Validate an unknown stored session into a WindowState (D-032 corrupt-state
 * fallback): malformed tabs drop out, duplicates collapse, a stale
 * active_tab falls back to the last remaining tab.
 */
export function parseWindowState(value: unknown): WindowState {
  if (typeof value !== 'object' || value === null) return defaultWindowState();
  const raw = value as Record<string, unknown>;

  const seen = new Set<string>();
  const tabs: TabRef[] = [];
  if (Array.isArray(raw.tabs)) {
    for (const entry of raw.tabs) {
      if (!isTabRef(entry)) continue;
      const key = tabKey(entry);
      if (seen.has(key)) continue;
      seen.add(key);
      tabs.push({ entity_type: entry.entity_type, entity_id: entry.entity_id });
    }
  }

  let active_tab: TabRef | null = null;
  if (isTabRef(raw.active_tab) && tabs.some((t) => tabKey(t) === tabKey(raw.active_tab as TabRef))) {
    active_tab = raw.active_tab as TabRef;
  } else {
    active_tab = tabs.length > 0 ? tabs[tabs.length - 1] : null;
  }

  return {
    active_project_id:
      typeof raw.active_project_id === 'string' && raw.active_project_id.trim() !== ''
        ? raw.active_project_id
        : null,
    active_studio:
      typeof raw.active_studio === 'string' && raw.active_studio.trim() !== ''
        ? raw.active_studio
        : 'plan',
    tabs,
    active_tab,
    inspector_open: typeof raw.inspector_open === 'boolean' ? raw.inspector_open : true,
  };
}
