'use client';

import React from 'react';
import { X } from 'lucide-react';

export const inputClass =
  'w-full min-w-0 bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors';
export const primaryButtonClass =
  'px-4 py-2 bg-blue-600 hover:bg-blue-500 disabled:opacity-40 disabled:pointer-events-none text-white text-sm font-medium rounded-lg transition-colors';
export const secondaryButtonClass =
  'px-3 py-2 bg-neutral-800 hover:bg-neutral-700 disabled:opacity-40 disabled:pointer-events-none border border-neutral-700 text-neutral-200 text-sm font-medium rounded-lg transition-colors';

/** A dialog that scrolls when it doesn't fit on the screen. */
export const Modal: React.FC<{ title: string; onClose: () => void; children: React.ReactNode }> = ({ title, onClose, children }) => (
  <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm">
    <div
      role="dialog"
      aria-modal="true"
      aria-label={title}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onClose();
      }}
      className="w-full max-w-lg max-h-full flex flex-col bg-neutral-900 border border-neutral-800 rounded-xl shadow-2xl overflow-hidden"
    >
      <div className="flex items-center justify-between gap-3 p-4 border-b border-neutral-800">
        <h2 className="text-lg font-semibold text-neutral-100 min-w-0 break-words">{title}</h2>
        <button type="button" onClick={onClose} aria-label="Close" className="text-neutral-500 hover:text-neutral-300">
          <X size={20} />
        </button>
      </div>
      <div className="overflow-y-auto p-4 space-y-5">{children}</div>
    </div>
  </div>
);

/** A labelled form control. */
export const Field: React.FC<{ label: string; hint?: string; children: React.ReactNode }> = ({ label, hint, children }) => (
  <label className="block min-w-0">
    <span className="block text-xs font-medium text-neutral-500 uppercase mb-1">{label}</span>
    {children}
    {hint && <span className="block mt-1 text-xs text-neutral-500">{hint}</span>}
  </label>
);
