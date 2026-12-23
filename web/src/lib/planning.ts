import type { GoalChanges, GoalStatus, Progress, Sprint } from '@/types';

const DAY = 24 * 60 * 60 * 1000;

// Calendar dates are counted in UTC, where every day has 24 hours.
const toDay = (date: string) => Date.parse(`${date}T00:00:00Z`) / DAY;

/** The "YYYY-MM-DD" date `days` after `date`. */
export function addDays(date: string, days: number): string {
  return new Date((toDay(date) + days) * DAY).toISOString().slice(0, 10);
}

/** Where `today` falls in a sprint, as a short text such as "Day 3 of 14". */
export function sprintTiming(sprint: Sprint, today: string): { text: string; over: boolean } {
  const day = toDay(today) - toDay(sprint.startDate) + 1;
  const total = toDay(sprint.endDate) - toDay(sprint.startDate) + 1;
  if (day < 1) return { text: day === 0 ? 'Starts tomorrow' : `Starts in ${1 - day} days`, over: false };
  if (day > total) return { text: 'Time for the review', over: true };
  return { text: day === total ? 'Last day' : `Day ${day} of ${total}`, over: false };
}

/** When to start the sprint after `sprint` if it ends today: tomorrow on its last day, and at once if it ends early or late. */
export function nextSprintStart(sprint: Sprint, today: string): string {
  return sprint.endDate === today ? addDays(today, 1) : today;
}

const amount = (n: number) => String(Number(n.toFixed(2)));

/** Progress in words, such as "14 of 60 homes". Null if there is nothing to count yet. */
export function progressText({ by, done, total }: Progress, unit: string): string | null {
  if (total === 0) return null;
  const what = by === 'count' ? unit : by === 'goals' ? 'smaller goals' : 'tasks';
  return `${amount(done)} of ${amount(total)}${what && ` ${what}`}`;
}

export function progressPercent({ done, total }: Progress): number {
  return total === 0 ? 0 : Math.min(100, Math.max(0, (done / total) * 100));
}

/** The goals that `goal` can be made part of: not itself, and nothing below it. */
export function possibleParents(goals: GoalStatus[], goal?: GoalStatus): GoalStatus[] {
  if (!goal) return goals;
  const below = new Set([goal.id]);
  let size;
  do {
    size = below.size;
    for (const g of goals) if (g.parentId && below.has(g.parentId)) below.add(g.id);
  } while (below.size > size);
  return goals.filter(g => !below.has(g.id));
}

/** The fields of `after` that differ from `before`. Only these are sent, so that other changes survive. */
export function changedFields(before: GoalChanges, after: GoalChanges): GoalChanges {
  const old = before as Record<string, unknown>;
  return Object.fromEntries(Object.entries(after).filter(([key, value]) => value !== old[key]));
}
