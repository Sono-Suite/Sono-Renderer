import assert from 'node:assert/strict';
import test from 'node:test';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { previewImageFileName, rgb24ToRgba, rgbIsBlank, sanitizeFileBase } from '../src/lib/renderer/preview-image.ts';

const webRoot = resolve(import.meta.dirname, '..');
const read = (rel: string) => readFileSync(resolve(webRoot, rel), 'utf8');

test('the file name base keeps only safe characters and falls back to sono', () => {
  assert.equal(sanitizeFileBase('My Chart (v2) ✓.sus'), 'My_Chart_v2');
  assert.equal(sanitizeFileBase('../../etc/passwd'), 'etc_passwd');
  assert.equal(sanitizeFileBase(''), 'sono');
  assert.equal(sanitizeFileBase(null), 'sono');
  assert.equal(sanitizeFileBase('???'), 'sono');
  assert.ok(sanitizeFileBase('x'.repeat(300)).length <= 80);
});

test('the image file name carries the chart, the frame and a UTC timestamp, with a png extension', () => {
  const name = previewImageFileName('Chart One.sus', 42, new Date(Date.UTC(2026, 11, 29, 8, 5, 9)));
  assert.equal(name, 'Chart_One-frame42-20261229T080509.png');
  assert.match(previewImageFileName(null, -1, new Date(0)), /^sono-frame0-19700101T000000\.png$/);
});

test('a black RGB buffer is reported as blank, and any lit pixel is not', () => {
  assert.equal(rgbIsBlank(new Uint8Array(12)), true);
  const lit = new Uint8Array(12);
  lit[11] = 1;
  assert.equal(rgbIsBlank(lit), false);
});

test('RGB24 expands to opaque RGBA and rejects a size mismatch', () => {
  const rgba = rgb24ToRgba(new Uint8Array([1, 2, 3, 4, 5, 6]), 2, 1);
  assert.deepEqual([...rgba], [1, 2, 3, 255, 4, 5, 6, 255]);
  assert.throws(() => rgb24ToRgba(new Uint8Array(5), 2, 1), /wrong size/);
});

test('the preview page saves the frame on screen, with a disabled state and revoked object URLs', () => {
  const page = read('src/routes/(site)/_site/renderer/+page.svelte');
  assert.match(page, /data-download-image/);
  assert.match(page, /disabled=\{!previewFrameShown \|\| engineOptionsLoading \|\| \(busy && !playing\) \|\| imageSaving\}/);
  assert.match(page, /client\.renderFrame\(shownFrame, fps, w, h, undefined, true\)/);
  assert.match(page, /if \(usingDirectPreview\) \{/);
  assert.match(page, /URL\.revokeObjectURL\(url\)/);
  assert.match(page, /output\.toBlob\(/);
  assert.match(page, /the captured frame is blank, so nothing was saved/);
});
