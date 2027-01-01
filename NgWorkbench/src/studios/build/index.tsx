import { useState } from 'react';
import { useWorkspace } from '../../workspace/context';
import { CommitsView } from './CommitsView';
import { CodeView } from './CodeView';
import { DevCommandsView } from './DevCommandsView';
import { IssuesView } from './IssuesView';
import { ReleasesView } from './ReleasesView';
import { RepositoriesView } from './RepositoriesView';
import { SnippetsView } from './SnippetsView';
import './build.css';

type BuildView = 'repositories' | 'code' | 'commands' | 'commits' | 'issues' | 'releases' | 'snippets';

const VIEW_LABELS: Record<BuildView, string> = {
  repositories: 'Repositories',
  code: 'Code',
  commands: 'Dev Commands',
  commits: 'Commit Links',
  issues: 'Issues',
  releases: 'Releases',
  snippets: 'Snippets & Environment',
};

/// Build studio (Stage D): Git repository links with read-only status,
/// VS Code handoff, stored dev commands, commit–task links, issues,
/// releases, snippets, and environment notes for the active project.
/// Git is read only; repositories are never modified. No studio-to-studio
/// imports — task references go through the workspace context.
export default function BuildStudio() {
  const { activeProjectId } = useWorkspace();
  const [view, setView] = useState<BuildView>('repositories');

  return (
    <section className="studio">
      <header className="studio__header">
        <h1 className="studio__title">Build</h1>
        <div className="studio__view-toggle" role="group" aria-label="Build views">
          {Object.entries(VIEW_LABELS).map(([key, label]) => {
            const v = key as BuildView;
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
            Select a project from the sidebar to link repositories and track build work for it.
          </p>
        ) : view === 'repositories' ? (
          <RepositoriesView projectId={activeProjectId} />
        ) : view === 'code' ? (
          <CodeView projectId={activeProjectId} />
        ) : view === 'commands' ? (
          <DevCommandsView projectId={activeProjectId} />
        ) : view === 'commits' ? (
          <CommitsView projectId={activeProjectId} />
        ) : view === 'issues' ? (
          <IssuesView projectId={activeProjectId} />
        ) : view === 'releases' ? (
          <ReleasesView projectId={activeProjectId} />
        ) : view === 'snippets' ? (
          <SnippetsView projectId={activeProjectId} />
        ) : null}
      </div>
    </section>
  );
}
