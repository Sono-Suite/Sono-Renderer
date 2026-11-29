import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

import { frontendBase } from './base-path.js';
const base = frontendBase();

/** @type {import('@sveltejs/kit').Config} */
const config = {
  preprocess: vitePreprocess(),
  kit: {
    adapter: adapter({ fallback: '200.html' }),
    paths: { base },
    // Catch-all routes are handled by the generated SPA fallback at runtime.
    prerender: { handleUnseenRoutes: 'ignore' }
  }
};

export default config;
