import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { BlockTime, TimeBlock } from '@/types';
import { backdropAt, dayOf, hoursText, isBackdrop, localDate, looseTime, plannedHours, timeOnDay, toRfc3339, weekdayOf } from './calendar.ts';

process.env.TZ = 'America/Denver';

let count = 0;
const block = (time: BlockTime, taskId?: string): TimeBlock => ({
  id: String(count++), title: 'x', time, createdAt: '', updatedAt: '', ...(taskId && { taskId }),
});

test('times carry the offset of their own day', () => {
  assert.equal(toRfc3339(localDate('2026-01-05', '09:00')), '2026-01-05T09:00:00-07:00');
  assert.equal(toRfc3339(localDate('2026-07-05', '09:00')), '2026-07-05T09:00:00-06:00');
});

test('an end before the start is on the next day', () => {
  assert.deepEqual(timeOnDay('2026-01-31', '23:00', '07:00'), {
    kind: 'fixed', start: '2026-01-31T23:00:00-07:00', end: '2026-02-01T07:00:00-07:00', timeZone: 'America/Denver',
  });
  // Equal times are left for the server to refuse.
  const equal = timeOnDay('2026-01-31', '09:00', '09:00');
  assert(equal.kind === 'fixed' && equal.start === equal.end);
});

test('planned hours count shared time once and only for tasks', () => {
  const day = localDate('2026-01-05');
  const blocks = [
    block(timeOnDay('2026-01-05', '09:00', '11:00'), 'a'),
    block(timeOnDay('2026-01-05', '10:00', '12:00'), 'b'),
    block(timeOnDay('2026-01-05', '10:15', '10:30'), 'c'),
    block(timeOnDay('2026-01-05', '13:00', '14:00')),
    block(looseTime(day), 'd'),
    block(timeOnDay('2026-01-06', '09:00', '10:00'), 'a'),
  ];
  assert.equal(plannedHours(blocks, day), 3);
});

test('planned hours split at midnight', () => {
  const blocks = [block(timeOnDay('2026-01-05', '22:00', '01:30'), 'a')];
  assert.equal(plannedHours(blocks, localDate('2026-01-05')), 2);
  assert.equal(plannedHours(blocks, localDate('2026-01-06')), 1.5);
  assert.equal(plannedHours(blocks, localDate('2026-01-07')), 0);
});

test('hours are short', () => {
  assert.equal(hoursText(2), '2 h');
  assert.equal(hoursText(1.25), '1.3 h');
});

test('the day of a block is the one in its own time zone', () => {
  assert.equal(dayOf({ kind: 'fixed', start: '2026-01-05T23:00:00+09:00', end: '2026-01-06T01:00:00+09:00', timeZone: 'Asia/Tokyo' }), '2026-01-05');
  assert.equal(dayOf(looseTime(localDate('2026-01-05'))), '2026-01-05');
  assert.equal(weekdayOf('2026-01-05'), 'mon');
  assert.equal(weekdayOf('2026-01-11'), 'sun');
});

test('only long entries without a task are a backdrop', () => {
  assert(isBackdrop(block(timeOnDay('2026-01-05', '23:00', '07:00'))));
  assert(!isBackdrop(block(timeOnDay('2026-01-05', '09:00', '12:59'))));
  assert(!isBackdrop(block(timeOnDay('2026-01-05', '09:00', '17:00'), 'a')));
  assert(!isBackdrop(block(looseTime(localDate('2026-01-05')))));
});

test('a backdrop is found from its start until just before its end', () => {
  const work = block(timeOnDay('2026-01-05', '08:00', '17:00'));
  const at = (time: string) => backdropAt([block(timeOnDay('2026-01-05', '08:00', '09:00'), 'a'), work], timeOnDay('2026-01-05', time, '18:00'));
  assert.equal(at('07:45'), undefined);
  assert.equal(at('08:00'), work);
  assert.equal(at('17:00'), undefined);
});
