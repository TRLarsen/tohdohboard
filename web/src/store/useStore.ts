import { create } from 'zustand';
import { Task, Context, Column, ArchivedTask, TohdohBoardData } from '@/types';
import { BoardChangedError, httpStorageProvider as storageProvider } from '@/lib/storage/HttpStorageProvider';
import { withFields, type TaskFields } from '@/lib/board';
import { isEqual, mergeBoards } from '@/lib/mergeBoards';
import { v4 as uuidv4 } from 'uuid';

// Saves run one at a time, in order. Each one sends the whole board, so an older save arriving
// after a newer one would undo it.
let lastSave: Promise<void> = Promise.resolve();
let waitingSave: Promise<void> | null = null; // queued, not started yet

let refreshing: Promise<void> | null = null; // queued or running

// The board as last loaded from or saved to the server. What differs from it was changed here and
// is not saved yet. Null until the first load succeeds.
let synced: TohdohBoardData | null = null;

// A missing position counts as 0, as in the CLI.
const byPosition = (a: { position?: number }, b: { position?: number }) => (a.position ?? 0) - (b.position ?? 0);

const sorted = (data: TohdohBoardData): TohdohBoardData => ({
  ...data,
  contexts: data.contexts.sort(byPosition),
  columns: data.columns.sort(byPosition),
});

/** The parts of the board that this app shows and edits. */
const shown = ({ tasks, contexts, columns }: TohdohBoardData) => ({ tasks, contexts, columns });

const EMPTY: TohdohBoardData = { tasks: [], contexts: [], columns: [] };

const SAVE_FAILED = "Your last change couldn't be saved. The app will try again with your next change.";
const ARCHIVE_FAILED = "The archive couldn't be changed. Check your connection and try again.";
const NEVER_LOADED = "Your last change wasn't saved because the board hadn't loaded. This is the latest board; please make your change again.";
const refusedNotice = (items: string[]) =>
  `Also changed on another device: ${items.join(', ')}. Your change there wasn't saved. This is the latest version; please make your change again.`;

// Which swimlanes are collapsed is a view preference of this device, so it is not part of the board.
const COLLAPSED_LANES_KEY = 'tohdohboard-collapsed-lanes';

function readCollapsedLanes(): string[] {
  try {
    return typeof window === 'undefined' ? [] : JSON.parse(localStorage.getItem(COLLAPSED_LANES_KEY) || '[]');
  } catch {
    return [];
  }
}

interface BoardState {
  tasks: Task[];
  contexts: Context[];
  columns: Column[];
  loading: boolean;
  /** Tells the user that a change was not saved. */
  saveNotice: string | null;
  /** Goes up whenever the server has a board we didn't know before. */
  serverChanges: number;
  editMode: boolean;
  collapsedLanes: string[];
  archiveOpen: boolean;
  /** Null until loaded. */
  archivedTasks: ArchivedTask[] | null;
  archiveLoadFailed: boolean;
  
  // Actions
  setEditMode: (editMode: boolean) => void;
  loadData: () => Promise<void>;
  board: () => TohdohBoardData;
  sync: () => Promise<void>;
  flush: () => Promise<void>;
  save: () => Promise<void>;
  refresh: () => Promise<void>;
  dismissSaveNotice: () => void;
  /** Returns the new task's id at once; the task is saved in the background. */
  addTask: (fields: TaskFields) => string;
  /** `openedAs` is the task as it was when the user started editing it. */
  updateTask: (task: Task, openedAs?: Task) => Promise<void>;
  deleteTask: (taskId: string) => Promise<void>;
  moveTask: (taskId: string, status: string, contextId: string) => Promise<void>;
  
  addContext: (name: string) => Promise<void>;
  updateContext: (context: Context) => Promise<void>;
  deleteContext: (contextId: string) => Promise<void>;
  updateSwimlaneOrder: (laneIds: string[]) => Promise<void>;

  addColumn: (name: string) => Promise<void>;
  updateColumn: (column: Column) => Promise<void>;
  deleteColumn: (columnId: string) => Promise<void>;
  updateColumnOrder: (columnIds: string[]) => Promise<void>;

  toggleLaneCollapsed: (contextId: string) => void;

  setArchiveOpen: (open: boolean) => void;
  loadArchive: () => Promise<void>;
  changeOnServer: (request: () => Promise<void>) => Promise<void>;
  /** Saves whatever is not saved yet, after the saves before it; throws if that fails. */
  flushInOrder: () => Promise<void>;
  changeArchive: (request: () => Promise<void>) => Promise<void>;
  archiveTasks: (taskIds: string[]) => Promise<void>;
  restoreTasks: (taskIds: string[]) => Promise<void>;
}

export const useStore = create<BoardState>((set, get) => ({
  tasks: [],
  contexts: [],
  columns: [],
  loading: true,
  saveNotice: null,
  serverChanges: 0,
  editMode: false,
  collapsedLanes: readCollapsedLanes(),
  archiveOpen: false,
  archivedTasks: null,
  archiveLoadFailed: false,

  setEditMode: (editMode) => set({ editMode }),

  loadData: async () => {
    set({ loading: true });
    try {
      synced = sorted(await storageProvider.getData());
      set({ ...shown(synced), loading: false, serverChanges: get().serverChanges + 1 });
    } catch (error) {
      console.error('Failed to load data from server, falling back to empty state', error);
      set({ loading: false });
    }
  },

  // Includes what other apps store on the board and this one doesn't know about, so that saving
  // doesn't erase it.
  board: () => ({ ...synced, ...shown(get()) }),

  // Loads the latest board and reapplies the changes made here that are not saved yet. Must run
  // inside the save queue, so that it can't overlap a save.
  sync: async () => {
    const latest = sorted(await storageProvider.getData());
    const local = get().board();
    if (synced) {
      const { board, refused } = mergeBoards(synced, local, latest);
      set({ ...shown(board), ...(refused.length > 0 && { saveNotice: refusedNotice(refused) }) });
    } else {
      // Without a loaded board there is nothing to compare with.
      set({ ...shown(latest), ...(!isEqual(local, EMPTY) && { saveNotice: NEVER_LOADED }) });
    }
    if (!isEqual(synced, latest)) set({ serverChanges: get().serverChanges + 1 });
    synced = latest;
  },

  // Saves whatever is not saved yet; throws if that fails. Must run inside the save queue.
  flush: async () => {
    // Never save a board that didn't load: it would replace the real one.
    if (!synced) await get().sync();
    for (let attempt = 0; !isEqual(get().board(), synced); attempt++) {
      const board = get().board();
      try {
        await storageProvider.saveData(board);
        synced = board;
        set({ serverChanges: get().serverChanges + 1 });
        break;
      } catch (error) {
        if (!(error instanceof BoardChangedError) || attempt === 4) throw error;
        await get().sync();
      }
    }
    if (get().saveNotice === SAVE_FAILED) set({ saveNotice: null });
  },

  // Sends the board as it is when the save starts, so changes made while it waits are included
  // and don't need a save of their own.
  save: () => {
    if (!waitingSave) {
      waitingSave = lastSave.then(async () => {
        waitingSave = null;
        try {
          await get().flush();
        } catch (error) {
          console.error('Failed to save the board', error);
          set({ saveNotice: SAVE_FAILED });
        }
      });
      lastSave = waitingSave;
    }
    return waitingSave;
  },

  // Picks up changes made elsewhere, and saves changes made here that couldn't be saved before.
  refresh: () => {
    if (get().loading) return Promise.resolve();
    if (!refreshing) {
      refreshing = lastSave.then(async () => {
        try {
          await get().sync();
          if (!isEqual(get().board(), synced)) get().save();
          if (get().archiveOpen) get().loadArchive();
        } catch (error) {
          // Not worth a message: nothing was lost, and the next save checks the version anyway.
          console.error('Failed to refresh the board', error);
        } finally {
          refreshing = null;
        }
      });
      lastSave = refreshing;
    }
    return refreshing;
  },

  dismissSaveNotice: () => set({ saveNotice: null }),

  addTask: (fields) => {
    const newTask: Task = withFields({
      id: uuidv4(),
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
    }, fields);

    set({ tasks: [...get().tasks, newTask] });
    get().save();
    return newTask.id;
  },

  updateTask: async (task, openedAs) => {
    // The latest board may have arrived while the user was editing.
    if (openedAs && !isEqual(get().tasks.find(t => t.id === task.id), openedAs)) {
      set({ saveNotice: refusedNotice([`“${openedAs.title}”`]) });
      return;
    }
    const updatedTask = { ...task, updatedAt: new Date().toISOString() };
    const updatedTasks = get().tasks.map(t => t.id === task.id ? updatedTask : t);
    set({ tasks: updatedTasks });
    await get().save();
  },

  deleteTask: async (taskId) => {
    const updatedTasks = get().tasks.filter(t => t.id !== taskId);
    set({ tasks: updatedTasks });
    await get().save();
  },

  moveTask: async (taskId, status, contextId) => {
    const updatedTasks = get().tasks.map(t => 
      t.id === taskId ? { ...t, status, contextId, updatedAt: new Date().toISOString() } : t
    );
    set({ tasks: updatedTasks });
    await get().save();
  },

  addContext: async (name) => {
    const id = name.toLowerCase().trim().replace(/\s+/g, '-');
    if (get().contexts.find(c => c.id === id)) {
      console.error(`Context with ID "${id}" already exists.`);
      return;
    }

    const newContext: Context = {
      id,
      name,
      position: get().contexts.length,
    };
    
    const updatedContexts = [...get().contexts, newContext].sort(byPosition);
    set({ contexts: updatedContexts });
    await get().save();
  },

  updateContext: async (context) => {
    const updatedContexts = get().contexts.map(c => c.id === context.id ? context : c).sort(byPosition);
    set({ contexts: updatedContexts });
    await get().save();
  },

  deleteContext: async (contextId) => {
    const updatedContexts = get().contexts.filter(c => c.id !== contextId);
    const updatedTasks = get().tasks.filter(t => t.contextId !== contextId);
    set({ contexts: updatedContexts, tasks: updatedTasks });
    await get().save();
  },

  updateSwimlaneOrder: async (laneIds) => {
    const updatedContexts = get().contexts.map(c => {
      const index = laneIds.indexOf(c.id);
      return { ...c, position: index !== -1 ? index : c.position };
    }).sort(byPosition);
    
    set({ contexts: updatedContexts });
    await get().save();
  },

  addColumn: async (name) => {
    const id = name.toLowerCase().trim().replace(/\s+/g, '-');
    if (get().columns.find(c => c.id === id)) {
      console.error(`Column with ID "${id}" already exists.`);
      return;
    }

    const newColumn: Column = {
      id,
      name,
      position: get().columns.length,
    };
    
    const updatedColumns = [...get().columns, newColumn].sort(byPosition);
    set({ columns: updatedColumns });
    await get().save();
  },

  updateColumn: async (column) => {
    const updatedColumns = get().columns.map(c => c.id === column.id ? column : c).sort(byPosition);
    set({ columns: updatedColumns });
    await get().save();
  },

  deleteColumn: async (columnId) => {
    const updatedColumns = get().columns.filter(c => c.id !== columnId);
    set({ columns: updatedColumns });
    await get().save();
  },

  updateColumnOrder: async (columnIds) => {
    const updatedColumns = get().columns.map(c => {
      const index = columnIds.indexOf(c.id);
      return { ...c, position: index !== -1 ? index : c.position };
    }).sort(byPosition);
    
    set({ columns: updatedColumns });
    await get().save();
  },

  toggleLaneCollapsed: (contextId) => {
    const collapsed = get().collapsedLanes;
    const updated = collapsed.includes(contextId)
      ? collapsed.filter(id => id !== contextId)
      : [...collapsed, contextId];
    set({ collapsedLanes: updated });
    try {
      localStorage.setItem(COLLAPSED_LANES_KEY, JSON.stringify(updated));
    } catch {
      // Storage unavailable (e.g. private mode): keep the in-memory state only.
    }
  },

  setArchiveOpen: (archiveOpen) => {
    set({ archiveOpen, archivedTasks: null, archiveLoadFailed: false });
    if (archiveOpen) get().loadArchive();
  },

  loadArchive: async () => {
    try {
      set({ archivedTasks: await storageProvider.getArchive(), archiveLoadFailed: false });
    } catch (error) {
      console.error('Failed to load the archive', error);
      set({ archivedTasks: null, archiveLoadFailed: true });
    }
  },

  // For actions in which the server itself uses or changes the board. It needs our unsaved changes
  // first (it can't archive a task it doesn't know), and we need its board afterwards.
  changeOnServer: (request) => {
    const result = lastSave.then(async () => {
      await get().flush();
      await request();
      await get().sync();
    });
    lastSave = result.catch(() => {}); // the caller handles it; the next save still has to run
    return result;
  },

  flushInOrder: () => {
    const result = lastSave.then(() => get().flush());
    lastSave = result.catch(() => {}); // as above
    return result;
  },

  changeArchive: async (request) => {
    try {
      await get().changeOnServer(request);
    } catch (error) {
      console.error('Failed to change the archive', error);
      set({ saveNotice: ARCHIVE_FAILED });
    }
    if (get().archiveOpen) await get().loadArchive();
  },

  archiveTasks: (taskIds) => get().changeArchive(() => storageProvider.archiveTasks(taskIds)),

  restoreTasks: (taskIds) => get().changeArchive(() => storageProvider.restoreTasks(taskIds)),
}));
