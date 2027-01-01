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
import { TimeReports } from './TimeReports';
import { RecurringView } from './RecurringView';
import { WeeklyPlanner } from './WeeklyPlanner';
import { HealthView } from './HealthView';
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
  | 'critical-path'
  | 'reports'
  | 'recurring'
  | 'week'
  | 'health';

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
  reports: 'Reports',
  recurring: 'Recurring',
  week: 'Week',
  health: 'Health',
};

/// Plan studio (Stage A): task board, task list, today/backlog views,
/// project/portfolio dashboard, time tracking, time reports, decision log,
/// rules &amp; automation, saved views, critical path, time reports, recurring
/// tasks, weekly planner, project health, and milestones &amp; phases for the
/// active project (health is portfolio-wide).
/// No studio-to-studio imports.
export default function PlanStudio() {
  const { activeProjectId } = useWorkspace();
  const [view, setView] = useState<PlanView>('board');
  const [appliedFilter, setAppliedFilter] = useState<SavedViewFilter | null>(null);

  const handleApplyView = (filter: SavedViewFilter) => {
    setAppliedFilter(filter);
    setView('list');
  };

  // Portfolio health works without an active project; every other view needs one.
  const renderView = (): React.ReactNode => {
    if (view === 'health') {
      return <HealthView />;
    }
    if (activeProjectId === null) {
      return (
        <p className="studio__placeholder">
          Select a project from the sidebar to plan its tasks. Project health is
          available without a project — open the Health tab.
        </p>
      );
    }
    const projectId = activeProjectId;
    switch (view) {
      case 'board':
        return <Kanban projectId={projectId} />;
      case 'list':
        return <TaskList projectId={projectId} filter={appliedFilter} />;
      case 'today':
        return <TodayView projectId={projectId} />;
      case 'backlog':
        return <BacklogView projectId={projectId} />;
      case 'dashboard':
        return <ProjectDashboard projectId={projectId} />;
      case 'time':
        return <TimeTracker projectId={projectId} />;
      case 'decisions':
        return <DecisionLog projectId={projectId} />;
      case 'rules':
        return <RulesView projectId={projectId} />;
      case 'saved-views':
        return <SavedViewManager projectId={projectId} onApplyView={handleApplyView} />;
      case 'critical-path':
        return <CriticalPathView projectId={projectId} />;
      case 'reports':
        return <TimeReports projectId={projectId} />;
      case 'recurring':
        return <RecurringView projectId={projectId} />;
      case 'week':
        return <WeeklyPlanner projectId={projectId} />;
      default:
        return null;
    }
  };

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
        {renderView()}
        {activeProjectId !== null && view !== 'health' ? (
          <MilestonesPhases projectId={activeProjectId} />
        ) : null}
      </div>
    </section>
  );
}
