import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Task, TaskDependency, SavedViewFilter } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { formatDueDate } from '../../core-api/date';
import { applySavedViewFilter, describeFilter } from './saved-view-filter';
import { taskRecurrenceLabel } from './recurrence-format';
import { ScheduleImpactPreview } from './ScheduleImpactPreview';
import { TASK_STATUS_LABELS } from './task-labels';

interface TaskListProps {
  projectId: string;
  filter?: SavedViewFilter | null;
}

/// Task list with dependencies (D-011 / Stage A). Lists the project's tasks
/// with status, priority, and the tasks each task depends on. Clicking the
/// status chip cycles the task status via `set_task_status`. Supports saved
/// view filters for status, priority, and sorting. Includes schedule impact
/// preview for due date shifts.
export function TaskList({ projectId, filter }: TaskListProps) {
  const { openArtifact } = useWorkspace();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [depsByTask, setDepsByTask] = useState<
    Record<string, TaskDependency[]>
  >({});
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [impactTaskId, setImpactTaskId] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<Task[]>('list_tasks', { projectId });
      setTasks(loaded);
      const deps: Record<string, TaskDependency[]> = {};
      for (const task of loaded) {
        const taskDeps = await command<TaskDependency[]>(
          'list_task_dependencies',
          { task_id: task.id },
        );
        deps[task.id] = taskDeps;
      }
      setDepsByTask(deps);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const filteredTasks = applySavedViewFilter(tasks, filter);

  const cycleStatus = useCallback(
    async (task: Task) => {
      const target: Task['status'] =
        task.status === 'todo'
          ? 'in_progress'
          : task.status === 'in_progress'
            ? 'done'
            : task.status === 'done'
              ? 'cancelled'
              : 'todo';
      setLoading(true);
      try {
        const updated = await command<Task>('set_task_status', {
          id: task.id,
          status: target,
        });
        setTasks((prev) =>
          prev.map((t) => (t.id === updated.id ? updated : t)),
        );
      } catch (err: unknown) {
        setError(errorMessage(err));
      } finally {
        setLoading(false);
      }
    },
    [],
  );

  if (loading) return <p className="task-list__loading">Loading tasks…</p>;
  if (error !== null)
    return <p role="alert" className="error-text">{error}</p>;
  if (filteredTasks.length === 0)
    return (
      <section className="task-list">
        <h2 className="task-list__title">Tasks</h2>
        <p className="task-list__hint">
          {filter ? 'No tasks match the current filter.' : 'No tasks yet.'}
        </p>
      </section>
    );

  const filterDesc = filter ? describeFilter(filter) : null;

  return (
    <section className="task-list">
      <h2 className="task-list__title">Tasks</h2>
      {filterDesc && filterDesc !== 'All tasks' ? (
        <p className="task-list__filter-info">Filter: {filterDesc}</p>
      ) : null}
      <ul className="task-list__rows">
        {filteredTasks.map((task) => {
          const deps = depsByTask[task.id] ?? [];
          return (
            <li key={task.id} className="task-list__row">
              <div className="task-list__row__main">
                <button
                  type="button"
                  className="task-list__row__title"
                  onClick={() =>
                    void openArtifact({
                      entity_type: 'task',
                      entity_id: task.id,
                    })
                  }
                >
                  {task.title}
                </button>
                <span className="task-list__row__status-chip">
                  {TASK_STATUS_LABELS[task.status]}
                </span>
                <span className="task-list__row__priority">
                  {task.priority.charAt(0).toUpperCase() + task.priority.slice(1)}
                </span>
                {taskRecurrenceLabel(task, formatDueDate) !== null ? (
                  <span
                    className="task-list__row__recurrence"
                    title="Recurring task: marking it Done creates the next occurrence"
                  >
                    ↻ {taskRecurrenceLabel(task, formatDueDate)}
                  </span>
                ) : null}
                {deps.length > 0 ? (
                  <span className="task-list__row__deps">
                    Depends on:{' '}
                    {deps.map((d) => {
                      const target = tasks.find((t) => t.id === d.depends_on_task_id);
                      return (
                        <span
                          key={d.id}
                          className="task-list__dep"
                          onClick={() => {
                            if (target) {
                              void openArtifact({
                                entity_type: 'task',
                                entity_id: target.id,
                              });
                            }
                          }}
                        >
                          {target?.title ?? d.depends_on_task_id}
                        </span>
                      );
                    })}
                  </span>
                ) : null}
              </div>
              <button
                type="button"
                className="task-list__row__status"
                onClick={() => void cycleStatus(task)}
                aria-label={`Set status of ${task.title} to ${targetStatus(task.status)}`}
              >
                {TASK_STATUS_LABELS[task.status]}
              </button>
              <button
                type="button"
                className="task-list__row__impact-btn"
                onClick={() => setImpactTaskId(impactTaskId === task.id ? null : task.id)}
                title="Preview schedule impact of changing this task's due date"
              >
                Impact
              </button>
              {impactTaskId === task.id ? (
                <ScheduleImpactPreview
                  taskId={task.id}
                  currentDueDate={task.due_date}
                  onClose={() => setImpactTaskId(null)}
                />
              ) : null}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

function targetStatus(status: Task['status']): string {
  if (status === 'todo') return 'in_progress';
  if (status === 'in_progress') return 'done';
  if (status === 'done') return 'cancelled';
  return 'todo';
}
