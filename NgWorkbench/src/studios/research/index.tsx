import { useState } from 'react';
import { useWorkspace } from '../../workspace/context';
import { ChecksView } from './ChecksView';
import { HomeView } from './HomeView';
import { KnowledgeGraphView } from './KnowledgeGraphView';
import { NotesView } from './NotesView';
import { SearchView } from './SearchView';
import { SourcesView } from './SourcesView';
import { SynthesisView } from './SynthesisView';

type ResearchView = 'home' | 'notes' | 'sources' | 'checks' | 'search' | 'graph' | 'synthesis';

const VIEW_LABELS: Record<ResearchView, string> = {
  home: 'Home',
  notes: 'Notes',
  sources: 'Sources',
  checks: 'Checks',
  search: 'Search',
  graph: 'Graph',
  synthesis: 'Synthesis',
};

/// Research studio (Stage C): Markdown notes with an in-app editor, a
/// source library with reading notes and citations, reference checks, and
/// body search — all scoped to the active project.
/// No studio-to-studio imports.
export default function ResearchStudio() {
  const { activeProjectId } = useWorkspace();
  const [view, setView] = useState<ResearchView>('home');

  return (
    <section className="studio studio--research">
      <header className="studio__header">
        <h1 className="studio__title">Research</h1>
        <div className="studio__view-toggle">
          {Object.entries(VIEW_LABELS).map(([key, label]) => {
            const v = key as ResearchView;
            return (
              <button
                key={v}
                type="button"
                className={`studio__view-btn ${view === v ? 'studio__view-btn--active' : ''}`}
                onClick={() => setView(v)}
                aria-pressed={view === v}
              >
                {label}
              </button>
            );
          })}
        </div>
      </header>
      <div className="studio__surface">
        {activeProjectId === null ? (
          <p className="studio__placeholder">
            Select a project from the sidebar to work with its notes and sources.
          </p>
        ) : view === 'home' ? (
          <HomeView projectId={activeProjectId} onOpenChecks={() => setView('checks')} />
        ) : view === 'notes' ? (
          <NotesView projectId={activeProjectId} />
        ) : view === 'sources' ? (
          <SourcesView projectId={activeProjectId} />
        ) : view === 'checks' ? (
          <ChecksView projectId={activeProjectId} />
        ) : view === 'graph' ? (
          <KnowledgeGraphView projectId={activeProjectId} />
        ) : view === 'synthesis' ? (
          <SynthesisView projectId={activeProjectId} />
        ) : (
          <SearchView projectId={activeProjectId} />
        )}
      </div>
    </section>
  );
}
