import { useState } from 'react';
import { useWorkspace } from '../../workspace/context';
import { Kanban } from './Kanban';
import { TaskList } from './TaskList';
import { TodayView } from './TodayView';
import { BacklogView } from './BacklogView';
import { ProjectDashboard } from './ProjectDashboard';
import { MilestonesPhases } from './MilestonesPhases';
import { TimeTracker } from './TimeTracker';
import { DecisionLog } from './DecisionLog';
import { RulesView } from './RulesView';
import { SavedViewManager } from './SavedViewManager';
import { CriticalPathView } from './CriticalPathView';
import type { SavedViewFilter } from '../../core-api/types';

type PlanView =
  | 'board'
  | 'list'
  | 'today'
  | 'backlog'
  | 'dashboard'
  | 'time'
  | 'decisions'
  | 'rules'
  | 'saved-views'
  | 'critical-path';

const VIEW_LABELS: Record<PlanView, string> = {
  board: 'Board',
  list: 'List',
  today: 'Today',
  backlog: 'Backlog',
  dashboard: 'Dashboard',
  time: 'Time',
  decisions: 'Decisions',
  rules: 'Rules',
  'saved-views': 'Saved Views',
  'critical-path': 'Critical Path',
};

/// Plan studio (Stage A): task board, task list, today/backlog views,
/// project/portfolio dashboard, time tracking, decision log, rules &amp;
/// automation, saved views, and milestones &amp; phases for the active project.
/// No studio-to-studio imports.
export default function PlanStudio() {
  const { activeProjectId } = useWorkspace();
  const [view, setView] = useState<PlanView>('board');
  const [appliedFilter, setAppliedFilter] = useState<SavedViewFilter | null>(null);

  const handleApplyView = (filter: SavedViewFilter) => {
    setAppliedFilter(filter);
    setView('list');
  };

  if (activeProjectId === null) {
    return (
      <section className="studio">
        <h1 className="studio__title">Plan</h1>
        <p className="studio__placeholder">
          Select a project from the sidebar to plan its tasks.
        </p>
      </section>
    );
  }

  const ViewComponent: React.FC = {
    board: () => <Kanban projectId={activeProjectId} />,
    list: () => <TaskList projectId={activeProjectId} filter={appliedFilter} />,
    today: () => <TodayView projectId={activeProjectId} />,
    backlog: () => <BacklogView projectId={activeProjectId} />,
    dashboard: () => <ProjectDashboard projectId={activeProjectId} />,
    time: () => <TimeTracker projectId={activeProjectId} />,
    decisions: () => <DecisionLog projectId={activeProjectId} />,
    rules: () => <RulesView projectId={activeProjectId} />,
    'saved-views': () => <SavedViewManager projectId={activeProjectId} onApplyView={handleApplyView} />,
    'critical-path': () => <CriticalPathView projectId={activeProjectId} />,
  }[view];

  return (
    <section className="studio studio--plan">
      <header className="studio__header">
        <h1 className="studio__title">Plan</h1>
        <div className="studio__view-toggle">
          {Object.entries(VIEW_LABELS).map(([key, label]) => {
            const v = key as PlanView;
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
        <ViewComponent />
        <MilestonesPhases projectId={activeProjectId} />
      </div>
    </section>
  );
}
