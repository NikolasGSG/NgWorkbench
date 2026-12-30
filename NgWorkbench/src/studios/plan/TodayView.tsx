import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Task } from '../../core-api/types';
import { todayStartMs, isDueToday, isOverdue, formatDueDate } from '../../core-api/date';

interface TodayViewProps {
  projectId: string | null;
}

/// Today view: tasks due today or overdue across all projects (D-011 /
/// Stage A). When a project is selected it still shows every due task so
/// nothing is missed regardless of which project is open in the sidebar.
export function TodayView({ projectId }: TodayViewProps) {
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

  const start = todayStartMs();
  const dueToday = tasks.filter((t) => isDueToday(t.due_date));
  const overdue = tasks.filter((t) => isOverdue(t.due_date) && t.status !== 'done' && t.status !== 'cancelled');

  if (loading) return <p className="today-view__loading">Loading tasks…</p>;
  if (error !== null) return <p role="alert" className="error-text">{error}</p>;

  return (
    <section className="today-view">
      <header className="today-view__header">
        <h2 className="today-view__title">Today</h2>
        <p className="today-view__subtitle">
          {new Date(start).toLocaleDateString(undefined, { weekday: 'long', month: 'long', day: 'numeric' })}
        </p>
      </header>
      <div className="today-view__panels">
        <div className="today-view__panel">
          <h3 className="today-view__panel__title">Due today</h3>
          {dueToday.length === 0 ? (
            <p className="today-view__panel__empty">No tasks due today.</p>
          ) : (
            <ul className="today-view__list">
              {dueToday.map((task) => (
                <li key={task.id} className="today-view__item">
                  <span className="today-view__item__title">{task.title}</span>
                  <span className="today-view__item__due">{formatDueDate(task.due_date)}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="today-view__panel">
          <h3 className="today-view__panel__title">Overdue</h3>
          {overdue.length === 0 ? (
            <p className="today-view__panel__empty">Nothing overdue.</p>
          ) : (
            <ul className="today-view__list">
              {overdue.map((task) => (
                <li key={task.id} className="today-view__item today-view__item--overdue">
                  <span className="today-view__item__title">{task.title}</span>
                  <span className="today-view__item__due today-view__item__due--overdue">
                    Overdue {formatDueDate(task.due_date)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
    </section>
  );
}
