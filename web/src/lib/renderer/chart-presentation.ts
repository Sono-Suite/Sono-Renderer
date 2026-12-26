/**
 * Browser Unified Chart Presentation module.
 *
 * Mirrors the Rust `ChartPresentationConfig` schema in `src/chart_presentation.rs`
 * and renders optional pre-chart intro and post-chart results screens using the
 * exact `Sono-Overlay` `main2_16-9_1920x1080.object` bottom-left coordinates and
 * variable **Noto Sans JP** typography (SIL OFL 1.1). Zero proprietary assets.
 */

export const MAX_STAGE_DURATION_SECONDS = 30.0;
export const MIN_FONT_SIZE = 8.0;
export const MAX_FONT_SIZE = 192.0;

export const PRESENTATION_FONT_FAMILY = '"Noto Sans JP"';
export const PRESENTATION_FONT_URL = '/fonts/NotoSansJP-VF.ttf';

/** Exact `Sono-Overlay` `main2_16-9_1920x1080.object` bottom-left coordinates. */
export const OVERLAY_REF_WIDTH = 1920;
export const OVERLAY_REF_HEIGHT = 1080;

export const OVERLAY_COORDS = {
  coverJacket: { x: -618.0, y: 245.0 },
  difficultyBacking: { x: -661.5, y: 288.0 },
  difficultyText: { x: -845.0, y: 422.0 },
  subtitle: { x: -380.0, y: 200.0 },
  title: { x: -378.5, y: 274.0 },
  artists: { x: -380.0, y: 364.5 },
  author: { x: -380.0, y: 413.0 }
} as const;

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

const FONT_STACK = `${PRESENTATION_FONT_FAMILY}, sans-serif`;

let cachedFontLoadPromise: Promise<boolean> | null = null;

/**
 * Load the bundled variable Noto Sans JP font (`100–900`) into `document.fonts`.
 * Safe no-op returning `false` in headless/Node environments where `FontFace`
 * or `document` is unavailable.
 */
export function loadPresentationFontFace(url = PRESENTATION_FONT_URL): Promise<boolean> {
  if (cachedFontLoadPromise && url === PRESENTATION_FONT_URL) {
    return cachedFontLoadPromise;
  }
  if (typeof FontFace === 'undefined' || typeof document === 'undefined' || !document.fonts) {
    return Promise.resolve(false);
  }
  const task = (async () => {
    try {
      const face = new FontFace('Noto Sans JP', `url(${url})`, {
        weight: '100 900',
        style: 'normal',
        display: 'swap'
      });
      const loaded = await face.load();
      document.fonts.add(loaded);
      return true;
    } catch {
      return false;
    }
  })();
  if (url === PRESENTATION_FONT_URL) {
    cachedFontLoadPromise = task;
  }
  return task;
}

/**
 * Convert centered `Sono-Overlay` 1920×1080 coordinates `(ox, oy)` into canvas
 * pixel coordinates scaled to `(width, height)`.
 */
export function overlayToPx(
  ox: number,
  oy: number,
  width: number,
  height: number
): { x: number; y: number } {
  return {
    x: (ox + OVERLAY_REF_WIDTH / 2) * (width / OVERLAY_REF_WIDTH),
    y: (oy + OVERLAY_REF_HEIGHT / 2) * (height / OVERLAY_REF_HEIGHT)
  };
}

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

function easeOutCubic(t: number): number {
  const u = 1 - clamp01(t);
  return 1 - u * u * u;
}

/**
 * Compute normalized [0, 1] alpha for a presentation stage transition.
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
): { alpha: number; coverOffsetX: number; coverOffsetY: number } {
  if (preset === 'none' || timing.transitionSeconds <= 0) {
    return { alpha: 1, coverOffsetX: 0, coverOffsetY: 0 };
  }
  const fadeIn = transitionAlpha(localSeconds, totalSeconds, timing.transitionSeconds, true);
  const fadeOut = transitionAlpha(localSeconds, totalSeconds, timing.transitionSeconds, false);
  const alpha = Math.min(fadeIn, fadeOut);
  const decel = easeOutCubic(fadeIn);
  // Sono-Overlay cover jacket decel slide-in: (X: +43 -> 0, Y: -43 -> 0).
  const coverOffsetX = 43 * (1 - decel);
  const coverOffsetY = -43 * (1 - decel);
  return { alpha, coverOffsetX, coverOffsetY };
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
  gradient.addColorStop(
    1,
    rgbaCss([
      Math.min(255, style.backgroundColor[0] + Math.round(style.accentColor[0] * 0.14)),
      Math.min(255, style.backgroundColor[1] + Math.round(style.accentColor[1] * 0.14)),
      Math.min(255, style.backgroundColor[2] + Math.round(style.accentColor[2] * 0.18)),
      255
    ])
  );
  ctx.fillStyle = gradient;
  ctx.fillRect(0, 0, width, height);
}

function drawJacket(
  ctx: CanvasRenderingContext2D,
  jacket: PresentationJacketImage | null | undefined,
  centerX: number,
  centerY: number,
  size: number,
  style: ChartPresentationStyle
): void {
  const x = centerX - size / 2;
  const y = centerY - size / 2;
  const radius = size * 0.04;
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
    ctx.font = `600 ${Math.max(12, Math.round(size * 0.12))}px ${FONT_STACK}`;
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('NO COVER', centerX, centerY);
  }
  ctx.restore();
  roundedRectPath(ctx, x, y, size, size, radius);
  ctx.lineWidth = Math.max(1.5, size * 0.006);
  ctx.strokeStyle = rgbaCss(style.accentColor, 0.55);
  ctx.stroke();
}

function drawPill(
  ctx: CanvasRenderingContext2D,
  text: string,
  x: number,
  y: number,
  fontSize: number,
  weight: number,
  bgColor: string,
  textColor: string
): number {
  ctx.font = `${weight} ${fontSize}px ${FONT_STACK}`;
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
  if (results.isAllPerfect) return { text: 'ALL PERFECT', color: 'rgba(104, 224, 255, 0.96)' };
  if (results.isFullCombo) return { text: 'FULL COMBO', color: 'rgba(255, 198, 92, 0.96)' };
  return { text: 'STAGE CLEAR', color: 'rgba(160, 225, 168, 0.94)' };
}

/**
 * Draw the shared `Sono-Overlay` bottom-left song metadata block:
 * cover jacket, difficulty backing & text, subtitle, title, artists, and author.
 */
function drawOverlaySongBlock(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  style: ChartPresentationStyle,
  metadata: ResolvedChartMetadata,
  jacket: PresentationJacketImage | null | undefined,
  coverOffsetX: number,
  coverOffsetY: number
): void {
  const sx = width / OVERLAY_REF_WIDTH;
  const sy = height / OVERLAY_REF_HEIGHT;
  const scale = Math.min(sx, sy);

  const jacketSize = 360 * scale;
  const coverPos = overlayToPx(
    OVERLAY_COORDS.coverJacket.x + coverOffsetX,
    OVERLAY_COORDS.coverJacket.y + coverOffsetY,
    width,
    height
  );

  // Difficulty backing polygon/rect anchored at (-661.5, +288.0).
  const diffBackPos = overlayToPx(
    OVERLAY_COORDS.difficultyBacking.x,
    OVERLAY_COORDS.difficultyBacking.y,
    width,
    height
  );
  const diffBackW = 420 * sx;
  const diffBackH = 340 * sy;
  roundedRectPath(
    ctx,
    diffBackPos.x - diffBackW / 2,
    diffBackPos.y - diffBackH / 2,
    diffBackW,
    diffBackH,
    18 * scale
  );
  ctx.fillStyle = rgbaCss([10, 14, 24, 212]);
  ctx.fill();
  ctx.lineWidth = Math.max(1.5, 2.5 * scale);
  ctx.strokeStyle = rgbaCss(style.accentColor, 0.6);
  ctx.stroke();

  // Cover jacket drawn above the backing card with decel slide-in offset.
  drawJacket(ctx, jacket, coverPos.x, coverPos.y, jacketSize, style);

  // Difficulty text at (-845.0, +422.0) — Rodin NTLG EB equivalent (800).
  const diffLabel = [metadata.difficulty, metadata.level ? `LV.${metadata.level}` : undefined]
    .filter((v): v is string => Boolean(v))
    .join(' ');
  if (diffLabel) {
    const diffTextPos = overlayToPx(
      OVERLAY_COORDS.difficultyText.x,
      OVERLAY_COORDS.difficultyText.y,
      width,
      height
    );
    const diffPx = Math.max(12, Math.round(30 * scale));
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = rgbaCss(style.accentColor, 1);
    ctx.font = `800 ${diffPx}px ${FONT_STACK}`;
    ctx.fillText(diffLabel, diffTextPos.x, diffTextPos.y, 400 * sx);
  }

  const maxTextW = Math.max(120, width - overlayToPx(OVERLAY_COORDS.title.x, 0, width, height).x - 64 * sx);
  const titlePx = Math.max(MIN_FONT_SIZE, Math.round(style.fontSize * 1.15 * scale));
  const subtitlePx = Math.max(12, Math.round(28 * scale));
  const artistPx = Math.max(12, Math.round(30 * scale));
  const authorPx = Math.max(11, Math.round(24 * scale));

  // Subtitle at (-380.0, +200.0) — Rodin NTLG DB equivalent (600).
  if (metadata.subtitle) {
    const p = overlayToPx(OVERLAY_COORDS.subtitle.x, OVERLAY_COORDS.subtitle.y, width, height);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = rgbaCss(style.accentColor, 0.94);
    ctx.font = `600 ${subtitlePx}px ${FONT_STACK}`;
    ctx.fillText(metadata.subtitle, p.x, p.y, maxTextW);
  }

  // Title at (-378.5, +274.0) — Rodin NTLG EB equivalent (800).
  const titlePos = overlayToPx(OVERLAY_COORDS.title.x, OVERLAY_COORDS.title.y, width, height);
  ctx.textAlign = 'left';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `800 ${titlePx}px ${FONT_STACK}`;
  ctx.fillText(metadata.title ?? 'Untitled Chart', titlePos.x, titlePos.y, maxTextW);

  // Artists at (-380.0, +364.5) — Rodin NTLG DB equivalent (600).
  if (metadata.artists) {
    const p = overlayToPx(OVERLAY_COORDS.artists.x, OVERLAY_COORDS.artists.y, width, height);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = rgbaCss(style.textColor, 0.88);
    ctx.font = `600 ${artistPx}px ${FONT_STACK}`;
    ctx.fillText(metadata.artists, p.x, p.y, maxTextW);
  }

  // Chart author at (-380.0, +413.0) — Rodin NTLG DB equivalent (600).
  if (metadata.author) {
    const p = overlayToPx(OVERLAY_COORDS.author.x, OVERLAY_COORDS.author.y, width, height);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = rgbaCss(style.textColor, 0.72);
    ctx.font = `600 ${authorPx}px ${FONT_STACK}`;
    ctx.fillText(`Chart: ${metadata.author}`, p.x, p.y, maxTextW);
  }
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
  const { alpha, coverOffsetX, coverOffsetY } = stageEnvelope(
    localSeconds,
    totalSeconds,
    config.intro,
    style.animationPreset
  );

  ctx.save();
  ctx.clearRect(0, 0, width, height);
  drawBackdrop(ctx, width, height, style);

  ctx.globalAlpha = alpha;
  drawOverlaySongBlock(ctx, width, height, style, metadata, jacket, coverOffsetX, coverOffsetY);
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
  const sx = width / OVERLAY_REF_WIDTH;
  const sy = height / OVERLAY_REF_HEIGHT;
  const scale = Math.min(sx, sy);
  const { alpha, coverOffsetX, coverOffsetY } = stageEnvelope(
    localSeconds,
    totalSeconds,
    config.results,
    style.animationPreset
  );

  ctx.save();
  ctx.clearRect(0, 0, width, height);
  drawBackdrop(ctx, width, height, style);

  // Native-matching 50% dim scrim over the backdrop.
  ctx.fillStyle = 'rgba(0, 0, 0, 0.5)';
  ctx.fillRect(0, 0, width, height);

  ctx.globalAlpha = alpha;

  // Bottom-left Sono-Overlay song block (kept clear of the top-right results panel).
  drawOverlaySongBlock(ctx, width, height, style, metadata, jacket, coverOffsetX, coverOffsetY);

  // Top-right results panel with provenance badge + score/combo/judgment grid.
  const panelW = Math.round(780 * sx);
  const panelH = Math.round(440 * sy);
  const panelX = width - panelW - Math.round(72 * sx);
  const panelY = Math.round(64 * sy);
  roundedRectPath(ctx, panelX, panelY, panelW, panelH, 24 * scale);
  ctx.fillStyle = rgbaCss([12, 16, 28, 224]);
  ctx.fill();
  ctx.lineWidth = Math.max(1.5, 2.5 * scale);
  ctx.strokeStyle = rgbaCss(style.accentColor, 0.6);
  ctx.stroke();

  const pad = Math.round(40 * scale);
  const innerX = panelX + pad;
  const innerW = panelW - pad * 2;
  let cursorY = panelY + pad;

  const badge = resultsBadgeLabel(results);
  const headingPx = Math.max(20, Math.round(54 * scale));
  const pillPx = Math.max(11, Math.round(20 * scale));
  const labelPx = Math.max(11, Math.round(18 * scale));
  const valuePx = Math.max(16, Math.round(42 * scale));

  // Provenance badge(s) pinned at top-right of the panel.
  const provText = provenanceLabel(results.source);
  ctx.font = `700 ${pillPx}px ${FONT_STACK}`;
  const provW = Math.ceil(ctx.measureText(provText).width + pillPx * 1.5);
  drawPill(
    ctx,
    provText,
    panelX + panelW - pad - provW,
    cursorY,
    pillPx,
    700,
    rgbaCss(style.accentColor, 0.22),
    rgbaCss(style.accentColor, 1)
  );
  if (results.potentiallyIncomplete) {
    const incText = 'INCOMPLETE';
    const incPx = Math.max(10, Math.round(pillPx * 0.85));
    ctx.font = `700 ${incPx}px ${FONT_STACK}`;
    const incW = Math.ceil(ctx.measureText(incText).width + incPx * 1.5);
    drawPill(
      ctx,
      incText,
      panelX + panelW - pad - incW,
      cursorY + Math.round(pillPx * 2.0),
      incPx,
      700,
      'rgba(255, 112, 92, 0.26)',
      'rgba(255, 178, 162, 0.98)'
    );
  }

  // Prominent results heading — weight 900.
  ctx.textAlign = 'left';
  ctx.textBaseline = 'top';
  ctx.fillStyle = badge.color;
  ctx.font = `900 ${headingPx}px ${FONT_STACK}`;
  ctx.fillText(badge.text, innerX, cursorY, innerW - provW - 16 * sx);
  cursorY += Math.round(headingPx * 1.6);

  // Score & Max Combo row — labels 600, values 800.
  const colW = Math.floor(innerW / 2);
  ctx.fillStyle = rgbaCss(style.textColor, 0.68);
  ctx.font = `600 ${labelPx}px ${FONT_STACK}`;
  ctx.fillText('SCORE', innerX, cursorY);
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `800 ${valuePx}px ${FONT_STACK}`;
  ctx.fillText(String(Math.max(0, Math.round(results.score))), innerX, cursorY + Math.round(labelPx * 1.35));

  ctx.fillStyle = rgbaCss(style.textColor, 0.68);
  ctx.font = `600 ${labelPx}px ${FONT_STACK}`;
  ctx.fillText('MAX COMBO', innerX + colW, cursorY);
  ctx.fillStyle = rgbaCss(style.textColor, 1);
  ctx.font = `800 ${valuePx}px ${FONT_STACK}`;
  ctx.fillText(
    String(Math.max(0, Math.round(results.maxCombo))),
    innerX + colW,
    cursorY + Math.round(labelPx * 1.35)
  );

  // Judgment grid — labels 700, values 700.
  const judges: Array<[string, number]> = [
    ['PERFECT', results.perfect],
    ['GREAT', results.great],
    ['GOOD', results.good],
    ['BAD', results.bad],
    ['MISS', results.miss]
  ];
  const judgeRowY = Math.round(cursorY + valuePx * 2.1);
  const judgeCellW = Math.floor(innerW / judges.length);
  for (let i = 0; i < judges.length; i++) {
    const [label, value] = judges[i];
    const x = innerX + i * judgeCellW;
    ctx.fillStyle = rgbaCss(style.accentColor, 0.92);
    ctx.font = `700 ${labelPx}px ${FONT_STACK}`;
    ctx.fillText(label, x, judgeRowY);
    ctx.fillStyle = rgbaCss(style.textColor, 1);
    ctx.font = `700 ${Math.round(valuePx * 0.72)}px ${FONT_STACK}`;
    ctx.fillText(String(Math.max(0, Math.round(value))), x, judgeRowY + Math.round(labelPx * 1.4));
  }

  ctx.restore();
}
