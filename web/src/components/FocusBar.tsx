'use client';

import React from 'react';
import { Target } from 'lucide-react';
import { listOf, reasonsText } from '@/lib/focus';
import { useFocus } from '@/store/useFocus';
import { useStore } from '@/store/useStore';

/** What is planned for now, with the switch that focuses its swimlanes. Nothing if nothing is planned. */
export const FocusBar: React.FC = () => {
  const { focus, isOn, setIsOn } = useFocus();
  const { contexts } = useStore();
  const names = contexts.filter(c => focus.contextIds.includes(c.id)).map(c => c.name);
  const reasons = names.length > 0 && `Now: ${reasonsText(focus.reasons)}`;

  // The first part is always there, because only then screen readers announce its changes.
  return (
    <>
      <p role="status" className="sr-only">{reasons}</p>
      {reasons && (
        <section aria-label="Planned for now" className="flex flex-wrap items-center gap-x-4 gap-y-1 mb-6 px-3 py-2 bg-blue-950/40 border border-blue-900 rounded-lg text-sm">
          <Target size={18} className="shrink-0 text-blue-400" />
          <p className="flex-1 basis-56 min-w-0 break-words text-neutral-200">{reasons}</p>
          <label className="flex items-center gap-2 py-1 text-neutral-300">
            <input type="checkbox" checked={isOn} onChange={e => setIsOn(e.target.checked)} className="h-4 w-4 shrink-0 accent-blue-600" />
            Focus on {listOf(names)}
          </label>
        </section>
      )}
    </>
  );
};
