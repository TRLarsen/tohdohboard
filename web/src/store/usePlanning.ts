import { create } from 'zustand';
import type { EndSprint, PlanningData } from '@/types';
import { planningApi } from '@/lib/storage/planningApi';
import { RefusedError } from '@/lib/storage/request';
import { useStore } from './useStore';

const CHANGE_FAILED = "Your change to the goals or the sprint couldn't be saved. Check your connection and try again.";

// Whether only the sprint's tasks are shown is a view preference of this device.
const SPRINT_ONLY_KEY = 'tohdohboard-sprint-only';

function readSprintOnly(): boolean {
  try {
    return typeof window !== 'undefined' && localStorage.getItem(SPRINT_ONLY_KEY) === 'true';
  } catch {
    return false;
  }
}

// Requests run one at a time. Otherwise an older answer could arrive last and replace a newer one.
let lastRequest: Promise<unknown> = Promise.resolve();

interface PlanningState {
  /** Null until loaded, and with servers that don't have goals and sprints yet. */
  planning: PlanningData | null;
  sprintOnly: boolean;

  setSprintOnly: (sprintOnly: boolean) => void;
  load: () => Promise<void>;
  /** Sends a change to the server. If that fails, tells the user and returns false. */
  change: (request: () => Promise<PlanningData>) => Promise<boolean>;
  /** Like `change`, for requests about tasks: the server gets the unsaved board changes first. */
  changeWithTasks: (request: () => Promise<PlanningData>) => Promise<boolean>;
  setInSprint: (taskId: string, inSprint: boolean) => Promise<boolean>;
  endSprint: (sprintId: string, end: EndSprint) => Promise<boolean>;
}

export const usePlanning = create<PlanningState>((set, get) => {
  const run = (request: () => Promise<PlanningData>): Promise<void> => {
    const result = lastRequest.then(async () => set({ planning: await request() }));
    lastRequest = result.catch(() => {}); // the caller handles it
    return result;
  };

  const report = (error: unknown) => {
    console.error('Failed to change goals or sprints', error);
    useStore.setState({ saveNotice: error instanceof RefusedError ? error.message : CHANGE_FAILED });
    get().load();
    return false;
  };

  return {
    planning: null,
    sprintOnly: readSprintOnly(),

    setSprintOnly: (sprintOnly) => {
      set({ sprintOnly });
      try {
        localStorage.setItem(SPRINT_ONLY_KEY, String(sprintOnly));
      } catch {
        // Storage unavailable (e.g. private mode): keep the in-memory state only.
      }
    },

    load: async () => {
      try {
        await run(planningApi.get);
      } catch (error) {
        console.error('Failed to load goals and sprints', error);
      }
    },

    change: (request) => run(request).then(() => true, report),

    changeWithTasks: (request) => useStore.getState().changeOnServer(() => run(request)).then(() => true, report),

    setInSprint: async (taskId, inSprint) => {
      const id = get().planning?.sprint?.id;
      if (!id) return false;
      const send = inSprint ? planningApi.addToSprint : planningApi.removeFromSprint;
      return get().changeWithTasks(() => send(id, [taskId]));
    },

    endSprint: (sprintId, end) => get().changeWithTasks(() => planningApi.endSprint(sprintId, end)),
  };
});
