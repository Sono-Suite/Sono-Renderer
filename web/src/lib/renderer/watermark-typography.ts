/**
 * Browser Watermark Typography Parity (`Noto Sans JP ExtraBold 800`).
 *
 * Mirrors desktop `src/watermark.rs` (`ATTRIBUTION_TEXT`, `FontWeight::ExtraBold`,
 * `DEFAULT_WATERMARK_LINE_HEIGHT = 1.2`, `MAX_CACHE_ENTRIES = 64`, padding,
 * 16-line cap, and rotated safe-bounds layout) using the bundled variable
 * `/fonts/NotoSansJP-VF.ttf` font (SIL OFL 1.1). Zero pixel/bitmap font fallback.
 */

import { loadPresentationFontFace } from './chart-presentation.ts';

export const ATTRIBUTION_TEXT = '\u203bMade with\u300cSono-Renderer\u300dby Nexint.';
export const WATERMARK_FONT_FAMILY = '"Noto Sans JP"';
export const WATERMARK_FONT_URL = '/fonts/NotoSansJP-VF.ttf';
export const WATERMARK_FONT_WEIGHT = 800;
export const DEFAULT_WATERMARK_LINE_HEIGHT = 1.2;
export const MAX_WATERMARK_CACHE_ENTRIES = 64;
export const MAX_WATERMARK_LINES = 16;

export interface WatermarkCacheStats {
  entries: number;
  hits: number;
  misses: number;
}

export interface WatermarkMeasurement {
  lines: string[];
  width: number;
  height: number;
  padding: number;
  lineHeight: number;
}

export interface WatermarkLayoutBounds {
  scale: number;
  center: [number, number];
  rotatedWidth: number;
  rotatedHeight: number;
}

/** Build the CSS font declaration locked to `Noto Sans JP` weight `800`. */
export function watermarkFontCss(fontSize: number): string {
  const safeSize = Number.isFinite(fontSize) && fontSize > 0 ? fontSize : 16;
  return `${WATERMARK_FONT_WEIGHT} ${safeSize}px ${WATERMARK_FONT_FAMILY}, sans-serif`;
}

/** Load the bundled `Noto Sans JP` variable font face (safe no-op in Node). */
export function loadWatermarkFontFace(url = WATERMARK_FONT_URL): Promise<boolean> {
  return loadPresentationFontFace(url);
}

/** Return up to `MAX_WATERMARK_LINES` newline-separated lines. */
export function splitWatermarkLines(text: string): string[] {
  return text.split('\n').slice(0, MAX_WATERMARK_LINES);
}

function isWideGlyph(ch: string): boolean {
  const code = ch.codePointAt(0) ?? 0;
  return (
    (code >= 0x2000 && code <= 0x206f && code === 0x203b) || // ※
    (code >= 0x2e80 && code <= 0x9fff) || // CJK radicals, kana, kanji, 「」
    (code >= 0xf900 && code <= 0xfaff) ||
    (code >= 0xff00 && code <= 0xffef)
  );
}

function estimateLineWidth(line: string, fontSize: number): number {
  let width = 0;
  for (const ch of line) {
    width += isWideGlyph(ch) ? fontSize : fontSize * 0.58;
  }
  return width;
}

/**
 * Measure multiline watermark text matching desktop `measure_default_watermark_text`.
 * When `measureLine` is omitted (e.g. headless Node tests), uses a deterministic
 * multilingual advance estimator distinguishing CJK/fullwidth glyphs from ASCII.
 */
export function measureWatermarkLines(
  text: string,
  fontSize: number,
  measureLine?: (line: string, fontCss: string) => number
): WatermarkMeasurement {
  const safeSize = Number.isFinite(fontSize) && fontSize > 0 ? fontSize : 16;
  const lines = splitWatermarkLines(text);
  const padding = Math.max(2, Math.ceil(safeSize * 0.25));
  const lineHeight = safeSize * DEFAULT_WATERMARK_LINE_HEIGHT;
  const fontCss = watermarkFontCss(safeSize);

  let maxLineWidth = 0;
  for (const line of lines) {
    const w = measureLine ? measureLine(line, fontCss) : estimateLineWidth(line, safeSize);
    if (Number.isFinite(w) && w > maxLineWidth) {
      maxLineWidth = w;
    }
  }
  if (maxLineWidth <= 0) {
    return { lines, width: 0, height: 0, padding, lineHeight };
  }
  return {
    lines,
    width: Math.ceil(maxLineWidth + padding * 2),
    height: Math.ceil(lineHeight * lines.length + padding * 2),
    padding,
    lineHeight
  };
}

/** Compute axis-aligned bounding box of a rotated `(width, height)` rectangle. */
export function computeRotatedSafeBounds(
  width: number,
  height: number,
  rotationDegrees: number
): { width: number; height: number } {
  const radians = (rotationDegrees * Math.PI) / 180;
  const cos = Math.abs(Math.cos(radians));
  const sin = Math.abs(Math.sin(radians));
  return {
    width: width * cos + height * sin,
    height: width * sin + height * cos
  };
}

/**
 * Compute scale and bottom-left anchored center clamped cleanly within the
 * viewport safe margin (matching desktop `src/watermark.rs`).
 */
export function clampWatermarkScaleToBounds(
  measuredWidth: number,
  measuredHeight: number,
  rotationDegrees: number,
  canvasWidth: number,
  canvasHeight: number,
  margin: number
): WatermarkLayoutBounds {
  const safeCanvasW = Math.max(1, canvasWidth);
  const safeCanvasH = Math.max(1, canvasHeight);
  const clampedMargin = Math.max(0, Math.min(margin, safeCanvasW * 0.25, safeCanvasH * 0.25));
  const availableW = Math.max(0.1, safeCanvasW - clampedMargin * 2);
  const availableH = Math.max(0.1, safeCanvasH - clampedMargin * 2);

  const rotated = computeRotatedSafeBounds(
    Math.max(0.1, measuredWidth),
    Math.max(0.1, measuredHeight),
    rotationDegrees
  );
  const scale = Math.min(1, availableW / rotated.width, availableH / rotated.height);
  const rotatedWidth = rotated.width * scale;
  const rotatedHeight = rotated.height * scale;

  return {
    scale,
    center: [clampedMargin + rotatedWidth * 0.5, safeCanvasH - clampedMargin - rotatedHeight * 0.5],
    rotatedWidth,
    rotatedHeight
  };
}

/**
 * Build a deterministic cache key sensitive to text, font size (0.1px),
 * weight, and resolution scale (0.01x).
 */
export function watermarkCacheKey(
  text: string,
  fontSize: number,
  resolutionScale = 1
): string {
  const sizeTenths = Math.round(Math.max(0.1, fontSize) * 10);
  const scaleHundredths = Math.round(Math.max(0.01, resolutionScale) * 100);
  return `${WATERMARK_FONT_WEIGHT}\0${sizeTenths}\0${scaleHundredths}\0${text}`;
}

/** Bounded FIFO cache mirroring desktop `MAX_CACHE_ENTRIES = 64`. */
export class WatermarkTypographyCache<T> {
  private readonly map = new Map<string, T>();
  private readonly order: string[] = [];
  private hits = 0;
  private misses = 0;
  private readonly maxEntries: number;

  constructor(maxEntries = MAX_WATERMARK_CACHE_ENTRIES) {
    this.maxEntries = Math.max(1, maxEntries);
  }

  getOrCreate(
    text: string,
    fontSize: number,
    resolutionScale: number,
    create: () => T
  ): T {
    const key = watermarkCacheKey(text, fontSize, resolutionScale);
    if (this.map.has(key)) {
      this.hits += 1;
      return this.map.get(key) as T;
    }
    this.misses += 1;
    const value = create();
    while (this.map.size >= this.maxEntries) {
      const oldest = this.order.shift();
      if (oldest === undefined) break;
      this.map.delete(oldest);
    }
    this.order.push(key);
    this.map.set(key, value);
    return value;
  }

  stats(): WatermarkCacheStats {
    return {
      entries: this.map.size,
      hits: this.hits,
      misses: this.misses
    };
  }

  clear(): void {
    this.map.clear();
    this.order.length = 0;
    this.hits = 0;
    this.misses = 0;
  }
}

export interface WatermarkDrawOptions {
  text?: string;
  fontSize?: number;
  opacity?: number;
  margin?: number;
  rotationDegrees?: number;
  color?: string;
  resolutionScale?: number;
  cache?: WatermarkTypographyCache<WatermarkMeasurement>;
}

/**
 * Render watermark text onto a 2D canvas context locked to `Noto Sans JP`
 * weight `800`, reusing `WatermarkTypographyCache`, `measureWatermarkLines`,
 * and `clampWatermarkScaleToBounds`.
 */
export function renderWatermarkTextOnContext(
  ctx: CanvasRenderingContext2D,
  canvasWidth: number,
  canvasHeight: number,
  options: WatermarkDrawOptions = {}
): WatermarkLayoutBounds {
  const text = options.text ?? ATTRIBUTION_TEXT;
  const fontSize = options.fontSize ?? Math.max(12, Math.round(canvasHeight * 0.022));
  const opacity = Math.max(0, Math.min(1, options.opacity ?? 0.85));
  const margin = options.margin ?? Math.max(10, Math.round(canvasHeight * 0.018));
  const rotationDegrees = options.rotationDegrees ?? 0;
  const color = options.color ?? '#ffffff';
  const resolutionScale = options.resolutionScale ?? 1;
  const fontCss = watermarkFontCss(fontSize);

  const measure = () => {
    ctx.font = fontCss;
    return measureWatermarkLines(text, fontSize, (line) => ctx.measureText(line).width);
  };
  const measured = options.cache
    ? options.cache.getOrCreate(text, fontSize, resolutionScale, measure)
    : measure();

  const bounds = clampWatermarkScaleToBounds(
    measured.width,
    measured.height,
    rotationDegrees,
    canvasWidth,
    canvasHeight,
    margin
  );

  ctx.save();
  ctx.globalAlpha *= opacity;
  ctx.translate(bounds.center[0], bounds.center[1]);
  if (rotationDegrees !== 0) {
    ctx.rotate((rotationDegrees * Math.PI) / 180);
  }
  ctx.scale(bounds.scale, bounds.scale);
  ctx.font = fontCss;
  ctx.fillStyle = color;
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  const totalLines = measured.lines.length;
  for (let i = 0; i < totalLines; i++) {
    const y = (i - (totalLines - 1) * 0.5) * measured.lineHeight;
    ctx.fillText(measured.lines[i], 0, y);
  }
  ctx.restore();
  return bounds;
}
