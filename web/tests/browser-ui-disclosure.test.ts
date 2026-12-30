import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync, statSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

// The Quick Render page is a Svelte component, so these checks read its source. They pin the
// FP-3-08 (progressive disclosure) and FP-3-10 (separate preview and export controls) structure
// without removing any option, and record which browser-adapter methods the UI actually calls (FP-5-07).

const webRoot = fileURLToPath(new URL('../', import.meta.url));
const page = readFileSync(path.join(webRoot, 'src/routes/(site)/_site/renderer/+page.svelte'), 'utf8');

function sourceFiles(directory: string): string[] {
  return readdirSync(directory).flatMap((name) => {
    const full = path.join(directory, name);
    if (statSync(full).isDirectory()) return sourceFiles(full);
    return /\.(svelte|ts)$/.test(name) && !/\.test\.ts$/.test(name) ? [full] : [];
  });
}

test('preview and export controls sit in separately labelled sections with visible headings', () => {
  assert.match(page, /<section[^>]*aria-label="Preview"[^>]*data-preview-section[^>]*>\s*<h2[^>]*>Preview<\/h2>/);
  assert.match(page, /<section[^>]*aria-label="Export"[^>]*data-export-section[^>]*>\s*<h2[^>]*>Export<\/h2>/);
  // The transport and the render action stay in the preview section; the export button stays in the export section.
  const previewStart = page.indexOf('data-preview-section');
  const exportStart = page.indexOf('data-export-section');
  const renderFrame = page.indexOf("'Render frame'");
  const exportButton = page.indexOf("onclick={exportVideo}");
  assert.ok(previewStart > 0 && exportStart > previewStart, 'preview section must precede the export section');
  assert.ok(renderFrame > previewStart && renderFrame < exportStart, 'Render frame must stay in the preview section');
  assert.ok(exportButton > exportStart, 'the export button must stay in the export section');
});

test('the export action keeps its labels and the preview keeps its transport controls', () => {
  assert.match(page, /Export offline \$\{exportContainer === 'webm' \? 'WebM' : 'MP4'\}/);
  assert.match(page, /'Record real-time WebM'/);
  assert.match(page, /onclick=\{cancelWork\}>\s*Cancel export/);
  for (const label of ['Restart', 'Play', 'Fullscreen', 'Render frame']) {
    assert.ok(page.includes(label), `preview control "${label}" must remain`);
  }
});

test('the experimental moving text watermark is disclosed, opens when enabled, and keeps its bound controls', () => {
  const start = page.indexOf('data-settings-section="moving-watermark"');
  assert.ok(start > 0, 'moving watermark disclosure is missing');
  const block = page.slice(page.lastIndexOf('<details', start), page.indexOf('</details>', start) + '</details>'.length);
  assert.match(block, /<details[^>]*open=\{watermarkMovingEnabled\}/);
  assert.match(block, /<summary[^>]*>Experimental moving text watermark/);
  assert.match(block, /<MovingWatermarkControls[^>]*bind:settings=\{movingSettings\}/);
  assert.doesNotMatch(block, /bind:checked=\{watermarkMovingEnabled\}/, 'the moving checkbox is replaced by the mode select');
  assert.match(page, /data-watermark-mode/);
  const controls = readFileSync(path.join(webRoot, 'src/lib/components/MovingWatermarkControls.svelte'), 'utf8');
  assert.match(controls, /data-moving-watermark-controls/);
  assert.match(controls, /bind:value=\{settings\.text\}/);
});

test('advanced disclosures keep their default open state', () => {
  // Defaults that the saved-settings restore depends on: nothing advanced opens by itself.
  assert.match(page, /let advancedOpen = \$state\(false\);/);
  assert.match(page, /let exportAdvancedOpen = \$state\(false\);/);
  assert.match(page, /let exportOptionsOpen = \$state\(false\);/);
  assert.match(page, /let previewSectionOpen = \$state\(true\);/);
});

test('the browser UI calls only setWatermark on the browser adapter (FP-5-07 evidence)', () => {
  // Non-desktop source files that call the browser adapter returned by asAdapter().
  const calls = new Set<string>();
  for (const file of sourceFiles(path.join(webRoot, 'src'))) {
    if (file.includes(`${path.sep}components${path.sep}DesktopRenderer`)) continue;
    const text = readFileSync(file, 'utf8');
    for (const match of text.matchAll(/asAdapter\(\s*[^)]*\)\s*\.\s*(\w+)\(/g)) calls.add(match[1]);
  }
  assert.deepEqual([...calls].sort(), ['setWatermark']);
});

test('settings the browser adapter cannot apply are reached only from the desktop shell and tests', () => {
  // The browser route never calls the adapter's setSettings or submitExport; DesktopRenderer uses the desktop adapter.
  assert.doesNotMatch(page, /\.submitExport\(/);
  assert.doesNotMatch(page, /asAdapter\(\)\.setSettings\(/);
  const desktop = readFileSync(path.join(webRoot, 'src/lib/components/DesktopRenderer.svelte'), 'utf8');
  assert.match(desktop, /createDesktopRendererAdapter/);
});
