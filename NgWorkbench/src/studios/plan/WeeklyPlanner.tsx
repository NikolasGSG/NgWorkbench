import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { Task, TimeEntry } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { TASK_STATUS_LABELS } from './task-labels';
import { formatMinutes } from './time-report-format';
import {
  WEEKDAY_LABELS,
  addLocalDays,
  dueTasksByDay,
  estimateMinutes,
  localDateIso,
  localDateTimeToMs,
  startOfLocalDay,
  trackedMinutesByDay,
  weekDays,
  weekStartMs,
} from './week-planner';

interface WeeklyPlannerProps {
  projectId: string | null;
}

function formatDayNumber(ms: number): string {
  return new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

/// Weekly planner for the active project (Stage A, FULL-APP-PLAN §2.1).
/// Shows one local Monday–Sunday week as seven day cards with tracked time and
/// the tasks due that day, with week totals. Lets the user schedule a task on
/// a day (sets its due date), clear a due date, and log a manual time entry
/// without running a timer.
export function WeeklyPlanner({ projectId }: WeeklyPlannerProps) {
  const { openArtifact } = useWorkspace();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [entries, setEntries] = useState<TimeEntry[]>([]);
  const [weekStart, setWeekStart] = useState(() => weekStartMs(Date.now()));
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // Schedule-task form.
  const [scheduleTaskId, setScheduleTaskId] = useState('');
  const [scheduleDate, setScheduleDate] = useState(() => localDateIso(Date.now()));

  // Manual time-entry form.
  const [logTaskId, setLogTaskId] = useState('');
  const [logDate, setLogDate] = useState(() => localDateIso(Date.now()));
  const [logStart, setLogStart] = useState('09:00');
  const [logEnd, setLogEnd] = useState('10:00');
  const [logComment, setLogComment] = useState('');

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setTasks([]);
      setEntries([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const [loadedTasks, loadedEntries] = await Promise.all([
        command<Task[]>('list_tasks', { projectId }),
        command<TimeEntry[]>('list_time_entries', { projectId }),
      ]);
      setTasks(loadedTasks);
      setEntries(loadedEntries);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    setWeekStart(weekStartMs(Date.now()));
    setNotice(null);
    void refresh();
  }, [refresh]);

  // Tasks, due dates, and time entries change in other views and windows;
  // refetch when the core broadcasts a mutation (no-op outside Tauri).
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void onEvent<null>(WORKSPACE_CHANGED_EVENT, () => {
      void refresh();
    })
      .then((off) => {
        if (cancelled) off();
        else unlisten = off;
      })
      .catch(() => {
        // Outside Tauri there is no event bus; the view still works on mount.
      });
    return () => {
      cancelled = true;
      if (unlisten !== null) unlisten();
    };
  }, [refresh]);

  const now = Date.now();
  const todayStart = startOfLocalDay(now);
  const days = weekDays(weekStart);
  const tracked = trackedMinutesByDay(entries, weekStart, now);
  const due = dueTasksByDay(tasks, weekStart);
  const weekTracked = tracked.reduce((sum, minutes) => sum + minutes, 0);
  const dueFlat = due.flat();
  const weekEstimate = estimateMinutes(dueFlat);
  const openTasks = tasks.filter((t) => t.status === 'todo' || t.status === 'in_progress');
  const loggableTasks = tasks.filter((t) => t.status !== 'cancelled');

  const goToWeek = (deltaDays: number) => {
    setWeekStart((current) => addLocalDays(current, deltaDays));
    setNotice(null);
  };

  const submitSchedule = useCallback(async () => {
    if (scheduleTaskId === '') {
      setError('Pick a task to schedule.');
      return;
    }
    // End of the chosen local day, so the task stays on time for the whole day.
    const dueDate = localDateTimeToMs(scheduleDate, '23:59');
    if (dueDate === null) {
      setError('Pick a valid day for the task.');
      return;
    }
    setError(null);
    setNotice(null);
    try {
      const task = await command<Task>('set_task_due_date', {
        id: scheduleTaskId,
        dueDate,
      });
      setNotice(`“${task.title}” is due ${formatDayNumber(dueDate)}.`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [scheduleTaskId, scheduleDate]);

  const clearDue = useCallback(async (task: Task) => {
    setError(null);
    setNotice(null);
    try {
      await command<Task>('set_task_due_date', { id: task.id, dueDate: null });
      setNotice(`Removed the due date from “${task.title}”.`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  const submitLog = useCallback(async () => {
    if (projectId === null) return;
    const startTs = localDateTimeToMs(logDate, logStart);
    const endTs = localDateTimeToMs(logDate, logEnd);
    if (startTs === null || endTs === null) {
      setError('Enter a valid date and start/end times.');
      return;
    }
    setError(null);
    setNotice(null);
    try {
      await command<TimeEntry>('log_time_entry', {
        projectId,
        taskId: logTaskId === '' ? null : logTaskId,
        startTs,
        endTs,
        comment: logComment,
      });
      setNotice('Time entry logged.');
      setLogComment('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, logDate, logStart, logEnd, logTaskId, logComment]);

  if (projectId === null) {
    return (
      <section className="week-planner">
        <h3 className="week-planner__title">Weekly planner</h3>
        <p className="week-planner__hint">Select a project to plan its week.</p>
      </section>
    );
  }

  return (
    <section className="week-planner">
      <header className="week-planner__header">
        <h3 className="week-planner__title">Weekly planner</h3>
        <div className="week-planner__nav">
          <button
            type="button"
            className="week-planner__nav-btn"
            onClick={() => goToWeek(-7)}
          >
            ‹ Previous
          </button>
          <button
            type="button"
            className="week-planner__nav-btn"
            onClick={() => {
              setWeekStart(weekStartMs(Date.now()));
              setNotice(null);
            }}
          >
            This week
          </button>
          <button
            type="button"
            className="week-planner__nav-btn"
            onClick={() => goToWeek(7)}
          >
            Next ›
          </button>
        </div>
      </header>

      <p className="week-planner__range">
        {formatDayNumber(days[0])} – {formatDayNumber(days[6])}
        {' · '}Tracked {formatMinutes(weekTracked)}
        {' · '}Due {dueFlat.length} {dueFlat.length === 1 ? 'task' : 'tasks'}
        {weekEstimate > 0 ? `, estimated ${formatMinutes(weekEstimate)}` : ''}
        {loading ? ' · Refreshing…' : ''}
      </p>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="week-planner__notice">
          {notice}
        </p>
      ) : null}

      <div className="week-planner__grid">
        {days.map((dayStart, idx) => {
          const dayTasks = due[idx];
          const isToday = dayStart === todayStart;
          const dayEstimate = estimateMinutes(dayTasks);
          return (
            <article
              key={dayStart}
              className={`week-planner__day ${isToday ? 'week-planner__day--today' : ''}`}
            >
              <header className="week-planner__day__header">
                <span className="week-planner__day__name">{WEEKDAY_LABELS[idx]}</span>
                <span className="week-planner__day__date">{formatDayNumber(dayStart)}</span>
                {isToday ? <span className="week-planner__day__today">Today</span> : null}
              </header>
              <div className="week-planner__day__stats">
                <span className="week-planner__day__tracked">
                  Tracked {formatMinutes(tracked[idx])}
                </span>
                {dayEstimate > 0 ? (
                  <span className="week-planner__day__estimate">
                    Est. {formatMinutes(dayEstimate)}
                  </span>
                ) : null}
              </div>
              {dayTasks.length === 0 ? (
                <p className="week-planner__day__empty">No tasks due</p>
              ) : (
                <ul className="week-planner__tasks">
                  {dayTasks.map((task) => (
                    <li key={task.id} className="week-planner__task">
                      <button
                        type="button"
                        className="week-planner__task__title"
                        onClick={() =>
                          void openArtifact({ entity_type: 'task', entity_id: task.id })
                        }
                      >
                        {task.title}
                      </button>
                      <span className="week-planner__task__status">
                        {TASK_STATUS_LABELS[task.status]}
                      </span>
                      <button
                        type="button"
                        className="week-planner__task__clear"
                        onClick={() => void clearDue(task)}
                        aria-label={`Clear due date for ${task.title}`}
                        title="Clear due date"
                      >
                        ×
                      </button>
                    </li>
                  ))}
                </ul>
              )}
            </article>
          );
        })}
      </div>

      <div className="week-planner__forms">
        <div className="week-planner__form">
          <h4 className="week-planner__form__title">Schedule a task</h4>
          <div className="week-planner__form__row">
            <label className="week-planner__field">
              Task
              <select
                className="week-planner__select"
                value={scheduleTaskId}
                onChange={(e) => setScheduleTaskId(e.target.value)}
              >
                <option value="">— select a task —</option>
                {openTasks.map((task) => (
                  <option key={task.id} value={task.id}>
                    {task.title}
                  </option>
                ))}
              </select>
            </label>
            <label className="week-planner__field">
              Day
              <input
                className="week-planner__input"
                type="date"
                value={scheduleDate}
                onChange={(e) => setScheduleDate(e.target.value)}
                aria-label="Day to schedule the task"
              />
            </label>
            <button
              type="button"
              className="week-planner__btn"
              onClick={() => void submitSchedule()}
              disabled={scheduleTaskId === ''}
            >
              Schedule
            </button>
          </div>
          <p className="week-planner__form__hint">
            Sets the task&apos;s due date to the end of that day (23:59 local
            time). Open tasks only.
          </p>
        </div>

        <div className="week-planner__form">
          <h4 className="week-planner__form__title">Log time</h4>
          <div className="week-planner__form__row">
            <label className="week-planner__field">
              Task
              <select
                className="week-planner__select"
                value={logTaskId}
                onChange={(e) => setLogTaskId(e.target.value)}
              >
                <option value="">— no task —</option>
                {loggableTasks.map((task) => (
                  <option key={task.id} value={task.id}>
                    {task.title}
                  </option>
                ))}
              </select>
            </label>
            <label className="week-planner__field">
              Day
              <input
                className="week-planner__input"
                type="date"
                value={logDate}
                onChange={(e) => setLogDate(e.target.value)}
                aria-label="Day for the manual time entry"
              />
            </label>
            <label className="week-planner__field">
              Start
              <input
                className="week-planner__input week-planner__input--time"
                type="time"
                value={logStart}
                onChange={(e) => setLogStart(e.target.value)}
                aria-label="Manual entry start time"
              />
            </label>
            <label className="week-planner__field">
              End
              <input
                className="week-planner__input week-planner__input--time"
                type="time"
                value={logEnd}
                onChange={(e) => setLogEnd(e.target.value)}
                aria-label="Manual entry end time"
              />
            </label>
            <label className="week-planner__field">
              Comment
              <input
                className="week-planner__input"
                type="text"
                value={logComment}
                placeholder="Optional"
                onChange={(e) => setLogComment(e.target.value)}
              />
            </label>
            <button type="button" className="week-planner__btn" onClick={() => void submitLog()}>
              Log entry
            </button>
          </div>
          <p className="week-planner__form__hint">
            Adds a completed time entry without running a timer. End must be
            after start, not in the future, and at most 24 hours later.
          </p>
        </div>
      </div>
    </section>
  );
}
