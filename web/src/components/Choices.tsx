'use client';

import React from 'react';

/** Buttons of which any number can be on. */
export function Choices<Id extends string>({ label, options, chosen, onChange }: {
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
