import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import test from 'node:test';

// The export borrows the preview's renderer session. These read source text, like the other page tests,
// because the client cannot be imported outside the bundler.
const read = (path: string) => readFileSync(new URL(`../src/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');

test('a lent session holds page requests, ignores page cancellation and outlives the page', () => {
  const client = read('lib/renderer/client.ts');
  assert.match(client, /if \(this\.lent\) return this\.lent\.then\(\(\) => this\.send\(type, payload, transfer\)\);/);
  assert.match(client, /cancelPending\(\): void \{\n\s*if \(this\.lent\) return;/);
  assert.match(client, /dispose\(\): void \{[\s\S]*?if \(this\.lent\) \{\n\s*this\.disposeRequested = true;/);
});

test('the export uses the preview session from a clean playback state, without loading the files again', () => {
  const exporter = read('lib/renderer/worker-export.ts');
  assert.match(exporter, /if \(shared\) \{[\s\S]*?await client\.reset\(\);\n\s*\} else \{[\s\S]*?await client\.loadResources\(/);
  assert.match(exporter, /if \(!shared\) await client\.loadPresentation\(/);
  assert.match(read('routes/(site)/_site/renderer/+page.svelte'), /await ensureFilesLoaded\(\);\n\s*const result = await exportManager\.start\(exportFiles, exportSettings, base, fileHandle, client\);/);
  assert.match(read('lib/renderer/export-manager.ts'), /worker\.terminate\(\); loan\?\.release\(\);/);
});
