'use client';

import React, { useState } from 'react';
import type { BlockTime, DayPart, RepeatScope, Task, TimeBlock, Weekday } from '@/types';
import { dateText, dayPartNames, dayPartOrder, looseTime, localDate, timeOnDay, timeText, weekdayName, weekdayOf, weekdays } from '@/lib/calendar';
import { useCalendar } from '@/store/useCalendar';
import { useStore } from '@/store/useStore';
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

  const [repeats, setRepeats] = useState(!!block?.repeat);
  // Null while it only repeats on the day of the week of `date`.
  const [chosenDays, setChosenDays] = useState<Weekday[] | null>(block?.repeat?.days ?? null);
  const [until, setUntil] = useState(block?.repeat?.until ?? '');
  const [scope, setScope] = useState<RepeatScope>('one');

  const days = chosenDays ?? (date ? [weekdayOf(date)] : []);
  const canSetRepeat = !block?.repeat || scope === 'later';
  const taskToOpen = block ? task : tasks.find(t => t.id === chosenTask);
  const isForTask = !!(block ? block.taskId : chosenTask);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const time = kind === 'fixed' ? timeOnDay(date, start, end) : looseTime(localDate(date), part);
    const repeat = canSetRepeat && (repeats || block?.repeat)
      ? { repeat: { days: repeats ? days : [], ...(until && { until }) } }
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
            <label className="flex items-center gap-2 text-sm text-neutral-300">
              <input type="checkbox" checked={repeats} onChange={e => setRepeats(e.target.checked)} className="h-4 w-4 accent-blue-600" />
              Repeat every week
            </label>
            {repeats && (
              <>
                <Choices
                  label="Days to repeat on"
                  options={weekdays.map(day => ({ id: day, name: weekdayName(day, 'short'), fullName: weekdayName(day, 'long') }))}
                  chosen={days}
                  onChange={setChosenDays}
                />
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
          <button type="submit" disabled={(kind === 'fixed' && start === end) || (canSetRepeat && repeats && days.length === 0)} className={`${primaryButtonClass} ml-auto`}>
            {block ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    </Modal>
  );
};

/** Buttons of which any number can be on. */
function Choices<Id extends string>({ label, options, chosen, onChange }: {
  label: string;
  options: { id: Id; name: string; fullName?: string }[];
  chosen: Id[];
  onChange: (chosen: Id[]) => void;
}) {
  return (
    <div role="group" aria-label={label} className="flex flex-wrap gap-1.5">
      {options.map(({ id, name, fullName }) => {
        const on = chosen.includes(id);
        return (
          <button
            key={id}
            type="button"
            aria-pressed={on}
            aria-label={fullName}
            onClick={() => onChange(on ? chosen.filter(c => c !== id) : [...chosen, id])}
            className={`max-w-full truncate px-2.5 py-1.5 text-sm rounded-md border transition-colors ${on ? 'bg-blue-600 border-blue-600 text-white' : 'bg-neutral-800 border-neutral-700 text-neutral-400 hover:text-neutral-200'}`}
          >
            {name}
          </button>
        );
      })}
    </div>
  );
}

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
