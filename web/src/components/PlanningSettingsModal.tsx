'use client';

import React, { useState } from 'react';
import type { PlanningSettings } from '@/types';
import { planningApi } from '@/lib/storage/planningApi';
import { usePlanning } from '@/store/usePlanning';
import { Field, inputClass, Modal, primaryButtonClass } from './Modal';

export const PlanningSettingsModal: React.FC<{ settings: PlanningSettings; onClose: () => void }> = ({ settings, onClose }) => {
  const { change } = usePlanning();
  const [goalCap, setGoalCap] = useState(String(settings.goalCap));
  const [sprintDays, setSprintDays] = useState(String(settings.sprintDays));

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const changes = { goalCap: Number(goalCap), sprintDays: Number(sprintDays) };
    if (await change(() => planningApi.changeSettings(changes))) onClose();
  };

  return (
    <Modal title="Goal and sprint settings" onClose={onClose}>
      <form onSubmit={handleSubmit} className="space-y-4">
        <Field label="Active goals at once" hint="You get a reminder above this number, but can still add more. Visions and smaller goals don't count.">
          <input type="number" min={1} max={99} value={goalCap} onChange={e => setGoalCap(e.target.value)} required className={inputClass} />
        </Field>
        <Field label="Sprint length in days" hint="Applies from the next sprint.">
          <input type="number" min={1} max={90} value={sprintDays} onChange={e => setSprintDays(e.target.value)} required className={inputClass} />
        </Field>
        <div className="flex justify-end">
          <button type="submit" className={primaryButtonClass}>Save</button>
        </div>
      </form>
    </Modal>
  );
};
