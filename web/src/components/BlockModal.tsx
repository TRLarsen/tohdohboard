'use client';

import React, { useState } from 'react';
import type { BlockTime, DayPart, RepeatScope, Task, TimeBlock, Weekday } from '@/types';
import { dateText, dayOf, dayPartNames, dayPartOrder, looseTime, localDate, timeOnDay, timeText, weekdayName, weekdayOf, weekdays } from '@/lib/calendar';
import { useCalendar } from '@/store/useCalendar';
import { useStore } from '@/store/useStore';
import { Choices } from './Choices';
import { Field, inputClass, Modal, primaryButtonClass, secondaryButtonClass } from './Modal';

interface BlockModalProps {
  /** The block to change. Without it, a new one is created. */
  block?: TimeBlock;
  /** When a new block is suggested to be. */
  suggested?: BlockTime;
  /** The task a new block is for, if it is already chosen. */
  taskId?: string;
  /** The tasks to choose from. */
  tasks: Task[];
  /** The task of `block`, unless it is gone. */
  task?: Task;
  /** Switches to adding worked time. Only for a new block. */
  onAddWork?: (taskId: string) => void;
  onOpenTask: (task: Task) => void;
  onClose: () => void;
}

const HOUR = 60 * 60 * 1000;

/** How often an entry repeats. A number means every so many weeks. */
type Rhythm = 'never' | 'month' | number;

const toRhythm = (value: string): Rhythm => (value === 'never' || value === 'month' ? value : Number(value));

function rhythmHint(rhythm: Rhythm, monthDay: number): string | undefined {
  if (rhythm === 'month') return `On day ${monthDay}${monthDay > 28 ? ', or on the last day of shorter months' : ''}`;
  if (typeof rhythm === 'number' && rhythm > 1) return 'Counted from the week of the date above';
}

/** The next full hour, for one hour. */
function soon(): { start: Date; end: Date } {
  const start = new Date();
  start.setHours(start.getHours() + 1, 0, 0, 0);
  return { start, end: new Date(start.getTime() + HOUR) };
}

export const BlockModal: React.FC<BlockModalProps> = ({ block, suggested, taskId = '', tasks, task, onAddWork, onOpenTask, onClose }) => {
  const { add, change, remove } = useCalendar();
  const { contexts } = useStore();
  const [initial] = useState(() => {
    const time = block?.time ?? suggested;
    const { start, end } = time?.kind === 'fixed' ? { start: new Date(time.start), end: new Date(time.end) } : soon();
    return {
      kind: time?.kind ?? 'fixed',
      date: time?.kind === 'loose' ? time.date : dateText(start),
      start: timeText(start),
      end: timeText(end),
      part: time?.kind === 'loose' ? time.part : ('any' as DayPart),
    };
  });
  const [chosenTask, setChosenTask] = useState(taskId);
  const [title, setTitle] = useState(block?.title ?? '');
  const [note, setNote] = useState(block?.note ?? '');
  // Null until the user changes them, so that only then they are sent.
  const [chosenLanes, setChosenLanes] = useState<string[] | null>(null);
  const laneIds = chosenLanes ?? block?.contextIds ?? [];
  const [kind, setKind] = useState(initial.kind);
  const [date, setDate] = useState(initial.date);
  const [start, setStart] = useState(initial.start);
  const [end, setEnd] = useState(initial.end);
  const [part, setPart] = useState(initial.part);

  const stored = block?.repeat;
  const storedRhythm: Rhythm = stored ? (stored.monthDay ? 'month' : (stored.weeks ?? 1)) : 'never';
  const [rhythm, setRhythm] = useState(storedRhythm);
  // Null until the user changes them.
  const [chosenDays, setChosenDays] = useState<Weekday[] | null>(null);
  const [until, setUntil] = useState(block?.repeat?.until ?? '');
  const [scope, setScope] = useState<RepeatScope>('one');

  const dateDays = date ? [weekdayOf(date)] : [];
  // As on the server, another date moves the entries of that day of the week.
  const storedDays = stored && stored.days.length < 7 ? stored.days.flatMap(d => (d === weekdayOf(initial.date) ? dateDays : d)) : stored?.days;
  const days = chosenDays ?? (storedDays?.length ? storedDays : dateDays);
  const onWeekdays = typeof rhythm === 'number';
  // An entry on the last day of a short month may be one for the 31st.
  const monthDay = (block && date === initial.date && date === dayOf(block.time) && stored?.monthDay) || (date ? localDate(date).getDate() : 1);
  const canSetRepeat = !block?.repeat || scope === 'later';
  const taskToOpen = block ? task : tasks.find(t => t.id === chosenTask);
  const isForTask = !!(block ? block.taskId : chosenTask);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const time = kind === 'fixed' ? timeOnDay(date, start, end) : looseTime(localDate(date), part);
    // Left out if it stays the same. The server then adapts it to a new date.
    const isChanged = rhythm !== storedRhythm || chosenDays !== null || until !== (stored?.until ?? '');
    const repeat = canSetRepeat && isChanged
      ? {
        repeat: {
          days: onWeekdays ? days : [],
          ...(onWeekdays && rhythm > 1 && { weeks: rhythm }),
          ...(rhythm === 'month' && { monthDay }),
          ...(until && { until }),
        },
      }
      : {};
    const lanes = chosenLanes ? { contextIds: chosenLanes } : {};
    if (block) {
      change(block, { time, ...repeat, ...(isForTask ? { note } : { title, ...lanes }) }, scope);
    } else {
      add({ ...(isForTask ? { taskId: chosenTask, note } : { title, ...lanes }), time, ...repeat });
    }
    onClose();
  };

  return (
    <Modal title={block ? (task?.title ?? block.title) : 'Plan time'} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        {block?.repeat && <ScopeChoice scope={scope} onChange={setScope} />}
        {!block && (
          <Field label="For">
            <select value={chosenTask} onChange={e => setChosenTask(e.target.value)} className={inputClass}>
              <option value="">Something that isn&apos;t a task</option>
              {tasks.map(t => <option key={t.id} value={t.id}>{t.title}</option>)}
            </select>
          </Field>
        )}
        {isForTask && (
          <Field label="What to do (optional)">
            <input value={note} onChange={e => setNote(e.target.value)} placeholder="Such as: write the introduction" className={inputClass} />
          </Field>
        )}
        {!isForTask && (
          <Field label="Title">
            <input value={title} onChange={e => setTitle(e.target.value)} required autoFocus className={inputClass} />
          </Field>
        )}

        <fieldset className="flex flex-wrap gap-x-5 gap-y-2 text-sm text-neutral-300">
          <legend className="sr-only">Kind of time</legend>
          {([['fixed', 'At a set time'], ['loose', 'Some time that day']] as const).map(([value, name]) => (
            <label key={value} className="flex items-center gap-2 py-1">
              <input type="radio" name="kind" checked={kind === value} onChange={() => setKind(value)} className="h-4 w-4 accent-blue-600" />
              {name}
            </label>
          ))}
        </fieldset>

        <div className="grid gap-3 sm:grid-cols-3">
          <Field label="Date">
            <input type="date" value={date} onChange={e => setDate(e.target.value)} required className={inputClass} />
          </Field>
          {kind === 'fixed' ? (
            <>
              <Field label="Start">
                <input type="time" value={start} onChange={e => setStart(e.target.value)} required className={inputClass} />
              </Field>
              <Field label="End" hint={end < start ? 'On the next day' : undefined}>
                <input type="time" value={end} onChange={e => setEnd(e.target.value)} required className={inputClass} />
              </Field>
            </>
          ) : (
            <Field label="When">
              <select value={part} onChange={e => setPart(e.target.value as DayPart)} className={inputClass}>
                {dayPartOrder.map(p => <option key={p} value={p}>{dayPartNames[p]}</option>)}
              </select>
            </Field>
          )}
        </div>

        {!isForTask && kind === 'fixed' && contexts.length > 0 && (
          <div>
            <p className="mb-1 text-xs font-medium text-neutral-500 uppercase">Swimlanes to focus (optional)</p>
            <Choices label="Swimlanes to focus" options={contexts} chosen={laneIds} onChange={setChosenLanes} />
            <p className="mt-1 text-xs text-neutral-500">While this entry runs, the board folds the other swimlanes.</p>
          </div>
        )}

        {canSetRepeat && (
          <div className="space-y-3">
            <Field label="Repeat" hint={rhythmHint(rhythm, monthDay)}>
              <select value={rhythm} onChange={e => setRhythm(toRhythm(e.target.value))} className={inputClass}>
                <option value="never">Never</option>
                <option value={1}>Every week</option>
                {/* Another number can only have been set through the API. */}
                {[...new Set([2, stored?.weeks ?? 2])].map(weeks => <option key={weeks} value={weeks}>Every {weeks} weeks</option>)}
                <option value="month">Every month</option>
              </select>
            </Field>
            {rhythm !== 'never' && (
              <>
                {onWeekdays && (
                  <Choices
                    label="Days to repeat on"
                    options={weekdays.map(day => ({ id: day, name: weekdayName(day, 'short'), fullName: weekdayName(day, 'long') }))}
                    chosen={days}
                    onChange={setChosenDays}
                  />
                )}
                <Field label="Last day (optional)">
                  <input type="date" value={until} min={date} onChange={e => setUntil(e.target.value)} className={inputClass} />
                </Field>
              </>
            )}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-2">
          {block && (
            <button type="button" onClick={() => { remove(block, scope); onClose(); }} className={secondaryButtonClass}>
              Remove from calendar
            </button>
          )}
          {!block && onAddWork && (
            <button type="button" onClick={() => onAddWork(chosenTask)} className={secondaryButtonClass}>
              Add worked time instead
            </button>
          )}
          {taskToOpen && (
            <button type="button" onClick={() => { onClose(); onOpenTask(taskToOpen); }} className={secondaryButtonClass}>
              Edit task and dates
            </button>
          )}
          <button type="submit" disabled={(kind === 'fixed' && start === end) || (canSetRepeat && onWeekdays && days.length === 0)} className={`${primaryButtonClass} ml-auto`}>
            {block ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    </Modal>
  );
};

/** Asks which entries of a repeating block a change is for. */
const ScopeChoice: React.FC<{ scope: RepeatScope; onChange: (scope: RepeatScope) => void }> = ({ scope, onChange }) => (
  <fieldset className="flex flex-wrap gap-x-5 gap-y-2 text-sm text-neutral-300">
    <legend className="mb-1 text-xs font-medium text-neutral-500 uppercase">This entry repeats. Change</legend>
    {([['one', 'Only this one'], ['later', 'This and later ones']] as const).map(([value, name]) => (
      <label key={value} className="flex items-center gap-2 py-1">
        <input type="radio" name="scope" checked={scope === value} onChange={() => onChange(value)} className="h-4 w-4 accent-blue-600" />
        {name}
      </label>
    ))}
  </fieldset>
);
