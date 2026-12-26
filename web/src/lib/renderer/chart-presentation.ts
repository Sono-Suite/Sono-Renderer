/**
 * Browser Unified Chart Presentation module.
 *
 * Mirrors the Rust `ChartPresentationConfig` schema in `src/chart_presentation.rs`
 * and renders optional pre-chart intro and post-chart results screens using the
 * standard 2D Canvas API with zero proprietary assets.
 */

export const MAX_STAGE_DURATION_SECONDS = 30.0;
export const MIN_FONT_SIZE = 8.0;
export const MAX_FONT_SIZE = 192.0;

export type RgbaColor = [number, number, number, number];

export type PresentationAnimationPreset = 'fade' | 'slide' | 'none';

export type ResultDataMode = 'auto' | 'autoplay_forecast' | 'manual';

export type ResultDataSource = 'autoplay_forecast' | 'replay_data' | 'manual_override';

export interface ChartMetadataOverrides {
  title?: string;
  artists?: string;
  author?: string;
  difficulty?: string;
  level?: string;
  subtitle?: string;
  coverPath?: string;
}

export interface ChartPresentationStyle {
  backgroundColor: RgbaColor;
  accentColor: RgbaColor;
  textColor: RgbaColor;
  fontSize: number;
  assetPackPath?: string;
  animationPreset: PresentationAnimationPreset;
}

export interface StageTiming {
  durationSeconds: number;
  transitionSeconds: number;
}

export interface ChartResultsSummary {
  source: ResultDataSource;
  score: number;
  perfect: number;
  great: number;
  good: number;
  bad: number;
  miss: number;
  maxCombo: number;
  isAllPerfect: boolean;
  isFullCombo: boolean;
  potentiallyIncomplete: boolean;
}

export interface ChartPresentationConfig {
  enabled: boolean;
  introEnabled: boolean;
  resultsEnabled: boolean;
  onlyOnFullChart: boolean;
  metadataOverrides: ChartMetadataOverrides;
  style: ChartPresentationStyle;
  intro: StageTiming;
  results: StageTiming;
  resultsSource: ResultDataMode;
  manualResults?: ChartResultsSummary;
}

export interface ResolvedChartMetadata {
  title?: string;
  artists?: string;
  author?: string;
  difficulty?: string;
  level?: string;
  subtitle?: string;
  coverPath?: string;
}

export type PresentationJacketImage = CanvasImageSource;

const DEFAULT_BACKGROUND_COLOR: RgbaColor = [12, 14, 22, 255];
const DEFAULT_ACCENT_COLOR: RgbaColor = [82, 196, 255, 255];
const DEFAULT_TEXT_COLOR: RgbaColor = [245, 247, 250, 255];
const DEFAULT_FONT_SIZE = 48;

export function defaultChartPresentationConfig(): ChartPresentationConfig {
  return {
    enabled: false,
    introEnabled: true,
    resultsEnabled: true,
    onlyOnFullChart: true,
    metadataOverrides: {},
    style: {
      backgroundColor: [...DEFAULT_BACKGROUND_COLOR] as RgbaColor,
      accentColor: [...DEFAULT_ACCENT_COLOR] as RgbaColor,
      textColor: [...DEFAULT_TEXT_COLOR] as RgbaColor,
      fontSize: DEFAULT_FONT_SIZE,
      animationPreset: 'fade'
    },
    intro: {
      durationSeconds: 0,
      transitionSeconds: 0
    },
    results: {
      durationSeconds: 0,
      transitionSeconds: 0
    },
    resultsSource: 'auto'
  };
}

function nonEmptyTrimmed(value: unknown): string | undefined {
  if (typeof value !== 'string') return undefined;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : undefined;
}

function extractLocalizedString(value: unknown): string | undefined {
  if (typeof value === 'string') return nonEmptyTrimmed(value);
  if (typeof value === 'number' && Number.isFinite(value)) return String(value);
  if (value && typeof value === 'object' && !Array.isArray(value)) {
    const map = value as Record<string, unknown>;
    const en = nonEmptyTrimmed(map.en);
    if (en) return en;
    const ja = nonEmptyTrimmed(map.ja);
    if (ja) return ja;
    for (const candidate of Object.values(map)) {
      const trimmed = nonEmptyTrimmed(candidate);
      if (trimmed) return trimmed;
    }
  }
  return undefined;
}

export function resolveChartMetadata(
  overrides: ChartMetadataOverrides,
  rawLevelMetadata?: Record<string, unknown> | null
): ResolvedChartMetadata {
  const field = (key: string): string | undefined =>
    rawLevelMetadata ? extractLocalizedString(rawLevelMetadata[key]) : undefined;

  return {
    title: nonEmptyTrimmed(overrides.title) ?? field('title'),
    artists: nonEmptyTrimmed(overrides.artists) ?? field('artists'),
    author: nonEmptyTrimmed(overrides.author) ?? field('author'),
    difficulty: nonEmptyTrimmed(overrides.difficulty) ?? field('difficulty'),
    level: nonEmptyTrimmed(overrides.level) ?? field('level') ?? field('rating'),
    subtitle: nonEmptyTrimmed(overrides.subtitle),
    coverPath: overrides.coverPath
  };
}

function effectiveStageSeconds(
  config: ChartPresentationConfig,
  stageEnabled: boolean,
  stage: StageTiming,
  isFullChart: boolean
): number {
  if (!config.enabled || !stageEnabled || (config.onlyOnFullChart && !isFullChart)) {
    return 0;
  }
  if (Number.isFinite(stage.durationSeconds) && stage.durationSeconds > 0) {
    return stage.durationSeconds;
  }
  return 0;
}

function secondsToFrames(seconds: number, fps: number): number {
  if (seconds > 0) {
    return Math.max(0, Math.ceil(seconds * Math.max(1, fps) - 1e-10));
  }
  return 0;
}

export function effectiveIntroFrames(
  config: ChartPresentationConfig,
  fps: number,
  isFullChart: boolean
): number {
  return secondsToFrames(
    effectiveStageSeconds(config, config.introEnabled, config.intro, isFullChart),
    fps
  );
}

export function effectiveResultsFrames(
  config: ChartPresentationConfig,
  fps: number,
  isFullChart: boolean
): number {
  return secondsToFrames(
    effectiveStageSeconds(config, config.resultsEnabled, config.results, isFullChart),
    fps
  );
}

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  if (value <= 0) return 0;
  if (value >= 1) return 1;
  return value;
}

/**
 * Compute normalized [0, 1] alpha for a presentation stage transition.
 *
 * When `fadeIn` is true, ramps from 0 -> 1 over `[0, transitionSeconds]`.
 * When `fadeIn` is false, ramps from 1 -> 0 over `[totalSeconds - transitionSeconds, totalSeconds]`.
 * When both apply, callers may take `Math.min(transitionAlpha(..., true), transitionAlpha(..., false))`.
 */
export function transitionAlpha(
  localSeconds: number,
  totalSeconds: number,
  transitionSeconds: number,
  fadeIn: boolean
): number {
  if (!Number.isFinite(totalSeconds) || totalSeconds <= 0) return 0;
  if (!Number.isFinite(transitionSeconds) || transitionSeconds <= 0) return 1;
  const clampedLocal = Math.max(0, Math.min(totalSeconds, localSeconds));
  const effectiveTransition = Math.min(transitionSeconds, totalSeconds);
  if (fadeIn) {
    return clamp01(clampedLocal / effectiveTransition);
  }
  const remaining = totalSeconds - clampedLocal;
  return clamp01(remaining / effectiveTransition);
}

function stageEnvelope(
  localSeconds: number,
  totalSeconds: number,
  timing: StageTiming,
  preset: PresentationAnimationPreset
): { alpha: number; offsetY: number } {
  if (preset === 'none' || timing.transitionSeconds <= 0) {
    return { alpha: 1, offsetY: 0 };
  }
  const fadeIn = transitionAlpha(localSeconds, totalSeconds, timing.transitionSeconds, true);
  const fadeOut = transitionAlpha(localSeconds, totalSeconds, timing.transitionSeconds, false);
  const alpha = Math.min(fadeIn, fadeOut);
  if (preset === 'slide') {
    const enterShift = (1 - fadeIn) * 28;
    const exitShift = (1 - fadeOut) * -18;
    return { alpha, offsetY: enterShift + exitShift };
  }
  return { alpha, offsetY: 0 };
}

function rgbaCss(color: RgbaColor, alphaScale = 1): string {
  const [r, g, b, a] = color;
  const alpha = clamp01((a / 255) * alphaScale);
  return `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${alpha.toFixed(4)})`;
}

function roundedRectPath(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number
): void {
  const radius = Math.max(0, Math.min(r, w / 2, h / 2));
  ctx.beginPath();
  ctx.moveTo(x + radius, y);
  ctx.lineTo(x + w - radius, y);
  ctx.arcTo(x + w, y, x + w, y + radius, radius);
  ctx.lineTo(x + w, y + h - radius);
  ctx.arcTo(x + w, y + h, x + w - radius, y + h, radius);
  ctx.lineTo(x + radius, y + h);
  ctx.arcTo(x, y + h, x, y + h - radius, radius);
  ctx.lineTo(x, y + radius);
  ctx.arcTo(x, y, x + radius, y, radius);
  ctx.closePath();
}

function drawBackdrop(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  style: ChartPresentationStyle
): void {
  const gradient = ctx.createLinearGradient(0, 0, width, height);
  gradient.addColorStop(0, rgbaCss(style.backgroundColor, 1));
  gradient.addColorStop(1, rgbaCss([
    Math.min(255, style.backgroundColor[0] + Math.round(style.accentColor[0] * 0.14)),
    Math.min(255, style.backgroundColor[1] + Math.round(style.accentColor[1] * 0.14)),
    Math.min(255, style.backgroundColor[2] + Math.round(style.accentColor[2] * 0.18)),
    255
  ]));
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, width, height);
}

function drawCardFrame(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  radius: number,
  style: ChartPresentationStyle
): void {
  roundedRectPath(ctx, x, y, w, h, radius);
  ctx.fillStyle = rgbaCss([18, 22, 34, 232]);
  ctx.fill();
  ctx.lineWidth = Math.max(1.5, Math.min(w, h) * 0.004);
  ctx.strokeStyle = rgbaCss(style.accentColor, 0.55);
  ctx.stroke();
}

function drawJacket(
  ctx: CanvasRenderingContext2D,
  jacket: PresentationJacketImage | null | undefined,
  x: number,
  y: number,
  size: number,
  style: ChartPresentationStyle
): void {
  const radius = size * 0.08;
  ctx.save();
  roundedRectPath(ctx, x, y, size, size, radius);
  ctx.clip();
  if (jacket) {
    ctx.drawImage(jacket, x, y, size, size);
  } else {
    const ph = ctx.createLinearGradient(x, y, x + size, y + size);
    ph.addColorStop(0, rgbaCss(style.accentColor, 0.35));
    ph.addColorStop(1, rgbaCss(style.backgroundColor, 0.95));
    ctx.fillStyle = ph;
    ctx.fillRect(x, y, size, size);
    ctx.fillStyle = rgbaCss(style.textColor, 0.72);
    ctx.font = `600 ${Math.max(12, Math.round(size * 0.12))}px sans-serif`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('NO COVER', x + size / 2, y + size / 2);
  }
  ctx.restore();
  roundedRectPath(ctx, x, y, size, size, radius);
  ctx.lineWidth = 1.5;
  ctx.strokeStyle = rgbaCss(style.accentColor, 0.5);
  ctx.stroke();
}

function drawPill(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  fontSize: number,
  bgColor: string,
  textColor: string
): number {
  ctx.font = `700 ${fontSize}px sans-serif`;
  const padX = Math.round(fontSize * 0.75);
  const height = Math.round(fontSize * 1.65);
  const width = Math.ceil(ctx.measureText(text).width + padX * 2);
  roundedRectPath(ctx, x, y, width, height, height / 2);
  ctx.fillStyle = bgColor;
  ctx.fill();
  ctx.fillStyle = textColor;
  ctx.textAlign = 'left';
  ctx.textBaseline = 'middle';
  ctx.fillText(text, x + padX, y + height / 2 + 0.5);
  return width;
}

function provenanceLabel(source: ResultDataSource): string {
  if (source === 'autoplay_forecast') return 'AUTOPLAY FORECAST';
  if (source === 'replay_data') return 'REPLAY';
  return 'MANUAL';
}

function resultsBadgeLabel(results: ChartResultsSummary): { text: string; color: string } {
  if (results.isAllPerfect) return { text: 'ALL PERFECT', color: 'rgba(104, 224, 255, 0.95)' };
  if (results.isFullCombo) return { text: 'FULL COMBO', color: 'rgba(255, 198, 92, 0.95)' };
  return { text: 'CLEAR', color: 'rgba(160, 225, 168, 0.92)' };
}

export function renderIntroFrameToCanvas(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  config: ChartPresentationConfig,
  metadata: ResolvedChartMetadata,
  jacket: PresentationJacketImage | null | undefined,
  localSeconds: number,
  totalSeconds: number
): void {
  const { style } = config;
  const scale = Math.min(width / 1280, height / 720);
  const titlePx = Math.max(MIN_FONT_SIZE, Math.round(style.fontSize * scale));
  const bodyPx = Math.max(12, Math.round(titlePx * 0.46));
  const pillPx = Math.max(11, Math.round(titlePx * 0.34));
  const { alpha, offsetY } = stageEnvelope(localSeconds, totalSeconds, config.intro, style.animationPreset);

  ctx.save();
  ctx.clearRect(0, 0, width, height);
  drawBackdrop(ctx, width, height, style);

  ctx.globalAlpha = alpha;
  ctx.translate(0, offsetY);

  const cardW = Math.round(width * 0.8);
  const cardH = Math.round(height * 0.62);
  const cardX = Math.round((width - cardW) / 2);
  const cardY = Math.round((height - cardH) / 2);
  drawCardFrame(ctx, cardX, cardY, cardW, cardH, Math.round(24 * scale), style);

  const pad = Math.round(Math.min(cardW, cardH) * 0.1);
  const jacketSize = Math.round(Math.min(cardH - pad * 2, cardW * 0.32));
  const jacketX = cardX + pad;
  const jacketY = Math.round(cardY + (cardH - jacketSize) / 2);
  drawJacket(ctx, jacket, jacketX, jacketY, jacketSize, style);

  const textX = jacketX + jacketSize + pad;
  const maxTextW = Math.max(80, cardX + cardW - pad - textX);
  let cursorY = jacketY + Math.round(jacketSize * 0.08);

  const diffParts = [metadata.difficulty, metadata.level ? `LV.${metadata.level}` : undefined]
    .filter((v): v is string => Boolean(v));
  if (diffParts.length > 0) {
    drawPill(
      ctx,
      diffParts.join(' '),
      textX,
      cursorY,
      pillPx,
      rgbaCss(style.accentColor, 0.24),
      rgbaCss(style.accentColor, 1)
    );
    cursorY += Math.round(pillPx * 2.4);
  }

  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `700 ${titlePx}px sans-serif`;
  ctx.fillText(metadata.title ?? 'Untitled Chart', textX, cursorY, maxTextW);
  cursorY += Math.round(titlePx * 1.3);

  if (metadata.subtitle) {
    ctx.fillStyle = rgbaCss(style.accentColor, 0.9);
    ctx.font = `500 ${bodyPx}px sans-serif`;
    ctx.fillText(metadata.subtitle, textX, cursorY, maxTextW);
    cursorY += Math.round(bodyPx * 1.45);
  }

  if (metadata.artists) {
    ctx.fillStyle = rgbaCss(style.textColor, 0.85);
    ctx.font = `500 ${bodyPx}px sans-serif`;
    ctx.fillText(metadata.artists, textX, cursorY, maxTextW);
    cursorY += Math.round(bodyPx * 1.45);
  }

  if (metadata.author) {
    ctx.fillStyle = rgbaCss(style.textColor, 0.65);
    ctx.font = `400 ${Math.max(11, Math.round(bodyPx * 0.88))}px sans-serif`;
    ctx.fillText(`Chart: ${metadata.author}`, textX, cursorY, maxTextW);
  }

  ctx.restore();
}

export function renderResultsFrameToCanvas(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  config: ChartPresentationConfig,
  metadata: ResolvedChartMetadata,
  results: ChartResultsSummary,
  jacket: PresentationJacketImage | null | undefined,
  localSeconds: number,
  totalSeconds: number
): void {
  const { style } = config;
  const scale = Math.min(width / 1280, height / 720);
  const titlePx = Math.max(MIN_FONT_SIZE, Math.round(style.fontSize * 0.78 * scale));
  const bodyPx = Math.max(12, Math.round(titlePx * 0.5));
  const pillPx = Math.max(11, Math.round(titlePx * 0.36));
  const { alpha, offsetY } = stageEnvelope(localSeconds, totalSeconds, config.results, style.animationPreset);

  ctx.save();
  ctx.clearRect(0, 0, width, height);
  drawBackdrop(ctx, width, height, style);

  ctx.globalAlpha = alpha;
  ctx.translate(0, offsetY);

  const cardW = Math.round(width * 0.84);
  const cardH = Math.round(height * 0.72);
  const cardX = Math.round((width - cardW) / 2);
  const cardY = Math.round((height - cardH) / 2);
  drawCardFrame(ctx, cardX, cardY, cardW, cardH, Math.round(24 * scale), style);

  const pad = Math.round(Math.min(cardW, cardH) * 0.08);
  const jacketSize = Math.round(Math.min(cardH * 0.42, cardW * 0.22));
  const headerX = cardX + pad;
  const headerY = cardY + pad;
  drawJacket(ctx, jacket, headerX, headerY, jacketSize, style);

  const infoX = headerX + jacketSize + pad;
  const maxInfoW = Math.max(80, cardX + cardW - pad - infoX);
  let cursorY = headerY;

  const badge = resultsBadgeLabel(results);
  const badgeW = drawPill(ctx, badge.text, infoX, cursorY, pillPx, badge.color, 'rgba(12, 16, 26, 0.98)');
  drawPill(
    ctx,
    provenanceLabel(results.source),
    infoX + badgeW + Math.round(12 * scale),
    cursorY,
    pillPx,
    rgbaCss(style.accentColor, 0.2),
    rgbaCss(style.accentColor, 1)
  );
  if (results.potentiallyIncomplete) {
    drawPill(
      ctx,
      'INCOMPLETE',
      infoX + badgeW + Math.round(12 * scale),
      cursorY + Math.round(pillPx * 2.1),
      Math.max(10, Math.round(pillPx * 0.88)),
      'rgba(255, 112, 92, 0.26)',
      'rgba(255, 178, 162, 0.98)'
    );
  }
  cursorY += Math.round(pillPx * 2.4);

  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `700 ${titlePx}px sans-serif`;
  ctx.fillText(metadata.title ?? 'Untitled Chart', infoX, cursorY, maxInfoW);
  cursorY += Math.round(titlePx * 1.25);

  const metaLine = [metadata.artists, metadata.author ? `Chart: ${metadata.author}` : undefined]
    .filter((v): v is string => Boolean(v))
    .join('  •  ');
  if (metaLine) {
    ctx.fillStyle = rgbaCss(style.textColor, 0.78);
    ctx.font = `400 ${bodyPx}px sans-serif`;
    ctx.fillText(metaLine, infoX, cursorY, maxInfoW);
  }

  const diffParts = [metadata.difficulty, metadata.level ? `LV.${metadata.level}` : undefined]
    .filter((v): v is string => Boolean(v));
  if (diffParts.length > 0) {
    drawPill(
      ctx,
      diffParts.join(' '),
      headerX,
      headerY + jacketSize + Math.round(14 * scale),
      pillPx,
      rgbaCss(style.accentColor, 0.2),
      rgbaCss(style.accentColor, 1)
    );
  }

  // Score, Max Combo, and Judgment grid.
  const gridY = Math.round(headerY + jacketSize + pad * 1.25);
  const gridW = cardW - pad * 2;
  const colW = Math.floor(gridW / 2);

  ctx.fillStyle = rgbaCss(style.textColor, 0.65);
  ctx.font = `600 ${pillPx}px sans-serif`;
  ctx.fillText('SCORE', headerX, gridY);
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `700 ${Math.round(titlePx * 1.1)}px sans-serif`;
  ctx.fillText(String(Math.max(0, Math.round(results.score))), headerX, gridY + Math.round(pillPx * 1.4));

  ctx.fillStyle = rgbaCss(style.textColor, 0.65);
  ctx.font = `600 ${pillPx}px sans-serif`;
  ctx.fillText('MAX COMBO', headerX + colW, gridY);
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `700 ${Math.round(titlePx * 1.1)}px sans-serif`;
  ctx.fillText(String(Math.max(0, Math.round(results.maxCombo))), headerX + colW, gridY + Math.round(pillPx * 1.4));

  const judges: Array<[string, number]> = [
    ['PERFECT', results.perfect],
    ['GREAT', results.great],
    ['GOOD', results.good],
    ['BAD', results.bad],
    ['MISS', results.miss]
  ];
  const judgeRowY = Math.round(gridY + titlePx * 2.1);
  const judgeCellW = Math.floor(gridW / judges.length);
  for (let i = 0; i < judges.length; i++) {
    const [label, value] = judges[i];
    const x = headerX + i * judgeCellW;
    ctx.fillStyle = rgbaCss(style.accentColor, 0.9);
    ctx.font = `600 ${Math.max(10, Math.round(pillPx * 0.92))}px sans-serif`;
    ctx.fillText(label, x, judgeRowY);
    ctx.fillStyle = rgbaCss(style.textColor, 1);
    ctx.font = `700 ${Math.round(bodyPx * 1.15)}px sans-serif`;
    ctx.fillText(String(Math.max(0, Math.round(value))), x, judgeRowY + Math.round(pillPx * 1.35));
  }

  ctx.restore();
}
