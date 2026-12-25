import { apiBase } from './apiBase';

/** The server turned a request down. The message is meant for the user. */
export class RefusedError extends Error {}

/** Sends a request to one of the server's actions and returns its answer. */
export async function request<T>(method: string, path: string, body?: object, signal?: AbortSignal): Promise<T> {
  const response = await fetch(`${apiBase()}${path}`, {
    method,
    cache: 'no-store',
    signal,
    ...(body && { headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) }),
  });
  if (response.status === 404 || response.status === 422) {
    throw new RefusedError((await response.text()).trim());
  }
  if (!response.ok) {
    throw new Error(`${method} ${path} failed: ${response.statusText}`);
  }
  return response.status === 204 ? (undefined as T) : response.json();
}
