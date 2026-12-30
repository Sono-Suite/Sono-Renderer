import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

// AUD-007: the replay touch overlay composites onto RGB frames only. The
// browser client must route overlay-enabled previews through that path instead
// of the WebGPU direct/bitmap presentation, which would silently skip touches.
// client.ts cannot be loaded by node's ESM resolver (extensionless imports), so
// this checks the wiring in source, as the other renderer UI tests do.
const clientPath = resolve(import.meta.dirname, 'client.ts');

test('replay overlay forces the CPU RGB render path and rejects direct WebGPU presentation', () => {
  const src = readFileSync(clientPath, 'utf8');

  const renderStart = src.indexOf('async renderFrame(');
  const renderEnd = src.indexOf('setReplayTouchTrack(', renderStart);
  const renderBody = src.slice(renderStart, renderEnd);
  assert.match(renderBody, /overlayActive\s*=\s*this\.replayTouchOverlay !== null && this\.replayTouchConfig\.enabled/);
  assert.match(renderBody, /backend: cpu \? 'cpu' : this\.backend/);
  assert.match(renderBody, /const cpu = overlayActive \|\| forceCpu;/);

  const presentStart = src.indexOf('async presentPreviewFrame(');
  const presentBody = src.slice(presentStart, src.indexOf('loadPresentation(', presentStart));
  const guard = presentBody.indexOf('this.replayTouchConfig.enabled');
  const send = presentBody.indexOf("this.send('present_preview'");
  assert.ok(guard > 0 && send > guard, 'presentPreviewFrame must check the overlay before sending present_preview');
  assert.match(presentBody.slice(0, send), /presented: false, fallback: true/);
});
