import assert from 'node:assert/strict';
import test from 'node:test';
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join } from 'node:path';
import { once } from 'node:events';
import { createFrontendServer } from '../server.js';

const scratchRoot = fileURLToPath(new URL('../target/test-tmp/', import.meta.url));
mkdirSync(scratchRoot, { recursive: true });

for (const base of ['', '/website']) {
  test(`standalone frontend handles health, config, assets and deep links at ${base || '/'}`, async t => {
    const directory = mkdtempSync(join(scratchRoot, 'sono-web-'));
    mkdirSync(join(directory, '_app', 'immutable'), { recursive: true });
    writeFileSync(join(directory, 'service.json'), JSON.stringify({ base }));
    writeFileSync(join(directory, 'index.html'), '<html>index</html>');
    writeFileSync(join(directory, '200.html'), '<html>fallback</html>');
    writeFileSync(join(directory, '_app', 'immutable', 'app.js'), 'export {};');
    const server = createFrontendServer({ directory, env: { PUBLIC_SONO_SERVER_URL: 'https://api.example.invalid/server/', DB_PASSWORD: 'private-value' } });
    t.after(() => { server.closeAllConnections(); server.close(); rmSync(directory, { recursive: true, force: true }); });
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    const address = server.address();
    assert(address && typeof address !== 'string');
    const origin = `http://127.0.0.1:${address.port}`;
    assert.equal((await fetch(`${origin}/health`)).status, 200);
    const config = await fetch(`${origin}${base}/frontend-config.js`);
    assert.equal(config.headers.get('cache-control'), 'no-store');
    const script = await config.text();
    assert(script.includes('https://api.example.invalid/server/'));
    assert(!script.includes('private-value'));
    assert.equal(await (await fetch(`${origin}${base}/levels/example`, { headers: { Accept: 'text/html' } })).text(), '<html>fallback</html>');
    assert.equal((await fetch(`${origin}${base}/`, { method: 'HEAD' })).status, 200);
    assert.equal((await fetch(`${origin}${base}/_app/immutable/app.js`)).headers.get('cache-control'), 'public, max-age=31536000, immutable');
    for (const path of ['/api/community/levels/x', '/sonolus/info', '/_app/missing.js', '/service.json', '/%2e%2e%2fconfig.js']) {
      assert.equal((await fetch(`${origin}${base}${path}`, { headers: { Accept: 'text/html' } })).status, 404, path);
    }
    assert.equal((await fetch(`${origin}${base}/levels/example`, { method: 'POST' })).status, 405);
    if (base) assert.equal((await fetch(`${origin}/outside`)).status, 404);
  });
}
