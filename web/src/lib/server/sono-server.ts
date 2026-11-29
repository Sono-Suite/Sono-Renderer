import { env } from '$env/dynamic/private';
import { z } from 'zod';
import { createSonoClient } from '../api/client.ts';

// This directory and private environment imports enforce server-only access.
// Pass SvelteKit event.fetch from future server loads/actions.
export function createServerSonoClient(requestFetch: typeof fetch = globalThis.fetch) {
  return createSonoClient({
    baseUrl: z.url().parse(env.SONO_SERVER_URL ?? 'http://127.0.0.1:39039/'),
    timeoutMs: z.coerce.number().int().positive().parse(env.SONO_REQUEST_TIMEOUT_MS ?? 10000),
    fetch: requestFetch
  });
}
