import { create } from 'zustand';
import type { NewTaskRepeat, RepeatsData, TaskRepeat } from '@/types';
import { repeatsApi } from '@/lib/storage/repeatsApi';
import { RefusedError } from '@/lib/storage/request';
import { useStore } from './useStore';

const CHANGE_FAILED = "How this task repeats couldn't be saved. Check your connection and try again.";

// Requests run one at a time. Otherwise an older answer could arrive last and replace a newer one.
let lastRequest: Promise<unknown> = Promise.resolve();

export type RepeatChange = Omit<NewTaskRepeat, 'timeZone'>;

interface RepeatsState {
  /** Null until loaded, and with servers that don't have repeating tasks yet. */
  repeats: TaskRepeat[] | null;
  load: () => Promise<void>;
  /** Makes a task repeat. Null stops it. */
  setRepeat: (taskId: string, change: RepeatChange | null) => Promise<void>;
}

export const useRepeats = create<RepeatsState>((set, get) => {
  const run = (request: () => Promise<RepeatsData>): Promise<void> => {
    const result = lastRequest.then(async () => set({ repeats: (await request()).repeats }));
    lastRequest = result.catch(() => {}); // the caller handles it
    return result;
  };

  return {
    repeats: null,

    load: async () => {
      try {
        await run(repeatsApi.get);
      } catch (error) {
        console.error('Failed to load the repeating tasks', error);
        return;
      }
      // The server may just have added a card.
      const { tasks, refresh } = useStore.getState();
      if (get().repeats?.some(r => !tasks.some(t => t.id === r.taskId))) await refresh();
    },

    setRepeat: async (taskId, change) => {
      const { timeZone } = Intl.DateTimeFormat().resolvedOptions();
      const send = () => (change ? repeatsApi.set(taskId, { ...change, timeZone }) : repeatsApi.stop(taskId));
      try {
        // The server needs the task's latest dates.
        await useStore.getState().changeOnServer(() => run(send));
      } catch (error) {
        console.error('Failed to change how a task repeats', error);
        useStore.setState({ saveNotice: error instanceof RefusedError ? error.message : CHANGE_FAILED });
        get().load();
      }
    },
  };
});
