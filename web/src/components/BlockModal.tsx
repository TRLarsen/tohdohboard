'use client';

import React, { useState } from 'react';
import type { BlockTime, DayPart, Task, TimeBlock } from '@/types';
import { dateText, dayPartNames, dayPartOrder, looseTime, localDate, timeOnDay, timeText } from '@/lib/calendar';
import { useCalendar } from '@/store/useCalendar';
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

export const BlockModal: React.FC<BlockModalProps> = ({ block, suggested, taskId = '', tasks, task, onOpenTask, onClose }) => {
  const { add, change, remove } = useCalendar();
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
  const [kind, setKind] = useState(initial.kind);
  const [date, setDate] = useState(initial.date);
  const [start, setStart] = useState(initial.start);
  const [end, setEnd] = useState(initial.end);
  const [part, setPart] = useState(initial.part);

  const isForTask = !!(block ? block.taskId : chosenTask);

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const time = kind === 'fixed' ? timeOnDay(date, start, end) : looseTime(localDate(date), part);
    if (block) {
      change(block.id, { time, ...(!isForTask && { title }) });
    } else {
      add(isForTask ? { taskId: chosenTask, time } : { title, time });
    }
    onClose();
  };

  return (
    <Modal title={block ? (task?.title ?? block.title) : 'Plan time'} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        {!block && (
          <Field label="For">
            <select value={chosenTask} onChange={e => setChosenTask(e.target.value)} className={inputClass}>
              <option value="">Something that isn&apos;t a task</option>
              {tasks.map(t => <option key={t.id} value={t.id}>{t.title}</option>)}
            </select>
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

        <div className="flex flex-wrap items-center gap-2">
          {block && (
            <button type="button" onClick={() => { remove(block.id); onClose(); }} className={secondaryButtonClass}>
              Remove from calendar
            </button>
          )}
          {task && (
            <button type="button" onClick={() => { onClose(); onOpenTask(task); }} className={secondaryButtonClass}>
              Open task
            </button>
          )}
          <button type="submit" disabled={kind === 'fixed' && start === end} className={`${primaryButtonClass} ml-auto`}>
            {block ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    </Modal>
  );
};
