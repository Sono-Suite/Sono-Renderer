import { copyFileSync, existsSync, readFileSync, writeFileSync } from 'node:fs';
import { frontendBase } from '../base-path.js';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

// SvelteKit prerenders the hostname-routed internal entry as _site.html.
// The standalone static server uses a stable index.html.
const output = fileURLToPath(new URL('../build/', import.meta.url));
const base = frontendBase();
writeFileSync(resolve(output, 'service.json'), JSON.stringify({ base }));
const index = resolve(output, 'index.html');
if (!existsSync(index)) {
  const siteShell = resolve(output, '_site.html');
  if (!existsSync(siteShell)) throw new Error('SvelteKit did not generate the personal site shell.');
  copyFileSync(siteShell, index);
}

// The adapter's SPA fallback is emitted at the origin root with base="".
// Adjust the fallback's asset and router base for the frontend mount.
for (const file of [index, resolve(output, '200.html')]) {
  const html = readFileSync(file, 'utf8')
    .replace(/(["'])\.?\/_app\//g, `$1${base}/_app/`)
    .replace(/src="(?:\.?\/)?frontend-config\.js"/g, `src="${base}/frontend-config.js"`)
    .replace('base: new URL(".", location).pathname.slice(0, -1),', `base: "${base}",`)
    .replace('base: "",', `base: "${base}",`);
  writeFileSync(file, html);
}

for (const artifact of [index, resolve(output, '200.html'), resolve(output, '_app')]) {
  if (!existsSync(artifact)) throw new Error(`Missing SvelteKit static artifact: ${artifact}`);
}
