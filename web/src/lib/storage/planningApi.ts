import type { EndSprint, GoalChanges, NewProgress, NewSprint, PlanningData, SettingsChanges, SprintChanges } from '@/types';
import { request as send } from './request';

const request = send<PlanningData>;

const goal = (id: string) => `/goals/${encodeURIComponent(id)}`;
const sprint = (id: string) => `/sprints/${encodeURIComponent(id)}`;

/** Goals, sprints and their settings on the server. Every change returns the new state of it all. */
export const planningApi = {
  get: () => request('GET', '/planning'),
  changeSettings: (changes: SettingsChanges) => request('PATCH', '/planning/settings', changes),

  addGoal: (changes: GoalChanges) => request('POST', '/goals', changes),
  changeGoal: (id: string, changes: GoalChanges) => request('PATCH', goal(id), changes),
  deleteGoal: (id: string) => request('DELETE', goal(id)),
  logProgress: (id: string, entry: NewProgress) => request('POST', `${goal(id)}/log`, entry),
  deleteProgress: (id: string, entryId: string) => request('DELETE', `${goal(id)}/log/${encodeURIComponent(entryId)}`),

  startSprint: (sprint: NewSprint) => request('POST', '/sprints', sprint),
  changeSprint: (id: string, changes: SprintChanges) => request('PATCH', sprint(id), changes),
  addToSprint: (id: string, taskIds: string[]) => request('POST', `${sprint(id)}/tasks`, { taskIds }),
  removeFromSprint: (id: string, taskIds: string[]) => request('POST', `${sprint(id)}/tasks/remove`, { taskIds }),
  endSprint: (id: string, end: EndSprint) => request('POST', `${sprint(id)}/end`, end),
};
