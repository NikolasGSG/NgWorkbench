/// Shared task option lists and display labels for the Plan studio views.
/// Pure data — no IPC, no React.
import type { Priority, TaskStatus } from '../../core-api/types';

export const TASK_STATUS_OPTIONS: TaskStatus[] = ['todo', 'in_progress', 'done', 'cancelled'];
export const TASK_PRIORITY_OPTIONS: Priority[] = ['low', 'medium', 'high', 'urgent'];

export const TASK_STATUS_LABELS: Record<TaskStatus, string> = {
  todo: 'To do',
  in_progress: 'In progress',
  done: 'Done',
  cancelled: 'Cancelled',
};

export const TASK_PRIORITY_LABELS: Record<Priority, string> = {
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  urgent: 'Urgent',
};
