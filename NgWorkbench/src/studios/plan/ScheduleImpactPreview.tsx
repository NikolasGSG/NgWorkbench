import { useCallback, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { ScheduleImpactResult } from '../../core-api/types';

interface ScheduleImpactPreviewProps {
  taskId: string;
  currentDueDate: number | null;
  onClose: () => void;
}

function formatDate(ms: number | null): string {
  if (ms === null) return '—';
  return new Date(ms).toLocaleDateString();
}

function formatShift(ms: number): string {
  if (ms === 0) return 'no shift';
  const days = Math.round(ms / (24 * 60 * 60 * 1000));
  if (days === 0) {
    const hours = Math.round(ms / (60 * 60 * 1000));
    return hours > 0 ? `+${hours}h` : `${hours}h`;
  }
  return days > 0 ? `+${days}d` : `${days}d`;
}

/// Schedule impact preview (Stage A): shows downstream tasks affected by
/// shifting a task's due date. User picks a new date, previews impact,
/// then can close (actual date change is done via existing task commands).
export function ScheduleImpactPreview({ taskId, currentDueDate, onClose }: ScheduleImpactPreviewProps) {
  const [newDate, setNewDate] = useState<string>(
    currentDueDate ? new Date(currentDueDate).toISOString().slice(0, 10) : ''
  );
  const [result, setResult] = useState<ScheduleImpactResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const preview = useCallback(async () => {
    if (newDate === '') return;
    const newDueMs = new Date(newDate + 'T00:00:00').getTime();
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<ScheduleImpactResult>('preview_schedule_impact', {
        taskId,
        newDueDate: newDueMs,
      });
      setResult(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [taskId, newDate]);

  return (
    <section className="schedule-impact">
      <header className="schedule-impact__header">
        <h4 className="schedule-impact__title">Schedule impact preview</h4>
        <button type="button" className="schedule-impact__close" onClick={onClose}>
          Close
        </button>
      </header>

      <div className="schedule-impact__controls">
        <label className="schedule-impact__label">
          New due date:
          <input
            type="date"
            className="schedule-impact__date-input"
            value={newDate}
            onChange={(e) => setNewDate(e.target.value)}
          />
        </label>
        <button
          type="button"
          className="schedule-impact__preview-btn"
          onClick={() => void preview()}
          disabled={newDate === '' || loading}
        >
          {loading ? 'Previewing…' : 'Preview impact'}
        </button>
      </div>

      {error !== null ? <p role="alert" className="error-text">{error}</p> : null}

      {result !== null ? (
        <div className="schedule-impact__result">
          <p className="schedule-impact__shift">
            Shift: {formatShift(result.shift_ms)}
          </p>
          {result.impacted_tasks.length === 0 ? (
            <p className="schedule-impact__empty">No downstream tasks affected.</p>
          ) : (
            <ul className="schedule-impact__list">
              {result.impacted_tasks.map((task) => (
                <li key={task.task_id} className="schedule-impact__item">
                  <span className="schedule-impact__item__depth">{'→'.repeat(task.depth)}</span>
                  <span className="schedule-impact__item__title">{task.title}</span>
                  <span className="schedule-impact__item__dates">
                    {formatDate(task.original_due_date)} → {formatDate(task.shifted_due_date)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      ) : null}
    </section>
  );
}