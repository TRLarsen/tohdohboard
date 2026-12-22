'use client';

import React, { useState } from 'react';
import type { OpenSprint, SprintDecision } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { addDays, nextSprintStart } from '@/lib/planning';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';
import { Field, inputClass, Modal, primaryButtonClass } from './Modal';

const DECISIONS: { value: SprintDecision; label: string }[] = [
  { value: 'carryOver', label: 'Carry over' },
  { value: 'backlog', label: 'Back to board' },
  { value: 'drop', label: 'Drop' },
];

/** Ends the sprint, after a decision about each unfinished task. */
export const SprintReviewModal: React.FC<{ sprint: OpenSprint; onClose: () => void }> = ({ sprint, onClose }) => {
  const { planning, endSprint } = usePlanning();
  const { tasks } = useStore();
  const [decisions, setDecisions] = useState<Record<string, SprintDecision>>({});
  const [review, setReview] = useState('');
  const [startNext, setStartNext] = useState(true);
  const [startDate, setStartDate] = useState(() => nextSprintStart(sprint, localToday()));
  const [focus, setFocus] = useState('');
  const [sending, setSending] = useState(false);

  const undecided = sprint.unfinished.filter(id => !decisions[id]).length;
  const carriesOver = sprint.unfinished.some(id => decisions[id] === 'carryOver');
  const days = planning?.settings.sprintDays ?? 14;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSending(true);
    const ended = await endSprint(sprint.id, { decisions, review, ...(startNext && { next: { startDate, focus } }) });
    setSending(false);
    if (ended) onClose();
  };

  return (
    <Modal title="End the sprint" onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-5">
        <p className="text-sm text-neutral-300">
          {sprint.doneCount} of {sprint.doneCount + sprint.unfinished.length} tasks done.
          {sprint.unfinished.length > 0 && ' Decide what happens to the rest:'}
        </p>
        {sprint.unfinished.length > 0 && (
          <ul className="divide-y divide-neutral-800 border-y border-neutral-800">
            {sprint.unfinished.map(id => {
              const title = tasks.find(t => t.id === id)?.title ?? id;
              const carried = sprint.carried[id];
              return (
                <li key={id} className="py-3">
                  <fieldset>
                    <legend className="mb-2 text-sm font-medium text-neutral-200">
                      {title}
                      {!!carried && <span className="ml-2 text-xs font-normal text-amber-400">Already carried over {carried === 1 ? 'once' : `${carried} times`}</span>}
                    </legend>
                    <div className="flex flex-wrap gap-2">
                      {DECISIONS.map(({ value, label }) => (
                        <label key={value} className="px-3 py-1.5 text-sm text-neutral-300 border border-neutral-700 rounded-lg cursor-pointer hover:bg-neutral-800 has-checked:bg-blue-600/20 has-checked:border-blue-500 has-checked:text-blue-200 has-focus-visible:outline-2 has-focus-visible:outline-blue-500">
                          <input type="radio" name={`decision-${id}`} checked={decisions[id] === value} onChange={() => setDecisions({ ...decisions, [id]: value })} className="sr-only" />
                          {label}
                        </label>
                      ))}
                    </div>
                  </fieldset>
                </li>
              );
            })}
          </ul>
        )}
        <p className="text-xs text-neutral-500">Dropped tasks move to the archive, where you can restore them.</p>
        <Field label="What went well, and what would you change?">
          <textarea value={review} onChange={e => setReview(e.target.value)} className={`${inputClass} h-20 resize-none`} placeholder="Optional" />
        </Field>
        <label className="flex items-center gap-2 text-sm text-neutral-300">
          <input type="checkbox" checked={startNext} onChange={e => setStartNext(e.target.checked)} className="h-4 w-4 accent-blue-600" />
          Start the next sprint
        </label>
        {startNext && (
          <div className="grid grid-cols-2 gap-4">
            <Field label="First day" hint={startDate && `${days} days, until ${formatDueDate(addDays(startDate, days - 1))}`}>
              <input type="date" value={startDate} onChange={e => setStartDate(e.target.value)} required className={inputClass} />
            </Field>
            <Field label="Focus">
              <input type="text" value={focus} onChange={e => setFocus(e.target.value)} className={inputClass} placeholder="Optional" />
            </Field>
          </div>
        )}
        {!startNext && carriesOver && <p className="text-sm text-amber-500">Tasks can only be carried over into a next sprint.</p>}
        <div className="flex items-center justify-end gap-3">
          {undecided > 0 && <span className="text-xs text-neutral-500">{undecided} left to decide</span>}
          <button type="submit" disabled={sending || undecided > 0 || (!startNext && carriesOver)} className={primaryButtonClass}>End sprint</button>
        </div>
      </form>
    </Modal>
  );
};
