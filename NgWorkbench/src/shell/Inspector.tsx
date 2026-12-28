import { useWorkspace } from '../workspace/context';

export function Inspector() {
  const { toggleInspector } = useWorkspace();
  return (
    <aside className="inspector" aria-label="Inspector">
      <header className="inspector__header">
        <span>Inspector</span>
        <button type="button" onClick={toggleInspector} aria-label="Hide inspector">
          ×
        </button>
      </header>
      <p className="inspector__placeholder">Context details appear here.</p>
    </aside>
  );
}