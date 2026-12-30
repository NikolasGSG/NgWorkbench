import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Task, TimeEntry } from '../../core-api/types';

interface TimeTrackerProps {
  projectId: string | null;
}

/// Time tracker for the active project (D-011 / Stage A). Lets the user
/// start/stop a timer per task and lists time entries. Only one timer runs
/// at a time per entry; stopping an entry records its end timestamp.
export function TimeTracker({ projectId }: TimeTrackerProps) {
  const [entries, setEntries] = useState<TimeEntry[]>([]);
  const [tasks, setTasks] = useState<Task[]>([]);
  const [selectedTaskId, setSelectedTaskId] = useState<string | null>(null);
  const [comment, setComment] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setEntries([]);
      setTasks([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const [loadedEntries, loadedTasks] = await Promise.all([
        command<TimeEntry[]>('list_time_entries', { projectId }),
        command<Task[]>('list_tasks', { projectId }),
      ]);
      setEntries(loadedEntries);
      setTasks(loadedTasks);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const running = entries.find((e) => e.end_ts === null);

  const startTimer = useCallback(async () => {
    if (projectId === null || selectedTaskId === null) return;
    setError(null);
    try {
      const created = await command<TimeEntry>('create_time_entry', {
        projectId,
        task_id: selectedTaskId,
        comment,
      });
      setEntries((prev) => [created, ...prev]);
      setComment('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, selectedTaskId, comment]);

  const stopTimer = useCallback(async () => {
    if (running === undefined) return;
    setError(null);
    try {
      const stopped = await command<TimeEntry>('stop_time_entry', {
        id: running.id,
      });
      setEntries((prev) =>
        prev.map((e) => (e.id === stopped.id ? stopped : e)),
      );
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [running]);

  const totalMinutes = entries.reduce((sum, e) => {
    const end = e.end_ts ?? Date.now();
    return sum + (end - e.start_ts) / 60_000;
  }, 0);

  if (projectId === null) {
    return (
      <section className="time-tracker">
        <h3 className="time-tracker__title">Time tracking</h3>
        <p className="time-tracker__hint">Select a project to track time.</p>
      </section>
    );
  }

  return (
    <section className="time-tracker">
      <header className="time-tracker__header">
        <h3 className="time-tracker__title">Time tracking</h3>
        {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      </header>

      <div className="time-tracker__timer">
        {running !== undefined ? (
          <div className="time-tracker__running">
            <span className="time-tracker__running__label">Running:</span>
            <span className="time-tracker__running__task">
              {tasks.find((t) => t.id === running.task_id)?.title ?? running.task_id}
            </span>
            <button
              type="button"
              className="time-tracker__running__stop"
              onClick={stopTimer}
              aria-label={`Stop timer for ${running.comment || 'task'}`}
            >
              Stop timer
            </button>
          </div>
        ) : (
          <div className="time-tracker__idle">
            <label className="time-tracker__idle__label">Start timer for</label>
            <select
              className="time-tracker__idle__select"
              value={selectedTaskId ?? ''}
              onChange={(e) => setSelectedTaskId(e.target.value || null)}
              disabled={tasks.length === 0}
            >
              <option value="">— select a task —</option>
              {tasks.map((task) => (
                <option key={task.id} value={task.id}>
                  {task.title}
                </option>
              ))}
            </select>
            <input
              className="time-tracker__idle__comment"
              value={comment}
              onChange={(e) => setComment(e.target.value)}
              placeholder="Comment (optional)"
            />
            <button
              type="button"
              className="time-tracker__idle__start"
              onClick={startTimer}
              disabled={selectedTaskId === null || tasks.length === 0}
            >
              Start
            </button>
          </div>
        )}
      </div>

      <div className="time-tracker__summary">
        <span className="time-tracker__summary__label">Total tracked:</span>
        <span className="time-tracker__summary__value">
          {Math.round(totalMinutes)} min
        </span>
      </div>

      <h4 className="time-tracker__entries__title">Time entries</h4>
      {entries.length === 0 ? (
        <p className="time-tracker__entries__empty">No time entries yet.</p>
      ) : (
        <ul className="time-tracker__list">
          {entries.map((entry) => (
            <li key={entry.id} className="time-tracker__item">
              <span className="time-tracker__item__task">
                {tasks.find((t) => t.id === entry.task_id)?.title ?? entry.task_id}
              </span>
              <span className="time-tracker__item__status">
                {entry.end_ts === null ? 'running' : 'stopped'}
              </span>
              <span className="time-tracker__item__comment">
                {entry.comment || '—'}
              </span>
            </li>
          ))}
        </ul>
      )}
      {loading ? <p className="time-tracker__loading">Loading…</p> : null}
    </section>
  );
}
