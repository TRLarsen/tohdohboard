'use client';

import React, { useEffect, useRef } from 'react';
import { Draggable } from '@fullcalendar/react/interaction';
import { CalendarCheck, CalendarDays } from 'lucide-react';
import type { Task } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';

interface CalendarTasksProps {
  /** The unfinished tasks. */
  tasks: Task[];
  /** The tasks that have time in the period that is shown. */
  plannedIds: Set<string>;
  laneColor: (contextId: string) => string;
  onPlan: (task: Task) => void;
}

// Tasks without a due date come last.
const byDueDate = (a: Task, b: Task) => (a.dueDate || '9999').localeCompare(b.dueDate || '9999');

/** The tasks that can be dragged into the calendar. Clicking one opens a dialog instead. */
export const CalendarTasks: React.FC<CalendarTasksProps> = ({ tasks, plannedIds, laneColor, onPlan }) => {
  const { contexts } = useStore();
  const { planning, sprintOnly, setSprintOnly } = usePlanning();
  const listRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!listRef.current) return;
    const draggable = new Draggable(listRef.current, {
      itemSelector: '[data-task-id]',
      eventData: el => ({ title: el.dataset.title, color: el.dataset.color, duration: '01:00' }),
    });
    return () => draggable.destroy();
  }, []);

  return (
    <aside aria-label="Tasks to plan" className="flex flex-col min-h-0 p-3 bg-neutral-900/50 border border-neutral-800 rounded-lg">
      <h2 className="text-sm font-bold text-neutral-300">Tasks to plan</h2>
      <p className="mt-1 mb-2 text-xs text-neutral-500">Drag a task into the calendar, or click it.</p>
      {planning?.sprint && (
        <label className="flex items-center gap-2 py-1 mb-1 text-sm text-neutral-300">
          <input type="checkbox" checked={sprintOnly} onChange={e => setSprintOnly(e.target.checked)} className="h-4 w-4 accent-blue-600" />
          Only this sprint
        </label>
      )}
      <div ref={listRef} className="flex-1 min-h-0 overflow-y-auto space-y-4">
        {tasks.length === 0 && <p className="py-2 text-sm text-neutral-500">No unfinished tasks{planning?.sprint && sprintOnly ? ' in this sprint' : ''}.</p>}
        {contexts.map(lane => {
          const inLane = tasks.filter(t => t.contextId === lane.id).sort(byDueDate);
          if (inLane.length === 0) return null;
          return (
            <section key={lane.id}>
              <h3 className="flex items-center gap-2 mb-1.5 text-xs font-semibold text-neutral-400">
                <span className="w-2 h-2 rounded-full" style={{ background: laneColor(lane.id) }} />
                {lane.name}
              </h3>
              <ul className="space-y-1.5">
                {inLane.map(task => (
                  <li key={task.id}>
                    <button
                      data-task-id={task.id}
                      data-title={task.title}
                      data-color={laneColor(lane.id)}
                      onClick={() => onPlan(task)}
                      className="w-full px-2.5 py-2 text-left text-sm text-neutral-200 bg-neutral-800 border border-neutral-700 hover:border-neutral-500 rounded-md cursor-grab transition-colors"
                    >
                      <span className="block break-words">{task.title}</span>
                      {(task.dueDate || plannedIds.has(task.id)) && (
                        <span className="flex gap-3 mt-1 text-xs text-neutral-400">
                          {task.dueDate && (
                            <span className={`flex items-center gap-1 ${task.dueDate < localToday() ? 'text-red-300' : ''}`}>
                              <CalendarDays size={12} />
                              Due {formatDueDate(task.dueDate)}
                            </span>
                          )}
                          {plannedIds.has(task.id) && (
                            <span className="flex items-center gap-1"><CalendarCheck size={12} />Planned</span>
                          )}
                        </span>
                      )}
                    </button>
                  </li>
                ))}
              </ul>
            </section>
          );
        })}
      </div>
    </aside>
  );
};
