import type { Task, TohdohBoardData } from '@/types';

/** Compares JSON values, ignoring key order and treating undefined fields as missing. */
export function isEqual(a: unknown, b: unknown): boolean {
  if (a === b) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) !== Array.isArray(b)) return false;
  const x = a as Record<string, unknown>;
  const y = b as Record<string, unknown>;
  return [...new Set([...Object.keys(x), ...Object.keys(y)])].every(key => isEqual(x[key], y[key]));
}

export interface MergeResult {
  board: TohdohBoardData;
  /** What was changed on both sides, for a message. The latest version of these was kept. */
  refused: string[];
}

/**
 * Applies the changes made between `base` and `local` to `latest`.
 *
 * Tasks are merged one by one. If both sides changed the same task, the latest version wins.
 * Swimlanes and columns are each treated as one unit, because their positions depend on each
 * other. Anything else on the board isn't edited by this app, so it is taken from `latest`.
 */
export function mergeBoards(base: TohdohBoardData, local: TohdohBoardData, latest: TohdohBoardData): MergeResult {
  const refused: string[] = [];

  const mergeList = <T>(name: string, base: T[], local: T[], latest: T[]): T[] => {
    if (isEqual(local, base) || isEqual(local, latest)) return latest;
    if (isEqual(latest, base)) return local;
    refused.push(name);
    return latest;
  };
  const contexts = mergeList('the swimlanes', base.contexts, local.contexts, latest.contexts);
  const columns = mergeList('the columns', base.columns, local.columns, latest.columns);

  const byId = (tasks: Task[]) => new Map(tasks.map(t => [t.id, t]));
  const baseTasks = byId(base.tasks);
  const localTasks = byId(local.tasks);
  const latestTasks = byId(latest.tasks);
  const tasks: Task[] = [];
  for (const theirs of latest.tasks) {
    const before = baseTasks.get(theirs.id);
    const ours = localTasks.get(theirs.id); // undefined if deleted here
    if (isEqual(ours, before) || isEqual(ours, theirs)) {
      tasks.push(theirs);
    } else if (isEqual(theirs, before)) {
      if (ours) tasks.push(ours);
    } else {
      refused.push(`“${theirs.title}”`);
      tasks.push(theirs);
    }
  }
  for (const ours of local.tasks) {
    if (latestTasks.has(ours.id)) continue;
    const before = baseTasks.get(ours.id);
    if (!before) tasks.push(ours);
    else if (!isEqual(ours, before)) refused.push(`“${ours.title}”`); // edited here, removed there
  }

  // Each side can be fine on its own and still not fit together, e.g. a task added here to a
  // swimlane deleted there. Such a task would be invisible, so keep the latest board as it is.
  const hidden = (board: TohdohBoardData) => {
    const lanes = new Set(board.contexts.map(c => c.id));
    const statuses = new Set(board.columns.map(c => c.id));
    return board.tasks.filter(t => !lanes.has(t.contextId) || !statuses.has(t.status)).map(t => t.id);
  };
  const alreadyHidden = new Set([...hidden(local), ...hidden(latest)]);
  const board = { ...latest, tasks, contexts, columns };
  if (hidden(board).some(id => !alreadyHidden.has(id))) {
    return { board: latest, refused: ['the swimlanes or columns'] };
  }
  return { board, refused };
}
