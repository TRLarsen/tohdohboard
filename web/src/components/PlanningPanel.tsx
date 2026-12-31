'use client';

import React, { useState } from 'react';
import { CalendarDays, Compass, Plus, SlidersHorizontal } from 'lucide-react';
import type { GoalKind, GoalStatus } from '@/types';
import { formatDueDate, localToday } from '@/lib/board';
import { progressPercent, progressText } from '@/lib/planning';
import { usePlanning } from '@/store/usePlanning';
import { GoalModal } from './GoalModal';
import { PastSprintsModal } from './PastSprintsModal';
import { PlanningSettingsModal } from './PlanningSettingsModal';
import { ProgressBar } from './ProgressBar';
import { SprintBar } from './SprintBar';
import { SprintModal } from './SprintModal';
import { SprintReviewModal } from './SprintReviewModal';

type OpenDialog =
  | { name: 'goal'; id: string }
  | { name: 'newGoal'; kind: GoalKind }
  | { name: 'sprint' | 'review' | 'pastSprints' | 'settings' };

const smallButtonClass =
  'flex items-center gap-1.5 px-2.5 py-2 md:py-1.5 text-xs font-semibold text-neutral-400 hover:text-neutral-200 rounded-md hover:bg-neutral-800 transition-colors';

interface PlanningPanelProps {
  /** The goals to concentrate on now. The others stand back, unless none of the pinned ones is among them. */
  focusedGoals?: Set<string>;
}

/** The pinned goals and the sprint, above the board. */
export const PlanningPanel: React.FC<PlanningPanelProps> = ({ focusedGoals }) => {
  const { planning } = usePlanning();
  const [dialog, setDialog] = useState<OpenDialog | null>(null);
  const [showClosed, setShowClosed] = useState(false);

  if (!planning) return null;

  const { goals, settings, sprint, overGoalCap, pastSprints } = planning;
  const visionIds = new Set(goals.filter(g => g.kind === 'vision').map(g => g.id));
  // Smaller goals are shown inside the goal they belong to.
  const topLevel = goals.filter(g => g.kind === 'vision' || !g.parentId || visionIds.has(g.parentId));
  const pinned = topLevel.filter(g => g.state === 'active');
  const others = topLevel.filter(g => g.state !== 'active');
  const visions = pinned.filter(g => g.kind === 'vision');
  const pinnedGoals = pinned.filter(g => g.kind === 'goal');
  const hasFocus = pinnedGoals.some(g => focusedGoals?.has(g.id));

  const close = () => setDialog(null);
  const openGoal = (id: string) => setDialog({ name: 'goal', id });
  const selected = dialog?.name === 'goal' ? goals.find(g => g.id === dialog.id) : undefined;

  return (
    <section aria-label="Goals and sprint" className="mb-8 space-y-4">
      <div>
        <div className="flex flex-wrap items-center gap-1 mb-2">
          <h2 className="mr-2 text-sm font-bold text-neutral-300">Goals</h2>
          <button onClick={() => setDialog({ name: 'newGoal', kind: 'goal' })} className={smallButtonClass}>
            <Plus size={14} />
            Goal
          </button>
          <button onClick={() => setDialog({ name: 'newGoal', kind: 'vision' })} className={smallButtonClass}>
            <Plus size={14} />
            Vision
          </button>
          {others.length > 0 && (
            <button onClick={() => setShowClosed(!showClosed)} aria-expanded={showClosed} className={smallButtonClass}>
              {showClosed ? 'Hide' : 'Show'} later and closed ({others.length})
            </button>
          )}
          <button onClick={() => setDialog({ name: 'settings' })} aria-label="Planning settings" title="Settings" className={`${smallButtonClass} ml-auto`}>
            <SlidersHorizontal size={14} />
          </button>
        </div>

        {visions.map(vision => (
          <button key={vision.id} onClick={() => openGoal(vision.id)} className="flex items-start gap-2 w-full py-1.5 md:py-1 text-left text-sm text-neutral-400 hover:text-neutral-200 transition-colors">
            <Compass size={14} className="mt-0.5 shrink-0 text-violet-400" />
            {vision.title}
          </button>
        ))}

        {overGoalCap && (
          <p className="py-1 text-xs text-amber-500">
            You have {pinnedGoals.length} active goals, more than the {settings.goalCap} you planned for. Consider setting one aside for later.
          </p>
        )}

        {pinnedGoals.length > 0 ? (
          <div className="mt-2 grid gap-3 grid-cols-[repeat(auto-fill,minmax(min(100%,16rem),1fr))]">
            {pinnedGoals.map(goal => <GoalCard key={goal.id} goal={goal} faded={hasFocus && !focusedGoals?.has(goal.id)} onClick={() => openGoal(goal.id)} />)}
          </div>
        ) : (
          <p className="py-1 text-sm text-neutral-500">No active goals. Add one that takes one to three months.</p>
        )}

        {showClosed && others.length > 0 && (
          <ul className="mt-3 divide-y divide-neutral-800 border-y border-neutral-800">
            {others.map(goal => (
              <li key={goal.id}>
                <button onClick={() => openGoal(goal.id)} className="flex justify-between gap-3 w-full px-1 py-2 text-left text-sm text-neutral-400 hover:text-neutral-200">
                  <span className="truncate">{goal.title}</span>
                  <span className="shrink-0 text-xs text-neutral-500">{{ later: 'Later', done: 'Done', dropped: 'Dropped', active: '' }[goal.state]}</span>
                </button>
              </li>
            ))}
          </ul>
        )}
      </div>

      <SprintBar
        onStart={() => setDialog({ name: 'sprint' })}
        onEdit={() => setDialog({ name: 'sprint' })}
        onReview={() => setDialog({ name: 'review' })}
        onShowPast={() => setDialog({ name: 'pastSprints' })}
      />

      {selected && <GoalModal key={selected.id} goal={selected} onClose={close} onOpenGoal={openGoal} />}
      {dialog?.name === 'newGoal' && <GoalModal key={`new-${dialog.kind}`} kind={dialog.kind} onClose={close} onOpenGoal={openGoal} />}
      {dialog?.name === 'sprint' && <SprintModal sprint={sprint} onClose={close} />}
      {dialog?.name === 'review' && sprint && <SprintReviewModal key={sprint.id} sprint={sprint} onClose={close} />}
      {dialog?.name === 'pastSprints' && <PastSprintsModal sprints={pastSprints} onClose={close} />}
      {dialog?.name === 'settings' && <PlanningSettingsModal settings={settings} onClose={close} />}
    </section>
  );
};

const GoalCard: React.FC<{ goal: GoalStatus; faded: boolean; onClick: () => void }> = ({ goal, faded, onClick }) => {
  const late = !!goal.targetDate && goal.targetDate < localToday();
  const text = goal.progress && progressText(goal.progress, goal.unit);
  return (
    <button onClick={onClick} className={`p-3 text-left bg-neutral-900/50 border border-neutral-800 hover:border-neutral-600 rounded-lg transition ${faded ? 'opacity-50 hover:opacity-100 focus-visible:opacity-100' : ''}`}>
      <span className="block text-sm font-semibold text-neutral-200 line-clamp-2">{goal.title}</span>
      <span className="flex justify-between gap-2 mt-2 mb-1.5 text-xs text-neutral-400">
        <span>{text ?? 'No progress yet'}</span>
        {goal.targetDate && (
          <span className={`flex items-center gap-1 whitespace-nowrap ${late ? 'text-red-300' : ''}`}>
            <CalendarDays size={12} />
            {formatDueDate(goal.targetDate)}
          </span>
        )}
      </span>
      {goal.progress && <ProgressBar percent={progressPercent(goal.progress)} label={`Progress of ${goal.title}`} />}
    </button>
  );
};
