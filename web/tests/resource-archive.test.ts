import test from 'node:test';
import assert from 'node:assert/strict';
import { strToU8, zipSync } from 'fflate';
import {
  OPTIONAL_RESOURCE_CATEGORIES,
  RESOURCE_NEXT_SEKAI_DEFAULT,
  RESOURCE_NONE,
  readResourceCatalog,
  resolveResourceSelection,
  resourceCatalogFromEntryNames,
  resourceSelectionKey,
  resourceSelectionProblems,
  resourceSelectionWire,
  type ResourceCatalog,
  type ResourceSelection
} from '../src/lib/renderer/resource-archive.ts';

// Names deliberately differ from the Next SEKAI engine defaults.
const CUSTOM_ENTRIES = [
  'sonolus/skins/custom-skin',
  'sonolus/skins/list',
  'sonolus/skins/info',
  'sonolus/backgrounds/custom-bg',
  'sonolus/backgrounds/other-bg',
  'sonolus/effects/custom-fx',
  'sonolus/particles/custom-pt',
  'sonolus/repository/0123456789abcdef0123456789abcdef01234567',
  'sonolus/backgrounds/nested/ignored',
  'README.txt'
];

function syntheticArchive(entries: readonly string[]): Blob {
  const files: Record<string, Uint8Array> = {};
  for (const name of entries) files[name] = strToU8(`payload for ${name}`);
  const bytes = zipSync(files);
  return new Blob([bytes as BlobPart], { type: 'application/zip' });
}

test('catalog lists items per category from sonolus/<category>/<name> entries only', () => {
  const catalog = resourceCatalogFromEntryNames(CUSTOM_ENTRIES);
  assert.deepEqual(catalog, {
    skins: ['custom-skin'],
    backgrounds: ['custom-bg', 'other-bg'],
    effects: ['custom-fx'],
    particles: ['custom-pt']
  });
});

test('reading a real ZIP directory yields the same catalog without decompressing members', async () => {
  const catalog = await readResourceCatalog(syntheticArchive(CUSTOM_ENTRIES));
  assert.deepEqual(catalog.skins, ['custom-skin']);
  assert.deepEqual(catalog.backgrounds, ['custom-bg', 'other-bg']);
  assert.deepEqual(catalog.effects, ['custom-fx']);
  assert.deepEqual(catalog.particles, ['custom-pt']);
});

test('an archive with no sonolus folders has empty categories', async () => {
  const catalog = await readResourceCatalog(syntheticArchive(['notes.txt']));
  assert.deepEqual(catalog, { skins: [], backgrounds: [], effects: [], particles: [] });
});

test('a non-ZIP file is rejected with a plain message', async () => {
  await assert.rejects(readResourceCatalog(new Blob([new TextEncoder().encode('not a zip at all, nothing here')])), /not a ZIP archive/);
});

const catalog: ResourceCatalog = {
  skins: ['custom-skin'],
  backgrounds: ['custom-bg', 'other-bg'],
  effects: [],
  particles: ['custom-pt'],
  bundledSkin: true,
  bundledDefaults: true
};

test('engine default is preselected when the archive has it', () => {
  const selection = resolveResourceSelection(catalog, { skins: 'custom-skin', backgrounds: 'other-bg' }, null);
  assert.equal(selection.skins, 'custom-skin');
  assert.equal(selection.backgrounds, 'other-bg');
});

test('a single item is preselected when the engine default is absent', () => {
  const selection = resolveResourceSelection(catalog, { particles: 'coconut-next-sekai-1' }, null);
  assert.equal(selection.particles, 'custom-pt');
});

test('an ambiguous category stays unselected and is reported by name', () => {
  const selection = resolveResourceSelection(catalog, {}, null);
  assert.equal(selection.backgrounds, null);
  assert.deepEqual(resourceSelectionProblems(catalog, selection), [
    'Choose a background from the resource archive, None, or the Next SEKAI default.'
  ]);
});

test('an empty category takes the Next SEKAI default, never None, and an empty skin category takes the bundled skin', () => {
  const selection = resolveResourceSelection(catalog, {}, null);
  assert.equal(selection.effects, RESOURCE_NEXT_SEKAI_DEFAULT);
  const noSkinsCatalog: ResourceCatalog = { ...catalog, skins: [], backgrounds: ['custom-bg'] };
  const noSkins = resolveResourceSelection(noSkinsCatalog, {}, null);
  assert.equal(noSkins.skins, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.deepEqual(resourceSelectionProblems(noSkinsCatalog, noSkins), []);
});

test('an empty category with no bundled defaults stays unselected and blocks with a clear message, never None', () => {
  const unbundled = { ...catalog, bundledDefaults: false, bundledSkin: false, effects: [] };
  const selection = resolveResourceSelection(unbundled, {}, null);
  assert.equal(selection.effects, null);
  assert.notEqual(selection.effects, RESOURCE_NONE);
  assert.match(resourceSelectionProblems(unbundled, selection).join(' '), /Next SEKAI defaults are not loaded/);
  const noSkins = resolveResourceSelection({ ...unbundled, skins: [] }, {}, null);
  assert.equal(noSkins.skins, null);
  assert.match(resourceSelectionProblems({ ...unbundled, skins: [] }, noSkins)[0], /Next SEKAI skin is not loaded/);
});

test('a previous valid choice is kept, and an invalid one is dropped', () => {
  const kept = resolveResourceSelection(catalog, { backgrounds: 'custom-bg' }, { backgrounds: 'other-bg', particles: null } as Partial<ResourceSelection>);
  assert.equal(kept.backgrounds, 'other-bg');
  const dropped = resolveResourceSelection(catalog, { backgrounds: 'custom-bg' }, { backgrounds: 'gone-bg' } as Partial<ResourceSelection>);
  assert.equal(dropped.backgrounds, 'custom-bg');
  const skinNone = resolveResourceSelection(catalog, {}, { skins: RESOURCE_NONE } as Partial<ResourceSelection>);
  assert.equal(skinNone.skins, 'custom-skin', 'the skin never accepts None');
});

test('the Next SEKAI default is a valid choice for all four categories when bundled, and is dropped otherwise', () => {
  const kept = resolveResourceSelection(catalog, {}, { skins: RESOURCE_NEXT_SEKAI_DEFAULT, backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT, effects: RESOURCE_NEXT_SEKAI_DEFAULT, particles: RESOURCE_NEXT_SEKAI_DEFAULT } as Partial<ResourceSelection>);
  assert.equal(kept.skins, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.equal(kept.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.deepEqual(resourceSelectionProblems(catalog, kept), []);
  const unbundled = { ...catalog, bundledDefaults: false, bundledSkin: false };
  const dropped = resolveResourceSelection(unbundled, {}, { backgrounds: RESOURCE_NEXT_SEKAI_DEFAULT } as Partial<ResourceSelection>);
  assert.notEqual(dropped.backgrounds, RESOURCE_NEXT_SEKAI_DEFAULT);
});

test('a complete selection maps to wire values, and an incomplete one refuses to load', () => {
  const selection: ResourceSelection = { skins: 'custom-skin', backgrounds: RESOURCE_NONE, effects: RESOURCE_NONE, particles: 'custom-pt' };
  assert.deepEqual(resourceSelectionProblems(catalog, selection), []);
  assert.deepEqual(resourceSelectionWire(selection), { skin: 'custom-skin', background: 'none', effect: 'none', particle: 'custom-pt' });
  assert.throws(() => resourceSelectionWire({ ...selection, skins: null }), /skin/);
});

test('the Next SEKAI default skin passes through as its own wire value', () => {
  const selection = resolveResourceSelection({ ...catalog, skins: [], backgrounds: ['custom-bg'] }, {}, null);
  assert.deepEqual(resourceSelectionWire(selection).skin, RESOURCE_NEXT_SEKAI_DEFAULT);
});

test('the selection key changes whenever a choice changes, so resources reload', () => {
  const base: ResourceSelection = { skins: 'custom-skin', backgrounds: 'custom-bg', effects: RESOURCE_NONE, particles: RESOURCE_NONE };
  assert.notEqual(resourceSelectionKey(base), resourceSelectionKey({ ...base, backgrounds: 'other-bg' }));
  assert.notEqual(resourceSelectionKey(base), resourceSelectionKey({ ...base, effects: 'custom-fx' }));
  assert.notEqual(resourceSelectionKey(base), resourceSelectionKey({ ...base, effects: RESOURCE_NEXT_SEKAI_DEFAULT }));
  assert.equal(resourceSelectionKey(base), resourceSelectionKey({ ...base }));
});

test('only background, effects and particles accept None', () => {
  assert.deepEqual([...OPTIONAL_RESOURCE_CATEGORIES], ['backgrounds', 'effects', 'particles']);
});

test('an archive without skins uses the bundled skin for the skin category, and only when it is loaded', () => {
  const without = resourceCatalogFromEntryNames(['sonolus/backgrounds/mine']);
  assert.equal(resolveResourceSelection(without, {}).skins, null);
  const withBundled = { ...without, bundledSkin: true, bundledDefaults: true };
  const selection = resolveResourceSelection(withBundled, {});
  assert.equal(selection.skins, RESOURCE_NEXT_SEKAI_DEFAULT);
  assert.deepEqual(resourceSelectionProblems(withBundled, selection), []);
});
