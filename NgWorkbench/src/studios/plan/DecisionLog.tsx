import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Decision } from '../../core-api/types';

interface DecisionLogProps {
  projectId: string | null;
}

/// Decision log for the active project (D-011 / Stage A). Records decisions
/// with title, body, and when they were decided.
export function DecisionLog({ projectId }: DecisionLogProps) {
  const [decisions, setDecisions] = useState<Decision[]>([]);
  const [title, setTitle] = useState('');
  const [body, setBody] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setDecisions([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<Decision[]>('list_decisions', { projectId });
      setDecisions(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createDecision = useCallback(async () => {
    if (projectId === null || title.trim() === '') return;
    setError(null);
    try {
      const created = await command<Decision>('create_decision', {
        projectId,
        title,
        body,
      });
      setDecisions((prev) => [created, ...prev]);
      setTitle('');
      setBody('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, title, body]);

  if (projectId === null) {
    return (
      <section className="decision-log">
        <h3 className="decision-log__title">Decision log</h3>
        <p className="decision-log__hint">Select a project to record decisions.</p>
      </section>
    );
  }

  return (
    <section className="decision-log">
      <header className="decision-log__header">
        <h3 className="decision-log__title">Decision log</h3>
        {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      </header>

      <div className="decision-log__create">
        <label className="decision-log__create__label">Record a decision</label>
        <input
          className="decision-log__create__title"
          autoComplete="off"
          value={title}
          onChange={(e) => setTitle(e.target.value)}
          placeholder="Decision title"
        />
        <textarea
          className="decision-log__create__body"
          value={body}
          onChange={(e) => setBody(e.target.value)}
          placeholder="Why was this decided? Options considered, consequences."
          rows={3}
        />
        <button
          type="button"
          className="decision-log__create__button"
          onClick={createDecision}
          disabled={title.trim() === ''}
        >
          Record decision
        </button>
      </div>

      <h4 className="decision-log__entries__title">Decisions</h4>
      {decisions.length === 0 ? (
        <p className="decision-log__entries__empty">No decisions recorded yet.</p>
      ) : (
        <ul className="decision-log__list">
          {decisions.map((d) => (
            <li key={d.id} className="decision-log__item">
              <div className="decision-log__item__head">
                <span className="decision-log__item__title">{d.title}</span>
                <span className="decision-log__item__date">
                  {d.decided_at !== null
                    ? new Date(d.decided_at).toLocaleDateString(undefined, {
                        month: 'short',
                        day: 'numeric',
                        year: 'numeric',
                      })
                    : '—'}
                </span>
              </div>
              <p className="decision-log__item__body">{d.body || '—'}</p>
            </li>
          ))}
        </ul>
      )}
      {loading ? <p className="decision-log__loading">Loading…</p> : null}
    </section>
  );
}
