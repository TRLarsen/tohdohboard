'use client';

import React from 'react';
import type { Sprint } from '@/types';
import { formatDueDate } from '@/lib/board';
import { Modal } from './Modal';

export const PastSprintsModal: React.FC<{ sprints: Sprint[]; onClose: () => void }> = ({ sprints, onClose }) => (
  <Modal title="Past sprints" onClose={onClose}>
    <ul className="divide-y divide-neutral-800">
      {sprints.map(sprint => {
        const count = (outcome: string) => sprint.tasks.filter(t => t.outcome === outcome).length;
        const rest = [[count('carriedOver'), 'carried over'], [count('backlog'), 'back to the board'], [count('dropped'), 'dropped']] as const;
        return (
          <li key={sprint.id} className="py-3 first:pt-0 last:pb-0 text-sm text-neutral-300">
            <p className="font-semibold">{sprint.focus || 'Sprint'}</p>
            <p className="text-xs text-neutral-500">{formatDueDate(sprint.startDate)} to {formatDueDate(sprint.endDate)}</p>
            <p className="mt-1">
              {count('done')} of {sprint.tasks.length} tasks done
              {rest.filter(([n]) => n > 0).map(([n, what]) => `, ${n} ${what}`).join('')}
            </p>
            {sprint.review && <p className="mt-1 whitespace-pre-wrap break-words text-neutral-400">{sprint.review}</p>}
          </li>
        );
      })}
    </ul>
  </Modal>
);
