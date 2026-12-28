import { createContext, useContext, useState, type ReactNode } from 'react';

interface WorkspaceState {
  activeStudio: string;
  setActiveStudio: (id: string) => void;
  inspectorOpen: boolean;
  toggleInspector: () => void;
}

const WorkspaceContext = createContext<WorkspaceState | null>(null);

export function WorkspaceProvider({ children }: { children: ReactNode }) {
  const [activeStudio, setActiveStudio] = useState('plan');
  const [inspectorOpen, setInspectorOpen] = useState(true);
  return (
    <WorkspaceContext.Provider
      value={{
        activeStudio,
        setActiveStudio,
        inspectorOpen,
        toggleInspector: () => setInspectorOpen((open) => !open),
      }}
    >
      {children}
    </WorkspaceContext.Provider>
  );
}

export function useWorkspace(): WorkspaceState {
  const ctx = useContext(WorkspaceContext);
  if (!ctx) throw new Error('useWorkspace must be used within WorkspaceProvider');
  return ctx;
}