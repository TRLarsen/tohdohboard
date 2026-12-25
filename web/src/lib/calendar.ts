import type { BlockTime, CalendarEvent, DayPart, TimeBlock, Weekday } from '@/types';

const MINUTE = 60 * 1000;
const HOUR = 60 * MINUTE;

const pad = (n: number) => String(n).padStart(2, '0');

/** The local date as "YYYY-MM-DD". */
export const dateText = (d: Date) => `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;

/** The local time as "HH:MM", as time inputs have it. */
export const timeText = (d: Date) => `${pad(d.getHours())}:${pad(d.getMinutes())}`;

/** The time as RFC 3339 with the local offset, as the server wants it. */
export function toRfc3339(d: Date): string {
  const offset = -d.getTimezoneOffset();
  const size = Math.abs(offset);
  return `${dateText(d)}T${timeText(d)}:${pad(d.getSeconds())}${offset < 0 ? '-' : '+'}${pad(Math.floor(size / 60))}:${pad(size % 60)}`;
}

/** The local time `time` ("HH:MM") on `date` ("YYYY-MM-DD"), or `days` later. */
export function localDate(date: string, time = '00:00', days = 0): Date {
  const [year, month, day] = date.split('-').map(Number);
  const [hours, minutes] = time.split(':').map(Number);
  return new Date(year, month - 1, day + days, hours, minutes);
}

export function fixedTime(start: Date, end: Date): BlockTime {
  return {
    kind: 'fixed',
    start: toRfc3339(start),
    end: toRfc3339(end),
    timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
  };
}

export const looseTime = (day: Date, part: DayPart = 'any'): BlockTime => ({ kind: 'loose', date: dateText(day), part });

/** The time from a form. An end before the start is on the next day, as for a night's sleep. */
export function timeOnDay(date: string, start: string, end: string): BlockTime {
  return fixedTime(localDate(date, start), localDate(date, end, end < start ? 1 : 0));
}

/** The day a block is on, as "YYYY-MM-DD" in the time zone it was planned in. */
export const dayOf = (time: BlockTime) => (time.kind === 'fixed' ? time.start.slice(0, 10) : time.date);

/** Tells apart the entries of a repeating block, which all have the same id. */
export const entryKey = (block: TimeBlock) => `${block.id} ${dayOf(block.time)}`;

export const weekdays: Weekday[] = ['mon', 'tue', 'wed', 'thu', 'fri', 'sat', 'sun'];

/** The weekday of a "YYYY-MM-DD" date. */
export const weekdayOf = (date: string) => weekdays[(localDate(date).getDay() + 6) % 7];

/** The weekday in the user's language. */
export const weekdayName = (day: Weekday, length: 'long' | 'short') =>
  // 2024-01-01 was a Monday.
  new Date(2024, 0, 1 + weekdays.indexOf(day)).toLocaleDateString(undefined, { weekday: length });

/** Whether an entry is a long one that tasks are planned within, such as "Work" or "Sleep". */
export const isBackdrop = ({ taskId, time }: TimeBlock) =>
  !taskId && time.kind === 'fixed' && Date.parse(time.end) - Date.parse(time.start) >= 4 * HOUR;

/** From when to when an event is. */
export function eventSpan({ allDay, start, end }: CalendarEvent): [Date, Date] {
  if (!allDay) return [new Date(start), new Date(end)];
  return [localDate(start), localDate(end > start ? end : start, '00:00', end > start ? 0 : 1)];
}

/** The title is missing if the calendar shares only when its owner is busy. */
export const eventTitle = (event: CalendarEvent) => event.title || 'Busy';

/** When an event is, in words. */
export function eventWords(event: CalendarEvent): string {
  const [start, end] = eventSpan(event);
  const day = { weekday: 'short', month: 'short', day: 'numeric' } as const;
  if (event.allDay) {
    // The last day is the one before the end.
    const last = new Date(end.getFullYear(), end.getMonth(), end.getDate() - 1);
    return `${new Intl.DateTimeFormat(undefined, day).formatRange(start, last)}, all day`;
  }
  return new Intl.DateTimeFormat(undefined, { ...day, hour: 'numeric', minute: '2-digit' }).formatRange(start, end);
}

/** Whether an event is worth more hours on the screen. As with `isBackdrop`, long ones aren't. */
export const stretchesHours = (event: CalendarEvent) =>
  !event.allDay && Date.parse(event.end) - Date.parse(event.start) < 4 * HOUR;

export const dayPartNames: Record<DayPart, string> = {
  any: 'Any time',
  morning: 'Morning',
  afternoon: 'Afternoon',
  evening: 'Evening',
};

export const dayPartOrder: DayPart[] = ['morning', 'afternoon', 'evening', 'any'];

/**
 * How many hours are set aside for tasks on the day that starts at `day`. Time that two tasks share
 * counts once. Entries that aren't tasks and loose plans don't count.
 */
export function plannedHours(blocks: TimeBlock[], day: Date): number {
  const from = day.getTime();
  const to = new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1).getTime();
  const spans = blocks
    .flatMap(({ taskId, time }) => (taskId && time.kind === 'fixed' ? [[Date.parse(time.start), Date.parse(time.end)]] : []))
    .map(([start, end]) => [Math.max(start, from), Math.min(end, to)])
    .sort((a, b) => a[0] - b[0]);
  let total = 0;
  let countedUntil = from;
  for (const [start, end] of spans) {
    total += Math.max(0, end - Math.max(start, countedUntil));
    countedUntil = Math.max(countedUntil, end);
  }
  return total / HOUR;
}

/** Hours for people, such as "1.5 h". */
export const hoursText = (hours: number) => `${Number(hours.toFixed(1))} h`;
