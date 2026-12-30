import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { CriticalPathResult, ScheduledTask } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';

interface CriticalPathViewProps {
  projectId: string | null;
}

function formatDuration(ms: number): string {
  if (ms === 0) return '0';
  const days = Math.floor(ms / (24 * 60 * 60 * 1000));
  const hours = Math.floor((ms % (24 * 60 * 60 * 1000)) / (60 * 60 * 1000));
  const minutes = Math.floor((ms % (60 * 60 * 1000)) / (60 * 1000));
  const parts: string[] = [];
  if (days > 0) parts.push(`${days}d`);
  if (hours > 0) parts.push(`${hours}h`);
  if (minutes > 0) parts.push(`${minutes}m`);
  return parts.join(' ') || '<1m';
}

/// Critical path view (Stage A): shows the longest dependency chain through
/// the project's tasks, with per-task duration, float/slack, and critical flag.
export function CriticalPathView({ projectId }: CriticalPathViewProps) {
  const { openArtifact } = useWorkspace();
  const [result, setResult] = useState<CriticalPathResult | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setResult(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<CriticalPathResult>('get_critical_path', { projectId });
      setResult(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  if (projectId === null) {
    return (
      <section className="critical-path">
        <h3 className="critical-path__title">Critical path</h3>
        <p className="critical-path__hint">Select a project to analyze its critical path.</p>
      </section>
    );
  }

  if (loading) return <p className="critical-path__loading">Analyzing schedule…</p>;
  if (error !== null) return <p role="alert" className="error-text">{error}</p>;
  if (result === null) return null;

  if (result.has_cycle) {
    return (
      <section className="critical-path">
        <h3 className="critical-path__title">Critical path</h3>
        <p className="critical-path__cycle-warning" role="alert">
          Dependency cycle detected. Remove circular dependencies to compute the critical path.
        </p>
      </section>
    );
  }

  if (result.tasks.length === 0) {
    return (
      <section className="critical-path">
        <h3 className="critical-path__title">Critical path</h3>
        <p className="critical-path__hint">No tasks in this project yet.</p>
      </section>
    );
  }

  const criticalTasks = result.tasks.filter((t) => t.is_critical);
  const nonCriticalTasks = result.tasks.filter((t) => !t.is_critical);

  return (
    <section className="critical-path">
      <header className="critical-path__header">
        <h3 className="critical-path__title">Critical path</h3>
        <span className="critical-path__total">
          Total duration: {formatDuration(result.total_duration_ms)}
        </span>
      </header>

      {criticalTasks.length > 0 ? (
        <div className="critical-path__chain">
          <h4 className="critical-path__section-title">
            Critical chain ({criticalTasks.length} tasks)
          </h4>
          <ol className="critical-path__list">
            {criticalTasks.map((task, idx) => (
              <CriticalTaskRow
                key={task.task_id}
                task={task}
                index={idx}
                onOpen={() => void openArtifact({ entity_type: 'task', entity_id: task.task_id })}
              />
            ))}
          </ol>
        </div>
      ) : (
        <p className="critical-path__hint">No critical tasks (all tasks have float or are complete).</p>
      )}

      {nonCriticalTasks.length > 0 ? (
        <div className="critical-path__non-critical">
          <h4 className="critical-path__section-title">
            Non-critical tasks ({nonCriticalTasks.length})
          </h4>
          <ul className="critical-path__list critical-path__list--compact">
            {nonCriticalTasks.map((task) => (
              <li key={task.task_id} className="critical-path__row critical-path__row--non-critical">
                <button
                  type="button"
                  className="critical-path__row__title"
                  onClick={() => void openArtifact({ entity_type: 'task', entity_id: task.task_id })}
                >
                  {task.title}
                </button>
                <span className="critical-path__row__float">
                  Float: {formatDuration(task.float_ms)}
                </span>
                <span className="critical-path__row__duration">
                  {formatDuration(task.duration_ms)}
                </span>
              </li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

function CriticalTaskRow({
  task,
  index,
  onOpen,
}: {
  task: ScheduledTask;
  index: number;
  onOpen: () => void;
}) {
  return (
    <li className="critical-path__row critical-path__row--critical">
      <span className="critical-path__row__index">{index + 1}</span>
      <button type="button" className="critical-path__row__title" onClick={onOpen}>
        {task.title}
      </button>
      <span className="critical-path__row__duration">{formatDuration(task.duration_ms)}</span>
      <span className="critical-path__row__badge">Critical</span>
    </li>
  );
}