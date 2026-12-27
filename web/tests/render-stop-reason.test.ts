import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

// The Quick Render page is a Svelte component, so these checks read its source: a stopped render must
// name its reason in the status line, and a level that fails to load must be named as the cause.
const page = readFileSync(new URL('../src/routes/(site)/_site/renderer/+page.svelte', import.meta.url), 'utf8');

test('a stopped render shows the actual reason in the status line, not only the banner', () => {
  assert.doesNotMatch(page, /status = 'Rendering stopped\.';/);
  assert.match(page, /status = `Rendering stopped: \$\{message\}`;/);
});

test('a level that fails to load is reported as the file that is not valid LevelData', () => {
  assert.match(page, /await client\.loadLevel\(levelFile\);\s*\} catch \(reason\) \{[\s\S]*?not valid LevelData: \$\{messageOf\(reason\)\}/);
});

test('frame and speed inputs report their clamps through the status line and banner', () => {
  assert.match(page, /const check = checkFrameNumber\(frameIndex\);[\s\S]*?status = check\.problem;/);
  assert.match(page, /const check = checkPlaybackSpeed\(playbackSpeed\);[\s\S]*?status = check\.problem;/);
  assert.doesNotMatch(page, /Math\.max\(MIN_PLAYBACK_SPEED, Math\.min\(MAX_PLAYBACK_SPEED, Number\(playbackSpeed\) \|\| 1\)\)/);
});
