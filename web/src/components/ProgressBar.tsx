'use client';

import React from 'react';

export const ProgressBar: React.FC<{ percent: number; label: string }> = ({ percent, label }) => (
  <div
    role="progressbar"
    aria-label={label}
    aria-valuenow={Math.round(percent)}
    aria-valuemin={0}
    aria-valuemax={100}
    className="h-1.5 rounded-full bg-neutral-800 overflow-hidden"
  >
    <div className="h-full rounded-full bg-emerald-500 transition-[width]" style={{ width: `${percent}%` }} />
  </div>
);
