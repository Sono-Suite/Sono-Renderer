/**
 * Browser Unified Chart Presentation module.
 *
 * Mirrors the Rust `ChartPresentationConfig` schema in `src/chart_presentation.rs`
 * and renders optional pre-chart intro and post-chart results screens using the
 * exact `Sono-Overlay` `main2_16-9_1920x1080.object` bottom-left coordinates and
 * variable **Noto Sans JP** typography (SIL OFL 1.1). Zero proprietary assets.
 */

export const MAX_STAGE_DURATION_SECONDS = 30.0;
export const DEFAULT_AP_VIDEO_DURATION_SECONDS = 10.28335;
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

/** Exact recovered `Sono-Overlay` 60 FPS intro & ending timeline constants (seconds). */
export const OVERLAY_INTRO_DURATION_SECS = 300 / 60;
export const OVERLAY_INTRO_BLACK_FADE_END_SECS = 59 / 60;
export const OVERLAY_INTRO_SLIDE_END_SECS = 111 / 60;
export const OVERLAY_INTRO_SWEEP1_START_SECS = 60 / 60;
export const OVERLAY_INTRO_SWEEP1_END_SECS = 179 / 60;
export const OVERLAY_INTRO_SWEEP2_START_SECS = 180 / 60;
export const OVERLAY_INTRO_SWEEP2_END_SECS = 299 / 60;
export const OVERLAY_INTRO_EXIT_START_SECS = 270 / 60;
export const OVERLAY_INTRO_EXIT_END_SECS = 299 / 60;
export const OVERLAY_ENDING_FADE_START_SECS = (3891 - 3620) / 60;
export const OVERLAY_ENDING_FADE_END_SECS = (3935 - 3620) / 60;
export const OVERLAY_ENDING_HOLD_END_SECS = (4000 - 3620) / 60;
/** `.object` timeline frame rate and AP ending hold end (frames relative to `3620`). */
export const OVERLAY_OBJECT_FPS = 60;
export const OVERLAY_ENDING_HOLD_END_FRAME = 380;

function decelQuad(t: number): number {
  const x = clamp01(t);
  const inv = 1 - x;
  return 1 - inv * inv;
}

/** Intro black fade overlay opacity: `1.0 -> 0.0` over `0..59/60s`. */
export function introBlackFadeOpacity(localSeconds: number): number {
  if (!Number.isFinite(localSeconds) || localSeconds <= 0) return 1.0;
  if (localSeconds >= OVERLAY_INTRO_BLACK_FADE_END_SECS) return 0.0;
  return 1.0 - localSeconds / OVERLAY_INTRO_BLACK_FADE_END_SECS;
}

/** Intro exit opacity: `1.0` until `270/60s`, fading linearly to `0.0` at `299/60s`. */
export function introExitOpacity(localSeconds: number): number {
  if (!Number.isFinite(localSeconds) || localSeconds <= OVERLAY_INTRO_EXIT_START_SECS) return 1.0;
  if (localSeconds >= OVERLAY_INTRO_EXIT_END_SECS) return 0.0;
  const span = OVERLAY_INTRO_EXIT_END_SECS - OVERLAY_INTRO_EXIT_START_SECS;
  return 1.0 - (localSeconds - OVERLAY_INTRO_EXIT_START_SECS) / span;
}

/** Dual `start_grad` sweep Y offset (`+1500 -> 0` quadratic decel) for `60..179` & `180..299`. */
export function introSweepYOffset(localSeconds: number): number | null {
  if (!Number.isFinite(localSeconds)) return null;
  if (
    localSeconds >= OVERLAY_INTRO_SWEEP1_START_SECS &&
    localSeconds <= OVERLAY_INTRO_SWEEP1_END_SECS
  ) {
    const t =
      (localSeconds - OVERLAY_INTRO_SWEEP1_START_SECS) /
      (OVERLAY_INTRO_SWEEP1_END_SECS - OVERLAY_INTRO_SWEEP1_START_SECS);
    return 1500 * (1 - decelQuad(t));
  }
  if (
    localSeconds >= OVERLAY_INTRO_SWEEP2_START_SECS &&
    localSeconds <= OVERLAY_INTRO_SWEEP2_END_SECS
  ) {
    const t =
      (localSeconds - OVERLAY_INTRO_SWEEP2_START_SECS) /
      (OVERLAY_INTRO_SWEEP2_END_SECS - OVERLAY_INTRO_SWEEP2_START_SECS);
    return 1500 * (1 - decelQuad(t));
  }
  return null;
}

/** Ending black fade opacity: `0.0` until `271/60s`, `1.0` at `315/60s`, held at `1.0`. */
export function endingBlackFadeOpacity(localSeconds: number): number {
  if (!Number.isFinite(localSeconds) || localSeconds <= OVERLAY_ENDING_FADE_START_SECS) return 0.0;
  if (localSeconds >= OVERLAY_ENDING_FADE_END_SECS) return 1.0;
  const span = OVERLAY_ENDING_FADE_END_SECS - OVERLAY_ENDING_FADE_START_SECS;
  return (localSeconds - OVERLAY_ENDING_FADE_START_SECS) / span;
}

/**
 * Map an intro-local time onto the 5.0 s reference `.object` timeline (mirrors Rust
 * `intro_object_seconds`). A configured intro of `totalSeconds` scales all keyframes
 * by `OVERLAY_INTRO_DURATION_SECS / totalSeconds`; non-positive totals stay 1:1.
 */
export function introObjectSeconds(localSeconds: number, totalSeconds: number): number {
  if (!Number.isFinite(localSeconds) || !Number.isFinite(totalSeconds) || totalSeconds <= 0) {
    return localSeconds;
  }
  return localSeconds * (OVERLAY_INTRO_DURATION_SECS / totalSeconds);
}

/** Default stage lengths: the 5 s intro and the 380-frame AP ending at 60 FPS. */
export const OVERLAY_INTRO_REFERENCE_SECONDS = 5;
export const OVERLAY_ENDING_REFERENCE_SECONDS = 380 / 60;

/** Visible AP ending frames at `fps`: `ceil(380 * fps / 60)` (mirrors Rust `ap_ending_hold_frames`). */
export function apEndingHoldFrames(fps: number): number {
  const rate = Number.isFinite(fps) && fps >= 1 ? fps : 1;
  return Math.ceil((OVERLAY_ENDING_HOLD_END_FRAME * rate) / OVERLAY_OBJECT_FPS);
}

export type RgbaColor = [number, number, number, number];

export type PresentationAnimationPreset = 'fade' | 'slide' | 'none';

export type ResultDataMode = 'auto' | 'autoplay_forecast' | 'manual';

/** Output aspect-ratio policy; mirrors Rust `AspectMode` (`"16:9"` default, `"4:3"`, `"auto"`). */
export type AspectMode = '16:9' | '4:3' | 'auto';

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
  /** Mirrors Rust `aspect_mode` (serialized as `aspectMode` over IPC). */
  aspectMode: AspectMode;
  /** Mirrors Rust `auto_play_badge`: draw the AUTO-PLAY badge on gameplay (default off). */
  autoPlayBadge?: boolean;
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
      durationSeconds: OVERLAY_INTRO_REFERENCE_SECONDS,
      transitionSeconds: 0
    },
    results: {
      durationSeconds: OVERLAY_ENDING_REFERENCE_SECONDS,
      transitionSeconds: 0
    },
    resultsSource: 'auto',
    aspectMode: '16:9',
    autoPlayBadge: false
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

function resultsBadgeLabel(results: ChartResultsSummary): { text: string; color: string } {
  if (results.isAllPerfect) return { text: 'ALL PERFECT', color: 'rgba(104, 224, 255, 0.96)' };
  if (results.isFullCombo) return { text: 'FULL COMBO', color: 'rgba(255, 198, 92, 0.96)' };
  return { text: 'STAGE CLEAR', color: 'rgba(160, 225, 168, 0.94)' };
}

/**
 * Composite an `assets/ap.mp4` / `assets/ap_43.mp4` RGB24 frame over the frozen
 * final gameplay frame using the `Sono-Overlay` dim toward black, then `unmult`
 * with Normal blending: `src + dst * (255 - max(src)) / 255` per RGB pixel.
 * Mirrors Rust `render_ap_ending_frame`.
 */
export function renderApEndingFrame(
  rgb: Uint8Array | Uint8ClampedArray,
  apRgb: Uint8Array | Uint8ClampedArray,
  dimOpacity = 0.5
): void {
  const a = clamp01(dimOpacity);
  const inv = 1 - a;
  const len = Math.min(rgb.length, apRgb.length);
  for (let i = 0; i + 2 < len; i += 3) {
    const keep = 255 - Math.max(apRgb[i], apRgb[i + 1], apRgb[i + 2]);
    for (let c = i; c < i + 3; c++) {
      const dimmed = Math.round(rgb[c] * inv);
      rgb[c] = Math.min(255, apRgb[c] + Math.floor((dimmed * keep + 127) / 255));
    }
  }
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

  // Artists at (-380.0, +364.5) — Rodin NTLG DB / Bold equivalent (700).
  if (metadata.artists) {
    const p = overlayToPx(OVERLAY_COORDS.artists.x, OVERLAY_COORDS.artists.y, width, height);
    ctx.textAlign = 'left';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = rgbaCss(style.textColor, 0.88);
    ctx.font = `700 ${artistPx}px ${FONT_STACK}`;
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

/**
 * Render the post-chart ending frame over the frozen final gameplay frame.
 *
 * The custom AP results dashboard (score panel, judgment grid, song info card,
 * placeholder jacket, and provenance badge) has been removed.
 * When `apVideoActive` is `true`, only the `Sono-Overlay` 50% dim is applied so
 * `assets/ap.mp4` / `assets/ap_43.mp4` can be composited on top.
 * When `apVideoActive` is `false`, only the minimal centered status banner is
 * drawn over the dimmed frame.
 */
export function renderResultsFrameToCanvas(
  ctx: CanvasRenderingContext2D,
  width: number,
  height: number,
  config: ChartPresentationConfig,
  _metadata: ResolvedChartMetadata,
  results: ChartResultsSummary,
  _jacket: PresentationJacketImage | null | undefined,
  localSeconds: number,
  totalSeconds: number,
  apVideoActive = false
): void {
  const { style } = config;
  const sx = width / OVERLAY_REF_WIDTH;
  const sy = height / OVERLAY_REF_HEIGHT;
  const scale = Math.min(sx, sy);
  const { alpha } = stageEnvelope(
    localSeconds,
    totalSeconds,
    config.results,
    style.animationPreset
  );

  ctx.save();
  // 1. Native-matching 50% dim scrim over the frozen final gameplay frame.
  ctx.fillStyle = 'rgba(0, 0, 0, 0.5)';
  ctx.fillRect(0, 0, width, height);

  // 2. When ap.mp4 is composited on top, keep the ending completely clean.
  if (apVideoActive) {
    ctx.restore();
    return;
  }

  // 3. Fallback when no AP video frame is available: minimal centered status banner only.
  ctx.globalAlpha = alpha;
  const badge = resultsBadgeLabel(results);
  const bannerW = Math.max(200, width * 0.68);
  const bannerH = Math.max(40, 150 * sy);
  const bannerX = (width - bannerW) / 2;
  const bannerY = (height - bannerH) / 2;
  roundedRectPath(ctx, bannerX, bannerY, bannerW, bannerH, 16 * scale);
  ctx.fillStyle = 'rgba(10, 12, 22, 0.6471)';
  ctx.fill();

  const headingPx = Math.max(20, Math.round(96 * sy));
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillStyle = badge.color;
  ctx.font = `900 ${headingPx}px ${FONT_STACK}`;
  ctx.fillText(badge.text, width / 2, height / 2, Math.max(40, bannerW - 40 * sx));

  ctx.restore();
}
