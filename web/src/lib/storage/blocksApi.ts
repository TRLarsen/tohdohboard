import type { BlockChanges, BlocksData, NewBlock, TimeBlock } from '@/types';
import { request } from './request';

const path = (id: string) => `/blocks/${encodeURIComponent(id)}`;

/** Time blocks on the server. */
export const blocksApi = {
  /** The blocks between two RFC 3339 times. */
  get: async (start: string, end: string) =>
    (await request<BlocksData>('GET', `/blocks?${new URLSearchParams({ start, end })}`)).blocks,
  add: (block: NewBlock) => request<TimeBlock>('POST', '/blocks', block),
  change: (id: string, changes: BlockChanges) => request<TimeBlock>('PATCH', path(id), changes),
  delete: (id: string) => request<void>('DELETE', path(id)),
};
