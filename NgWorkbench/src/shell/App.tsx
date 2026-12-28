import { Sidebar } from './Sidebar';
import { WorkArea } from './WorkArea';
import { Inspector } from './Inspector';
import { useWorkspace } from '../workspace/context';

export function App() {
  const { inspectorOpen } = useWorkspace();
  return (
    <div className="shell">
      <Sidebar />
      <WorkArea />
      {inspectorOpen && <Inspector />}
    </div>
  );
}