import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { GoalStatus, Sprint } from '@/types';
import { addDays, changedFields, nextSprintStart, possibleParents, progressPercent, progressText, sprintTiming } from './planning.ts';

const sprint: Sprint = { id: 's', startDate: '2026-03-02', endDate: '2026-03-15', focus: '', tasks: [], review: '' };

test('dates cross months and daylight saving time without shifting', () => {
  assert.equal(addDays('2026-03-02', 13), '2026-03-15');
  assert.equal(addDays('2026-12-31', 1), '2027-01-01');
  assert.equal(addDays('2028-03-01', -1), '2028-02-29');
});

test('sprint timing counts both the first and the last day', () => {
  const text = (today: string) => sprintTiming(sprint, today).text;
  assert.equal(text('2026-02-27'), 'Starts in 3 days');
  assert.equal(text('2026-03-01'), 'Starts tomorrow');
  assert.equal(text('2026-03-02'), 'Day 1 of 14');
  assert.equal(text('2026-03-14'), 'Day 13 of 14');
  assert.equal(text('2026-03-15'), 'Last day');
  assert.deepEqual(sprintTiming(sprint, '2026-03-16'), { text: 'Time for the review', over: true });
});

test('the next sprint starts tomorrow on the last day, and today otherwise', () => {
  assert.equal(nextSprintStart(sprint, '2026-03-15'), '2026-03-16');
  assert.equal(nextSprintStart(sprint, '2026-03-17'), '2026-03-17');
  assert.equal(nextSprintStart(sprint, '2026-03-10'), '2026-03-10');
});

test('progress in words', () => {
  assert.equal(progressText({ by: 'count', done: 14, total: 60 }, 'homes'), '14 of 60 homes');
  assert.equal(progressText({ by: 'count', done: 0.1 + 0.2, total: 3 }, ''), '0.3 of 3');
  assert.equal(progressText({ by: 'goals', done: 1, total: 3 }, ''), '1 of 3 smaller goals');
  assert.equal(progressText({ by: 'tasks', done: 0, total: 0 }, ''), null);
});

test('the progress bar stays within its bounds', () => {
  assert.equal(progressPercent({ by: 'count', done: 90, total: 60 }), 100);
  assert.equal(progressPercent({ by: 'count', done: -1, total: 60 }), 0);
  assert.equal(progressPercent({ by: 'tasks', done: 0, total: 0 }), 0);
});

test('a goal cannot be moved below itself', () => {
  const goals = [['c', 'b'], ['a'], ['b', 'a'], ['other']].map(([id, parentId]) => ({ id, parentId }) as GoalStatus);
  const ids = (goal?: GoalStatus) => possibleParents(goals, goal).map(g => g.id);
  assert.deepEqual(ids(goals[1]), ['other']);
  assert.deepEqual(ids(goals[2]), ['a', 'other']);
  assert.deepEqual(ids(), ['c', 'a', 'b', 'other']);
});

test('only changed goal fields are sent', () => {
  const before = { title: 'a', target: null, unit: 'x' };
  assert.deepEqual(changedFields(before, { title: 'a', target: 5, unit: '' }), { target: 5, unit: '' });
});
