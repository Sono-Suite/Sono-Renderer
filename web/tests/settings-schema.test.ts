import test from 'node:test';
import assert from 'node:assert/strict';
import {
  SETTINGS_CATEGORIES,
  SETTING_DEFINITIONS,
  defaultSettingsByScope,
  groupSettingsByCategory,
  validateSettingValue,
  validateSettingsSnapshot
} from '../src/lib/renderer/settings-schema.ts';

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
