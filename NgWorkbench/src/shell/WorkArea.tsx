import { studioComponents } from '../studios';
import { useWorkspace } from '../workspace/context';
import { Tabs } from './Tabs';

export function WorkArea() {
  const { activeStudio } = useWorkspace();
  const Studio = studioComponents[activeStudio];
  return (
    <main className="workarea">
      <Tabs />
      <div className="workarea__surface">
        {Studio ? <Studio /> : <p>Unknown studio.</p>}
      </div>
    </main>
  );
}