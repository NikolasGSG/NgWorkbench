import { useCallback, useEffect, useState } from 'react';
import { command } from '../../core-api/client';
import { errorMessage } from '../../core-api/errors';
import type { SavedView, SavedViewFilter, TaskStatus, Priority } from '../../core-api/types';
import { describeFilter } from './saved-view-filter';

interface SavedViewManagerProps {
  projectId: string | null;
  onApplyView: (filter: SavedViewFilter) => void;
}

/// Saved views manager (Stage A): create, list, apply, and delete custom
/// task views with filter criteria. Filters are stored as JSON in the DB.
export function SavedViewManager({ projectId, onApplyView }: SavedViewManagerProps) {
  const [views, setViews] = useState<SavedView[]>([]);
  const [name, setName] = useState('');
  const [statusFilter, setStatusFilter] = useState<TaskStatus | ''>('');
  const [priorityFilter, setPriorityFilter] = useState<Priority | ''>('');
  const [sortBy, setSortBy] = useState<SavedViewFilter['sort_by']>('due_date');
  const [sortOrder, setSortOrder] = useState<SavedViewFilter['sort_order']>('asc');
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [deleteConfirm, setDeleteConfirm] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    if (projectId === null) {
      setViews([]);
      return;
    }
    setLoading(true);
    setError(null);
    try {
      const loaded = await command<SavedView[]>('list_saved_views', { projectId });
      setViews(loaded);
    } catch (err: unknown) {
      setError(errorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [projectId]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const createView = useCallback(async () => {
    if (projectId === null || name.trim() === '') return;
    setError(null);
    const filter: SavedViewFilter = {
      sort_by: sortBy,
      sort_order: sortOrder,
    };
    if (statusFilter !== '') filter.status = statusFilter;
    if (priorityFilter !== '') filter.priority = priorityFilter;
    try {
      const created = await command<SavedView>('create_saved_view', {
        projectId,
        name: name.trim(),
        filterJson: JSON.stringify(filter),
      });
      setViews((prev) => [...prev, created]);
      setName('');
      setStatusFilter('');
      setPriorityFilter('');
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [projectId, name, statusFilter, priorityFilter, sortBy, sortOrder]);

  const applyView = useCallback((view: SavedView) => {
    try {
      const filter = JSON.parse(view.filter_json) as SavedViewFilter;
      onApplyView(filter);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, [onApplyView]);

  const deleteView = useCallback(async (id: string) => {
    setError(null);
    try {
      await command<void>('delete_saved_view', { id });
      setViews((prev) => prev.filter((v) => v.id !== id));
      setDeleteConfirm(null);
    } catch (err: unknown) {
      setError(errorMessage(err));
    }
  }, []);

  if (projectId === null) {
    return (
      <section className="saved-views">
        <h3 className="saved-views__title">Saved views</h3>
        <p className="saved-views__hint">Select a project to manage saved views.</p>
      </section>
    );
  }

  return (
    <section className="saved-views">
      <header className="saved-views__header">
        <h3 className="saved-views__title">Saved views</h3>
        {error !== null ? <p role="alert" className="error-text">{error}</p> : null}
      </header>

      <div className="saved-views__create">
        <label className="saved-views__create__label">Create a saved view</label>
        <input
          className="saved-views__create__name"
          autoComplete="off"
          value={name}
          onChange={(e) => setName(e.target.value)}
          placeholder="View name"
        />
        <div className="saved-views__create__filters">
          <select
            className="saved-views__create__select"
            value={statusFilter}
            onChange={(e) => setStatusFilter(e.target.value as TaskStatus | '')}
          >
            <option value="">Any status</option>
            <option value="todo">Todo</option>
            <option value="in_progress">In Progress</option>
            <option value="done">Done</option>
            <option value="cancelled">Cancelled</option>
          </select>
          <select
            className="saved-views__create__select"
            value={priorityFilter}
            onChange={(e) => setPriorityFilter(e.target.value as Priority | '')}
          >
            <option value="">Any priority</option>
            <option value="low">Low</option>
            <option value="medium">Medium</option>
            <option value="high">High</option>
            <option value="urgent">Urgent</option>
          </select>
          <select
            className="saved-views__create__select"
            value={sortBy}
            onChange={(e) => setSortBy(e.target.value as SavedViewFilter['sort_by'])}
          >
            <option value="due_date">Sort by due date</option>
            <option value="priority">Sort by priority</option>
            <option value="created_at">Sort by created</option>
            <option value="title">Sort by title</option>
          </select>
          <select
            className="saved-views__create__select"
            value={sortOrder}
            onChange={(e) => setSortOrder(e.target.value as SavedViewFilter['sort_order'])}
          >
            <option value="asc">Ascending</option>
            <option value="desc">Descending</option>
          </select>
        </div>
        <button
          type="button"
          className="saved-views__create__btn"
          onClick={() => void createView()}
          disabled={name.trim() === ''}
        >
          Create view
        </button>
      </div>

      {loading ? (
        <p className="saved-views__loading">Loading…</p>
      ) : views.length === 0 ? (
        <p className="saved-views__empty">No saved views yet. Create one above.</p>
      ) : (
        <ul className="saved-views__list">
          {views.map((view) => {
            const filter = JSON.parse(view.filter_json) as SavedViewFilter;
            const filterDesc = describeFilter(filter);
            return (
              <li key={view.id} className="saved-views__item">
                <div className="saved-views__item__info">
                  <span className="saved-views__item__name">{view.name}</span>
                  <span className="saved-views__item__filter">{filterDesc || 'All tasks'}</span>
                </div>
                <div className="saved-views__item__actions">
                  <button
                    type="button"
                    className="saved-views__item__apply"
                    onClick={() => applyView(view)}
                  >
                    Apply
                  </button>
                  {deleteConfirm === view.id ? (
                    <>
                      <button
                        type="button"
                        className="saved-views__item__confirm-delete"
                        onClick={() => void deleteView(view.id)}
                      >
                        Confirm
                      </button>
                      <button
                        type="button"
                        className="saved-views__item__cancel-delete"
                        onClick={() => setDeleteConfirm(null)}
                      >
                        Cancel
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="saved-views__item__delete"
                      onClick={() => setDeleteConfirm(view.id)}
                    >
                      Delete
                    </button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      )}
    </section>
  );
}