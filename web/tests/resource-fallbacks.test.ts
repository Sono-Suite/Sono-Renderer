import assert from 'node:assert/strict';
import test from 'node:test';
import {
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
    backgrounds: ['custom-bg', 'other-bg'],
    effects: [],
    particles: [],
    bundledSkin: true,
    bundledDefaults: true,
    ...overrides
  };
}

test('an empty category takes the Next SEKAI default with any engine when the bundled files are loaded', () => {
  const custom = resolveResourceSelection(catalog(), { backgrounds: 'some-engine-bg' });
  assert.equal(custom.effects, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(custom.particles, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(custom.backgrounds, null, 'several items and no engine default: the user chooses');
});

test('no category is ever silently None, and without the bundled files the selection stays unset', () => {
  const unbundled = catalog({ bundledDefaults: false, bundledSkin: false, particles: [] });
  const selection = resolveResourceSelection(unbundled, {});
  assert.equal(selection.particles, null);
  assert.equal(selection.effects, null);
  assert.ok(Object.values(selection).every((value) => value !== RESOURCE_NONE));
  assert.ok(resourceSelectionProblems(unbundled, selection).some((text) => /Next SEKAI defaults are not loaded/.test(text)));
});

test('the Next SEKAI default is offered for all four categories when bundled, and the skin never accepts None', () => {
  const cat = catalog({ skins: [] });
  const selection: ResourceSelection = { skins: RESOURCE_NEXT_SEKAI_DEFAULT, backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT, effects: RESOURCE_NEXT_SEKAI_DEFAULT, particles: RESOURCE_NEXT_SEKAI_DEFAULT };
  assert.deepEqual(resourceSelectionProblems(cat, selection), []);
  assert.deepEqual(resourceSelectionProblems(cat, { ...selection, skins: RESOURCE_NONE }).length, 1, 'None is not a skin');
  assert.equal(selectionUsesBundledDefaults(selection), true);
});

test('the Next SEKAI default is kept only when its bundled files are loaded', () => {
  const kept = resolveResourceSelection(catalog({ bundledDefaults: false, backgrounds: ['mine'] }), {}, { backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT } as Partial<ResourceSelection>);
  assert.notEqual(kept.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT);
});

test('a user-made choice among several items is not reported as a fallback', () => {
  const cat = catalog({ backgrounds: ['a', 'b'], effects: ['x', 'y'], particles: ['p', 'q'] });
  const defaults = { skins: 'custom-skin' };
  const selection = resolveResourceSelection(cat, defaults, { backgrounds: 'b' } as Partial<ResourceSelection>);
  assert.deepEqual(resourceFallbackNotices(cat, defaults, selection), [], 'a kept user choice is not a fallback');
  const none = { ...selection, backgrounds: RESOURCE_NONE };
  assert.deepEqual(resourceFallbackNotices(cat, defaults, none), [], "choosing None among items is the user's choice");
});

test('the None fallback message is gone: an empty category with an explicit None is not a fallback', () => {
  const cat = catalog({ backgrounds: [], effects: [], particles: [] });
  const selection: ResourceSelection = { skins: 'custom-skin', backgrounds: RESOURCE_NONE, effects: RESOURCE_NONE, particles: RESOURCE_NONE };
  assert.deepEqual(resourceFallbackNotices(cat, { skins: 'custom-skin' }, selection), []);
});

test('every automatic fallback is named: Next SEKAI default for an empty category, the skin default, and a single item', () => {
  const cat = catalog({ backgrounds: [], effects: ['only-fx'], particles: [] });
  const defaults = { effects: 'fx-default' };
  const selection = resolveResourceSelection(cat, defaults);
  const notices = resourceFallbackNotices(cat, defaults, selection);
  assert.ok(notices.some((text) => /Background: .*Next SEKAI default is used/.test(text)), notices.join(' | '));
  assert.ok(notices.some((text) => /Particles: .*Next SEKAI default is used/.test(text)), notices.join(' | '));
  assert.ok(notices.some((text) => /Effects: .*"only-fx".*engine default is missing/.test(text)), notices.join(' | '));
  const skinless = resolveResourceSelection(catalog({ skins: [] }), {});
  assert.ok(resourceFallbackNotices(catalog({ skins: [] }), {}, skinless).some((text) => /Skin: .*Next SEKAI default skin is used/.test(text)));
});

test('the Next SEKAI default skin wire value is passed through for the renderer to load the bundled skin', () => {
  const selection: ResourceSelection = { skins: RESOURCE_NEXT_SEKAI_DEFAULT, backgrounds: RESOURCE_NONE, effects: RESOURCE_NONE, particles: RESOURCE_NONE };
  assert.equal(resourceSelectionWire(selection).skin, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(resourceSelectionWire(selection).background, RESOURCE_NONE);
});

test('the Next SEKAI default wire value is detected for loading the bundled defaults', () => {
  const selection: ResourceSelection = { skins: 'custom-skin', backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT, effects: RESOURCE_NONE, particles: RESOURCE_NONE };
  assert.equal(resourceSelectionWire(selection).background, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(selectionUsesBundledDefaults(selection), true);
  assert.equal(selectionUsesBundledDefaults({ ...selection, backgrounds: RESOURCE_NONE }), false);
  assert.equal(selectionUsesBundledDefaults({ ...selection, backgrounds: 'custom-bg', skins: RESOURCE_NEXT_SEKAI_DEFAULT }), false, 'the skin alone uses the bundled skin, not the defaults archive');
});

test('the dropdowns are always rendered, with or without a custom archive, and offer None and the Next SEKAI default', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /<div class="grid gap-3" data-resource-choices>/);
  assert.doesNotMatch(page, /\{#if resourcesFile\}\s*<div class="grid gap-3" data-resource-choices>/);
  assert.match(page, /<option value=\{RESOURCE_NONE\}>None<\/option>/);
  assert.match(page, /<option value=\{RESOURCE_NEXT_SEKAI_DEFAULT\}>Next SEKAI default<\/option>/);
  assert.match(page, /category === 'skins' \? resourceCatalog\.bundledSkin : resourceCatalog\.bundledDefaults/);
  assert.doesNotMatch(page, /RESOURCE_BUILTIN/);
});

test('the preview and export both pass the choices and the bundled Next SEKAI files, with or without a custom archive', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /client\.loadResources\(activeResources, '', resourceSelectionSnapshot\(\), bundledNextSekai\(\)\)/);
  assert.match(page, /resourceSelection: resourceSelectionSnapshot\(\), nextSekaiSkin: bundledSkinFile, nextSekaiDefaults: bundledDefaultsFile, nextSekaiEngine: bundledEngineFile/);
  assert.match(page, /function effectiveResourcesFile\(\): File \| null \{\s*return resourcesFile \?\? bundledDefaultsFile;/);
  assert.match(page, /resourceKey: resourceSelectionKey\(resourceSelection\)/);
  const exportSource = read('src/lib/renderer/worker-export.ts');
  assert.match(exportSource, /const bundledNextSekai = files\.nextSekaiDefaults && files\.nextSekaiEngine \? \{ defaults: files\.nextSekaiDefaults, engine: files\.nextSekaiEngine \} : undefined;/);
  assert.match(exportSource, /client\.loadResources\(activeResources, files\.skinName \?\? '', files\.resourceSelection \?\? undefined, bundledNextSekai\)/);
});

test('fallback notices are shown outside the collapsed picker, hidden only for the bundled no-archive default, and warn in preflight', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  const notice = page.indexOf('data-resource-fallbacks');
  const picker = page.indexOf('data-settings-section="custom-resources"');
  assert.ok(notice > 0 && picker > 0 && notice < picker, 'notice must sit before the collapsible picker');
  assert.match(page, /resourceFallbackNotes: resourceNotices/);
  assert.match(page, /\(resourcesFile \|\| engineFile !== bundledEngineFile\) \? resourceFallbackNotices/);
  const preflight = read('src/lib/renderer/components/quick-render-preflight.ts');
  assert.match(preflight, /id: 'resource-fallbacks', label: 'Resource fallbacks', status: 'warn', blocking: false/);
});

test('bundled Next SEKAI defaults are loaded into the worker, with their engine names, only when a choice needs them', () => {
  const client = read('src/lib/renderer/client.ts');
  assert.match(client, /if \(selectionUsesBundledDefaults\(selection\)\) \{[\s\S]*?await this\.loadNextSekaiDefaults\(bundled\.defaults, bundled\.engine\)/);
  assert.match(client, /if \(!bundled\) throw new Error\('The Next SEKAI default needs the bundled Next SEKAI defaults/);
  assert.match(read('src/lib/renderer/renderer.worker.ts'), /case 'load_next_sekai_defaults':[\s\S]*?engineBytes/);
});

test('the browser adapter passes the bundled Next SEKAI skin, defaults and engine when a bundle asks for them', () => {
  const adapter = read('src/lib/renderer/browser-adapter.ts');
  assert.match(adapter, /if \(nextSekai\) \{[\s\S]*?await client\.loadNextSekaiSkin\(nextSekai\.skin\);/);
  assert.match(adapter, /await client\.loadResources\(resourcesFile, bundle\.skinName \?\? '', bundle\.resourceSelection, nextSekai \?/);
});
