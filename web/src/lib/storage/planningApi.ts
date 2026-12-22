import type { EndSprint, GoalChanges, NewProgress, NewSprint, PlanningData, SettingsChanges, SprintChanges } from '@/types';
import { apiBase } from './apiBase';

/** The server turned a request down. The message is meant for the user. */
export class RefusedError extends Error {}

async function request(method: string, path: string, body?: object): Promise<PlanningData> {
  const response = await fetch(`${apiBase()}${path}`, {
    method,
    cache: 'no-store',
    ...(body && { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
  });
  if (response.status === 404 || response.status === 422) {
    throw new RefusedError((await response.text()).trim());
  }
  if (!response.ok) {
    throw new Error(`${method} ${path} failed: ${response.statusText}`);
  }
  return response.json();
}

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
