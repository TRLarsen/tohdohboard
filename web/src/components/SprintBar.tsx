'use client';

import React from 'react';
import { IterationCw } from 'lucide-react';
import { formatDueDate, localToday } from '@/lib/board';
import { sprintTiming } from '@/lib/planning';
import { usePlanning } from '@/store/usePlanning';
import { primaryButtonClass, secondaryButtonClass } from './Modal';

interface SprintBarProps {
  onStart: () => void;
  onEdit: () => void;
  onReview: () => void;
  onShowPast: () => void;
}

/** One line about the current sprint, with the switch that shows only its tasks. */
export const SprintBar: React.FC<SprintBarProps> = ({ onStart, onEdit, onReview, onShowPast }) => {
  const { planning, sprintOnly, setSprintOnly } = usePlanning();
  if (!planning) return null;

  const { sprint, pastSprints } = planning;
  const timing = sprint && sprintTiming(sprint, localToday());
  const pastButton = pastSprints.length > 0 && (
    <button onClick={onShowPast} className="px-2 py-2 text-sm text-neutral-400 hover:text-neutral-200">Past sprints</button>
  );

  return (
    <div className="flex flex-wrap items-center gap-x-4 gap-y-3 p-3 bg-neutral-900/50 border border-neutral-800 rounded-lg">
      <IterationCw size={18} className="shrink-0 text-blue-400" />
      {sprint && timing ? (
        <>
          <div className="flex-1 basis-56 min-w-0">
            <p className="text-sm font-semibold text-neutral-200 break-words">
              {sprint.focus || 'Sprint'}
              <span className={`ml-2 font-normal ${timing.over ? 'text-amber-400' : 'text-neutral-400'}`}>{timing.text}</span>
            </p>
            <p className="text-xs text-neutral-500">
              {formatDueDate(sprint.startDate)} to {formatDueDate(sprint.endDate)} · {sprint.doneCount} of {sprint.doneCount + sprint.unfinished.length} tasks done
            </p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <label className="flex items-center gap-2 px-2 py-2 text-sm text-neutral-300">
              <input type="checkbox" checked={sprintOnly} onChange={e => setSprintOnly(e.target.checked)} className="h-4 w-4 accent-blue-600" />
              Only this sprint
            </label>
            {pastButton}
            <button onClick={onEdit} className={secondaryButtonClass}>Edit</button>
            <button onClick={onReview} className={timing.over ? primaryButtonClass : secondaryButtonClass}>{timing.over ? 'Review' : 'End sprint'}</button>
          </div>
        </>
      ) : (
        <>
          <p className="flex-1 basis-56 text-sm text-neutral-400">No sprint is running. Start one and pick the tasks to finish in it.</p>
          {pastButton}
          <button onClick={onStart} className={primaryButtonClass}>Start sprint</button>
        </>
      )}
    </div>
  );
};
