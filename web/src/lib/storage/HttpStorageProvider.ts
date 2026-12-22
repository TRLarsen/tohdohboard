import { TohdohBoardData, Task, Context, Column } from '@/types';
import { BoardChangedError, StorageProvider } from './StorageProvider';

export class HttpStorageProvider implements StorageProvider {
  // Version (ETag) of the board our copy is based on. Null before the first load, and with
  // servers that don't send versions; saves then overwrite unconditionally.
  private version: string | null = null;

  private getApiUrl(): string {
    if (typeof window !== 'undefined') {
      return `http://${window.location.hostname}:3001/api/data`;
    }
    return 'http://127.0.0.1:3001/api/data';
  }

  async getData(): Promise<TohdohBoardData> {
    const response = await fetch(this.getApiUrl(), {
      cache: 'no-store'
    });
    if (!response.ok) {
      throw new Error(`Failed to fetch data: ${response.statusText}`);
    }
    const data = await response.json();
    this.version = response.headers.get('ETag');
    return data;
  }

  async saveData(data: TohdohBoardData): Promise<void> {
    try {
      const response = await fetch(this.getApiUrl(), {
        method: 'PUT',
        headers: {
          'Content-Type': 'application/json',
          ...(this.version && { 'If-Match': this.version }),
        },
        body: JSON.stringify(data),
      });
      if (response.status === 412) {
        throw new BoardChangedError();
      }
      if (!response.ok) {
        throw new Error(`Failed to save data: ${response.statusText}`);
      }
      this.version = response.headers.get('ETag') ?? this.version;
    } catch (error) {
      if (error instanceof BoardChangedError) throw error;
      console.error('Error saving to backend:', error);
    }
  }

  async getTasks(): Promise<Task[]> {
    const data = await this.getData();
    return data.tasks;
  }

  async saveTask(task: Task): Promise<void> {
    const data = await this.getData();
    const index = data.tasks.findIndex(t => t.id === task.id);
    if (index !== -1) {
      data.tasks[index] = task;
    } else {
      data.tasks.push(task);
    }
    await this.saveData(data);
  }

  async deleteTask(taskId: string): Promise<void> {
    const data = await this.getData();
    data.tasks = data.tasks.filter(t => t.id !== taskId);
    await this.saveData(data);
  }

  async getSwimlanes(): Promise<Context[]> {
    const data = await this.getData();
    return data.contexts;
  }

  async saveSwimlane(context: Context): Promise<void> {
    const data = await this.getData();
    const index = data.contexts.findIndex(c => c.id === context.id);
    if (index !== -1) {
      data.contexts[index] = context;
    } else {
      data.contexts.push(context);
    }
    await this.saveData(data);
  }

  async deleteSwimlane(contextId: string): Promise<void> {
    const data = await this.getData();
    data.contexts = data.contexts.filter(c => c.id !== contextId);
    data.tasks = data.tasks.filter(t => t.contextId !== contextId);
    await this.saveData(data);
  }

  async updateSwimlaneOrder(laneIds: string[]): Promise<void> {
    try {
      const data = await this.getData();
      const updatedContexts = data.contexts.map(c => {
        const index = laneIds.indexOf(c.id);
        return { ...c, position: index !== -1 ? index : c.position };
      });
      await this.saveData({ ...data, contexts: updatedContexts });
    } catch (error) {
      console.error('Failed to update swimlane order:', error);
    }
  }

  async getColumns(): Promise<Column[]> {
    const data = await this.getData();
    return data.columns;
  }

  async saveColumn(column: Column): Promise<void> {
    const data = await this.getData();
    const index = data.columns.findIndex(c => c.id === column.id);
    if (index !== -1) {
      data.columns[index] = column;
    } else {
      data.columns.push(column);
    }
    await this.saveData(data);
  }

  async deleteColumn(columnId: string): Promise<void> {
    const data = await this.getData();
    data.columns = data.columns.filter(c => c.id !== columnId);
    data.tasks = data.tasks.filter(t => t.status !== columnId);
    await this.saveData(data);
  }

  async updateColumnOrder(columnIds: string[]): Promise<void> {
    try {
      const data = await this.getData();
      const updatedColumns = data.columns.map(c => {
        const index = columnIds.indexOf(c.id);
        return { ...c, position: index !== -1 ? index : c.position };
      });
      await this.saveData({ ...data, columns: updatedColumns });
    } catch (error) {
      console.error('Failed to update column order:', error);
    }
  }
}

export const httpStorageProvider = new HttpStorageProvider();
