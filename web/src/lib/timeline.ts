import type { BlockTime, DayPart, Task, TimeBlock, WorkSession } from '@/types';
import { formatTime } from './board.ts';
import { dateText, fixedTime, isBackdrop, localDate, looseTime, timeText } from './calendar.ts';

const MINUTE = 60 * 1000;
const DAY = 24 * 60;

const midnight = (d: Date, days = 0) => new Date(d.getFullYear(), d.getMonth(), d.getDate() + days);
const minuteOfDay = (d: Date) => d.getHours() * 60 + d.getMinutes();
const between = (low: number, value: number, high: number) => Math.min(high, Math.max(low, value));

/** Days next to each other on one line. Each shows only its hours from `from` to `to`. */
export interface Scale {
  /** The start of each day. */
  days: Date[];
  /** The end of the last day. */
  end: Date;
  from: number;
  to: number;
}

export const viewNames = {
  day: 'Day',
  threeDays: '3 days',
  workWeek: 'Work week',
  week: 'Week',
  sprint: 'Sprint',
  month: 'Month',
} as const;
export type View = keyof typeof viewNames;

/** Views with few days show hours, and planned time above worked time. */
export const isDetailed = (view: View) => view === 'day' || view === 'threeDays';

interface SprintDates {
  startDate: string;
  endDate: string;
}

const countDays = (from: Date, to: Date) => Math.round((to.getTime() - from.getTime()) / (DAY * MINUTE));

/** The length of the sprint view. Without a sprint it shows two weeks. */
const sprintLength = (sprint?: SprintDates) =>
  (sprint ? countDays(localDate(sprint.startDate), localDate(sprint.endDate)) + 1 : 14);

/** The days that a view shows around `anchor`. `firstWeekday` is 0 for Sunday. */
export function daysOf(view: View, anchor: Date, firstWeekday: number, sprint?: SprintDates): Date[] {
  const startOfWeek = (first: number) => midnight(anchor, -((anchor.getDay() - first + 7) % 7));
  const days = (start: Date, count: number) => Array.from({ length: count }, (_, i) => midnight(start, i));
  switch (view) {
    case 'day': return days(anchor, 1);
    case 'threeDays': return days(anchor, 3);
    // On a weekend, the week that comes next is the useful one.
    case 'workWeek': return days(midnight(anchor, anchor.getDay() === 6 ? 2 : 1 - anchor.getDay()), 5);
    case 'week': return days(startOfWeek(firstWeekday), 7);
    case 'month': {
      const first = new Date(anchor.getFullYear(), anchor.getMonth(), 1);
      return days(first, new Date(anchor.getFullYear(), anchor.getMonth() + 1, 0).getDate());
    }
    case 'sprint': {
      const length = sprintLength(sprint);
      const start = sprint ? localDate(sprint.startDate) : startOfWeek(firstWeekday);
      return days(midnight(start, Math.floor(countDays(start, midnight(anchor)) / length) * length), length);
    }
  }
}

/** The anchor for the next period, or the one before if `direction` is -1. */
export function step(view: View, anchor: Date, direction: 1 | -1, sprint?: SprintDates): Date {
  if (view === 'month') return new Date(anchor.getFullYear(), anchor.getMonth() + direction, 1);
  const length = { day: 1, threeDays: 3, workWeek: 7, week: 7, sprint: sprintLength(sprint) }[view];
  return midnight(anchor, direction * length);
}

/** The scale for `days`, with the hours from 8 to 20 and any others in which something starts or ends. */
export function scaleFor(days: Date[], blocks: TimeBlock[], sessions: { start: string; end?: string }[], also: Date[] = []): Scale {
  const end = midnight(days[days.length - 1], 1);
  const spans = [
    // "Sleep" would stretch the scale without telling anything.
    ...blocks.flatMap(b => (b.time.kind === 'fixed' && !isBackdrop(b) ? [b.time] : [])),
    ...sessions,
  ].map(({ start, end }) => {
    const from = new Date(start);
    if (!end) return { from };
    const to = new Date(end);
    // What goes on past midnight continues on the next day's line.
    return { from, to: dateText(from) === dateText(to) ? to : midnight(from, 1) };
  });
  const starts = spans.map(s => s.from).filter(d => d >= days[0] && d < end).map(minuteOfDay);
  // An end at midnight belongs to the day before.
  const ends = [...spans.flatMap(s => s.to ?? []), ...also].filter(d => d > days[0] && d <= end).map(d => minuteOfDay(d) || DAY);
  const hours = [...starts, ...ends].map(minutes => minutes / 60);
  const from = Math.floor(Math.min(8, ...hours));
  const to = Math.ceil(Math.max(20, ...hours));
  return { days, end, from, to };
}

/** Where a time is on the scale: 0 at its start and 1 at its end. Hours that aren't shown take no room. */
export function position({ days, from, to }: Scale, time: Date): number {
  if (time < days[0]) return 0;
  const day = days.findLastIndex(d => d <= time);
  if (day === days.length - 1 && time >= midnight(days[day], 1)) return 1;
  return (day + between(0, (minuteOfDay(time) / 60 - from) / (to - from), 1)) / days.length;
}

/** The day and the minute of that day at a position. */
function pointAt({ days, from, to }: Scale, x: number): { day: number; minute: number } {
  const place = between(0, x, 1) * days.length;
  const day = Math.min(Math.floor(place), days.length - 1);
  return { day, minute: (from + (place - day) * (to - from)) * 60 };
}

const at = (day: Date, minute: number) => new Date(day.getFullYear(), day.getMonth(), day.getDate(), 0, minute);

/**
 * How finely time can be set by dragging, in minutes, so that a step is a few pixels wide. Null if
 * an hour is too narrow; then only the day can be set.
 */
export function snapFor({ days, from, to }: Scale, width: number, steps = [15, 30, 60]): number | null {
  const hour = width / (days.length * (to - from));
  return steps.find(minutes => (hour * minutes) / 60 >= 4) ?? null;
}

/** What is being dragged. */
export type DragKind =
  | { kind: 'new' }
  | { kind: 'move' | 'resize'; time: BlockTime };

/** The time that a drag from one position to another means. */
export function draggedTime(scale: Scale, drag: DragKind, fromX: number, toX: number, snap: number | null): BlockTime {
  const target = pointAt(scale, toX);
  const day = scale.days[target.day];
  if (drag.kind === 'new') {
    if (snap === null) return looseTime(day);
    const minute = between(0, Math.floor(target.minute / snap) * snap, DAY - 60);
    return fixedTime(at(day, minute), at(day, minute + 60));
  }
  const { time } = drag;
  if (drag.kind === 'resize' && time.kind === 'fixed') {
    if (snap === null) return time;
    const start = new Date(time.start);
    const end = at(day, Math.round(target.minute / snap) * snap);
    return fixedTime(start, new Date(Math.max(end.getTime(), start.getTime() + Math.min(15, snap) * MINUTE)));
  }
  const origin = pointAt(scale, fromX);
  const days = target.day - origin.day;
  if (time.kind === 'loose') return looseTime(localDate(time.date, '00:00', days), time.part);
  const minutes = snap === null ? 0 : Math.round((target.minute - origin.minute) / snap) * snap;
  const moved = (text: string) => {
    const d = new Date(text);
    return at(midnight(d, days), minuteOfDay(d) + minutes);
  };
  return fixedTime(moved(time.start), moved(time.end));
}

/** When a task is planned to start: at the beginning of the day, unless it has a time. */
export const startOf = (task: Task) => (task.startDate ? localDate(task.startDate, task.startTime) : undefined);

/** When a task becomes late: at the end of the day it is due, unless it has a time. */
export const deadlineOf = (task: Task) =>
  (task.dueDate ? localDate(task.dueDate, task.dueTime, task.dueTime ? 0 : 1) : undefined);

/** Whether the deadline has passed. A finished task counts too. */
export function isLate(task: Task, now = new Date()): boolean {
  const deadline = deadlineOf(task);
  return !!deadline && deadline <= now;
}

/** An end of a task's line: its start or its deadline. */
export type LineEnd = 'start' | 'due';

/** A date, and a time ("HH:MM") if it isn't for the whole day. */
export interface DateAndTime {
  date: string;
  time?: string;
}

/** Few enough days that an end of a line without a time gets one when it is dragged. */
const isShort = ({ days }: Scale) => days.length <= 3;

/**
 * As `snapFor`, for an end of a task's line. In longer views only a time that is already set can be
 * dragged, in steps of up to six hours. An end without one then stays for the whole day.
 */
export function snapForEnd(scale: Scale, task: Task, end: LineEnd, width: number): number | null {
  if (isShort(scale)) return snapFor(scale, width);
  const time = end === 'start' ? task.startTime : task.dueTime;
  return time ? snapFor(scale, width, [15, 30, 60, 120, 180, 360]) : null;
}

/**
 * What dragging an end of a task's line from one position to another means. With `snap` it sets the
 * time too. In a view of a few days, the edge of a day then means the whole day. Without `snap` it
 * changes only the day.
 * The start can't pass the deadline, nor the other way around.
 */
export function draggedEnd(scale: Scale, task: Task, end: LineEnd, fromX: number, toX: number, snap: number | null): DateAndTime {
  const { days, from, to } = scale;
  const [date, time] = end === 'start' ? [task.startDate, task.startTime] : [task.dueDate, task.dueTime];
  const place = between(0, toX, 1) * days.length;
  const edge = Math.round(place);
  let moved: DateAndTime;
  const isWholeDay = isShort(scale) && snap !== null && Math.abs(place - edge) * (to - from) * 60 < snap / 2;
  if (snap !== null && !isWholeDay) {
    const { day, minute } = pointAt(scale, toX);
    const target = at(days[day], Math.round(minute / snap) * snap);
    moved = { date: dateText(target), time: timeText(target) };
  } else if (snap === null && date && time) {
    moved = { date: dateText(localDate(date, '00:00', Math.round((toX - fromX) * days.length))), time };
  } else {
    moved = { date: dateText(days[between(0, end === 'start' ? edge : edge - 1, days.length - 1)]) };
  }
  const [starts, due] = end === 'start'
    ? [localDate(moved.date, moved.time), deadlineOf(task)]
    : [startOf(task), deadlineOf({ ...task, dueDate: moved.date, dueTime: moved.time })];
  if (!starts || !due || starts < due) return moved;
  return end === 'start' ? { date: task.dueDate!, time: task.dueTime } : { date: task.startDate!, time: task.startTime };
}

/** The time from one position to another, for a new entry. */
export function selectedTime(scale: Scale, x1: number, x2: number, snap: number | null): BlockTime {
  const [first, last] = [pointAt(scale, Math.min(x1, x2)), pointAt(scale, Math.max(x1, x2))];
  if (snap === null) return looseTime(scale.days[first.day]);
  const start = at(scale.days[first.day], Math.floor(first.minute / snap) * snap);
  const end = at(scale.days[last.day], Math.ceil(last.minute / snap) * snap);
  return fixedTime(start, new Date(Math.max(end.getTime(), start.getTime() + Math.min(15, snap) * MINUTE)));
}

/** From when to when a block is drawn. A loose one fills its part of the day. */
export function drawnSpan(time: BlockTime): [Date, Date] {
  if (time.kind === 'fixed') return [new Date(time.start), new Date(time.end)];
  const hours: Record<DayPart, [number, number]> = { any: [0, 24], morning: [0, 12], afternoon: [12, 17], evening: [17, 24] };
  const [from, to] = hours[time.part];
  const day = localDate(time.date);
  return [at(day, from * 60), at(day, to * 60)];
}

/** The task that is being worked on: of those in the column for work, the one that came there last. */
export function currentTask(tasks: Task[], sessions: WorkSession[], workColumn?: string): Task | undefined {
  // Its worked time is missing in past periods.
  const since = (task: Task) => sessions.find(s => s.taskId === task.id && !s.end)?.start ?? '';
  return tasks
    .filter(t => t.status === workColumn)
    .sort((a, b) => since(b).localeCompare(since(a)) || b.updatedAt.localeCompare(a.updatedAt))[0];
}

/**
 * The swimlanes that are unfolded until the user chooses: the one of the task that is being worked on,
 * and those in focus. If neither has a line, the one with the most.
 */
export function defaultLanes(lanes: { id: string; count: number }[], currentLane: string | undefined, focused: string[]): string[] {
  const shown = lanes.filter(l => l.count > 0);
  const wanted = shown.filter(l => l.id === currentLane || focused.includes(l.id));
  const most = shown.filter(l => shown.every(other => other.count <= l.count)).slice(0, 1);
  return (wanted.length > 0 ? wanted : most).map(l => l.id);
}

/** One line of the diagram. */
export interface Row {
  /** The id of the task. */
  id: string;
  title: string;
  /** Missing if the task is no longer on the board. */
  task?: Task;
  blocks: TimeBlock[];
  sessions: WorkSession[];
}

/**
 * The tasks that a view shows. A detailed one has those with planned or worked time in it, and those
 * that are due. Others also have those that can be worked on between their start and their deadline,
 * and `always`.
 */
export function rowsFor(
  scale: Scale, detailed: boolean, tasks: Task[], blocks: TimeBlock[], sessions: WorkSession[],
  { doneColumn, always }: { doneColumn?: string; always?: Set<string> } = {},
): Row[] {
  const start = scale.days[0];
  const rows = tasks.map((task): Row => ({
    id: task.id,
    title: task.title,
    task,
    blocks: blocks.filter(b => b.taskId === task.id),
    sessions: sessions.filter(s => s.taskId === task.id),
  })).filter(({ task, blocks, sessions }) => {
    if (blocks.length > 0 || sessions.length > 0) return true;
    if (!task || (task.status === doneColumn)) return !detailed && !!always?.has(task?.id ?? '');
    const deadline = deadlineOf(task);
    if (deadline && deadline > start && deadline <= scale.end) return true;
    if (detailed) return false;
    const begins = startOf(task);
    return !!always?.has(task.id) || ((!!begins || !!deadline) && (!begins || begins < scale.end) && (!deadline || deadline > start));
  });
  const known = new Set(tasks.map(t => t.id));
  const gone = new Map<string, Row>();
  for (const block of blocks) {
    if (!block.taskId || known.has(block.taskId)) continue;
    const row = gone.get(block.taskId) ?? { id: block.taskId, title: block.title, blocks: [], sessions: sessions.filter(s => s.taskId === block.taskId) };
    row.blocks.push(block);
    gone.set(block.taskId, row);
  }
  const firstTime = (row: Row) => Math.min(
    ...row.blocks.map(b => drawnSpan(b.time)[0].getTime()),
    ...row.sessions.map(s => Date.parse(s.start)),
    startOf(row.task ?? ({} as Task))?.getTime() ?? Infinity,
    deadlineOf(row.task ?? ({} as Task))?.getTime() ?? Infinity,
  );
  const byTime = (a: Row, b: Row) => (firstTime(a) < firstTime(b) ? -1 : firstTime(a) > firstTime(b) ? 1 : 0);
  return [...rows.sort(byTime), ...gone.values()];
}

const lengthOf = (start: Date, end: Date) => Math.max(0, end.getTime() - start.getTime()) / MINUTE;

/** The parts of a worked session that count, split at the deadline. `share` is how much of the time counts. */
export function workedParts(session: WorkSession, deadline?: Date): { start: Date; end: Date; late: boolean; share: number }[] {
  return session.parts.flatMap(part => {
    const [start, end, share] = [new Date(part.start), new Date(part.end), 1 / part.splitBetween];
    if (!deadline || end <= deadline) return [{ start, end, late: false, share }];
    if (start >= deadline) return [{ start, end, late: true, share }];
    return [{ start, end: deadline, late: false, share }, { start: deadline, end, late: true, share }];
  });
}

/** How many minutes of a worked session count, between two times if they are given. */
export function countedMinutes(session: WorkSession, from?: Date, to?: Date): number {
  const counted = workedParts(session).reduce((sum, { start, end, share }) =>
    sum + share * lengthOf(from && from > start ? from : start, to && to < end ? to : end), 0);
  return Math.round(counted);
}

/** Whether less than the whole session counts, because of other tasks. */
export const isSplit = ({ parts }: WorkSession) => parts.length !== 1 || parts[0].splitBetween > 1;

/** How many minutes longer a task was worked on than planned in the period, or 0. */
export function minutesOver(row: Row, scale: Scale): number {
  const [from, to] = [scale.days[0], scale.end];
  let planned = 0;
  for (const { time } of row.blocks) {
    if (time.kind !== 'fixed') continue;
    const [start, end] = [new Date(time.start), new Date(time.end)];
    planned += lengthOf(start < from ? from : start, end > to ? to : end);
  }
  if (planned === 0) return 0;
  const worked = row.sessions.reduce((sum, s) => sum + countedMinutes(s, from, to), 0);
  return Math.max(0, Math.round(worked - planned));
}

/** Minutes for people, such as "30 min" or "1 h 15 min". */
export function durationText(minutes: number): string {
  const [hours, rest] = [Math.floor(minutes / 60), minutes % 60];
  return [hours > 0 && `${hours} h`, (rest > 0 || hours === 0) && `${rest} min`].filter(Boolean).join(' ');
}

/** When a task is due, as seen from `now`. */
export function dueText({ dueDate, dueTime }: Pick<Task, 'dueDate' | 'dueTime'>, now: Date): string {
  if (!dueDate) return '';
  const days = countDays(midnight(now), localDate(dueDate));
  if (days < 0) return days === -1 ? 'due yesterday' : `${-days} days overdue`;
  const time = dueTime ? ` at ${formatTime(dueTime)}` : '';
  if (days === 0) return dueTime && localDate(dueDate, dueTime) <= now ? `was due${time}` : `due today${time}`;
  return days === 1 ? `due tomorrow${time}` : `due in ${days} days`;
}

/** Whether something that takes time falls entirely in hours that aren't shown. */
export const isOutside = (scale: Scale, [start, end]: [Date, Date]) => position(scale, end) <= position(scale, start);

/** Puts spans that overlap on different levels. Returns the level of each. */
export function levels(spans: [Date, Date][]): number[] {
  const ends: Date[] = [];
  const result: number[] = [];
  const order = spans.map((_, i) => i).sort((a, b) =>
    spans[a][0].getTime() - spans[b][0].getTime() || spans[b][1].getTime() - spans[a][1].getTime());
  for (const i of order) {
    const [start, end] = spans[i];
    const free = ends.findIndex(e => e <= start);
    const level = free < 0 ? ends.length : free;
    ends[level] = end;
    result[i] = level;
  }
  return result;
}
