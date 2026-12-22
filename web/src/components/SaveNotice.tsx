'use client';

import React from 'react';
import { X } from 'lucide-react';
import { useStore } from '@/store/useStore';

/** Tells the user that a change was not saved. Stays until dismissed, so it can't be missed. */
export const SaveNotice: React.FC = () => {
  const { saveNotice, dismissSaveNotice } = useStore();
  if (!saveNotice) return null;

  return (
    <div
      role="alert"
      className="fixed inset-x-4 bottom-4 z-[60] mx-auto flex max-w-xl items-start gap-3 rounded-lg border border-amber-600 bg-neutral-900 p-4 text-sm text-amber-200 shadow-xl"
    >
      <p className="flex-1">{saveNotice}</p>
      <button onClick={dismissSaveNotice} aria-label="Dismiss" className="p-1 text-amber-400 hover:text-amber-100">
        <X size={16} />
      </button>
    </div>
  );
};
