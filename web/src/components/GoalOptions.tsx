'use client';

import React from 'react';
import type { GoalStatus } from '@/types';

/** Options for picking a goal, smaller goals below the one they belong to. Closed goals are left out unless selected. */
export const GoalOptions: React.FC<{ goals: GoalStatus[]; selected: string }> = ({ goals, selected }) => {
  const shown = goals.filter(g => g.state === 'active' || g.state === 'later' || g.id === selected);
  const ids = new Set(shown.map(g => g.id));
  const options: { goal: GoalStatus; depth: number }[] = [];
  const add = (goal: GoalStatus, depth: number) => {
    options.push({ goal, depth });
    for (const g of shown) if (g.parentId === goal.id) add(g, depth + 1);
  };
  for (const g of shown) if (!g.parentId || !ids.has(g.parentId)) add(g, 0);

  return options.map(({ goal, depth }) => (
    <option key={goal.id} value={goal.id}>
      {'\u00a0\u00a0'.repeat(depth) + goal.title}
    </option>
  ));
};
