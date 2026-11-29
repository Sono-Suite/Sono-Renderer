import { sveltekit } from '@sveltejs/kit/vite';
import tailwindcss from '@tailwindcss/vite';
import { defineConfig, loadEnv } from 'vite';

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, process.cwd(), '');
  const target = env.DEV_BACKEND_URL || 'http://127.0.0.1:39039';
  return {
    optimizeDeps: { include: ['mediabunny'], exclude: ['@ffmpeg/ffmpeg'] },
    worker: { format: 'es' },
    plugins: [tailwindcss(), sveltekit()],
    server: {
      watch: { ignored: ['**/target/**', '**/artifacts/**'] },
      proxy: {
        '/sonolus': { target, changeOrigin: true },
        '/api': { target, changeOrigin: true }
      },
      port: 5173,
      strictPort: true
    },
    preview: { port: 4173, strictPort: true }
  };
});
