import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { GoalStatus, Task } from '@/types';
import { goalsInFocus, listOf } from './focus.ts';

const goal = (id: string, parentId?: string) => ({ id, parentId }) as GoalStatus;
const task = (contextId: string, goalId?: string, status = 'todo') => ({ contextId, goalId, status }) as Task;

test('goals are in focus if they, or parts of them, have unfinished tasks in the swimlanes', () => {
  const goals = [goal('vision'), goal('paper', 'vision'), goal('draft', 'paper'), goal('homes'), goal('move'), goal('old', 'deleted')];
  const tasks = [task('work', 'draft'), task('church', 'homes'), task('work', 'move', 'done'), task('work', 'old'), task('work', 'gone'), task('work')];
  const ids = (...lanes: string[]) => [...goalsInFocus(goals, tasks, lanes, 'done')];
  assert.deepEqual(ids('work'), ['draft', 'paper', 'vision', 'old']);
  assert.deepEqual(ids('church'), ['homes']);
  assert.deepEqual(ids(), []);
});

test('names are listed as in a sentence', () => {
  assert.deepEqual([listOf(['A']), listOf(['A', 'B']), listOf(['A', 'B', 'C'])], ['A', 'A and B', 'A, B, and C']);
});
