import { loadEnv } from 'vite';
import { fileURLToPath } from 'node:url';

// Frontend asset/router prefix is independent of the backend API prefix.
export function frontendBase(value = process.env.WEB_BASE_PATH ?? loadEnv(process.env.NODE_ENV ?? 'production', fileURLToPath(new URL('.', import.meta.url)), 'WEB_').WEB_BASE_PATH ?? '') {
  const base = value === '/' ? '' : value.replace(/\/$/, '');
  if (base && !/^\/(?:[A-Za-z0-9_-]+\/)*[A-Za-z0-9_-]+$/.test(base)) {
    throw new Error('WEB_BASE_PATH must be empty or a path such as /website.');
  }
  return base;
}
