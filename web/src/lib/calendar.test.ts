import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { BlockTime, CalendarEvent, TimeBlock } from '@/types';
import { dayOf, eventSpan, eventTitle, eventWords, hoursText, isBackdrop, localDate, looseTime, plannedHours, stretchesHours, timeOnDay, toRfc3339, weekdayOf } from './calendar.ts';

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

test('events from Google cover whole days or a time', () => {
  const event = (allDay: boolean, start: string, end: string): CalendarEvent => ({ id: 'e', calendarId: 'c', title: '', allDay, start, end });
  const trip = event(true, '2026-03-07', '2026-03-10');
  // Days are local, also over the start of daylight saving time.
  assert.deepEqual(eventSpan(trip).map(toRfc3339), ['2026-03-07T00:00:00-07:00', '2026-03-10T00:00:00-06:00']);
  assert.match(eventWords(trip), /Sat, Mar 7.*Mon, Mar 9, all day$/);
  assert.match(eventWords(event(true, '2026-03-07', '2026-03-08')), /^Sat, Mar 7, all day$/);
  // Without a length, which Google shouldn't send.
  assert.match(eventWords(event(true, '2026-03-07', '2026-03-07')), /^Sat, Mar 7, all day$/);
  const call = event(false, '2026-01-05T17:00:00+01:00', '2026-01-05T17:30:00+01:00');
  assert.deepEqual(eventSpan(call).map(toRfc3339), ['2026-01-05T09:00:00-07:00', '2026-01-05T09:30:00-07:00']);
  assert.equal(eventTitle(call), 'Busy');
  assert.deepEqual([call, trip, event(false, '2026-01-05T22:00:00-07:00', '2026-01-06T06:00:00-07:00')].map(stretchesHours), [true, false, false]);
});
