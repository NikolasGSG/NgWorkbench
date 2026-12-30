import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Task, TaskStatus } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';

const STATUSES: TaskStatus[] = ['todo', 'in_progress', 'done', 'cancelled'];

const STATUS_LABEL: Record<TaskStatus, string> = {
  todo: 'To do',
  in_progress: 'In progress',
  done: 'Done',
  cancelled: 'Cancelled',
};

function nextStatus(status: TaskStatus): TaskStatus {
  const index = STATUSES.indexOf(status);
  return STATUSES[(index + 1) % STATUSES.length];
}

interface KanbanProps {
  projectId: string;
}

/// Kanban board grouping the project's tasks by status (D-011 / Stage A).
/// Clicking a card cycles its status through todo → in_progress → done →
/// cancelled → todo via the `set_task_status` command.
export function Kanban({ projectId }: KanbanProps) {
  const { openArtifact } = useWorkspace();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<Task[]>('list_tasks', { projectId });
      setTasks(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const cycleStatus = useCallback(
    async (task: Task) => {
      const target = nextStatus(task.status);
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

  const grouped = STATUSES.map((status) => ({
    status,
    tasks: tasks.filter((t) => t.status === status),
  }));

  return (
    <section className="kanban" aria-label="Task board">
      <header className="kanban__header">
        <h2 className="kanban__title">Task board</h2>
        {error !== null ? (
          <p role="alert" className="error-text">{error}</p>
        ) : null}
      </header>
      <div className="kanban__columns">
        {grouped.map((column) => (
          <div
            key={column.status}
            className="kanban__column"
            aria-label={STATUS_LABEL[column.status]}
          >
            <div className="kanban__column__header">
              <span className="kanban__column__title">
                {STATUS_LABEL[column.status]}
              </span>
              <span className="kanban__column__count">{column.tasks.length}</span>
            </div>
            <ul className="kanban__cards">
              {column.tasks.map((task) => (
                <li
                  key={task.id}
                  className="kanban__card"
                  role="button"
                  tabIndex={0}
                  aria-pressed={false}
                  onClick={() => void cycleStatus(task)}
                  onKeyDown={(e) => {
                    if (e.key === 'Enter' || e.key === ' ') {
                      e.preventDefault();
                      void cycleStatus(task);
                    }
                  }}
                >
                  <span className="kanban__card__title">{task.title}</span>
                  <span className="kanban__card__status">
                    {STATUS_LABEL[task.status]}
                  </span>
                  {task.estimate_minutes !== null && task.estimate_minutes > 0 ? (
                    <span className="kanban__card__estimate">
                      {task.estimate_minutes} min
                    </span>
                  ) : null}
                  <button
                    type="button"
                    className="kanban__card__open"
                    onClick={(e) => {
                      e.stopPropagation();
                      void openArtifact({
                        entity_type: 'task',
                        entity_id: task.id,
                      });
                    }}
                    aria-label={`Open ${task.title}`}
                  >
                    open
                  </button>
                </li>
              ))}
              {column.tasks.length === 0 ? (
                <li className="kanban__card kanban__card--empty">
                  <span className="kanban__card__title">No tasks</span>
                </li>
              ) : null}
            </ul>
          </div>
        ))}
      </div>
      {loading ? <p className="kanban__loading">Loading tasks…</p> : null}
    </section>
  );
}
