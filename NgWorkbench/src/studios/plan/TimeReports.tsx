import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { utcOffsetMinutes } from '../../core-api/date';
import { errorMessage } from '../../core-api/errors';
import { onEvent, WORKSPACE_CHANGED_EVENT } from '../../core-api/events';
import type { TaskTimeRow, TimeReport } from '../../core-api/types';
import { useWorkspace } from '../../workspace/context';
import { TASK_STATUS_LABELS } from './task-labels';
import {
  formatMinutes,
  formatVariance,
  formatWeekLabel,
  varianceTone,
} from './time-report-format';
import type { VarianceTone } from './time-report-format';

interface TimeReportsProps {
  projectId: string | null;
}

type TotalTone = 'neutral' | VarianceTone;

/// Estimates vs actuals and time reports for the active project (Stage A,
/// FULL-APP-PLAN §2.1). Shows project totals, a per-task table of estimate,
/// actual minutes, variance, and entry count, and a weekly breakdown of
/// tracked time. Read-only: the report is computed by `get_time_report`.
export function TimeReports({ projectId }: TimeReportsProps) {
  const { openArtifact } = useWorkspace();
  const [report, setReport] = useState<TimeReport | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setReport(null);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<TimeReport>('get_time_report', {
        projectId,
        tzOffsetMinutes: utcOffsetMinutes(),
      });
      setReport(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    setReport(null);
    void refresh();
  }, [refresh]);

  // Tasks, estimates, and time entries change from other views and windows;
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

  if (projectId === null) {
    return (
      <section className="time-reports">
        <h3 className="time-reports__title">Time reports</h3>
        <p className="time-reports__hint">Select a project to view its time report.</p>
      </section>
    );
  }

  return (
    <section className="time-reports">
      <header className="time-reports__header">
        <h3 className="time-reports__title">Time reports</h3>
        {loading && report !== null ? (
          <span className="time-reports__loading">Refreshing…</span>
        ) : null}
      </header>
      {error !== null ? (
        <p role="alert" className="error-text">
          {error}
        </p>
      ) : null}
      {report === null ? (
        loading ? <p className="time-reports__hint">Loading time report…</p> : null
      ) : (
        <TimeReportBody
          report={report}
          onOpenTask={(taskId) =>
            void openArtifact({ entity_type: 'task', entity_id: taskId })
          }
        />
      )}
    </section>
  );
}

function TimeReportBody({
  report,
  onOpenTask,
}: {
  report: TimeReport;
  onOpenTask: (taskId: string) => void;
}) {
  const totalTone = varianceTone(report.total_variance_minutes);

  return (
    <>
      <div className="time-reports__totals">
        <TotalCard label="Estimated" value={formatMinutes(report.total_estimate_minutes)} />
        <TotalCard label="Actual" value={formatMinutes(report.total_actual_minutes)} />
        <TotalCard
          label="Variance"
          value={formatVariance(report.total_variance_minutes)}
          tone={totalTone}
        />
        {report.unassigned_minutes > 0 ? (
          <TotalCard
            label="Unassigned"
            value={formatMinutes(report.unassigned_minutes)}
          />
        ) : null}
      </div>

      <div className="time-reports__section">
        <h4 className="time-reports__section-title">Tasks: estimates vs actuals</h4>
        {report.task_rows.length === 0 ? (
          <p className="time-reports__hint">No tasks in this project yet.</p>
        ) : (
          <table className="time-reports__table">
            <thead>
              <tr>
                <th scope="col">Task</th>
                <th scope="col">Status</th>
                <th scope="col" className="time-reports__num">
                  Estimate
                </th>
                <th scope="col" className="time-reports__num">
                  Actual
                </th>
                <th scope="col" className="time-reports__num">
                  Variance
                </th>
                <th scope="col" className="time-reports__num">
                  Entries
                </th>
              </tr>
            </thead>
            <tbody>
              {report.task_rows.map((row) => (
                <TaskRow
                  key={row.task_id}
                  row={row}
                  onOpen={() => onOpenTask(row.task_id)}
                />
              ))}
            </tbody>
          </table>
        )}
      </div>

      <div className="time-reports__section">
        <h4 className="time-reports__section-title">Weekly time</h4>
        {report.weekly_summaries.length === 0 ? (
          <p className="time-reports__hint">No time tracked yet.</p>
        ) : (
          <table className="time-reports__table time-reports__table--weekly">
            <thead>
              <tr>
                <th scope="col">Week</th>
                <th scope="col" className="time-reports__num">
                  Entries
                </th>
                <th scope="col" className="time-reports__num">
                  Time
                </th>
              </tr>
            </thead>
            <tbody>
              {report.weekly_summaries.map((summary) => (
                <tr key={`${summary.year}-${summary.week}`}>
                  <td>{formatWeekLabel(summary.year, summary.week)}</td>
                  <td className="time-reports__num">{summary.entry_count}</td>
                  <td className="time-reports__num">
                    {formatMinutes(summary.total_minutes)}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      <p className="time-reports__note">
        Variance = actual minus estimate. Tasks without an estimate show “—” and
        add actual time only. Entries without a task, or linked to a task outside
        this project, count as unassigned and appear only in weekly time. Weeks
        follow your local time zone; minutes are rounded down per row and per
        week.
      </p>
    </>
  );
}

function TotalCard({
  label,
  value,
  tone = 'neutral',
}: {
  label: string;
  value: string;
  tone?: TotalTone;
}) {
  return (
    <div className={`time-reports__total time-reports__total--${tone}`}>
      <span className="time-reports__total__label">{label}</span>
      <span className="time-reports__total__value">{value}</span>
    </div>
  );
}

function TaskRow({ row, onOpen }: { row: TaskTimeRow; onOpen: () => void }) {
  const tone = varianceTone(row.variance_minutes);
  return (
    <tr>
      <td className="time-reports__task-cell">
        <button type="button" className="time-reports__task-link" onClick={onOpen}>
          {row.title}
        </button>
      </td>
      <td>{TASK_STATUS_LABELS[row.status]}</td>
      <td className="time-reports__num">{formatMinutes(row.estimate_minutes)}</td>
      <td className="time-reports__num">{formatMinutes(row.actual_minutes)}</td>
      <td
        className={`time-reports__num time-reports__variance--${tone}`}
      >
        {formatVariance(row.variance_minutes)}
      </td>
      <td className="time-reports__num">{row.entry_count}</td>
    </tr>
  );
}
