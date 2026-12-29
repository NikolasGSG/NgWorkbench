import { studioComponents } from '../studios';
import { useWorkspace } from '../workspace/context';
import { ArtifactSurface } from './ArtifactSurface';
import { Tabs } from './Tabs';

/// Work area: artifact tabs on top; the active tab's surface wins over the
/// selected studio placeholder until the tab is closed or a studio is
/// picked in the sidebar (D-032).
export function WorkArea() {
  const { activeStudio, activeTab } = useWorkspace();
  const Studio = studioComponents[activeStudio];
  return (
    <main className="workarea">
      <Tabs />
      <div className="workarea__surface">
        {activeTab !== null ? (
          <ArtifactSurface key={`${activeTab.entity_type}:${activeTab.entity_id}`} tab={activeTab} />
        ) : Studio ? (
          <Studio />
        ) : (
          <p>Unknown studio.</p>
        )}
      </div>
    </main>
  );
}
