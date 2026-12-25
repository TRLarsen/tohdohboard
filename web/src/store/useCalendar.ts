import { create } from 'zustand';
import type { BlockChanges, CalendarEvent, EventsData, NewBlock, NewWork, RepeatScope, TimeBlock, WorkChanges, WorkSession } from '@/types';
import { dayOf, entryKey, toRfc3339 } from '@/lib/calendar';
import { blocksApi } from '@/lib/storage/blocksApi';
import { RefusedError } from '@/lib/storage/request';
import { useFocus } from './useFocus';
import { useStore } from './useStore';

const CHANGE_FAILED = "Your change to the calendar couldn't be saved. Check your connection and try again.";

// Requests run one at a time. Otherwise an older answer could arrive last and replace a newer one.
let lastRequest: Promise<unknown> = Promise.resolve();
// Changes that are shown, but not saved yet. Answers from before them would undo them on the screen.
let unsaved = 0;
let nextTemporaryId = 0;
// The request for events that is waiting for an answer, or about to be sent.
let eventsRequest = new AbortController();

const entriesOf = (block: TimeBlock, scope?: RepeatScope) =>
  (block.repeat && scope ? { date: dayOf(block.time), scope } : undefined);

interface CalendarState {
  /** The blocks in the period that is shown. */
  blocks: TimeBlock[];
  /** When tasks were being worked on in that period. */
  sessions: WorkSession[];
  /** What is known about that period from Google Calendar. Null until the server has answered. */
  google: EventsData | null;
  /** Whether `google` is about this period. It is still about the last one while Google is being read. */
  eventsState: 'loading' | 'loaded' | 'failed';
  period: { start: Date; end: Date } | null;
  loadFailed: boolean;

  /** Shows another period. */
  show: (start: Date, end: Date) => Promise<void>;
  load: () => Promise<void>;
  /** Reads the events apart from the rest, because Google can take long to answer. */
  loadEvents: () => Promise<void>;
  /** Each of these shows the change at once. If saving it fails, they tell the user, undo it and return false. */
  add: (block: NewBlock) => Promise<boolean>;
  /** `scope` says which entries to change if the block repeats. */
  change: (block: TimeBlock, changes: BlockChanges, scope?: RepeatScope) => Promise<boolean>;
  remove: (block: TimeBlock, scope?: RepeatScope) => Promise<boolean>;
  /**
   * These correct worked time. What counts of it depends on the other tasks, so they show the change
   * when the server has answered. If saving it fails, they tell the user and return false.
   */
  addWork: (work: NewWork) => Promise<boolean>;
  changeWork: (id: string, changes: WorkChanges) => Promise<boolean>;
  removeWork: (id: string) => Promise<boolean>;
  /** Sets which swimlanes the events with this title in this calendar focus. Shown when saved. */
  setEventLanes: (event: CalendarEvent, contextIds: string[]) => Promise<boolean>;
}

export const useCalendar = create<CalendarState>((set, get) => {
  const inOrder = <T>(request: () => Promise<T>): Promise<T> => {
    const result = lastRequest.then(request);
    lastRequest = result.catch(() => {}); // the caller handles it
    return result;
  };

  const save = async (blocks: TimeBlock[], request: () => Promise<unknown>) => {
    set({ blocks });
    unsaved++;
    try {
      await inOrder(request);
      return true;
    } catch (error) {
      console.error('Failed to change the calendar', error);
      useStore.setState({ saveNotice: error instanceof RefusedError ? error.message : CHANGE_FAILED });
      // Such as a swimlane or a task that was deleted on another device.
      if (error instanceof RefusedError) useStore.getState().refresh();
      return false;
    } finally {
      unsaved--;
      get().load();
      useFocus.getState().load();
    }
  };

  return {
    blocks: [],
    sessions: [],
    google: null,
    eventsState: 'loading',
    period: null,
    loadFailed: false,

    show: (start, end) => {
      set({ period: { start, end }, eventsState: 'loading' });
      get().loadEvents();
      return get().load();
    },

    load: () => inOrder(async () => {
      const { period } = get();
      if (!period) return;
      try {
        const span = [toRfc3339(period.start), toRfc3339(period.end)] as const;
        const [blocks, sessions] = await Promise.all([blocksApi.get(...span), blocksApi.worked(...span)]);
        if (get().period === period) set({ sessions, loadFailed: false, ...(unsaved === 0 && { blocks }) });
      } catch (error) {
        console.error('Failed to load the calendar', error);
        set({ loadFailed: true });
      }
    }),

    loadEvents: async () => {
      const { period } = get();
      if (!period) return;
      // Requests for periods that are no longer shown would hold up the others.
      eventsRequest.abort();
      eventsRequest = new AbortController();
      const { signal } = eventsRequest;
      try {
        // Stepping quickly through periods asks only for the last one.
        await new Promise(resolve => setTimeout(resolve, 150));
        if (signal.aborted) return;
        const google = await blocksApi.events(toRfc3339(period.start), toRfc3339(period.end), signal);
        if (!signal.aborted) set({ google, eventsState: 'loaded' });
      } catch (error) {
        if (signal.aborted) return;
        console.error('Failed to load the events', error);
        set({ eventsState: 'failed' });
      }
    },

    add: (block) => {
      const now = new Date().toISOString();
      const task = useStore.getState().tasks.find(t => t.id === block.taskId);
      const shown = { ...block, id: `unsaved-${nextTemporaryId++}`, title: task?.title ?? block.title ?? '', createdAt: now, updatedAt: now };
      // The server has to know the task and the swimlanes, so it gets unsaved board changes first.
      const request = async () => {
        if (block.taskId || block.contextIds) await useStore.getState().flushInOrder();
        await blocksApi.add(block);
      };
      return save([...get().blocks, shown], request);
    },

    // The later entries of a repeating block follow with the server's answer.
    change: (block, changes, scope) => {
      const key = entryKey(block);
      return save(
        get().blocks.map(b => (entryKey(b) === key ? { ...b, ...changes } : b)),
        async () => {
          if (changes.contextIds) await useStore.getState().flushInOrder();
          await blocksApi.change(block.id, changes, entriesOf(block, scope));
        },
      );
    },

    remove: (block, scope) => {
      const key = entryKey(block);
      return save(get().blocks.filter(b => entryKey(b) !== key), () => blocksApi.delete(block.id, entriesOf(block, scope)));
    },

    addWork: work => save(get().blocks, async () => {
      await useStore.getState().flushInOrder();
      await blocksApi.addWork(work);
    }),
    changeWork: (id, changes) => save(get().blocks, () => blocksApi.changeWork(id, changes)),
    removeWork: id => save(get().blocks, () => blocksApi.deleteWork(id)),
    setEventLanes: async ({ calendarId, title }, contextIds) => {
      const saved = await save(get().blocks, async () => {
        await useStore.getState().flushInOrder();
        await blocksApi.setEventLanes({ calendarId, title, contextIds });
      });
      const { google } = get();
      if (saved && google) {
        // Shown at once, so that opening an event again doesn't start from the old ones.
        const key = title.trim().toLowerCase();
        const events = google.events.map(e => (e.calendarId === calendarId && e.title.trim().toLowerCase() === key ? { ...e, contextIds } : e));
        set({ google: { ...google, events } });
      }
      get().loadEvents();
      return saved;
    },
  };
});
