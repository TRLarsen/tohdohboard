'use client';

import React, { useState } from 'react';
import { ChevronRight, Plus, Trash2 } from 'lucide-react';
import type { GoalChanges, GoalKind, GoalState, GoalStatus } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { changedFields, possibleParents, progressPercent, progressText } from '@/lib/planning';
import { planningApi } from '@/lib/storage/planningApi';
import { usePlanning } from '@/store/usePlanning';
import { useStore } from '@/store/useStore';
import { GoalOptions } from './GoalOptions';
import { Field, inputClass, Modal, primaryButtonClass, secondaryButtonClass } from './Modal';
import { ProgressBar } from './ProgressBar';

interface GoalModalProps {
  /** The goal to show; left out for a new one. */
  goal?: GoalStatus;
  /** What a new one is. */
  kind?: GoalKind;
  onClose: () => void;
  onOpenGoal: (id: string) => void;
}

export const GoalModal: React.FC<GoalModalProps> = ({ goal, kind = goal?.kind ?? 'goal', onClose, onOpenGoal }) => {
  const goals = usePlanning().planning?.goals ?? [];
  const parent = goal?.parentId ? goals.find(g => g.id === goal.parentId) : undefined;

  return (
    <Modal title={goal?.title ?? (kind === 'vision' ? 'New vision' : 'New goal')} onClose={onClose}>
      {parent && (
        <button onClick={() => onOpenGoal(parent.id)} className="text-sm text-neutral-400 hover:text-neutral-200">
          Part of <span className="underline underline-offset-2">{parent.title}</span>
        </button>
      )}
      {goal?.kind === 'goal' && (
        <>
          <ProgressSection goal={goal} />
          <PartsSection goal={goal} parts={goals.filter(g => g.parentId === goal.id)} onOpenGoal={onOpenGoal} />
          <TasksSection goalId={goal.id} />
        </>
      )}
      <DetailsForm goal={goal} kind={kind} goals={goals} onClose={onClose} />
    </Modal>
  );
};

const Heading: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <h3 className="mb-2 text-sm font-semibold text-neutral-300">{children}</h3>
);

const ProgressSection: React.FC<{ goal: GoalStatus }> = ({ goal }) => {
  const { change } = usePlanning();
  const [date, setDate] = useState(localToday);
  const [amount, setAmount] = useState('');
  const [note, setNote] = useState('');
  const text = goal.progress && progressText(goal.progress, goal.unit);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const entry = { date, note, ...(amount && { amount: Number(amount) }) };
    if (await change(() => planningApi.logProgress(goal.id, entry))) {
      setAmount('');
      setNote('');
    }
  };

  return (
    <section>
      <Heading>Progress</Heading>
      {goal.progress && text && (
        <div className="mb-3 space-y-1.5">
          <p className="text-sm text-neutral-400">{text}</p>
          <ProgressBar percent={progressPercent(goal.progress)} label="Progress" />
        </div>
      )}
      <form onSubmit={handleSubmit} className="flex flex-wrap gap-2">
        <input type="date" aria-label="Date" value={date} onChange={e => setDate(e.target.value)} required className={`${inputClass} !w-auto`} />
        {goal.target !== undefined && (
          <input type="number" step="any" aria-label={goal.unit || 'Amount'} placeholder={goal.unit || 'Amount'} value={amount} onChange={e => setAmount(e.target.value)} className={`${inputClass} !w-28`} />
        )}
        <input type="text" aria-label="Note" placeholder="What did you get done?" value={note} onChange={e => setNote(e.target.value)} className={`${inputClass} !w-auto flex-1 basis-40`} />
        <button type="submit" disabled={!date || (!Number(amount) && !note.trim())} className={secondaryButtonClass}>Log</button>
      </form>
      {goal.log.length > 0 && (
        <ul className="mt-3 max-h-40 overflow-y-auto divide-y divide-neutral-800">
          {[...goal.log].reverse().map(entry => (
            <li key={entry.id} className="flex items-center gap-3 py-1 text-sm">
              <span className="shrink-0 text-xs text-neutral-500">{formatDueDate(entry.date)}</span>
              <span className="flex-1 min-w-0 break-words text-neutral-300">
                {entry.amount !== undefined && <strong className="mr-2">{entry.amount > 0 ? '+' : ''}{entry.amount}</strong>}
                {entry.note}
              </span>
              <button onClick={() => change(() => planningApi.deleteProgress(goal.id, entry.id))} aria-label="Delete this entry" className="p-2 text-neutral-500 hover:text-red-400">
                <Trash2 size={14} />
              </button>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
};

const PartsSection: React.FC<{ goal: GoalStatus; parts: GoalStatus[]; onOpenGoal: (id: string) => void }> = ({ goal, parts, onOpenGoal }) => {
  const { change } = usePlanning();
  const [title, setTitle] = useState('');

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (await change(() => planningApi.addGoal({ title, parentId: goal.id }))) setTitle('');
  };

  return (
    <section>
      <Heading>Smaller goals</Heading>
      <ul className="mb-2 divide-y divide-neutral-800">
        {parts.map(part => (
          <li key={part.id} className="flex items-center gap-3">
            <input
              type="checkbox"
              checked={part.state === 'done'}
              disabled={part.state === 'dropped'}
              onChange={() => change(() => planningApi.changeGoal(part.id, { state: part.state === 'done' ? 'active' : 'done' }))}
              aria-label={`${part.title} is done`}
              className="h-4 w-4 shrink-0 accent-emerald-600"
            />
            <button onClick={() => onOpenGoal(part.id)} className="flex items-center gap-2 flex-1 min-w-0 py-2 text-left text-sm text-neutral-300 hover:text-white">
              <span className={`flex-1 min-w-0 truncate ${part.state === 'done' || part.state === 'dropped' ? 'line-through text-neutral-500' : ''}`}>{part.title}</span>
              <span className="shrink-0 text-xs text-neutral-500">
                {[part.progress && progressText(part.progress, part.unit), part.targetDate && formatDueDate(part.targetDate)].filter(Boolean).join(' · ')}
              </span>
              <ChevronRight size={14} className="shrink-0 text-neutral-600" />
            </button>
          </li>
        ))}
      </ul>
      <form onSubmit={handleSubmit} className="flex gap-2">
        <input type="text" aria-label="New smaller goal" placeholder="Such as: write the first draft" value={title} onChange={e => setTitle(e.target.value)} className={inputClass} />
        <button type="submit" disabled={!title.trim()} aria-label="Add smaller goal" className={secondaryButtonClass}>
          <Plus size={16} />
        </button>
      </form>
    </section>
  );
};

const TasksSection: React.FC<{ goalId: string }> = ({ goalId }) => {
  const { tasks, columns } = useStore();
  const linked = tasks.filter(t => t.goalId === goalId);
  return (
    <section>
      <Heading>Tasks on the board</Heading>
      {linked.length === 0 && <p className="text-sm text-neutral-500">None yet. Choose this goal in a task&apos;s dialog to link it.</p>}
      <ul className="divide-y divide-neutral-800">
        {linked.map(task => (
          <li key={task.id} className="flex justify-between gap-3 py-1.5 text-sm text-neutral-300">
            <span className="truncate">{task.title}</span>
            <span className="shrink-0 text-xs text-neutral-500">{columns.find(c => c.id === task.status)?.name ?? task.status}</span>
          </li>
        ))}
      </ul>
    </section>
  );
};

const DetailsForm: React.FC<{ goal?: GoalStatus; kind: GoalKind; goals: GoalStatus[]; onClose: () => void }> = ({ goal, kind, goals, onClose }) => {
  const { change } = usePlanning();
  // What the form started with. Only what the user changes is sent.
  const [before] = useState({
    title: goal?.title ?? '',
    measure: goal?.measure ?? '',
    parentId: goal?.parentId ?? null,
    targetDate: goal?.targetDate ?? null,
    target: goal?.target ?? null,
    unit: goal?.unit ?? '',
    state: goal?.state ?? 'active',
  });
  const [title, setTitle] = useState(before.title);
  const [measure, setMeasure] = useState(before.measure);
  const [parentId, setParentId] = useState(before.parentId ?? '');
  const [targetDate, setTargetDate] = useState(before.targetDate ?? '');
  const [target, setTarget] = useState(before.target?.toString() ?? '');
  const [unit, setUnit] = useState(before.unit);
  const [state, setState] = useState<GoalState>(before.state);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const isVision = kind === 'vision';
  const parents = possibleParents(goals, goal);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const fields: GoalChanges = {
      title,
      measure,
      parentId: parentId || null,
      targetDate: targetDate || null,
      target: target ? Number(target) : null,
      unit,
      state,
    };
    const changes = changedFields(before, fields);
    const send = goal ? () => planningApi.changeGoal(goal.id, changes) : () => planningApi.addGoal({ kind, ...changes });
    if (await change(send)) onClose();
  };

  return (
    <form onSubmit={handleSubmit} className={`space-y-4 ${goal?.kind === 'goal' ? 'pt-4 border-t border-neutral-800' : ''}`}>
      <Field label={isVision ? 'Where do you want to be in a year or more?' : 'Goal'}>
        <input autoFocus={!goal} type="text" value={title} onChange={e => setTitle(e.target.value)} required className={inputClass} placeholder={isVision ? 'One sentence' : 'Something you can finish in one to three months'} />
      </Field>
      {!isVision && (
        <>
          <Field label="How will you know it's done?">
            <input type="text" value={measure} onChange={e => setMeasure(e.target.value)} className={inputClass} placeholder="Such as: the application is submitted" />
          </Field>
          {parents.length > 0 && (
            <Field label="Part of">
              <select value={parentId} onChange={e => setParentId(e.target.value)} className={inputClass}>
                <option value="">Nothing bigger</option>
                <GoalOptions goals={parents} selected={parentId} />
              </select>
            </Field>
          )}
          <div className="grid grid-cols-2 gap-4">
            <Field label="Number to reach" hint="Leave empty to count tasks or smaller goals.">
              <input type="number" min="0" step="any" value={target} onChange={e => setTarget(e.target.value)} className={inputClass} placeholder="60" />
            </Field>
            <Field label="Of what">
              <input type="text" value={unit} onChange={e => setUnit(e.target.value)} className={inputClass} placeholder="homes" />
            </Field>
          </div>
        </>
      )}
      <div className="grid grid-cols-2 gap-4">
        <Field label="Target date">
          <input type="date" value={targetDate} onChange={e => setTargetDate(e.target.value)} className={inputClass} />
        </Field>
        <Field label="State">
          <select value={state} onChange={e => setState(e.target.value as GoalState)} className={inputClass}>
            <option value="active">Active</option>
            <option value="later">Later</option>
            <option value="done">Done</option>
            <option value="dropped">Dropped</option>
          </select>
        </Field>
      </div>
      <div className="flex items-center justify-between gap-3">
        {goal ? (
          <button
            type="button"
            onClick={async () => {
              if (!confirmDelete) setConfirmDelete(true);
              else if (await change(() => planningApi.deleteGoal(goal.id))) onClose();
            }}
            className="flex items-center gap-1.5 py-2 text-red-500 hover:text-red-400 text-sm font-medium transition-colors"
          >
            <Trash2 size={16} />
            {confirmDelete ? 'Delete for good?' : 'Delete'}
          </button>
        ) : <div />}
        <button type="submit" disabled={!title.trim()} className={primaryButtonClass}>{goal ? 'Save' : 'Create'}</button>
      </div>
    </form>
  );
};
