import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { Milestone, Phase } from '../../core-api/types';

interface MilestonesPhasesProps {
  projectId: string | null;
}

/// Milestones & phases for the active project (D-011 / Stage A). Lists
/// existing milestones and phases and offers create forms for each.
export function MilestonesPhases({ projectId }: MilestonesPhasesProps) {
  const [milestones, setMilestones] = useState<Milestone[]>([]);
  const [phases, setPhases] = useState<Phase[]>([]);
  const [milestoneName, setMilestoneName] = useState('');
  const [phaseName, setPhaseName] = useState('');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setMilestones([]);
      setPhases([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const [loadedMilestones, loadedPhases] = await Promise.all([
        command<Milestone[]>('list_milestones', { projectId }),
        command<Phase[]>('list_phases', { projectId }),
      ]);
      setMilestones(loadedMilestones);
      setPhases(loadedPhases);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createMilestone = useCallback(async () => {
    if (projectId === null || milestoneName.trim() === '') return;
    setError(null);
    try {
      const created = await command<Milestone>('create_milestone', {
        projectId,
        name: milestoneName,
      });
      setMilestones((prev) => [...prev, created]);
      setMilestoneName('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, milestoneName]);

  const createPhase = useCallback(async () => {
    if (projectId === null || phaseName.trim() === '') return;
    setError(null);
    try {
      const created = await command<Phase>('create_phase', {
        projectId,
        name: phaseName,
      });
      setPhases((prev) => [...prev, created]);
      setPhaseName('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, phaseName]);

  if (projectId === null) {
    return (
      <section className="milestones-phases">
        <h3 className="milestones-phases__title">Milestones & phases</h3>
        <p className="milestones-phases__hint">Select a project to plan milestones and phases.</p>
      </section>
    );
  }

  return (
    <section className="milestones-phases">
      <h3 className="milestones-phases__title">Milestones &amp; phases</h3>
      {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      <div className="milestones-phases__create">
        <div className="milestones-phases__create__field">
          <label htmlFor="milestone-name">New milestone</label>
          <input
            id="milestone-name"
            autoComplete="off"
            value={milestoneName}
            onChange={(e) => setMilestoneName(e.target.value)}
            placeholder="e.g. Ship v1.0"
          />
          <button
            type="button"
            onClick={createMilestone}
            disabled={milestoneName.trim() === ''}
          >
            Add milestone
          </button>
        </div>
        <div className="milestones-phases__create__field">
          <label htmlFor="phase-name">New phase</label>
          <input
            id="phase-name"
            autoComplete="off"
            value={phaseName}
            onChange={(e) => setPhaseName(e.target.value)}
            placeholder="e.g. Discovery"
          />
          <button type="button" onClick={createPhase} disabled={phaseName.trim() === ''}>
            Add phase
          </button>
        </div>
      </div>
      <div className="milestones-phases__lists">
        <div className="milestones-phases__list">
          <h4 className="milestones-phases__list__title">Milestones</h4>
          {milestones.length === 0 ? (
            <p className="milestones-phases__empty">No milestones yet.</p>
          ) : (
            <ul className="milestones-phases__items">
              {milestones.map((m) => (
                <li key={m.id} className="milestones-phases__item">
                  <span className="milestones-phases__item__name">{m.name}</span>
                  {m.due_date !== null ? (
                    <span className="milestones-phases__item__due">
                      due {new Date(m.due_date).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}
                    </span>
                  ) : null}
                </li>
              ))}
            </ul>
          )}
        </div>
        <div className="milestones-phases__list">
          <h4 className="milestones-phases__list__title">Phases</h4>
          {phases.length === 0 ? (
            <p className="milestones-phases__empty">No phases yet.</p>
          ) : (
            <ul className="milestones-phases__items">
              {phases.map((p) => (
                <li key={p.id} className="milestones-phases__item">
                  <span className="milestones-phases__item__name">{p.name}</span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </div>
      {loading ? <p className="milestones-phases__loading">Loading…</p> : null}
    </section>
  );
}
