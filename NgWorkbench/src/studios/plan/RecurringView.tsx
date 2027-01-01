import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { formatDueDate } from '../../core-api/date';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { RecurrenceFreq, Task } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { TASK_STATUS_LABELS } from './task-labels';
import {
  MAX_RECURRENCE_INTERVAL,
  RECURRENCE_FREQ_LABELS,
  RECURRENCE_OPTIONS,
  describeRecurrence,
  recurrencePayloadFromDraft,
  toDateInputValue,
  validateRecurrenceDraft,
} from './recurrence-format';
import type { RecurrenceDraft } from './recurrence-format';

interface RecurringViewProps {
  projectId: string | null;
}

const FREQ_OPTION_NODES = RECURRENCE_OPTIONS.map((freq) => (
  <option key={freq} value={freq}>
    {RECURRENCE_FREQ_LABELS[freq]}
  </option>
));

/// Recurring tasks for the active project (Stage A, FULL-APP-PLAN §2.1).
/// Sets or clears a task's repeat rule (daily, weekly, or monthly every N
/// periods, optionally until a date) and lists the repeating tasks. When a
/// repeating task is marked Done, the next occurrence is created
/// automatically by the backend.
export function RecurringView({ projectId }: RecurringViewProps) {
  const { openArtifact } = useWorkspace();
  const [tasks, setTasks] = useState<Task[]>([]);
  const [selectedTaskId, setSelectedTaskId] = useState('');
  const [freq, setFreq] = useState<RecurrenceFreq | ''>('');
  const [intervalText, setIntervalText] = useState('1');
  const [until, setUntil] = useState('');
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setTasks([]);
      return;
    }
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
    setSelectedTaskId('');
    setFreq('');
    setIntervalText('1');
    setUntil('');
    setNotice(null);
    void refresh();
  }, [refresh]);

  // Status changes can spawn new occurrences, and other views edit tasks;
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

  const selectedTask = tasks.find((t) => t.id === selectedTaskId) ?? null;
  const recurringTasks = tasks.filter((t) => t.recurrence_freq !== null);

  const chooseTask = (taskId: string) => {
    setSelectedTaskId(taskId);
    setError(null);
    setNotice(null);
    const task = tasks.find((t) => t.id === taskId);
    if (task !== undefined && task.recurrence_freq !== null) {
      setFreq(task.recurrence_freq);
      setIntervalText(String(task.recurrence_interval));
      setUntil(toDateInputValue(task.recurrence_until));
    } else {
      setFreq('');
      setIntervalText('1');
      setUntil('');
    }
  };

  const saveRule = useCallback(async () => {
    if (selectedTask === null) return;
    const interval = intervalText.trim() === '' ? Number.NaN : Number(intervalText);
    const draft: RecurrenceDraft = {
      freq,
      interval: freq === '' ? 1 : interval,
      until: freq === '' ? '' : until,
    };
    const problem = validateRecurrenceDraft(draft);
    if (problem !== null) {
      setError(problem);
      return;
    }
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const payload = recurrencePayloadFromDraft(draft);
      await command<Task>('set_task_recurrence', {
        taskId: selectedTask.id,
        freq: payload.freq,
        interval: payload.interval,
        until: payload.until,
      });
      setNotice(
        payload.freq === null
          ? 'Repeat rule cleared.'
          : 'Repeat rule saved. Mark the task Done to create its next occurrence.',
      );
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setSaving(false);
    }
  }, [selectedTask, freq, intervalText, until]);

  const stopRepeating = useCallback(async (task: Task) => {
    setError(null);
    setNotice(null);
    try {
      await command<Task>('set_task_recurrence', {
        taskId: task.id,
        freq: null,
        interval: 1,
        until: null,
      });
      setNotice(`Stopped repeating “${task.title}”.`);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  if (projectId === null) {
    return (
      <section className="recurring">
        <h3 className="recurring__title">Recurring tasks</h3>
        <p className="recurring__hint">Select a project to manage recurring tasks.</p>
      </section>
    );
  }

  return (
    <section className="recurring">
      <header className="recurring__header">
        <h3 className="recurring__title">Recurring tasks</h3>
        {loading ? <span className="recurring__loading">Refreshing…</span> : null}
      </header>
      <p className="recurring__hint">
        When a repeating task is marked Done, the next occurrence is created
        automatically: same title, priority, and estimate, due on the next
        scheduled date after now. The task must have a due date to anchor the
        schedule; without one, the next occurrence is due one period from now.
      </p>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {notice !== null ? (
        <p role="status" className="recurring__notice">
          {notice}
        </p>
      ) : null}

      <div className="recurring__form">
        <label className="recurring__field">
          Task
          <select
            className="recurring__select"
            value={selectedTaskId}
            onChange={(e) => chooseTask(e.target.value)}
          >
            <option value="">— select a task —</option>
            {tasks.map((task) => (
              <option key={task.id} value={task.id}>
                {task.title}
              </option>
            ))}
          </select>
        </label>
        <label className="recurring__field">
          Repeat
          <select
            className="recurring__select"
            value={freq}
            onChange={(e) => setFreq(e.target.value as RecurrenceFreq | '')}
          >
            <option value="">Does not repeat</option>
            {FREQ_OPTION_NODES}
          </select>
        </label>
        <label className="recurring__field">
          Every
          <input
            className="recurring__input recurring__input--interval"
            type="number"
            min={1}
            max={MAX_RECURRENCE_INTERVAL}
            step={1}
            value={intervalText}
            disabled={freq === ''}
            onChange={(e) => setIntervalText(e.target.value)}
            aria-label="Repeat interval"
          />
        </label>
        <label className="recurring__field">
          Until (optional)
          <input
            className="recurring__input"
            type="date"
            value={until}
            disabled={freq === ''}
            onChange={(e) => setUntil(e.target.value)}
            aria-label="Repeat until"
          />
        </label>
        <button
          type="button"
          className="recurring__save-btn"
          onClick={() => void saveRule()}
          disabled={selectedTask === null || saving}
        >
          Save repeat rule
        </button>
      </div>

      <h4 className="recurring__list-title">Repeating in this project</h4>
      {recurringTasks.length === 0 ? (
        <p className="recurring__hint">
          No repeating tasks yet. Pick a task above and choose how often it should repeat.
        </p>
      ) : (
        <ul className="recurring__list">
          {recurringTasks.map((task) => (
            <li key={task.id} className="recurring__row">
              <button
                type="button"
                className="recurring__row__title"
                onClick={() =>
                  void openArtifact({ entity_type: 'task', entity_id: task.id })
                }
              >
                {task.title}
              </button>
              <span className="recurring__row__rule">
                {task.recurrence_freq !== null
                  ? describeRecurrence(
                      task.recurrence_freq,
                      task.recurrence_interval,
                      task.recurrence_until,
                      formatDueDate,
                    )
                  : null}
              </span>
              <span className="recurring__row__meta">{TASK_STATUS_LABELS[task.status]}</span>
              <span className="recurring__row__meta">
                {task.due_date !== null ? `Due ${formatDueDate(task.due_date)}` : 'No due date'}
              </span>
              <button
                type="button"
                className="recurring__row__stop"
                onClick={() => void stopRepeating(task)}
                aria-label={`Stop repeating ${task.title}`}
              >
                Stop repeating
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
