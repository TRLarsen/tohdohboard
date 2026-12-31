'use client';

import React from 'react';
import type { TaskRepeat, Weekday } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { weekdayName, weekdayOf, weekdays } from '@/lib/calendar';
import { Choices } from './Choices';
import { Field, inputClass } from './Modal';

/** What the user chose about repeating a task. */
export interface RepeatChoice {
  on: boolean;
  /** Null until chosen; then it is the day of the week on which the task starts, or Monday. */
  days: Weekday[] | null;
  until: string;
  /** Whether later cards get the dates that the user just gave this one. */
  movesDates: boolean;
}

export const choiceOf = (stored?: TaskRepeat): RepeatChoice => ({
  on: !!stored,
  days: stored?.repeat.days ?? null,
  until: stored?.repeat.until ?? '',
  movesDates: false,
});

export const chosenDays = ({ days }: RepeatChoice, startDate: string): Weekday[] =>
  days ?? [startDate ? weekdayOf(startDate) : 'mon'];

interface RepeatFieldsProps {
  stored?: TaskRepeat;
  choice: RepeatChoice;
  startDate: string;
  /** Whether the user has changed the dates of the task. */
  hasNewDates: boolean;
  onChange: (choice: RepeatChoice) => void;
}

const checkboxClass = 'h-4 w-4 shrink-0 accent-blue-600';

/** Whether and when a task comes back as a new card. */
export const RepeatFields: React.FC<RepeatFieldsProps> = ({ stored, choice, startDate, hasNewDates, onChange }) => {
  const days = chosenDays(choice, startDate);
  const change = (changes: Partial<RepeatChoice>) => onChange({ ...choice, ...changes });
  return (
    <div className="space-y-3 text-sm text-neutral-300">
      <label className="flex items-center gap-2">
        <input type="checkbox" checked={choice.on} onChange={e => change({ on: e.target.checked })} className={checkboxClass} />
        Add a new card every week
      </label>
      {choice.on && (
        <>
          <Choices
            label="Days on which a new card comes"
            options={weekdays.map(day => ({ id: day, name: weekdayName(day, 'short'), fullName: weekdayName(day, 'long') }))}
            chosen={days}
            onChange={chosen => change({ days: chosen })}
          />
          {days.length === 0 && <p className="text-amber-500">Choose at least one day.</p>}
          <Field label="No new cards after (optional)">
            <input type="date" value={choice.until} onChange={e => change({ until: e.target.value })} className={inputClass} />
          </Field>
          {stored && hasNewDates && (
            <label className="flex items-center gap-2">
              <input type="checkbox" checked={choice.movesDates} onChange={e => change({ movesDates: e.target.checked })} className={checkboxClass} />
              Move the dates of later cards too
            </label>
          )}
          <p className="text-neutral-500">
            {stored && nextCard(stored)} A new card only comes once this one is done, with its dates moved along.
            {stored && ' If you delete this card, the next one still comes.'}
          </p>
        </>
      )}
    </div>
  );
};

function nextCard({ nextDate, nextDueDate }: TaskRepeat): string {
  if (nextDate <= localToday()) return 'The next card is waiting.';
  return `Next card: ${formatDueDate(nextDate)}${nextDueDate ? `, due ${formatDueDate(nextDueDate)}` : ''}.`;
}
