import type { FocusReason, GoalStatus, Task } from '@/types';

/** The goals to concentrate on: those with unfinished tasks in these swimlanes, and what they are part of. */
export function goalsInFocus(goals: GoalStatus[], tasks: Task[], laneIds: string[], doneColumn?: string): Set<string> {
  const found = new Set<string>();
  for (const task of tasks) {
    if (task.status === doneColumn || !laneIds.includes(task.contextId)) continue;
    let goal = goals.find(g => g.id === task.goalId);
    while (goal && !found.has(goal.id)) {
      found.add(goal.id);
      const { parentId } = goal;
      goal = goals.find(g => g.id === parentId);
    }
  }
  return found;
}

/** Names in a sentence, such as "Research and Home". */
export const listOf = (names: string[]) => new Intl.ListFormat('en', { type: 'conjunction' }).format(names);

/** What runs now, such as "Work until 5:00 PM". */
export const reasonsText = (reasons: FocusReason[]) =>
  reasons.map(({ title, end }) =>
    `${title} until ${new Date(end).toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}`).join(', ');
