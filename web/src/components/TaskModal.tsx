'use client';

import React, { useState } from 'react';
import { Task, Column as ColumnType } from '@/types';
import { X, Trash2, Archive, CalendarPlus } from 'lucide-react';
import type { TaskFields } from '@/lib/board';
import { usePlanning } from '@/store/usePlanning';
import { useRepeats, type RepeatChange } from '@/store/useRepeats';
import { GoalOptions } from './GoalOptions';
import { PlannedTimes } from './PlannedTimes';
import { choiceOf, chosenDays, RepeatFields } from './RepeatFields';

interface TaskModalProps {
  isOpen: boolean;
  onClose: () => void;
  /**
   * With `thenPlan`, the user wants to plan time for the task next. `repeat` is undefined if it
   * didn't change, and null if the task no longer repeats.
   */
  onSave: (fields: TaskFields, inSprint: boolean, thenPlan: boolean, repeat?: RepeatChange | null) => void;
  onDelete?: (taskId: string) => void;
  onArchive?: (taskId: string) => void;
  task?: Task;
  defaultStatus?: string;
  defaultContextId?: string;
  contexts: { id: string, name: string }[];
  columns: ColumnType[];
}

export const TaskModal: React.FC<TaskModalProps> = ({
  isOpen,
  onClose,
  onSave,
  onDelete,
  onArchive,
  task,
  defaultStatus,
  defaultContextId,
  contexts,
  columns,
}) => {
  const [title, setTitle] = useState(task?.title || '');
  const [description, setDescription] = useState(task?.description || '');
  const [status, setStatus] = useState<string>(
    task?.status || defaultStatus || (columns.length > 0 ? columns[0].id : '')
  );
  const { planning, sprintOnly } = usePlanning();
  const sprint = planning?.sprint;
  // A new task joins the sprint if only the sprint is shown. Otherwise it would seem to vanish.
  const wasInSprint = task ? !!sprint?.tasks.some(t => t.taskId === task.id) : !!sprint && sprintOnly;
  const [inSprint, setInSprint] = useState(wasInSprint);
  const [startDate, setStartDate] = useState(task?.startDate || '');
  const [startTime, setStartTime] = useState(task?.startTime || '');
  const [goalId, setGoalId] = useState(task?.goalId || '');
  const [dueDate, setDueDate] = useState(task?.dueDate || '');
  const [dueTime, setDueTime] = useState(task?.dueTime || '');
  const [contextId, setContextId] = useState(
    task?.contextId || defaultContextId || (contexts.length > 0 ? contexts[0].id : '')
  );

  const { repeats } = useRepeats();
  const [stored] = useState(() => repeats?.find(r => r.taskId === task?.id));
  const [repeat, setRepeat] = useState(() => choiceOf(stored));
  const hasNewDates =
    startDate !== (task?.startDate || '') || startTime !== (task?.startTime || '') ||
    dueDate !== (task?.dueDate || '') || dueTime !== (task?.dueTime || '');

  if (!isOpen) return null;

  const repeatChange = (): RepeatChange | null | undefined => {
    if (!repeat.on) return stored ? null : undefined;
    const days = chosenDays(repeat, startDate);
    const isSame = stored && days.length === stored.repeat.days.length && days.every(d => stored.repeat.days.includes(d))
      && repeat.until === (stored.repeat.until ?? '');
    const moveDates = hasNewDates && repeat.movesDates;
    if (isSame && !moveDates) return undefined;
    return { repeat: { ...stored?.repeat, days, until: repeat.until || undefined }, moveDates };
  };

  const save = (thenPlan: boolean) => {
    if (!title.trim() || !contextId || !status) return;
    if (repeat.on && chosenDays(repeat, startDate).length === 0) return;
    onSave({ title, description, status, contextId, startDate, startTime, dueDate, dueTime, goalId }, inSprint, thenPlan, repeatChange());
    onClose();
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    save(false);
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center p-4 bg-black/60 backdrop-blur-sm">
      <div role="dialog" aria-modal="true" aria-label={task ? 'Edit Task' : 'New Task'} className="w-full max-w-md max-h-full overflow-y-auto bg-neutral-900 border border-neutral-800 rounded-xl shadow-2xl">
        <div className="flex items-center justify-between p-4 border-b border-neutral-800">
          <h2 className="text-lg font-semibold text-neutral-100">
            {task ? 'Edit Task' : 'New Task'}
          </h2>
          <button onClick={onClose} className="text-neutral-500 hover:text-neutral-300">
            <X size={20} />
          </button>
        </div>
        
        <form onSubmit={handleSubmit} className="p-4 space-y-4">
          <div>
            <label className="block text-xs font-medium text-neutral-500 uppercase mb-1">Title</label>
            <input
              autoFocus
              type="text"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
              className="w-full bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors"
              placeholder="What needs to be done?"
              required
            />
          </div>
          
          <div>
            <label className="block text-xs font-medium text-neutral-500 uppercase mb-1">Description</label>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              className="w-full bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors h-24 resize-none"
              placeholder="Add more details..."
            />
          </div>
          
          <div className="grid grid-cols-2 gap-4">
            <div>
              <label className="block text-xs font-medium text-neutral-500 uppercase mb-1">Status</label>
              <select
                value={status}
                onChange={(e) => setStatus(e.target.value)}
                className="w-full bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors"
              >
                {columns.map(c => (
                  <option key={c.id} value={c.id}>{c.name}</option>
                ))}
              </select>
            </div>
            
            <div>
              <label className="block text-xs font-medium text-neutral-500 uppercase mb-1">Context</label>
              <select
                value={contextId}
                onChange={(e) => setContextId(e.target.value)}
                className="w-full bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors"
              >
                {contexts.map(c => (
                  <option key={c.id} value={c.id}>{c.name}</option>
                ))}
              </select>
            </div>
          </div>
          
          <DateField id="task-start" label="Start date" timeLabel="Time (optional)" date={startDate} time={startTime} onDate={setStartDate} onTime={setStartTime} />
          <DateField id="task-due" label="Due date" timeLabel="Time (optional)" date={dueDate} time={dueTime} onDate={setDueDate} onTime={setDueTime} />
          {startDate && dueDate && `${startDate} ${startTime}` > `${dueDate} ${dueTime || '24:00'}` && (
            <p className="text-xs text-amber-500">The start date is after the due date.</p>
          )}

          {repeats && <RepeatFields stored={stored} choice={repeat} startDate={startDate} hasNewDates={hasNewDates} onChange={setRepeat} />}

          {planning && (planning.goals.length > 0 || sprint) && (
            <div className="space-y-3">
              {planning.goals.length > 0 && (
                <div>
                  <label htmlFor="task-goal" className="block text-xs font-medium text-neutral-500 uppercase mb-1">Goal</label>
                  <select
                    id="task-goal"
                    value={goalId}
                    onChange={(e) => setGoalId(e.target.value)}
                    className="w-full bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 transition-colors"
                  >
                    <option value="">None</option>
                    <GoalOptions goals={planning.goals.filter(g => g.kind === 'goal')} selected={goalId} />
                  </select>
                </div>
              )}
              {sprint && (
                <label className="flex items-center gap-2 text-sm text-neutral-300">
                  <input type="checkbox" checked={inSprint} onChange={(e) => setInSprint(e.target.checked)} className="h-4 w-4 accent-blue-600" />
                  In this sprint
                </label>
              )}
            </div>
          )}

          <div className="space-y-2">
            {task && <PlannedTimes taskId={task.id} />}
            <button
              type="button"
              onClick={e => { if (e.currentTarget.form?.reportValidity()) save(true); }}
              className="flex items-center gap-2 px-3 py-2 text-sm font-medium text-neutral-200 bg-neutral-800 hover:bg-neutral-700 border border-neutral-700 rounded-lg transition-colors"
            >
              <CalendarPlus size={16} />
              {task ? 'Save and plan time' : 'Create and plan time'}
            </button>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-3 pt-4 border-t border-neutral-800">
            {task ? (
              <div className="flex items-center gap-4">
                {onDelete && (
                  <button
                    type="button"
                    onClick={() => {
                      onDelete(task.id);
                      onClose();
                    }}
                    className="flex items-center gap-1.5 text-red-500 hover:text-red-400 text-sm font-medium transition-colors"
                  >
                    <Trash2 size={16} />
                    Delete
                  </button>
                )}
                {onArchive && (
                  <button
                    type="button"
                    onClick={() => {
                      onArchive(task.id);
                      onClose();
                    }}
                    className="flex items-center gap-1.5 text-neutral-400 hover:text-amber-500 text-sm font-medium transition-colors"
                  >
                    <Archive size={16} />
                    Archive
                  </button>
                )}
              </div>
            ) : <div />}
            
            <div className="flex gap-3 ml-auto">
              <button
                type="button"
                onClick={onClose}
                className="px-4 py-2 text-sm font-medium text-neutral-400 hover:text-neutral-200 transition-colors"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="px-4 py-2 bg-blue-600 hover:bg-blue-500 text-white text-sm font-medium rounded-lg transition-colors shadow-lg shadow-blue-900/20"
              >
                {task ? 'Update Task' : 'Create Task'}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
};

interface DateFieldProps {
  id: string;
  label: string;
  timeLabel: string;
  date: string;
  time: string;
  onDate: (date: string) => void;
  onTime: (time: string) => void;
}

const labelClass = 'text-xs font-medium text-neutral-500 uppercase';
const dateInputClass =
  'w-full min-w-0 bg-neutral-800 border border-neutral-700 rounded-lg px-3 py-2 text-neutral-200 focus:outline-none focus:border-blue-500 disabled:opacity-40 transition-colors';

/** A date, and a time that can only be set with it. */
const DateField: React.FC<DateFieldProps> = ({ id, label, timeLabel, date, time, onDate, onTime }) => (
  <div className="grid grid-cols-2 gap-4">
    <div className="min-w-0">
      <div className="flex items-baseline justify-between mb-1">
        <label htmlFor={`${id}-date`} className={labelClass}>{label}</label>
        {date && <ClearButton label={label} onClick={() => { onDate(''); onTime(''); }} />}
      </div>
      <input id={`${id}-date`} type="date" value={date} onChange={(e) => onDate(e.target.value)} className={dateInputClass} />
    </div>
    <div className="min-w-0">
      <div className="flex items-baseline justify-between mb-1">
        <label htmlFor={`${id}-time`} className={labelClass}>{timeLabel}</label>
        {time && <ClearButton label={label.replace('date', 'time')} onClick={() => onTime('')} />}
      </div>
      <input id={`${id}-time`} type="time" value={time} disabled={!date} aria-label={`${label.replace('date', 'time')} (optional)`} onChange={(e) => onTime(e.target.value)} className={dateInputClass} />
    </div>
  </div>
);

const ClearButton: React.FC<{ label: string; onClick: () => void }> = ({ label, onClick }) => (
  <button type="button" onClick={onClick} aria-label={`Clear ${label.toLowerCase()}`} className="text-xs text-neutral-400 hover:text-neutral-200">
    Clear
  </button>
);
