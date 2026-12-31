import type { NewTaskRepeat, RepeatsData } from '@/types';
import { request } from './request';

const path = (taskId: string) => `/tasks/${encodeURIComponent(taskId)}/repeat`;

/** Tasks that come back as a new card. Every request returns all of them. */
export const repeatsApi = {
  /** Adds the cards that are due to the board first. */
  get: () => request<RepeatsData>('GET', '/repeats'),
  set: (taskId: string, repeat: NewTaskRepeat) => request<RepeatsData>('PUT', path(taskId), repeat),
  stop: (taskId: string) => request<RepeatsData>('DELETE', path(taskId)),
};
