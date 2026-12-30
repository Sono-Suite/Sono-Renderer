import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import test from 'node:test';
import {
  PJSEKAI_BACKGROUND_ASSETS,
  pjsekaiBackgroundAllowed,
  pjsekaiBackgroundAssetUrl,
  pjsekaiBackgroundKey
} from '../src/lib/renderer/pjsekai-background.ts';
import { RESOURCE_NEXT_SEKAI_DEFAULT, RESOURCE_NONE } from '../src/lib/renderer/resource-archive.ts';

const webDir = join(dirname(fileURLToPath(import.meta.url)), '..');
const servedDir = join(webDir, 'static', 'pjsekai-background');
const canonicalDir = join(webDir, '..', 'assets', 'pjsekai-background');

function sha256(path: string): string {
  return createHash('sha256').update(readFileSync(path)).digest('hex');
}

test('the served copies of the generated-background assets match the canonical assets', () => {
  for (const name of PJSEKAI_BACKGROUND_ASSETS) {
    const served = join(servedDir, name);
    const canonical = join(canonicalDir, name);
    assert.ok(existsSync(served), `missing served asset ${name}`);
    assert.ok(existsSync(canonical), `missing canonical asset ${name}`);
    assert.equal(sha256(served), sha256(canonical), `${name} differs between web/static and assets/`);
  }
});

test('the served folder holds exactly the assets the generator uses', () => {
  assert.deepEqual(readdirSync(servedDir).sort(), [...PJSEKAI_BACKGROUND_ASSETS].sort());
});

test('asset URLs follow the renderer base-path convention', () => {
  assert.equal(pjsekaiBackgroundAssetUrl('', 'mask.png'), '/pjsekai-background/mask.png');
  assert.equal(pjsekaiBackgroundAssetUrl('/sono/', 'frame.png'), '/sono/pjsekai-background/frame.png');
});

test('the generated background is allowed only for the Next SEKAI default background', () => {
  assert.equal(pjsekaiBackgroundAllowed(RESOURCE_NEXT_SEKAI_DEFAULT), true);
  assert.equal(pjsekaiBackgroundAllowed(RESOURCE_NONE), false);
  assert.equal(pjsekaiBackgroundAllowed('some-background'), false);
  assert.equal(pjsekaiBackgroundAllowed(null), false);
});

test('the cache key is empty when off and changes with the jacket', () => {
  assert.equal(pjsekaiBackgroundKey(null), '');
  const jacket = { name: 'a.png', size: 10, lastModified: 1 };
  const key = pjsekaiBackgroundKey(jacket);
  assert.notEqual(key, '');
  assert.notEqual(pjsekaiBackgroundKey({ ...jacket, name: 'b.png' }), key);
  assert.notEqual(pjsekaiBackgroundKey({ ...jacket, size: 11 }), key);
  assert.notEqual(pjsekaiBackgroundKey({ ...jacket, lastModified: 2 }), key);
});

test('preview, reload and export all apply the generated background after loading resources', () => {
  const read = (path: string) => readFileSync(join(webDir, path), 'utf8');
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /await client\.loadResources\(activeResources, '', resourceSelectionSnapshot\(\), bundledNextSekai\(\)\);\s*if \(activePjsekaiJacket\) await client\.setPjsekaiBackground\(activePjsekaiJacket\);/);
  assert.match(page, /pjsekaiBackground: activePjsekaiJacket/);
  assert.match(page, /loadedFiles\?\.pjsekai !== pjsekaiKey/);
  const exportSource = read('src/lib/renderer/worker-export.ts');
  assert.match(exportSource, /await client\.loadResources\(activeResources[^\n]*\n\s*if \(files\.pjsekaiBackground\) await client\.setPjsekaiBackground\(files\.pjsekaiBackground\);/);
});
