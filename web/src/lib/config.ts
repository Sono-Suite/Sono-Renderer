import { env } from '$env/dynamic/public';

declare global {
  var __SONO_CONFIG__: Record<string, string> | undefined;
}

export function publicSetting(name: `PUBLIC_${string}`): string | undefined {
  // The SvelteKit public env object is absent when no PUBLIC_ variable was present at build time, and
  // reading a key from it would throw. Treat that as unset so the documented defaults apply.
  return globalThis.__SONO_CONFIG__?.[name] ?? env?.[name];
}

export function backendUrl(path: string): string {
  const base = (publicSetting('PUBLIC_SONO_SERVER_URL') ?? '/').trim();
  if (!/^\/(?!\/)/.test(base) && !/^https?:\/\//.test(base)) {
    throw new Error('PUBLIC_SONO_SERVER_URL must be HTTP(S) or root-relative.');
  }
  const parsed = new URL(base, 'http://validation.invalid');
  if (parsed.username || parsed.password || parsed.search || parsed.hash) {
    throw new Error('Backend URL cannot contain credentials, query, or fragment.');
  }
  return `${base.replace(/\/+$/, '')}/${path.replace(/^\/+/, '')}`;
}

// Protocol resources may be root-relative (already containing the API base).
export function backendResourceUrl(value: string): string {
  return new URL(value, new URL(backendUrl(''), globalThis.location?.origin ?? 'http://localhost')).href;
}
