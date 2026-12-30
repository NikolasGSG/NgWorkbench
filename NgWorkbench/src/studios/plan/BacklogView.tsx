import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Task } from '../../core-api/types';

interface BacklogViewProps {
  projectId: string | null;
}

/// Backlog view: tasks without a due date that are not yet done or
/// cancelled, across all projects (D-011 / Stage A).
export function BacklogView({ projectId }: BacklogViewProps) {
  void projectId;
  const [tasks, setTasks] = useState<Task[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<Task[]>('list_all_tasks');
      setTasks(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const backlog = tasks.filter(
    (t) => t.due_date === null && t.status !== 'done' && t.status !== 'cancelled',
  );

  if (loading) return <p className="backlog-view__loading">Loading tasks…</p>;
  if (error !== null) return <p role="alert" className="error-text">{error}</p>;

  return (
    <section className="backlog-view">
      <header className="backlog-view__header">
        <h2 className="backlog-view__title">Backlog</h2>
        <p className="backlog-view__subtitle">
          Tasks without a due date that still need attention.
        </p>
      </header>
      {backlog.length === 0 ? (
        <p className="backlog-view__empty">Backlog is clear.</p>
      ) : (
        <ul className="backlog-view__list">
          {backlog.map((task) => (
            <li key={task.id} className="backlog-view__item">
              <span className="backlog-view__item__title">{task.title}</span>
              <span className="backlog-view__item__status">
                {task.status.charAt(0).toUpperCase() + task.status.slice(1).replace('_', ' ')}
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
