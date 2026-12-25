import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { Task, TimeBlock, WorkSession } from '@/types';
import { dateText, localDate, looseTime, timeOnDay, toRfc3339 } from './calendar.ts';
import {
  countedMinutes, deadlineOf, isLate, currentTask, daysOf, defaultLanes, draggedEnd, draggedTime, dueText, durationText, isSplit, levels, minutesOver, position, rowsFor, scaleFor, selectedTime, snapFor, snapForEnd, step, workedParts, type Row,
} from './timeline.ts';

process.env.TZ = 'America/Denver';

const block = (time: TimeBlock['time'], taskId?: string): TimeBlock => ({ id: 'b', title: 'x', time, createdAt: '', updatedAt: '', ...(taskId && { taskId }) });
const utc = (day: string, time: string) => localDate(day, time).toISOString();
/** Worked time of which all counts, unless `parts` says otherwise: start, end and between how many tasks it is split. */
const session = (day: string, start: string, end: string, parts: [string, string, number][] = [[start, end, 1]]): WorkSession => ({
  id: start, taskId: 'a', start: utc(day, start), end: utc(day, end), edited: false,
  parts: parts.map(([from, to, splitBetween]) => ({ start: utc(day, from), end: utc(day, to), splitBetween })),
});
const task = (id: string, fields: Partial<Task> = {}): Task => ({ id, title: id, description: '', status: 'todo', contextId: 'w', createdAt: '', updatedAt: '', ...fields });
const names = (days: Date[]) => [dateText(days[0]), dateText(days[days.length - 1]), days.length];
const monday = localDate('2026-01-05');
const oneDay = scaleFor([monday], [], []);
const week = scaleFor(daysOf('week', monday, 1), [], []);

test('views show whole weeks, months and sprints', () => {
  const wednesday = localDate('2026-01-07', '15:00');
  assert.deepEqual(names(daysOf('threeDays', wednesday, 0)), ['2026-01-07', '2026-01-09', 3]);
  assert.deepEqual(names(daysOf('week', wednesday, 0)), ['2026-01-04', '2026-01-10', 7]);
  assert.deepEqual(names(daysOf('week', wednesday, 1)), ['2026-01-05', '2026-01-11', 7]);
  assert.deepEqual(names(daysOf('workWeek', wednesday, 0)), ['2026-01-05', '2026-01-09', 5]);
  assert.deepEqual(names(daysOf('workWeek', localDate('2026-01-10'), 0)), ['2026-01-12', '2026-01-16', 5]);
  assert.deepEqual(names(daysOf('month', localDate('2026-02-10'), 0)), ['2026-02-01', '2026-02-28', 28]);
  assert.deepEqual(names(daysOf('sprint', wednesday, 0)), ['2026-01-04', '2026-01-17', 14]);
});

test('the sprint view keeps to the sprint, also across daylight saving time', () => {
  const sprint = { startDate: '2026-03-04', endDate: '2026-03-13' };
  const inSprint = localDate('2026-03-13', '23:00');
  assert.deepEqual(names(daysOf('sprint', inSprint, 0, sprint)), ['2026-03-04', '2026-03-13', 10]);
  assert.deepEqual(names(daysOf('sprint', step('sprint', inSprint, 1, sprint), 0, sprint)), ['2026-03-14', '2026-03-23', 10]);
  assert.deepEqual(names(daysOf('sprint', step('sprint', inSprint, -1, sprint), 0, sprint)), ['2026-02-22', '2026-03-03', 10]);
});

test('the hours stretch for what happens in them', () => {
  const hours = (blocks: TimeBlock[], sessions: WorkSession[] = []) => {
    const { from, to } = scaleFor([monday], blocks, sessions);
    return [from, to];
  };
  assert.deepEqual(hours([]), [8, 20]);
  assert.deepEqual(hours([block(timeOnDay('2026-01-05', '06:30', '07:00'))], [session('2026-01-05', '20:15', '21:10')]), [6, 22]);
  // Past midnight, and a night's sleep.
  assert.deepEqual(hours([block(timeOnDay('2026-01-05', '22:00', '01:00'), 'a')]), [8, 24]);
  assert.deepEqual(hours([block(timeOnDay('2026-01-05', '22:00', '06:00'))]), [8, 20]);
  // From midnight, and until the midnight before the day.
  assert.deepEqual(hours([block(timeOnDay('2026-01-05', '00:00', '01:00'))]), [0, 20]);
  assert.deepEqual(hours([], [session('2026-01-04', '23:00', '24:00')]), [8, 20]);
});

test('hours that are not shown take no room', () => {
  assert.equal(position(oneDay, localDate('2026-01-05', '14:00')), 0.5);
  assert.equal(position(oneDay, localDate('2026-01-05', '05:00')), 0);
  assert.equal(position(oneDay, localDate('2026-01-06')), 1);
  assert.equal(position(week, localDate('2026-01-06', '02:00')), 1 / 7);
  assert.equal(position(week, localDate('2026-01-05', '22:00')), 1 / 7);
  assert.equal(position(week, localDate('2025-12-01')), 0);
});

test('dragging sets times in steps', () => {
  const nine = timeOnDay('2026-01-05', '09:00', '10:30');
  // Two hours and four minutes to the right.
  assert.deepEqual(draggedTime(oneDay, { kind: 'move', time: nine }, 0.1, 0.1 + 124 / 720, 15), timeOnDay('2026-01-05', '11:00', '12:30'));
  assert.deepEqual(draggedTime(oneDay, { kind: 'resize', time: nine }, 0, 0.5, 15), timeOnDay('2026-01-05', '09:00', '14:00'));
  assert.deepEqual(draggedTime(oneDay, { kind: 'resize', time: nine }, 0, 0, 15), timeOnDay('2026-01-05', '09:00', '09:15'));
  assert.deepEqual(draggedTime(oneDay, { kind: 'new' }, 0, 0.5, 30), timeOnDay('2026-01-05', '14:00', '15:00'));
  assert.deepEqual(selectedTime(oneDay, 0.5, 0.26, 60), timeOnDay('2026-01-05', '11:00', '14:00'));
});

test('without room for hours, dragging changes only the day', () => {
  assert.equal(snapFor(oneDay, 900), 15);
  assert.equal(snapFor(week, 900), 30);
  assert.equal(snapFor(week, 300), null);
  const nine = timeOnDay('2026-01-05', '09:00', '10:30');
  assert.deepEqual(draggedTime(week, { kind: 'move', time: nine }, 0.05, 0.05 + 2 / 7 + 0.05, null), timeOnDay('2026-01-07', '09:00', '10:30'));
  assert.deepEqual(draggedTime(week, { kind: 'new' }, 0, 0.99, null), looseTime(localDate('2026-01-11')));
  assert.deepEqual(draggedTime(week, { kind: 'move', time: looseTime(monday, 'evening') }, 0, 0.2, 15), looseTime(localDate('2026-01-06'), 'evening'));
});

test('a detailed view shows what is planned, worked on or due; others also what is under way', () => {
  const tasks = [
    task('planned'), task('due', { dueDate: '2026-01-05' }), task('under way', { startDate: '2026-01-01', dueDate: '2026-01-20' }),
    task('over', { dueDate: '2026-01-04' }), task('no dates'), task('finished', { status: 'done', dueDate: '2026-01-05' }), task('a', { status: 'done' }),
  ];
  const blocks = [block(timeOnDay('2026-01-05', '09:00', '10:00'), 'planned'), { ...block(timeOnDay('2026-01-05', '09:00', '10:00'), 'gone'), title: 'Old task' }];
  const ids = (detailed: boolean, always?: Set<string>) =>
    rowsFor(oneDay, detailed, tasks, blocks, [session('2026-01-05', '12:00', '13:00')], { doneColumn: 'done', always }).map(r => r.id);
  assert.deepEqual(ids(true), ['planned', 'a', 'due', 'gone']);
  assert.deepEqual(ids(false), ['under way', 'planned', 'a', 'due', 'gone']);
  assert.deepEqual(ids(false, new Set(['no dates'])), ['under way', 'planned', 'a', 'due', 'no dates', 'gone']);
});

test('work is late after the end of the day it was due', () => {
  const deadline = localDate('2026-01-06');
  const texts = (s: WorkSession) => workedParts(s, deadline).map(p => [toRfc3339(p.start).slice(8, 16), toRfc3339(p.end).slice(8, 16), p.late]);
  assert.deepEqual(texts(session('2026-01-05', '20:00', '23:00')), [['05T20:00', '05T23:00', false]]);
  assert.deepEqual(texts(session('2026-01-05', '20:00', '33:00')), [['05T20:00', '06T00:00', false], ['06T00:00', '06T09:00', true]]);
  assert.deepEqual(texts(session('2026-01-06', '08:00', '09:00')), [['06T08:00', '06T09:00', true]]);
});

test('only its share of split time counts', () => {
  const split = session('2026-01-05', '09:00', '13:00', [['09:00', '10:00', 1], ['10:30', '13:00', 2]]);
  assert.equal(countedMinutes(split), 135);
  assert.equal(countedMinutes(split, localDate('2026-01-05', '09:30'), localDate('2026-01-05', '11:30')), 60);
  assert.deepEqual([isSplit(split), isSplit(session('2026-01-05', '09:00', '10:00'))], [true, false]);
  const row = { id: 'a', title: 'a', blocks: [block(timeOnDay('2026-01-05', '09:00', '11:00'), 'a')], sessions: [split] };
  assert.equal(minutesOver(row, oneDay), 15);
});

test('extra time counts only against a plan', () => {
  const row = (blocks: TimeBlock[]): Row => ({ id: 'a', title: 'a', blocks, sessions: [session('2026-01-05', '11:00', '13:30')] });
  assert.equal(minutesOver(row([block(timeOnDay('2026-01-05', '11:00', '13:00'), 'a')]), oneDay), 30);
  assert.equal(minutesOver(row([block(timeOnDay('2026-01-05', '08:00', '12:00'), 'a')]), oneDay), 0);
  assert.equal(minutesOver(row([]), oneDay), 0);
  assert.equal(durationText(30), '30 min');
  assert.equal(durationText(120), '2 h');
  assert.equal(durationText(75), '1 h 15 min');
});

test('due dates in words', () => {
  const now = localDate('2026-03-07', '12:00');
  const due = (dueDate: string) => dueText({ dueDate }, now);
  assert.deepEqual(['2026-03-05', '2026-03-06', '2026-03-07', '2026-03-08', '2026-03-12'].map(due),
    ['2 days overdue', 'due yesterday', 'due today', 'due tomorrow', 'due in 5 days']);
  const dueAt = (dueDate: string, dueTime: string) => dueText({ dueDate, dueTime }, now).replace('\u202f', ' ');
  assert.deepEqual([dueAt('2026-03-07', '11:59'), dueAt('2026-03-07', '12:01'), dueAt('2026-03-08', '09:00')],
    ['was due at 11:59 AM', 'due today at 12:01 PM', 'due tomorrow at 9:00 AM']);
});

test('entries that overlap are on different levels', () => {
  const span = (from: string, to: string): [Date, Date] => [localDate('2026-01-05', from), localDate('2026-01-05', to)];
  assert.deepEqual(levels([span('12:00', '13:00'), span('08:00', '17:00'), span('13:00', '14:00'), span('17:00', '18:00')]), [1, 0, 1, 0]);
});

test('dragging an end of a line sets the date to the nearest day', () => {
  const dates = (fields: Partial<Task>, end: 'start' | 'due', ...xs: number[]) => xs.map(x => draggedEnd(week, task('a', fields), end, 0, x, null).date.slice(8));
  // The start is at the beginning of its day, and the deadline at the end.
  assert.deepEqual(dates({}, 'start', -1, 1 / 7, 1.4 / 7, 1.6 / 7, 1), ['05', '06', '06', '07', '11']);
  assert.deepEqual(dates({}, 'due', -1, 1 / 7, 1.4 / 7, 1.6 / 7, 1), ['05', '05', '05', '06', '11']);
  assert.deepEqual(dates({ dueDate: '2026-01-07' }, 'start', 1), ['07']);
  assert.deepEqual(dates({ startDate: '2026-01-07' }, 'due', 0), ['07']);
  // A time stays when only the day changes.
  assert.deepEqual(draggedEnd(week, task('a', { dueDate: '2026-01-06', dueTime: '17:05' }), 'due', 0.2, 0.2 + 2 / 7, null), { date: '2026-01-08', time: '17:05' });
});

test('where there is room, dragging an end of a line sets its time', () => {
  // The day has 12 hours, from 8 to 20.
  const end = (x: number, snap: number, fields: Partial<Task> = {}, which: 'start' | 'due' = 'due') => {
    const { date, time } = draggedEnd(oneDay, task('a', fields), which, 0, x, snap);
    return `${date.slice(8)} ${time ?? 'all day'}`;
  };
  assert.deepEqual([end(0.5, 15), end(0.51, 15), end(0.51, 1), end(1, 15), end(1, 1)], ['05 14:00', '05 14:00', '05 14:07', '05 all day', '05 all day']);
  assert.equal(end(0.9, 15, { dueDate: '2026-01-05', dueTime: '12:30' }, 'start'), '05 12:30');
  assert.equal(end(0.9, 15, { dueDate: '2026-01-05' }, 'start'), '05 18:45');
});

test('in longer views, dragging changes a time that is set, and otherwise only the day', () => {
  const timed = task('a', { dueDate: '2026-01-06', dueTime: '10:00' });
  assert.deepEqual([snapForEnd(week, timed, 'due', 1140), snapForEnd(week, timed, 'start', 1140), snapForEnd(oneDay, timed, 'start', 1140)], [30, null, 15]);
  const month = scaleFor(daysOf('month', monday, 0), [], []);
  assert.deepEqual([snapFor(month, 1140), snapForEnd(month, timed, 'due', 1140)], [null, 120]);
  // 2:30 PM on Wednesday, and the edge between two days.
  assert.deepEqual(draggedEnd(week, timed, 'due', 0.2, (2 + 6.4 / 12) / 7, 30), { date: '2026-01-07', time: '14:30' });
  assert.deepEqual(draggedEnd(week, timed, 'due', 0.2, 3 / 7, 30), { date: '2026-01-08', time: '08:00' });
});

test('a task with a time is late from that minute on', () => {
  const late = (fields: Partial<Task>, time: string) => isLate(task('a', { dueDate: '2026-01-05', ...fields }), localDate('2026-01-05', time));
  assert.deepEqual([late({ dueTime: '17:05' }, '17:04'), late({ dueTime: '17:05' }, '17:05'), late({}, '23:59')], [false, true, false]);
  assert.equal(deadlineOf(task('a', { dueTime: '17:05' })), undefined);
});

test('the current task is the one that came to the column for work last', () => {
  const ongoing = (taskId: string, start: string): WorkSession => ({ ...session('2026-01-05', start, start), taskId, end: undefined });
  const tasks = [task('a', { status: 'doing' }), task('b', { status: 'doing' }), task('c', { updatedAt: '2026-01-05' })];
  assert.equal(currentTask(tasks, [ongoing('a', '09:00'), ongoing('b', '10:00')], 'doing')?.id, 'b');
  assert.equal(currentTask([...tasks, task('d', { status: 'doing', updatedAt: '2026-01-05' })], [], 'doing')?.id, 'd');
  assert.equal(currentTask(tasks, [], 'review'), undefined);
});

test('the swimlanes of the current task and of the focus are unfolded, or else the fullest', () => {
  const lanes = [{ id: 'a', count: 1 }, { id: 'b', count: 3 }, { id: 'c', count: 3 }, { id: 'empty', count: 0 }];
  assert.deepEqual(defaultLanes(lanes, 'a', []), ['a']);
  assert.deepEqual(defaultLanes(lanes, 'c', ['a', 'c', 'empty']), ['a', 'c']);
  assert.deepEqual(defaultLanes(lanes, undefined, ['a']), ['a']);
  assert.deepEqual(defaultLanes(lanes, 'empty', ['empty']), ['b']);
  assert.deepEqual(defaultLanes([], 'a', ['a']), []);
});
