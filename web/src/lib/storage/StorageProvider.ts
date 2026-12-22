import { Task, Context, Column, TohdohBoardData } from '@/types';

/** The stored board has changed since it was loaded, so the save was refused. */
export class BoardChangedError extends Error {
  constructor() {
    super('The board has changed since it was loaded');
    this.name = 'BoardChangedError';
  }
}

export interface StorageProvider {
  getData(): Promise<TohdohBoardData>;
  /** Throws if the board was not saved: BoardChangedError if it has changed since it was loaded. */
  saveData(data: TohdohBoardData): Promise<void>;
  
  getTasks(): Promise<Task[]>;
  saveTask(task: Task): Promise<void>;
  deleteTask(taskId: string): Promise<void>;
  
  getSwimlanes(): Promise<Context[]>;
  saveSwimlane(context: Context): Promise<void>;
  deleteSwimlane(contextId: string): Promise<void>;
  updateSwimlaneOrder(laneIds: string[]): Promise<void>;
  
  getColumns(): Promise<Column[]>;
  saveColumn(column: Column): Promise<void>;
  deleteColumn(columnId: string): Promise<void>;
  updateColumnOrder(columnIds: string[]): Promise<void>;
}
