import type { BlockChanges, BlocksData, EventLanes, EventsData, FocusData, NewBlock, NewWork, RepeatScope, TimeBlock, WorkChanges, WorkedData } from '@/types';
import { request } from './request';

/** Which entries of a repeating block a request is about: the one on `date`, or also the later ones. */
export interface Entries {
  date: string;
  scope: RepeatScope;
}

const path = (id: string, entries?: Entries) =>
  `/blocks/${encodeURIComponent(id)}${entries ? `?${new URLSearchParams({ ...entries })}` : ''}`;

const workPath = (id: string) => `/worked/${encodeURIComponent(id)}`;

/** Time blocks and worked time on the server. */
export const blocksApi = {
  /** The blocks between two RFC 3339 times. */
  get: async (start: string, end: string) =>
    (await request<BlocksData>('GET', `/blocks?${new URLSearchParams({ start, end })}`)).blocks,
  /** What is planned for now. */
  focus: () => request<FocusData>('GET', '/focus'),
  /** When tasks were being worked on between two RFC 3339 times. */
  worked: async (start: string, end: string) =>
    (await request<WorkedData>('GET', `/worked?${new URLSearchParams({ start, end })}`)).sessions,
  /** Events from Google Calendar between two RFC 3339 times. */
  events: (start: string, end: string, signal: AbortSignal) =>
    request<EventsData>('GET', `/events?${new URLSearchParams({ start, end })}`, undefined, signal),
  setEventLanes: (lanes: EventLanes) => request<void>('PUT', '/events/lanes', lanes),
  addWork: (work: NewWork) => request<void>('POST', '/worked', work),
  changeWork: (id: string, changes: WorkChanges) => request<void>('PATCH', workPath(id), changes),
  deleteWork: (id: string) => request<void>('DELETE', workPath(id)),
  add: (block: NewBlock) => request<TimeBlock>('POST', '/blocks', block),
  change: (id: string, changes: BlockChanges, entries?: Entries) => request<TimeBlock>('PATCH', path(id, entries), changes),
  delete: (id: string, entries?: Entries) => request<void>('DELETE', path(id, entries)),
};
