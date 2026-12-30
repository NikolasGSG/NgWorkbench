import type { Task, SavedViewFilter } from '../../core-api/types';

/// Apply a saved view filter to a list of tasks (client-side).
/// Filters by status and priority, then sorts by the specified field.
export function applySavedViewFilter(tasks: Task[], filter: SavedViewFilter | null | undefined): Task[] {
  if (!filter) return tasks;

  let result = tasks;
  if (filter.status) {
    result = result.filter((t) => t.status === filter.status);
  }
  if (filter.priority) {
    result = result.filter((t) => t.priority === filter.priority);
  }
  if (filter.sort_by) {
    const order = filter.sort_order === 'desc' ? -1 : 1;
    result = [...result].sort((a, b) => {
      switch (filter.sort_by) {
        case 'due_date': {
          const aDate = a.due_date ?? Infinity;
          const bDate = b.due_date ?? Infinity;
          return (aDate - bDate) * order;
        }
        case 'priority': {
          const priorityOrder = { urgent: 0, high: 1, medium: 2, low: 3 };
          return (priorityOrder[a.priority] - priorityOrder[b.priority]) * order;
        }
        case 'created_at':
          return (a.created_at - b.created_at) * order;
        case 'title':
          return a.title.localeCompare(b.title) * order;
        default:
          return 0;
      }
    });
  }
  return result;
}

/// Describe a saved view filter in plain language for display.
export function describeFilter(filter: SavedViewFilter): string {
  const parts: string[] = [];
  if (filter.status) parts.push(`status: ${filter.status}`);
  if (filter.priority) parts.push(`priority: ${filter.priority}`);
  if (filter.sort_by) parts.push(`sort: ${filter.sort_by} ${filter.sort_order ?? 'asc'}`);
  return parts.length > 0 ? parts.join(', ') : 'All tasks';
}