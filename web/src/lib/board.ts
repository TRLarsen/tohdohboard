import type { Column, Task } from '@/types';

/** The backend's default `archive.done_column`. */
const DEFAULT_DONE_COLUMN = 'done';

/**
 * The column treated as "done": the one with id `done`, if any. That is the column the backend
 * auto-archives by default; its configured done column is not exposed to the web app.
 */
export function doneColumnId(columns: Column[]): string | undefined {
  return columns.some(c => c.id === DEFAULT_DONE_COLUMN) ? DEFAULT_DONE_COLUMN : undefined;
}

const pad = (n: number) => String(n).padStart(2, '0');

/** Today as "YYYY-MM-DD" in the local time zone (due dates are calendar dates, not instants). */
export function localToday(): string {
  const d = new Date();
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
}

/** Short label for a "YYYY-MM-DD" due date, built from local date parts so it never shifts a day. */
export function formatDueDate(dueDate: string): string {
  const [y, m, d] = dueDate.split('-').map(Number);
  const sameYear = y === new Date().getFullYear();
  return new Date(y, m - 1, d).toLocaleDateString(undefined, {
    month: 'short',
    day: 'numeric',
    ...(sameYear ? {} : { year: 'numeric' }),
  });
}

/** What the user fills in about a task. */
export type TaskFields = Pick<Task, 'title' | 'description' | 'status' | 'contextId' | 'startDate' | 'dueDate' | 'goalId'>;

/** A copy of the task with these fields. Optional ones that are empty are removed. */
export function withFields<T extends object>(task: T, fields: TaskFields): T & TaskFields {
  const updated = { ...task, ...fields };
  for (const key of ['startDate', 'dueDate', 'goalId'] as const) {
    if (!updated[key]) delete updated[key];
  }
  return updated;
}
