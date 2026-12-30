import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Milestone, Project, Task } from '../../core-api/types';

interface ProjectDashboardProps {
  projectId: string | null;
}

/// Project dashboard: aggregates the active project's milestones and task
/// counts by status (D-011 / Stage A). When no project is selected it shows
/// a cross-project portfolio summary instead.
export function ProjectDashboard({ projectId }: ProjectDashboardProps) {
  const [project, setProject] = useState<Project | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [milestoneCount, setMilestoneCount] = useState(0);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      if (projectId === null) {
        const [loadedProjects, loadedTasks] = await Promise.all([
          command<Project[]>('list_projects'),
          command<Task[]>('list_all_tasks'),
        ]);
        setProjects(loadedProjects);
        setTasks(loadedTasks);
        setMilestoneCount(0);
        setProject(null);
      } else {
        const [loadedProject, loadedTasks, loadedMilestones] = await Promise.all([
          command<Project | null>('get_project', { id: projectId }),
          command<Task[]>('list_tasks', { projectId }),
          command<Milestone[]>('list_milestones', { projectId }),
        ]);
        setProject(loadedProject ?? null);
        setTasks(loadedTasks);
        setMilestoneCount(loadedMilestones.length);
      }
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const byStatus: Record<string, number> = { todo: 0, in_progress: 0, done: 0, cancelled: 0 };
  for (const task of tasks) {
    byStatus[task.status] = (byStatus[task.status] ?? 0) + 1;
  }
  const total = tasks.length;
  const donePct = total === 0 ? 0 : Math.round((byStatus.done / total) * 100);
  const overdue = tasks.filter(
    (t) =>
      t.due_date !== null &&
      t.due_date < Date.now() &&
      t.status !== 'done' &&
      t.status !== 'cancelled',
  ).length;

  const projectStats = projects.map((p) => {
    const ptasks = tasks.filter((t) => t.project_id === p.id);
    const pdone = ptasks.filter((t) => t.status === 'done').length;
    return {
      id: p.id,
      name: p.name,
      total: ptasks.length,
      done: pdone,
      pct: ptasks.length === 0 ? 0 : Math.round((pdone / ptasks.length) * 100),
    };
  });

  if (projectId === null) {
    return (
      <section className="project-dashboard portfolio-dashboard">
        <header className="project-dashboard__header">
          <h3 className="project-dashboard__title">Portfolio dashboard</h3>
          <span className="project-dashboard__progress">{donePct}% complete</span>
        </header>
        {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
        <div className="project-dashboard__stats">
          <div className="project-dashboard__stat">
            <span className="project-dashboard__stat__value">{projects.length}</span>
            <span className="project-dashboard__stat__label">projects</span>
          </div>
          <div className="project-dashboard__stat">
            <span className="project-dashboard__stat__value">{total}</span>
            <span className="project-dashboard__stat__label">tasks</span>
          </div>
          <div className="project-dashboard__stat">
            <span className="project-dashboard__stat__value">{byStatus.done}</span>
            <span className="project-dashboard__stat__label">done</span>
          </div>
          <div className="project-dashboard__stat">
            <span className="project-dashboard__stat__value">{overdue}</span>
            <span className="project-dashboard__stat__label">overdue</span>
          </div>
        </div>
        <div className="portfolio-dashboard__projects">
          <h4 className="portfolio-dashboard__projects__title">By project</h4>
          {projectStats.length === 0 ? (
            <p className="portfolio-dashboard__empty">No projects yet.</p>
          ) : (
            <ul className="portfolio-dashboard__list">
              {projectStats.map((s) => (
                <li key={s.id} className="portfolio-dashboard__row">
                  <span className="portfolio-dashboard__row__name">{s.name}</span>
                  <span className="portfolio-dashboard__row__count">
                    {s.done} / {s.total}
                  </span>
                  <span className="portfolio-dashboard__row__pct">{s.pct}%</span>
                </li>
              ))}
            </ul>
          )}
        </div>
        {loading ? <p className="project-dashboard__loading">Loading…</p> : null}
      </section>
    );
  }

  if (project === null) {
    return (
      <section className="project-dashboard">
        <h3 className="project-dashboard__title">Project dashboard</h3>
        <p role="alert" className="error-text">Project not found.</p>
      </section>
    );
  }

  return (
    <section className="project-dashboard">
      <header className="project-dashboard__header">
        <h3 className="project-dashboard__title">Project dashboard</h3>
        <span className="project-dashboard__progress">{donePct}% complete</span>
      </header>
      {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      <p className="project-dashboard__name">{project.name}</p>
      {project.description !== '' ? (
        <p className="project-dashboard__description">{project.description}</p>
      ) : null}
      <div className="project-dashboard__stats">
        <div className="project-dashboard__stat">
          <span className="project-dashboard__stat__value">{total}</span>
          <span className="project-dashboard__stat__label">tasks</span>
        </div>
        <div className="project-dashboard__stat">
          <span className="project-dashboard__stat__value">{milestoneCount}</span>
          <span className="project-dashboard__stat__label">milestones</span>
        </div>
        <div className="project-dashboard__stat">
          <span className="project-dashboard__stat__value">{byStatus.done}</span>
          <span className="project-dashboard__stat__label">done</span>
        </div>
        <div className="project-dashboard__stat">
          <span className="project-dashboard__stat__value">
            {byStatus.todo + byStatus.in_progress}
          </span>
          <span className="project-dashboard__stat__label">active</span>
        </div>
      </div>
      <div className="project-dashboard__status-breakdown">
        {Object.entries(byStatus).map(([status, count]) => (
          <div
            key={status}
            className="project-dashboard__status-row"
          >
            <span className="project-dashboard__status__name">
              {status.charAt(0).toUpperCase() + status.slice(1).replace('_', ' ')}
            </span>
            <span className="project-dashboard__status__bar">
              <span
                className="project-dashboard__status__fill"
                style={{ width: `${total === 0 ? 0 : (count / total) * 100}%` }}
              />
            </span>
            <span className="project-dashboard__status__count">{count}</span>
          </div>
        ))}
      </div>
      {loading ? <p className="project-dashboard__loading">Loading…</p> : null}
    </section>
  );
}
