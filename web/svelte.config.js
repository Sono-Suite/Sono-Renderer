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
    // SvelteKit derives the `__sveltekit_<hash>` global from this name, and its default is Date.now()
    // evaluated on every config load. The client chunks and the prerendered shell are built from separate
    // config loads, so they can disagree and the page throws at startup. One value per build process keeps them equal.
    version: { name: (globalThis.__SONO_BUILD_VERSION ??= Date.now().toString()) },
    // Catch-all routes are handled by the generated SPA fallback at runtime.
    prerender: { handleUnseenRoutes: 'ignore' }
  }
};

export default config;
