'use client';

import React from 'react';
import { CalendarCheck, CalendarDays, Pencil } from 'lucide-react';
import type { Task } from '@/types';
import { formatDueDate } from '@/lib/board';
import { deadlineOf, isLate } from '@/lib/timeline';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';

interface CalendarTasksProps {
  /** The unfinished tasks. */
  tasks: Task[];
  /** The tasks that have time in the period that is shown. */
  plannedIds: Set<string>;
  onPlan: (task: Task) => void;
  onOpenTask: (task: Task) => void;
  onDrag: (event: React.PointerEvent, task: Task) => void;
}

// Tasks without a due date come last.
const dueOrder = (task: Task) => deadlineOf(task)?.getTime() ?? Number.MAX_VALUE;
const byDueDate = (a: Task, b: Task) => dueOrder(a) - dueOrder(b);

/** The tasks that can be dragged into the calendar. Clicking one opens a dialog instead. */
export const CalendarTasks: React.FC<CalendarTasksProps> = ({ tasks, plannedIds, onPlan, onOpenTask, onDrag }) => {
  const { contexts } = useStore();
  const { planning, sprintOnly, setSprintOnly } = usePlanning();

  return (
    <aside aria-label="Tasks to plan" className="flex flex-col lg:max-h-[calc(100vh-13rem)] lg:min-h-64 p-3 bg-neutral-900/50 border border-neutral-800 rounded-lg">
      <h2 className="text-sm font-bold text-neutral-300">Tasks to plan</h2>
      <p className="mt-1 mb-2 text-xs text-neutral-500">Drag a task into the calendar, or click it.</p>
      {planning?.sprint && (
        <label className="flex items-center gap-2 py-1 mb-1 text-sm text-neutral-300">
          <input type="checkbox" checked={sprintOnly} onChange={e => setSprintOnly(e.target.checked)} className="h-4 w-4 accent-blue-600" />
          Only this sprint
        </label>
      )}
      <div className="flex-1 min-h-0 overflow-y-auto space-y-4">
        {tasks.length === 0 && <p className="py-2 text-sm text-neutral-500">No unfinished tasks{planning?.sprint && sprintOnly ? ' in this sprint' : ''}.</p>}
        {contexts.map(lane => {
          const inLane = tasks.filter(t => t.contextId === lane.id).sort(byDueDate);
          if (inLane.length === 0) return null;
          return (
            <section key={lane.id}>
              <h3 className="mb-1.5 text-xs font-semibold text-neutral-400">{lane.name}</h3>
              <ul className="space-y-1.5">
                {inLane.map(task => (
                  <li key={task.id} className="relative">
                    <button
                      // With a finger, dragging scrolls the list.
                      onPointerDown={e => { if (e.pointerType !== 'touch') onDrag(e, task); }}
                      onClick={() => onPlan(task)}
                      className="w-full pl-2.5 pr-9 py-2 text-left text-sm text-neutral-200 bg-neutral-800 border border-neutral-700 hover:border-neutral-500 rounded-md cursor-grab select-none transition-colors"
                    >
                      <span className="block break-words">{task.title}</span>
                      {(task.dueDate || plannedIds.has(task.id)) && (
                        <span className="flex flex-wrap gap-x-3 mt-1 text-xs text-neutral-400 whitespace-nowrap">
                          {task.dueDate && (
                            <span className={`flex items-center gap-1 ${isLate(task) ? 'text-red-300' : ''}`}>
                              <CalendarDays size={12} />
                              Due {formatDueDate(task.dueDate, task.dueTime)}
                            </span>
                          )}
                          {plannedIds.has(task.id) && (
                            <span className="flex items-center gap-1"><CalendarCheck size={12} />Planned</span>
                          )}
                        </span>
                      )}
                    </button>
                    <button onClick={() => onOpenTask(task)} aria-label={`Edit ${task.title}`} title="Edit task and dates" className="absolute top-0 right-0 p-2.5 text-neutral-500 hover:text-neutral-200">
                      <Pencil size={14} />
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
