import { backendUrl } from '../config.ts';
import { createSonoClient } from './client.ts';

// Call from browser code when a future interface needs it. No requests on import.
export function createBrowserSonoClient(requestFetch: typeof fetch = globalThis.fetch) {
  return createSonoClient({ baseUrl: backendUrl(''), fetch: requestFetch });
}
