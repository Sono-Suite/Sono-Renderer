import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import {
  ATTRIBUTION_TEXT,
  DEFAULT_WATERMARK_LINE_HEIGHT,
  MAX_WATERMARK_CACHE_ENTRIES,
  WATERMARK_FONT_FAMILY,
  WATERMARK_FONT_URL,
  WATERMARK_FONT_WEIGHT,
  WatermarkTypographyCache,
  clampWatermarkScaleToBounds,
  computeRotatedSafeBounds,
  loadWatermarkFontFace,
  measureWatermarkLines,
  renderWatermarkTextOnContext,
  watermarkCacheKey,
  watermarkFontCss
} from '../src/lib/renderer/watermark-typography.ts';

const repoRoot = resolve(import.meta.dirname, '../..');

test('ATTRIBUTION_TEXT, font family, and ExtraBold 800 weight match desktop src/watermark.rs', (t) => {
  assert.equal(ATTRIBUTION_TEXT, '※Made with「Sono-Renderer」by Nexint.');
  assert.equal(WATERMARK_FONT_FAMILY, '"Noto Sans JP"');
  assert.equal(WATERMARK_FONT_URL, '/fonts/NotoSansJP-VF.ttf');
  assert.equal(WATERMARK_FONT_WEIGHT, 800);
  assert.equal(DEFAULT_WATERMARK_LINE_HEIGHT, 1.2);
  assert.equal(MAX_WATERMARK_CACHE_ENTRIES, 64);

  const css = watermarkFontCss(24);
  assert.equal(css, '800 24px "Noto Sans JP", sans-serif');
  assert.doesNotMatch(css, /monospace|bitmap|pixel/i);

  const watermarkRsPath = resolve(repoRoot, 'src/watermark.rs');
  if (!existsSync(watermarkRsPath)) {
    t.skip('Standalone web build without parent src/watermark.rs');
    return;
  }
  const src = readFileSync(watermarkRsPath, 'utf8');
  assert.match(src, /\\u\{203b\}Made with\\u\{300c\}Sono-Renderer\\u\{300d\}by Nexint\./);
  assert.match(src, /FontWeight::ExtraBold/);
  assert.match(src, /DEFAULT_WATERMARK_LINE_HEIGHT:\s*f64\s*=\s*1\.2/);
});

test('loadWatermarkFontFace is a safe no-op in Node without FontFace/document', async () => {
  assert.equal(await loadWatermarkFontFace(), false);
});

test('WatermarkTypographyCache reuses warm entries, invalidates on text/size/resolution, and caps FIFO', () => {
  const cache = new WatermarkTypographyCache<number>(2);
  let created = 0;
  const make = () => ++created;

  assert.equal(cache.getOrCreate(ATTRIBUTION_TEXT, 24, 1.0, make), 1);
  assert.equal(cache.getOrCreate(ATTRIBUTION_TEXT, 24, 1.0, make), 1);
  assert.deepEqual(cache.stats(), { entries: 1, hits: 1, misses: 1 });

  // Changing size or resolution invalidates the cache key.
  assert.notEqual(watermarkCacheKey(ATTRIBUTION_TEXT, 24, 1.0), watermarkCacheKey(ATTRIBUTION_TEXT, 28, 1.0));
  assert.notEqual(watermarkCacheKey(ATTRIBUTION_TEXT, 24, 1.0), watermarkCacheKey(ATTRIBUTION_TEXT, 24, 1.5));
  assert.notEqual(watermarkCacheKey('A', 24, 1.0), watermarkCacheKey('B', 24, 1.0));

  assert.equal(cache.getOrCreate(ATTRIBUTION_TEXT, 28, 1.0, make), 2);
  assert.equal(cache.getOrCreate(ATTRIBUTION_TEXT, 24, 1.5, make), 3); // evicts first entry
  assert.equal(cache.stats().entries, 2);

  cache.clear();
  assert.deepEqual(cache.stats(), { entries: 0, hits: 0, misses: 0 });
});

test('multilingual metrics and rotated safe bounds stay within viewport margins', () => {
  const jp = measureWatermarkLines(ATTRIBUTION_TEXT, 24);
  const ascii = measureWatermarkLines('Made with Sono-Renderer', 24);
  assert.ok(jp.width > 0 && jp.height > 0);
  assert.ok(jp.width > ascii.width, 'CJK/fullwidth attribution should measure wider than plain ASCII');
  assert.equal(jp.padding, 6);

  const rotated0 = computeRotatedSafeBounds(200, 40, 0);
  assert.equal(rotated0.width, 200);
  assert.equal(rotated0.height, 40);

  const rotated90 = computeRotatedSafeBounds(200, 40, 90);
  assert.ok(Math.abs(rotated90.width - 40) < 1e-6);
  assert.ok(Math.abs(rotated90.height - 200) < 1e-6);

  const rotated45 = computeRotatedSafeBounds(200, 40, 45);
  assert.ok(rotated45.width > 160 && rotated45.height > 160);

  // Oversized watermark shrinks to fit within margin on a small landscape frame.
  const bounds = clampWatermarkScaleToBounds(1200, 120, 30, 640, 360, 16);
  assert.ok(bounds.scale > 0 && bounds.scale < 1);
  assert.ok(bounds.rotatedWidth <= 640 - 32 + 1e-6);
  assert.ok(bounds.rotatedHeight <= 360 - 32 + 1e-6);
  assert.ok(bounds.center[0] >= 16);
  assert.ok(bounds.center[1] <= 360 - 16);
});

test('renderWatermarkTextOnContext uses Noto Sans JP 800, draws ATTRIBUTION_TEXT, and caches measurements', () => {
  const draws: Array<{ text: string; font: string }> = [];
  let measureCalls = 0;
  let currentFont = '';
  const mockCtx = {
    globalAlpha: 1,
    fillStyle: '',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    get font() {
      return currentFont;
    },
    set font(v: string) {
      currentFont = v;
    },
    save() {},
    restore() {},
    translate() {},
    rotate() {},
    scale() {},
    measureText(text: string) {
      measureCalls += 1;
      return { width: text.length * 10 };
    },
    fillText(text: string) {
      draws.push({ text, font: currentFont });
    }
  } as unknown as CanvasRenderingContext2D;

  const cache = new WatermarkTypographyCache<ReturnType<typeof measureWatermarkLines>>(4);
  renderWatermarkTextOnContext(mockCtx, 1280, 720, { fontSize: 20, cache, resolutionScale: 1.0 });
  assert.equal(draws.length, 1);
  assert.equal(draws[0].text, ATTRIBUTION_TEXT);
  assert.match(draws[0].font, /^800 20px "Noto Sans JP", sans-serif$/);
  const firstMeasureCalls = measureCalls;
  assert.equal(cache.stats().misses, 1);

  // Warm repeat reuses cached measurement.
  renderWatermarkTextOnContext(mockCtx, 1280, 720, { fontSize: 20, cache, resolutionScale: 1.0 });
  assert.equal(measureCalls, firstMeasureCalls);
  assert.equal(cache.stats().hits, 1);

  // Changing resolutionScale invalidates cache cleanly.
  renderWatermarkTextOnContext(mockCtx, 1920, 1080, { fontSize: 20, cache, resolutionScale: 1.5 });
  assert.ok(measureCalls > firstMeasureCalls);
  assert.equal(cache.stats().misses, 2);
});

test('production browser export path gates loadWatermarkFontFace on settings.watermark', () => {
  const workerExportPath = resolve(repoRoot, 'web/src/lib/renderer/worker-export.ts');
  const src = readFileSync(workerExportPath, 'utf8');
  assert.match(src, /import\s+\{\s*loadWatermarkFontFace\s*\}\s+from\s+'\.\/watermark-typography'/);
  assert.match(src, /const watermarkEnabled = settings\.watermark \?\? true;/);
  assert.match(src, /if \(watermarkEnabled\)\s*\{\s*await loadWatermarkFontFace\(\);\s*\}/);
  assert.match(src, /await client\.setWatermarkEnabled\(watermarkEnabled\);/);
  assert.doesNotMatch(src, /\b(monospace|bitmap font|pixel font)\b/i);
});
