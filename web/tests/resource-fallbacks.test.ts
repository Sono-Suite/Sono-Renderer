import assert from 'node:assert/strict';
import test from 'node:test';
import {
  RESOURCE_BUILTIN,
  RESOURCE_NEXT_SEKAI_DEFAULT,
  RESOURCE_NONE,
  resolveResourceSelection,
  resourceFallbackNotices,
  resourceSelectionProblems,
  resourceSelectionWire,
  selectionUsesBundledDefaults,
  type ResourceCatalog,
  type ResourceSelection
} from '../src/lib/renderer/resource-archive.ts';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

const webRoot = resolve(import.meta.dirname, '..');
const read = (rel: string) => readFileSync(resolve(webRoot, rel), 'utf8');

function catalog(overrides: Partial<ResourceCatalog> = {}): ResourceCatalog {
  return {
    skins: ['custom-skin'],
    backgrounds: [],
    effects: [],
    particles: [],
    builtinSkin: true,
    bundledDefaults: true,
    ...overrides
  };
}

test('an empty optional category preselects the Next SEKAI default with the bundled engine, None otherwise', () => {
  const bundled = resolveResourceSelection(catalog(), { backgrounds: 'bg-default' });
  assert.equal(bundled.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(bundled.effects, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(bundled.particles, RESOURCE_NEXT_SEKAI_DEFAULT);
  const custom = resolveResourceSelection(catalog({ builtinSkin: false, bundledDefaults: false }), {});
  assert.equal(custom.backgrounds, RESOURCE_NONE);
  assert.equal(custom.particles, RESOURCE_NONE);
});

test('the Next SEKAI default is a valid choice only with the bundled engine, and never for the skin', () => {
  const withBundled = resolveResourceSelection(catalog({ backgrounds: ['mine'] }), {}, { backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT } as Partial<ResourceSelection>);
  assert.equal(withBundled.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.deepEqual(resourceSelectionProblems(catalog({ backgrounds: ['mine'] }), withBundled), []);
  const withoutBundled = catalog({ backgrounds: ['mine'], bundledDefaults: false });
  const kept = resolveResourceSelection(withoutBundled, {}, { backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT } as Partial<ResourceSelection>);
  assert.notEqual(kept.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT, 'without the bundled engine the choice is not kept');
});

test('a user-made choice among several items is not reported as a fallback', () => {
  const cat = catalog({ backgrounds: ['a', 'b'], effects: ['x', 'y'], particles: ['p', 'q'] });
  const defaults = { skins: 'custom-skin' };
  const selection = resolveResourceSelection(cat, defaults, { backgrounds: 'b' } as Partial<ResourceSelection>);
  assert.deepEqual(resourceFallbackNotices(cat, defaults, selection), [], 'a kept user choice is not a fallback');
  const none = { ...selection, backgrounds: RESOURCE_NONE };
  assert.deepEqual(resourceFallbackNotices(cat, defaults, none), [], 'choosing None among items is the user\'s choice');
});

test('every automatic fallback is named: Next SEKAI default, None for an empty category, the skin default, and a single item', () => {
  const cat = catalog({ backgrounds: [], effects: ['only-fx'], particles: [] });
  // Engine defaults: effects default missing from the archive; backgrounds and particles empty.
  const selection = resolveResourceSelection(cat, { effects: 'fx-default' });
  const notices = resourceFallbackNotices(cat, { effects: 'fx-default' }, selection);
  assert.ok(notices.some((text) => /Background: .*Next SEKAI default is used/.test(text)), notices.join(' | '));
  assert.ok(notices.some((text) => /Particles: .*Next SEKAI default is used/.test(text)), notices.join(' | '));
  assert.ok(notices.some((text) => /Effects: .*"only-fx".*engine default is missing/.test(text)), notices.join(' | '));
  const noBundled = resolveResourceSelection(catalog({ bundledDefaults: false, builtinSkin: false, backgrounds: [], particles: [] }), {});
  const noBundledNotices = resourceFallbackNotices(catalog({ bundledDefaults: false, builtinSkin: false }), {}, noBundled);
  assert.ok(noBundledNotices.some((text) => /Background: .*None is used/.test(text)), noBundledNotices.join(' | '));
});

test('a skin-less archive on the bundled engine falls back to the Next SEKAI default skin, with a notice', () => {
  const cat = catalog({ skins: [] });
  const selection = resolveResourceSelection(cat, {});
  assert.equal(selection.skins, RESOURCE_BUILTIN);
  assert.ok(resourceFallbackNotices(cat, {}, selection).some((text) => /Skin: .*Next SEKAI default skin is used/.test(text)));
  assert.deepEqual(resourceSelectionWire(selection).skin, '', 'the built-in skin maps to the engine default wire value');
});

test('the Next SEKAI default wire value passes through unchanged and is detected for loading', () => {
  const selection: ResourceSelection = { skins: 'custom-skin', backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT, effects: RESOURCE_NONE, particles: RESOURCE_NONE };
  assert.equal(resourceSelectionWire(selection).background, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(selectionUsesBundledDefaults(selection), true);
  assert.equal(selectionUsesBundledDefaults({ ...selection, backgrounds: RESOURCE_NONE }), false);
});

test('the picker offers the Next SEKAI default for background, effects and particles, and the skin default in the skin list', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /<option value=\{RESOURCE_NEXT_SEKAI_DEFAULT\}>Next SEKAI default<\/option>/);
  assert.match(page, /<option value=\{RESOURCE_BUILTIN\}>Next SEKAI default<\/option>/);
  assert.match(page, /resourceCatalog\.bundledDefaults/);
});

test('the preview and export both pass the bundled defaults archive when a category needs it', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /client\.loadResources\(activeResources, '', customArchive \? resourceSelection : undefined, bundledDefaultsFile \?\? undefined\)/);
  const exportSource = read('src/lib/renderer/worker-export.ts');
  assert.match(exportSource, /client\.loadResources\(activeResources, files\.skinName \?\? '', files\.resourceSelection \?\? undefined, files\.nextSekaiDefaults \?\? undefined\)/);
});

test('fallback notices are shown outside the collapsed picker and reach the preflight as a non-blocking warning', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  const notice = page.indexOf('data-resource-fallbacks');
  const picker = page.indexOf('data-settings-section="custom-resources"');
  assert.ok(notice > 0 && picker > 0 && notice < picker, 'notice must sit before the collapsible picker');
  assert.match(page, /resourceFallbackNotes: resourceNotices/);
  const preflight = read('src/lib/renderer/components/quick-render-preflight.ts');
  assert.match(preflight, /id: 'resource-fallbacks', label: 'Resource fallbacks', status: 'warn', blocking: false/);
});

test('bundled defaults are loaded in the worker before the selection that needs them', () => {
  const client = read('src/lib/renderer/client.ts');
  assert.match(client, /if \(selectionUsesBundledDefaults\(selection\)\) \{[\s\S]*?await this\.loadNextSekaiDefaults\(bundledDefaults\)/);
  assert.match(read('src/lib/renderer/renderer.worker.ts'), /case 'load_next_sekai_defaults':/);
});
