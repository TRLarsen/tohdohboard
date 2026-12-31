import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Task } from '@/types';
import { formatDueDate, localToday, withFields } from './board.ts';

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

test('clearing an optional field removes it, and unknown fields stay', () => {
  const fields = { title: 'b', description: '', status: 'todo', contextId: 'work' };
  const task: Task & { future: number } = { id: 'a', ...fields, dueDate: '2026-03-04', goalId: 'g', createdAt: '', updatedAt: '', future: 1 };
  const updated = withFields(task, { ...fields, startDate: '2026-03-01', dueDate: undefined, goalId: '' });
  assert.deepEqual(updated, { id: 'a', ...fields, startDate: '2026-03-01', createdAt: '', updatedAt: '', future: 1 });
  assert.equal(task.dueDate, '2026-03-04');
  const timed = withFields(task, { ...fields, dueDate: '', dueTime: '17:05', startDate: '2026-03-01', startTime: '09:01' });
  assert.deepEqual([timed.dueTime, timed.startTime], [undefined, '09:01']);
});
