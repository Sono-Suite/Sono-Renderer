import test from 'node:test';
import assert from 'node:assert/strict';
import {
  SETTINGS_CATEGORIES,
  SETTING_DEFINITIONS,
  defaultSettingsByScope,
  groupSettingsByCategory,
  validateSettingValue,
  validateSettingsSnapshot,
  defaultSettingValue
} from '../src/lib/renderer/settings-schema.ts';
import { DEFAULT_HARDWARE_ACCELERATION } from '../src/lib/renderer/export-types.ts';

test('all 8 categories are populated with unique IDs and valid metadata', () => {
  const groups = groupSettingsByCategory();
  assert.equal(SETTINGS_CATEGORIES.length, 8);
  for (const category of SETTINGS_CATEGORIES) {
    assert.ok(groups[category].length > 0, `category ${category} must not be empty`);
  }

  const seen = new Set<string>();
  const validScopes = new Set(['AppPref', 'Project', 'Render', 'Preview']);
  const validStability = new Set(['stable', 'experimental', 'ultra-experimental']);
  const validApply = new Set(['live', 'rebuild', 'restart']);

  for (const def of SETTING_DEFINITIONS) {
    assert.equal(seen.has(def.id), false, `duplicate setting id: ${def.id}`);
    seen.add(def.id);
    assert.ok(validScopes.has(def.scope), `invalid scope on ${def.id}`);
    assert.ok(validStability.has(def.stability), `invalid stability on ${def.id}`);
    assert.ok(validApply.has(def.applyMode), `invalid applyMode on ${def.id}`);
  }
});

test('deprecated concurrent_sfx_prepass is strictly absent from schema', () => {
  assert.equal(
    SETTING_DEFINITIONS.some((def) => def.id.toLowerCase().includes('concurrent_sfx_prepass')),
    false
  );
  assert.match(
    validateSettingValue('concurrent_sfx_prepass', true) ?? '',
    /Unknown setting id/
  );
});

test('defaults pass validation and invalid values are rejected cleanly', () => {
  const allDefaults: Record<string, unknown> = {};
  for (const scope of ['AppPref', 'Project', 'Render', 'Preview'] as const) {
    Object.assign(allDefaults, defaultSettingsByScope(scope));
  }
  assert.deepEqual(validateSettingsSnapshot(allDefaults), []);

  assert.ok(validateSettingValue('width', 0));
  assert.ok(validateSettingValue('width', 1280.5));
  assert.ok(validateSettingValue('fps', 999));
  assert.ok(validateSettingValue('bgmVolume', 1.5));
  assert.ok(validateSettingValue('aspectMode', '21:9'));
  assert.ok(validateSettingValue('watermarkEnabled', 'yes'));
  assert.equal(validateSettingValue('aspectMode', '16:9'), null);
  assert.equal(validateSettingValue('aspectMode', '4:3'), null);
  assert.equal(validateSettingValue('aspectMode', 'auto'), null);
});

test('experimentalSvelteUi and aspectMode carry accurate restart and ultra-experimental metadata', () => {
  const svelteUi = SETTING_DEFINITIONS.find((d) => d.id === 'experimentalSvelteUi');
  assert.ok(svelteUi);
  assert.equal(svelteUi.applyMode, 'restart');
  assert.equal(svelteUi.stability, 'experimental');
  assert.equal(svelteUi.defaultValue, false);

  const aspectMode = SETTING_DEFINITIONS.find((d) => d.id === 'aspectMode');
  assert.ok(aspectMode);
  assert.equal(aspectMode.stability, 'ultra-experimental');
  assert.deepEqual(aspectMode.options, ['16:9', '4:3', 'auto']);
  assert.equal(aspectMode.defaultValue, '16:9');
  assert.ok(aspectMode.warning && aspectMode.warning.includes('ULTRA EXPERIMENTAL'));
});

test('browser-facing defaults match the live browser renderer page', () => {
  // Mirrors web/src/routes/(site)/_site/renderer/+page.svelte initial state and validateRenderSettings bounds.
  assert.equal(defaultSettingValue('width'), 960);
  assert.equal(defaultSettingValue('height'), 540);
  assert.equal(defaultSettingValue('fps'), 60);
  assert.equal(defaultSettingValue('backend'), 'auto');
  assert.equal(defaultSettingValue('bgmVolume'), 1);
  assert.equal(defaultSettingValue('sfxVolume'), 1);
  assert.equal(defaultSettingValue('videoCrf'), 18);
  assert.equal(defaultSettingValue('watermarkEnabled'), true);
  assert.equal(validateSettingValue('width', 4096), null);
  assert.ok(validateSettingValue('width', 4097));
  assert.equal(validateSettingValue('height', 4096), null);
  assert.ok(validateSettingValue('height', 4097));
});

test('exportHardware default agrees with export-types DEFAULT_HARDWARE_ACCELERATION', () => {
  assert.equal(DEFAULT_HARDWARE_ACCELERATION, 'prefer-hardware');
  assert.equal(defaultSettingValue('exportHardware'), DEFAULT_HARDWARE_ACCELERATION);
  assert.equal(validateSettingValue('exportHardware', DEFAULT_HARDWARE_ACCELERATION), null);
  assert.equal(validateSettingValue('exportHardware', 'no-preference'), null);
  assert.equal(validateSettingValue('exportHardware', 'prefer-software'), null);
  assert.ok(validateSettingValue('exportHardware', 'always'));
});

test('backend options match the browser page (no wgpu option)', () => {
  const backend = SETTING_DEFINITIONS.find((d) => d.id === 'backend');
  assert.deepEqual(backend?.options, ['auto', 'cpu', 'webgpu']);
  assert.ok(validateSettingValue('backend', 'wgpu'));
});

test('experimental settings default to disabled and fastHud is grouped with Experiments', () => {
  for (const def of SETTING_DEFINITIONS) {
    if (def.stability !== 'stable' && def.valueType === 'boolean') {
      assert.equal(def.defaultValue, false, `experimental boolean ${def.id} must default to off`);
    }
  }
  const presentation = SETTING_DEFINITIONS.find((d) => d.id === 'presentationEnabled');
  assert.equal(presentation?.stability, 'experimental');
  assert.equal(presentation?.defaultValue, false);
  assert.equal(SETTING_DEFINITIONS.find((d) => d.id === 'fastHud')?.category, 'Experiments');
});

test('defaultSettingValue rejects unknown IDs instead of returning undefined', () => {
  assert.throws(() => defaultSettingValue('concurrent_sfx_prepass'), /Unknown setting id/);
});
