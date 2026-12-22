import { create } from 'zustand';
import { Task, Context, Column, TohdohBoardData } from '@/types';
import { httpStorageProvider as storageProvider } from '@/lib/storage/HttpStorageProvider';
import { BoardChangedError } from '@/lib/storage/StorageProvider';
import { v4 as uuidv4 } from 'uuid';

// Saves run one at a time, in order. Each one sends the whole board, so an older save arriving
// after a newer one would undo it.
let lastSave: Promise<void> = Promise.resolve();
let waitingSave: Promise<void> | null = null; // queued, not started yet

const boardState = (data: TohdohBoardData) => ({
  tasks: data.tasks,
  contexts: data.contexts.sort((a, b) => a.position - b.position),
  columns: data.columns.sort((a, b) => a.position - b.position),
  loaded: true,
});

interface BoardState {
  tasks: Task[];
  contexts: Context[];
  columns: Column[];
  loading: boolean;
  /** True once the board was loaded from the server. */
  loaded: boolean;
  /** Tells the user that a change was not saved. */
  saveNotice: string | null;
  editMode: boolean;
  
  // Actions
  setEditMode: (editMode: boolean) => void;
  loadData: () => Promise<void>;
  save: () => Promise<void>;
  dismissSaveNotice: () => void;
  addTask: (title: string, description: string, status: string, contextId: string) => Promise<void>;
  updateTask: (task: Task) => Promise<void>;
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
}

export const useStore = create<BoardState>((set, get) => ({
  tasks: [],
  contexts: [],
  columns: [],
  loading: true,
  loaded: false,
  saveNotice: null,
  editMode: false,

  setEditMode: (editMode) => set({ editMode }),

  loadData: async () => {
    set({ loading: true });
    try {
      const data = await storageProvider.getData();
      set({ ...boardState(data), loading: false });
    } catch (error) {
      console.error('Failed to load data from server, falling back to empty state', error);
      set({ loading: false });
    }
  },

  // Sends the board as it is when the save starts, so changes made while it waits are included
  // and don't need a save of their own.
  //
  // If our copy is out of date, the change is given up and the latest board shown instead. The
  // same goes for a board that never loaded: saving it would replace the real one.
  save: () => {
    if (!waitingSave) {
      waitingSave = lastSave.then(async () => {
        waitingSave = null;
        const { tasks, contexts, columns, loaded } = get();
        try {
          if (!loaded) throw new BoardChangedError();
          await storageProvider.saveData({ tasks, contexts, columns });
        } catch {
          try {
            const latest = await storageProvider.getData();
            set({
              ...boardState(latest),
              saveNotice:
                "Your last change wasn't saved because this page was out of date. This is the latest board; please make your change again.",
            });
          } catch (error) {
            console.error('Failed to reload the board', error);
            set({
              saveNotice:
                "Your last change wasn't saved, and the latest board couldn't be loaded. Check your connection and reload the page.",
            });
          }
        }
      });
      lastSave = waitingSave;
    }
    return waitingSave;
  },

  dismissSaveNotice: () => set({ saveNotice: null }),

  addTask: async (title, description, status, contextId) => {
    const newTask: Task = {
      id: uuidv4(),
      title,
      description,
      status,
      contextId,
      createdAt: new Date().toISOString(),
      updatedAt: new Date().toISOString(),
    };
    
    const updatedTasks = [...get().tasks, newTask];
    set({ tasks: updatedTasks });
    await get().save();
  },

  updateTask: async (task) => {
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
    
    const updatedContexts = [...get().contexts, newContext].sort((a, b) => a.position - b.position);
    set({ contexts: updatedContexts });
    await get().save();
  },

  updateContext: async (context) => {
    const updatedContexts = get().contexts.map(c => c.id === context.id ? context : c).sort((a, b) => a.position - b.position);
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
    }).sort((a, b) => a.position - b.position);
    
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
    
    const updatedColumns = [...get().columns, newColumn].sort((a, b) => a.position - b.position);
    set({ columns: updatedColumns });
    await get().save();
  },

  updateColumn: async (column) => {
    const updatedColumns = get().columns.map(c => c.id === column.id ? column : c).sort((a, b) => a.position - b.position);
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
    }).sort((a, b) => a.position - b.position);
    
    set({ columns: updatedColumns });
    await get().save();
  },
}));
