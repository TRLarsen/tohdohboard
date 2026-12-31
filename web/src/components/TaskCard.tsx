'use client';

import React from 'react';
import { useSortable } from '@dnd-kit/sortable';
import { CSS } from '@dnd-kit/utilities';
import { Task } from '@/types';
import { MoreVertical, Clock, CalendarDays, Target, IterationCw, Repeat } from 'lucide-react';
import { doneColumnId, formatDueDate } from '@/lib/board';
import { isLate } from '@/lib/timeline';
import { useStore } from '@/store/useStore';
import { usePlanning } from '@/store/usePlanning';
import { useRepeats } from '@/store/useRepeats';

interface TaskCardProps {
  task: Task;
  onClick: (task: Task) => void;
}

export const TaskCard: React.FC<TaskCardProps> = ({ task, onClick }) => {
  const { editMode, columns } = useStore();
  const overdue = isLate(task) && task.status !== doneColumnId(columns);
  const { planning, setInSprint } = usePlanning();
  const goal = task.goalId ? planning?.goals.find(g => g.id === task.goalId) : undefined;
  const sprint = planning?.sprint;
  const inSprint = !!sprint?.tasks.some(t => t.taskId === task.id);
  const repeats = useRepeats(s => !!s.repeats?.some(r => r.taskId === task.id));
  const carried = sprint?.carried[task.id];
  const {
    attributes,
    listeners,
    setNodeRef,
    transform,
    transition,
    isDragging,
  } = useSortable({
    id: task.id,
    data: {
      type: 'Task',
      task,
    },
    disabled: editMode,
  });

  const style = {
    transform: CSS.Translate.toString(transform),
    transition,
    opacity: isDragging ? 0.5 : 1,
  };

  return (
    <div
      ref={setNodeRef}
      style={style}
      {...attributes}
      {...listeners}
      onClick={() => {
        if (!editMode) onClick(task);
      }}
      className={`p-3 mb-2 bg-neutral-800 border border-neutral-700 rounded-lg shadow-sm ${!editMode ? 'cursor-grab active:cursor-grabbing hover:border-neutral-500' : 'opacity-50'} transition-colors group`}
    >
      <div className="flex items-start justify-between">
        <h4 className="text-sm font-medium text-neutral-200 line-clamp-2">{task.title}</h4>
        <button className="text-neutral-500 hover:text-neutral-300 p-1 -mr-2">
          <MoreVertical size={14} />
        </button>
      </div>
      
      {task.description && (
        <p className="mt-1 text-xs text-neutral-400 line-clamp-2">{task.description}</p>
      )}
      
      {goal && (
        <p title={`Goal: ${goal.title}`} className="mt-2 flex items-center gap-1 text-[10px] font-medium text-emerald-400">
          <Target size={10} className="shrink-0" />
          <span className="truncate">{goal.title}</span>
        </p>
      )}

      <div className="mt-3 flex items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          {sprint ? (
            <button
              type="button"
              aria-pressed={inSprint}
              title={inSprint ? 'In this sprint. Click to take it out.' : 'Add to this sprint'}
              aria-label={`${task.title}: in this sprint`}
              disabled={editMode}
              // The card opens on a click and is picked up with the keyboard.
              onKeyDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                setInSprint(task.id, !inSprint);
              }}
              className={`p-1.5 -m-1 rounded transition-colors ${inSprint ? 'text-blue-400 hover:text-blue-300' : 'text-neutral-600 hover:text-neutral-300'}`}
            >
              <IterationCw size={14} />
            </button>
          ) : (
            <div className="h-1.5 w-1.5 rounded-full bg-blue-500" />
          )}
          {!!carried && (
            <span title={`Carried over from ${carried} earlier ${carried === 1 ? 'sprint' : 'sprints'}`} className="px-1.5 py-0.5 rounded border border-amber-800 bg-amber-950/60 text-[10px] font-medium text-amber-300 whitespace-nowrap">
              Carried {carried}×
            </span>
          )}
          {repeats && (
            <span role="img" aria-label="Comes back as a new card" title="Comes back as a new card" className="text-neutral-400">
              <Repeat size={12} />
            </span>
          )}
          {task.dueDate && (
            <span
              title={`Due ${task.dueDate}${task.dueTime ? ` ${task.dueTime}` : ''}${overdue ? ' (overdue)' : ''}`}
              className={`flex items-center gap-1 px-1.5 py-0.5 rounded border text-[10px] font-medium whitespace-nowrap ${overdue ? 'bg-red-950/60 text-red-300 border-red-800' : 'bg-neutral-900 text-neutral-400 border-neutral-700'}`}
            >
              <CalendarDays size={10} />
              {formatDueDate(task.dueDate, task.dueTime)}
            </span>
          )}
        </div>
        <div className="flex items-center text-[10px] text-neutral-500">
          <Clock size={10} className="mr-1" />
          <span>{new Date(task.updatedAt).toLocaleDateString()}</span>
        </div>
      </div>
    </div>
  );
};

