'use client';

import React, { useState } from 'react';
import type { Task, WorkSession } from '@/types';
import { dateText, timeText, toRfc3339 } from '@/lib/calendar';
import { countedMinutes, durationText, isSplit } from '@/lib/timeline';
import { useCalendar } from '@/store/useCalendar';
import { Field, inputClass, Modal, primaryButtonClass, secondaryButtonClass } from './Modal';

interface WorkModalProps {
  /** The worked time to correct. Without it, new time is added. */
  session?: WorkSession;
  /** The title of its task. */
  title?: string;
  /** When new worked time is suggested to be. */
  suggested?: { start: Date; end: Date };
  /** The task that new worked time is for, if it is already chosen. */
  taskId?: string;
  /** The tasks to choose from, finished ones included. */
  tasks: Task[];
  now: Date;
  onClose: () => void;
}

/** A local time as `datetime-local` inputs have it. */
const inputText = (d: Date) => `${dateText(d)}T${timeText(d)}`;

export const WorkModal: React.FC<WorkModalProps> = ({ session, title, suggested, taskId = '', tasks, now, onClose }) => {
  const { addWork, changeWork, removeWork } = useCalendar();
  const [initial] = useState(() => {
    if (session) return { start: inputText(new Date(session.start)), end: session.end ? inputText(new Date(session.end)) : '' };
    const end = suggested && suggested.start < now && suggested.end < now ? suggested.end : now;
    const start = suggested && suggested.start < end ? suggested.start : new Date(end.getTime() - 60 * 60 * 1000);
    return { start: inputText(start), end: inputText(end) };
  });
  const [chosenTask, setChosenTask] = useState(taskId);
  const [start, setStart] = useState(initial.start);
  const [end, setEnd] = useState(initial.end);
  const goesOn = !!session && !session.end;

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    const time = (text: string) => toRfc3339(new Date(text));
    if (session) {
      // The inputs leave out the seconds, so send only what was changed.
      const changes = { ...(start !== initial.start && { start: time(start) }), ...(end !== initial.end && { end: time(end) }) };
      if (Object.keys(changes).length > 0) changeWork(session.id, changes);
    } else {
      addWork({ taskId: chosenTask, start: time(start), end: time(end) });
    }
    onClose();
  };

  return (
    <Modal title={session ? `Worked on: ${title}` : 'Add worked time'} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        {!session && (
          <Field label="Task">
            <select value={chosenTask} onChange={e => setChosenTask(e.target.value)} required className={inputClass}>
              <option value="">Choose a task</option>
              {tasks.map(t => <option key={t.id} value={t.id}>{t.title}</option>)}
            </select>
          </Field>
        )}
        <div className="grid gap-3 sm:grid-cols-2">
          <Field label="Start">
            <input type="datetime-local" value={start} max={inputText(now)} onChange={e => setStart(e.target.value)} required className={inputClass} />
          </Field>
          <Field label="End" hint={goesOn ? 'Still going on. Set an end to stop it.' : undefined}>
            <input type="datetime-local" value={end} min={start} max={inputText(now)} onChange={e => setEnd(e.target.value)} required={!goesOn} className={inputClass} />
          </Field>
        </div>
        {session && isSplit(session) && (
          <p className="text-sm text-neutral-400">
            {durationText(countedMinutes(session))} of this counts. Time shared with other tasks is split evenly, and a short task in between pauses this one.
          </p>
        )}
        <div className="flex flex-wrap items-center gap-2">
          {session && (
            <button type="button" onClick={() => { removeWork(session.id); onClose(); }} className={secondaryButtonClass}>
              Remove worked time
            </button>
          )}
          <button type="submit" disabled={!!end && end <= start} className={`${primaryButtonClass} ml-auto`}>
            {session ? 'Save' : 'Add'}
          </button>
        </div>
      </form>
    </Modal>
  );
};
