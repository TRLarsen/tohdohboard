import type { ArchivedTask, TohdohBoardData } from '@/types';

/** The stored board has changed since it was loaded, so the save was refused. */
export class BoardChangedError extends Error {
  constructor() {
    super('The board has changed since it was loaded');
    this.name = 'BoardChangedError';
  }
}

/** The board and its archive on the server. */
export class HttpStorageProvider {
  // Version (ETag) of the board our copy is based on. Null before the first load, and with
  // servers that don't send versions; saves then overwrite unconditionally.
  private version: string | null = null;

  private getApiBase(): string {
    // `npm run dev` serves the app on its own port. The built app comes from the server itself.
    if (process.env.NODE_ENV === 'development') {
      return `http://${window.location.hostname}:3001/api`;
    }
    return '/api';
  }

  private getApiUrl(): string {
    return `${this.getApiBase()}/data`;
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

  /** Throws if the board was not saved: BoardChangedError if it has changed since it was loaded. */
  async saveData(data: TohdohBoardData): Promise<void> {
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
  }

  /** Archived tasks, newest first. */
  async getArchive(): Promise<ArchivedTask[]> {
    const response = await fetch(`${this.getApiBase()}/archive`, { cache: 'no-store' });
    if (!response.ok) {
      throw new Error(`Failed to fetch archive: ${response.statusText}`);
    }
    return (await response.json()).tasks;
  }

  /** Moves tasks from the board to the archive. The board has to be loaded again afterwards. */
  async archiveTasks(taskIds: string[]): Promise<void> {
    await this.postTaskIds('/archive', taskIds);
  }

  /** Moves archived tasks back onto the board, which has to be loaded again afterwards. */
  async restoreTasks(taskIds: string[]): Promise<void> {
    await this.postTaskIds('/archive/restore', taskIds);
  }

  private async postTaskIds(path: string, taskIds: string[]): Promise<void> {
    const response = await fetch(`${this.getApiBase()}${path}`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ taskIds }),
    });
    if (!response.ok) {
      throw new Error(`POST ${path} failed: ${response.statusText}`);
    }
  }
}

export const httpStorageProvider = new HttpStorageProvider();
