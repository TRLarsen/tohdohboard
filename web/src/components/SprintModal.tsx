'use client';

import React, { useState } from 'react';
import type { Sprint } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { addDays } from '@/lib/planning';
import { planningApi } from '@/lib/storage/planningApi';
import { usePlanning } from '@/store/usePlanning';
import { Field, inputClass, Modal, primaryButtonClass } from './Modal';

/** Starts a sprint, or edits the open one. */
export const SprintModal: React.FC<{ sprint?: Sprint; onClose: () => void }> = ({ sprint, onClose }) => {
  const { planning, change } = usePlanning();
  const [startDate, setStartDate] = useState(() => sprint?.startDate ?? localToday());
  const [endDate, setEndDate] = useState(sprint?.endDate ?? '');
  const [focus, setFocus] = useState(sprint?.focus ?? '');
  const days = planning?.settings.sprintDays ?? 14;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const send = sprint
      ? () => planningApi.changeSprint(sprint.id, { startDate, endDate, focus })
      : () => planningApi.startSprint({ startDate, focus });
    if (await change(send)) onClose();
  };

  return (
    <Modal title={sprint ? 'Edit sprint' : 'Start a sprint'} onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label="Focus" hint="Optional: what these weeks are mainly about.">
          <input autoFocus type="text" value={focus} onChange={e => setFocus(e.target.value)} className={inputClass} />
        </Field>
        <div className="grid grid-cols-2 gap-4">
          <Field label="First day" hint={!sprint && startDate ? `${days} days, until ${formatDueDate(addDays(startDate, days - 1))}` : undefined}>
            <input type="date" value={startDate} onChange={e => setStartDate(e.target.value)} required className={inputClass} />
          </Field>
          {sprint && (
            <Field label="Last day">
              <input type="date" value={endDate} min={startDate} onChange={e => setEndDate(e.target.value)} required className={inputClass} />
            </Field>
          )}
        </div>
        {!sprint && <p className="text-sm text-neutral-400">Then add tasks with the round arrow on each card.</p>}
        <div className="flex justify-end">
          <button type="submit" className={primaryButtonClass}>{sprint ? 'Save' : 'Start sprint'}</button>
        </div>
      </form>
    </Modal>
  );
};
