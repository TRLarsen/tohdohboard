import { create } from 'zustand';
import type { FocusData } from '@/types';
import { isEqual } from '@/lib/mergeBoards';
import { blocksApi } from '@/lib/storage/blocksApi';

// Whether swimlanes are focused is a view preference of this device.
const OFF_KEY = 'tohdohboard-focus-off';

function readIsOn(): boolean {
  try {
    return typeof window === 'undefined' || localStorage.getItem(OFF_KEY) !== 'true';
  } catch {
    return true;
  }
}

const NOTHING: FocusData = { contextIds: [], reasons: [] };

// Answers can arrive in another order than they were asked for. Older ones than the last that counted
// are ignored.
let newestLoad = 0;
let lastCounted = 0;

interface FocusState {
  /** What is planned for now. */
  focus: FocusData;
  isOn: boolean;
  /** Swimlanes that the user folded or unfolded by hand since the focus last changed. */
  toggledLanes: string[];

  setIsOn: (isOn: boolean) => void;
  toggleLane: (contextId: string) => void;
  load: () => Promise<void>;
  /** Ignores the answers that are still on their way. */
  cancelLoads: () => void;
}

export const useFocus = create<FocusState>((set, get) => ({
  focus: NOTHING,
  isOn: readIsOn(),
  toggledLanes: [],

  setIsOn: (isOn) => {
    set({ isOn, toggledLanes: [] });
    try {
      localStorage.setItem(OFF_KEY, String(!isOn));
    } catch {
      // Storage unavailable (e.g. private mode): keep the in-memory state only.
    }
  },

  toggleLane: (contextId) => {
    const { toggledLanes } = get();
    set({
      toggledLanes: toggledLanes.includes(contextId)
        ? toggledLanes.filter(id => id !== contextId)
        : [...toggledLanes, contextId],
    });
  },

  load: async () => {
    const load = ++newestLoad;
    try {
      const focus = await blocksApi.focus();
      if (load <= lastCounted) return;
      lastCounted = load;
      const old = get().focus;
      if (isEqual(old, focus)) return;
      set({ focus, ...(!isEqual(old.contextIds, focus.contextIds) && { toggledLanes: [] }) });
    } catch (error) {
      // Not worth a message: it is asked again soon.
      console.error('Failed to load the focus', error);
      // Without an answer, what is over still ends.
      if (load > lastCounted && get().focus.reasons.every(r => new Date(r.end) <= new Date())) {
        set({ focus: NOTHING, toggledLanes: [] });
      }
    }
  },

  cancelLoads: () => {
    lastCounted = newestLoad;
  },
}));
