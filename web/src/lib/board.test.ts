import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Task } from '@/types';
import { formatDueDate, localToday, withDueDate } from './board.ts';

const inZone = (zone: string, run: () => void) => {
  const before = process.env.TZ;
  process.env.TZ = zone;
  try {
    run();
  } finally {
    if (before === undefined) delete process.env.TZ;
    else process.env.TZ = before;
  }
};

test('a due date shows the same day in every time zone', () => {
  for (const zone of ['Pacific/Kiritimati', 'UTC', 'America/Los_Angeles']) {
    inZone(zone, () => assert.match(formatDueDate('2001-03-04'), /\b4\b/, zone));
  }
});

test('today is the local date, not the UTC date', t => {
  t.mock.timers.enable({ apis: ['Date'], now: new Date('2026-03-04T02:00:00Z') });
  inZone('America/Los_Angeles', () => assert.equal(localToday(), '2026-03-03'));
  inZone('Pacific/Kiritimati', () => assert.equal(localToday(), '2026-03-04'));
});

test('clearing a due date removes the field', () => {
  const task: Task = {
    id: 'a', title: '', description: '', status: 'todo', contextId: 'work', dueDate: '2026-03-04', createdAt: '', updatedAt: '',
  };
  assert.equal(withDueDate(task, '2026-05-06').dueDate, '2026-05-06');
  assert(!('dueDate' in withDueDate(task, undefined)));
  assert.equal(task.dueDate, '2026-03-04');
});
