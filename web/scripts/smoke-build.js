import assert from 'node:assert/strict';
import { cpSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { once } from 'node:events';

// Prove that the actual artifact works without source, node_modules or backend.
const root = fileURLToPath(new URL('../', import.meta.url));
const scratchRoot = join(root, 'target', 'test-tmp');
mkdirSync(scratchRoot, { recursive: true });
const isolated = mkdtempSync(join(scratchRoot, 'sono-built-web-'));
let server;
try {
  for (const name of ['build', 'server.js', 'package.json']) cpSync(join(root, name), join(isolated, name), { recursive: true });
  const { createFrontendServer } = await import(pathToFileURL(join(isolated, 'server.js')).href);
  server = createFrontendServer({ env: { PUBLIC_SONO_SERVER_URL: '/', PUBLIC_PERSONAL_HOSTS: 'sono.nexint.ca', PRIVATE_SECRET: 'must-not-be-public' } });
  server.listen(0, '127.0.0.1');
  await once(server, 'listening');
  const origin = `http://127.0.0.1:${server.address().port}`;
  assert.equal((await fetch(origin + '/health')).status, 200);
  for (const route of ['/', '/levels/test?lang=en']) {
    const response = await fetch(origin + route, { headers: { Accept: 'text/html' } });
    assert.equal(response.status, 200);
    const html = await response.text();
    assert(html.includes('src="/frontend-config.js"'));
    const js = html.match(/(?:import\(|href=)["']([^"']*\/_app\/immutable\/[^"']+\.js)/);
    assert(js, 'HTML references a production JS asset');
    assert.equal((await fetch(new URL(js[1], origin))).status, 200);
  }
  const config = await (await fetch(origin + '/frontend-config.js')).text();
  assert(config.includes('sono.nexint.ca'));
  assert(!config.includes('must-not-be-public'));
  assert.equal((await fetch(origin + '/sonolus/info')).status, 404);
  console.log('PASS: isolated production artifact, health, deep links, JS assets and runtime config; no backend or node_modules');
} finally {
  if (server) {
    server.closeAllConnections();
    await new Promise(resolve => server.close(resolve));
  }
  rmSync(isolated, { recursive: true, force: true });
}
