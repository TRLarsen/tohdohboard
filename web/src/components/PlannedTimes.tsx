'use client';

import React, { useEffect, useState } from 'react';
import type { TimeBlock } from '@/types';
import { dayOf, dayPartNames, entryKey, localDate, toRfc3339 } from '@/lib/calendar';
import { blocksApi } from '@/lib/storage/blocksApi';

const WEEKS = 8;
const MAX_SHOWN = 3;

function words({ time }: TimeBlock): string {
  const day = { weekday: 'short', month: 'short', day: 'numeric' } as const;
  if (time.kind === 'loose') {
    return `${localDate(dayOf(time)).toLocaleDateString(undefined, day)}, ${dayPartNames[time.part].toLowerCase()}`;
  }
  return new Intl.DateTimeFormat(undefined, { ...day, hour: 'numeric', minute: '2-digit' })
    .formatRange(new Date(time.start), new Date(time.end));
}

const startOf = ({ time }: TimeBlock) => (time.kind === 'fixed' ? Date.parse(time.start) : localDate(time.date).getTime());

/** When a task is planned from now on. */
export const PlannedTimes: React.FC<{ taskId: string }> = ({ taskId }) => {
  const [blocks, setBlocks] = useState<TimeBlock[]>([]);

  useEffect(() => {
    let isOpen = true;
    const now = new Date();
    const end = new Date(now.getFullYear(), now.getMonth(), now.getDate() + 7 * WEEKS);
    blocksApi.get(toRfc3339(now), toRfc3339(end))
      .then(all => {
        if (isOpen) setBlocks(all.filter(b => b.taskId === taskId).sort((a, b) => startOf(a) - startOf(b)));
      })
      // The task can be edited without it.
      .catch(error => console.error('Failed to load the planned times', error));
    return () => { isOpen = false; };
  }, [taskId]);

  if (blocks.length === 0) return null;
  return (
    <div className="text-sm text-neutral-300">
      <h3 className="mb-1 text-xs font-medium text-neutral-500 uppercase">Planned time</h3>
      <ul>
        {blocks.slice(0, MAX_SHOWN).map(block => <li key={entryKey(block)}>{words(block)}{block.repeat && ' (repeats)'}</li>)}
      </ul>
      {blocks.length > MAX_SHOWN && <p className="text-neutral-500">and {blocks.length - MAX_SHOWN} more in the next {WEEKS} weeks</p>}
    </div>
  );
};
