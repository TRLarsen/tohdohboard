import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Task, TohdohBoardData } from '@/types';
import { isEqual, mergeBoards } from './mergeBoards.ts';

const task = (id: string, more: Partial<Task> = {}): Task => ({
  id, title: id, description: '', status: 'todo', contextId: 'work', createdAt: '', updatedAt: '', ...more,
});
const lane = (id: string, position = 0) => ({ id, name: id, position });
const board = (tasks: Task[], more: Partial<TohdohBoardData> = {}): TohdohBoardData => ({
  tasks, contexts: [lane('work'), lane('home', 1)], columns: [lane('todo'), lane('done', 1)], ...more,
});
const base = board([task('a'), task('b')]);

test('isEqual ignores key order and undefined fields', () => {
  assert(isEqual({ a: 1, b: [{ c: 2, d: 3 }] }, { b: [{ d: 3, c: 2 }], a: 1, e: undefined }));
  assert(!isEqual({ a: 1 }, { a: 1, b: null }));
  assert(!isEqual([1, 2], [2, 1]));
  assert(!isEqual([], {}));
});

test('changes to different tasks are combined', () => {
  const local = board([task('a', { title: 'mine' }), task('b'), task('new')]);
  const latest = board([task('a'), task('b', { status: 'done' }), task('theirs')]);
  assert.deepEqual(mergeBoards(base, local, latest), {
    board: board([task('a', { title: 'mine' }), task('b', { status: 'done' }), task('theirs'), task('new')]),
    refused: [],
  });
});

test('deletions on either side are kept', () => {
  assert.deepEqual(mergeBoards(base, board([task('b')]), board([task('a')])), { board: board([]), refused: [] });
});

test('the latest version wins if both changed the same task', () => {
  const latest = board([task('a', { title: 'theirs' }), task('b')]);
  for (const local of [board([task('a', { title: 'mine' }), task('b')]), board([task('b')])]) {
    assert.deepEqual(mergeBoards(base, local, latest), { board: latest, refused: ['“theirs”'] });
  }
});

test('a task edited here and removed there stays removed', () => {
  const local = board([task('a', { title: 'mine' }), task('b')]);
  assert.deepEqual(mergeBoards(base, local, board([task('b')])), { board: board([task('b')]), refused: ['“mine”'] });
});

test('the same change on both sides is not a conflict', () => {
  const same = board([task('a', { title: 'same' })]);
  assert.deepEqual(mergeBoards(base, same, structuredClone(same)), { board: same, refused: [] });
});

test('swimlanes merge as a unit', () => {
  const mine = [lane('work'), lane('home', 1), lane('mine', 2)];
  const theirs = [lane('home'), lane('work', 1)];
  const local = board(base.tasks, { contexts: mine });
  const latestTasks = [...base.tasks, task('theirs')];
  assert.deepEqual(mergeBoards(base, local, board(latestTasks)), {
    board: board(latestTasks, { contexts: mine }), refused: [],
  });
  const latest = board(base.tasks, { contexts: theirs });
  assert.deepEqual(mergeBoards(base, local, latest), { board: latest, refused: ['the swimlanes'] });
});

test('a combination that would hide a task is refused', () => {
  const inHome = [...base.tasks, task('x', { contextId: 'home' })];
  const withoutHome = board(base.tasks, { contexts: [lane('work')] });
  const refused = ['the swimlanes or columns'];
  assert.deepEqual(mergeBoards(base, board(inHome), withoutHome), { board: withoutHome, refused });
  assert.deepEqual(mergeBoards(base, withoutHome, board(inHome)), { board: board(inHome), refused });
});

test('deleting a column still works while it has tasks', () => {
  const local = board(base.tasks, { columns: [lane('done', 1)] });
  const latest = board([...base.tasks, task('c', { status: 'done' })]);
  const merged = mergeBoards(base, local, latest);
  assert.deepEqual(merged.refused, []);
  assert.deepEqual(merged.board.columns, [lane('done', 1)]);
});

test("parts of the board that this app doesn't know about are kept", () => {
  const withGoals = (tasks: Task[], goals: string[]) => ({ ...board(tasks), goals });
  const local = withGoals([task('a', { title: 'mine' }), task('b')], ['old']);
  const latest = withGoals([task('a'), task('b')], ['old', 'new']);
  assert.deepEqual(mergeBoards(withGoals([task('a'), task('b')], ['old']), local, latest), {
    board: withGoals([task('a', { title: 'mine' }), task('b')], ['old', 'new']),
    refused: [],
  });
});
