import { tabKey } from '../workspace/state';
import { useWorkspace } from '../workspace/context';

/// Per-window artifact tabs (D-014 / D-032): ordered open records for this
/// window only; other windows keep independent tab lists over shared data.
export function Tabs() {
  const { tabs, activeTab, tabTitles, activateTab, closeTab } = useWorkspace();

  if (tabs.length === 0) {
    return (
      <div className="tabs" aria-label="Open tabs">
        <span className="tabs__empty">No open tabs</span>
      </div>
    );
  }

  return (
    <div className="tabs" role="tablist" aria-label="Open tabs">
      {tabs.map((tab) => {
        const title =
          tabTitles[tabKey(tab)] ?? `${tab.entity_type} ${tab.entity_id.slice(0, 8)}`;
        const selected = activeTab !== null && tabKey(activeTab) === tabKey(tab);
        return (
          <div
            key={tabKey(tab)}
            className={selected ? 'tabs__tab tabs__tab--active' : 'tabs__tab'}
          >
            <button
              type="button"
              role="tab"
              aria-selected={selected}
              className="tabs__select"
              onClick={() => activateTab(tab)}
            >
              {title}
            </button>
            <button
              type="button"
              className="tabs__close"
              aria-label={`Close ${title}`}
              onClick={() => closeTab(tab)}
            >
              ×
            </button>
          </div>
        );
      })}
    </div>
  );
}
