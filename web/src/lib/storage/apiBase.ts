/** Where the server's API is. */
export function apiBase(): string {
  // `npm run dev` serves the app on its own port. The built app comes from the server itself.
  if (process.env.NODE_ENV === 'development') {
    return `http://${window.location.hostname}:3001/api`;
  }
  return '/api';
}
