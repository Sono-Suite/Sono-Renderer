/**
 * Moving watermark settings for the browser UI, mapped to the renderer's `WatermarkConfig.moving`
 * JSON (serde shape of `MovingWatermarkConfig` in `src/watermark.rs`). The UI keeps friendly
 * camelCase names; `movingWatermarkJson` and `movingSettingsFromJson` convert both ways so the
 * same profile document works on desktop and in the browser.
 */

export const MOVING_LAYERS = ['after-background', 'before-gameplay-ui', 'after-gameplay-ui', 'topmost'] as const;
export type MovingLayer = (typeof MOVING_LAYERS)[number];

export const MOVING_ANCHORS = [
  'top-left', 'top-center', 'top-right', 'center-left', 'center', 'center-right', 'bottom-left', 'bottom-center', 'bottom-right'
] as const;
export type MovingAnchor = (typeof MOVING_ANCHORS)[number];

export const MOVING_MOVEMENTS = ['static', 'linear', 'waypoints', 'random-waypoints'] as const;
export type MovingMovement = (typeof MOVING_MOVEMENTS)[number];

export const MOVING_BOUNDARIES = ['bounce', 'wrap', 'clamp'] as const;
export type MovingBoundary = (typeof MOVING_BOUNDARIES)[number];

export const MOVING_INTERPOLATIONS = ['linear', 'smooth-step'] as const;
export type MovingInterpolation = (typeof MOVING_INTERPOLATIONS)[number];

export type MovingContentKind = 'text' | 'image';

export interface MovingWatermarkSettings {
  contentKind: MovingContentKind;
  /** Text shown when `contentKind` is `text`. */
  text: string;
  /** Image id (the PNG file name) when `contentKind` is `image`. */
  imageAssetId: string | null;
  /** True once the user has chosen the PNG in this session; the bytes are never saved. */
  imageLoaded: boolean;
  /** PNG bytes for the renderer; kept in memory only. */
  imageBytes: ArrayBuffer | null;
  fontSize: number;
  opacity: number;
  scale: number;
  rotationDegrees: number;
  /** `#rrggbb`; alpha is always 255. */
  color: string;
  anchor: MovingAnchor;
  /** Where the anchor point sits, as a fraction of the frame. */
  startX: number;
  startY: number;
  /** Not editable here; kept so an imported profile is not changed by saving it. */
  bounds: [number, number, number, number];
  imageHeight: number;
  movement: MovingMovement;
  velocityX: number;
  velocityY: number;
  boundary: MovingBoundary;
  /** Waypoints as normalised `[x, y]` pairs. */
  points: [number, number][];
  segmentSeconds: number;
  interpolation: MovingInterpolation;
  repeat: boolean;
  animated: boolean;
  animationPeriodSeconds: number;
  animationScaleAmplitude: number;
  animationRotationAmplitudeDegrees: number;
  animationOpacityAmplitude: number;
  startTime: number;
  /** `true` means visible until the end of the output. */
  untilEnd: boolean;
  durationSeconds: number;
  timingRepeat: boolean;
  layer: MovingLayer;
}

/** Limits copied from the desktop watermark controls (`src/gui/watermark_settings.rs`). */
export const MOVING_LIMITS = {
  fontSize: { min: 6, max: 256 },
  scale: { min: 0.05, max: 8 },
  rotationDegrees: { min: -180, max: 180 },
  velocity: { min: -2, max: 2 },
  segmentSeconds: { min: 0.1, max: 60 },
  animationPeriodSeconds: { min: 0.1, max: 120 },
  startTime: { min: 0, max: 86400 },
  durationSeconds: { min: 0.1, max: 86400 },
  animationRotationAmplitudeDegrees: { min: 0, max: 180 },
  unit: { min: 0, max: 1 }
} as const;

export const MOVING_IMAGE_MAX_BYTES = 8 * 1024 * 1024;

export const DEFAULT_MOVING_SETTINGS: MovingWatermarkSettings = {
  contentKind: 'text',
  text: 'Sono-Renderer',
  imageAssetId: null,
  imageLoaded: false,
  imageBytes: null,
  fontSize: 42,
  opacity: 0.16,
  scale: 1,
  rotationDegrees: -18,
  color: '#ffffff',
  anchor: 'center',
  startX: 0.5,
  startY: 0.5,
  bounds: [0.05, 0.05, 0.9, 0.9],
  imageHeight: 128,
  movement: 'static',
  velocityX: 0.08,
  velocityY: 0.06,
  boundary: 'bounce',
  points: [[0.15, 0.2], [0.85, 0.8]],
  segmentSeconds: 2,
  interpolation: 'linear',
  repeat: true,
  animated: false,
  animationPeriodSeconds: 4,
  animationScaleAmplitude: 0,
  animationRotationAmplitudeDegrees: 0,
  animationOpacityAmplitude: 0,
  startTime: 0,
  untilEnd: true,
  durationSeconds: 10,
  timingRepeat: false,
  layer: 'after-gameplay-ui'
};

/** Which controls the chosen movement needs; the UI shows only these. */
export function movingFieldsFor(movement: MovingMovement): { velocity: boolean; boundary: boolean; points: boolean; interval: boolean; interpolation: boolean } {
  return {
    velocity: movement === 'linear',
    boundary: movement === 'linear',
    points: movement === 'waypoints',
    interval: movement === 'waypoints' || movement === 'random-waypoints',
    interpolation: movement === 'waypoints' || movement === 'random-waypoints'
  };
}

/** `#rrggbb` to the renderer's `[r, g, b, a]`. Invalid colours fall back to white. */
export function hexToRgba(hex: string): [number, number, number, number] {
  const match = /^#([0-9a-fA-F]{6})$/.exec(hex.trim());
  if (!match) return [255, 255, 255, 255];
  const value = parseInt(match[1], 16);
  return [(value >> 16) & 255, (value >> 8) & 255, value & 255, 255];
}

/** `[r, g, b, a]` back to `#rrggbb` (alpha ignored). */
export function rgbaToHex(rgba: readonly number[]): string {
  const [r, g, b] = [0, 1, 2].map((i) => Math.max(0, Math.min(255, Math.round(Number(rgba[i]) || 0))));
  return '#' + [r, g, b].map((v) => v.toString(16).padStart(2, '0')).join('');
}

/** The `moving` object of a `WatermarkConfig` JSON document. */
export function movingWatermarkJson(settings: MovingWatermarkSettings, enabled: boolean): Record<string, unknown> {
  const content = settings.contentKind === 'image' && settings.imageAssetId
    ? { kind: 'image', asset: settings.imageAssetId, source: [0, 0, 1, 1] }
    : { kind: 'text', text: settings.text.trim() };
  const movement: Record<string, unknown> =
    settings.movement === 'linear' ? { kind: 'linear', velocity: [settings.velocityX, settings.velocityY], boundary: settings.boundary }
    : settings.movement === 'waypoints' ? { kind: 'waypoints', points: settings.points, segment_seconds: settings.segmentSeconds, interpolation: settings.interpolation, repeat: settings.repeat }
    : settings.movement === 'random-waypoints' ? { kind: 'random-waypoints', segment_seconds: settings.segmentSeconds, interpolation: settings.interpolation }
    : { kind: 'static' };
  return {
    enabled,
    content,
    font: null,
    font_size: settings.fontSize,
    image_height: settings.imageHeight,
    opacity: settings.opacity,
    scale: settings.scale,
    rotation_degrees: settings.rotationDegrees,
    color: [...hexToRgba(settings.color)],
    start: [settings.startX, settings.startY],
    anchor: settings.anchor,
    bounds: [...settings.bounds],
    movement,
    timing: { start_time: settings.startTime, duration: settings.untilEnd ? null : settings.durationSeconds, repeat: settings.timingRepeat },
    animation: settings.animated
      ? {
          period_seconds: settings.animationPeriodSeconds,
          scale_amplitude: settings.animationScaleAmplitude,
          rotation_amplitude_degrees: settings.animationRotationAmplitudeDegrees,
          opacity_amplitude: settings.animationOpacityAmplitude,
          phase_radians: 0
        }
      : null,
    layer: settings.layer
  };
}

function pick<T extends string>(value: unknown, allowed: readonly T[], fallback: T): T {
  return typeof value === 'string' && (allowed as readonly string[]).includes(value) ? (value as T) : fallback;
}

function num(value: unknown, fallback: number): number {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

/**
 * Settings from a `moving` object (profile import). Missing fields take the defaults, unknown
 * enum values are rejected so a typo in a profile is reported instead of silently changing the look.
 */
export function movingSettingsFromJson(json: unknown): { settings: MovingWatermarkSettings; enabled: boolean } | { error: string } {
  if (!json || typeof json !== 'object') return { error: 'The profile has no moving watermark section.' };
  const moving = json as Record<string, any>;
  const base: MovingWatermarkSettings = { ...DEFAULT_MOVING_SETTINGS };
  const content = moving.content ?? {};
  if (content.kind !== undefined && content.kind !== 'text' && content.kind !== 'image') return { error: `Unknown moving content kind "${String(content.kind)}".` };
  const movementJson = moving.movement ?? { kind: 'static' };
  const movement = pick(movementJson.kind, MOVING_MOVEMENTS, '' as MovingMovement);
  if (!movement) return { error: `Unknown movement "${String(movementJson.kind)}".` };
  const anchor = pick(moving.anchor, MOVING_ANCHORS, base.anchor);
  const layer = pick(moving.layer, MOVING_LAYERS, base.layer);
  if (moving.anchor !== undefined && anchor !== moving.anchor) return { error: `Unknown anchor "${String(moving.anchor)}".` };
  if (moving.layer !== undefined && layer !== moving.layer) return { error: `Unknown layer "${String(moving.layer)}".` };
  const boundary = pick(movementJson.boundary, MOVING_BOUNDARIES, base.boundary);
  const interpolation = pick(movementJson.interpolation, MOVING_INTERPOLATIONS, base.interpolation);
  const timing = moving.timing ?? {};
  const animation = moving.animation ?? null;
  const color = Array.isArray(moving.color) ? rgbaToHex(moving.color) : base.color;
  const points = Array.isArray(movementJson.points) && movementJson.points.length >= 2
    ? movementJson.points.map((p: unknown[]) => [num(p[0], 0), num(p[1], 0)] as [number, number])
    : base.points;
  const settings: MovingWatermarkSettings = {
    ...base,
    contentKind: content.kind === 'image' ? 'image' : 'text',
    text: typeof content.text === 'string' ? content.text : base.text,
    imageAssetId: content.kind === 'image' && typeof content.asset === 'string' ? content.asset : null,
    imageLoaded: false,
    imageBytes: null,
    fontSize: num(moving.font_size, base.fontSize),
    opacity: num(moving.opacity, base.opacity),
    scale: num(moving.scale, base.scale),
    rotationDegrees: num(moving.rotation_degrees, base.rotationDegrees),
    color,
    anchor,
    startX: num(moving.start?.[0], base.startX),
    startY: num(moving.start?.[1], base.startY),
    bounds: Array.isArray(moving.bounds) && moving.bounds.length === 4
      ? [0, 1, 2, 3].map((i) => num(moving.bounds[i], base.bounds[i])) as [number, number, number, number]
      : base.bounds,
    imageHeight: num(moving.image_height, base.imageHeight),
    movement,
    velocityX: num(movementJson.velocity?.[0], base.velocityX),
    velocityY: num(movementJson.velocity?.[1], base.velocityY),
    boundary,
    points,
    segmentSeconds: num(movementJson.segment_seconds, base.segmentSeconds),
    interpolation,
    repeat: typeof movementJson.repeat === 'boolean' ? movementJson.repeat : base.repeat,
    animated: animation !== null,
    animationPeriodSeconds: num(animation?.period_seconds, base.animationPeriodSeconds),
    animationScaleAmplitude: num(animation?.scale_amplitude, base.animationScaleAmplitude),
    animationRotationAmplitudeDegrees: num(animation?.rotation_amplitude_degrees, base.animationRotationAmplitudeDegrees),
    animationOpacityAmplitude: num(animation?.opacity_amplitude, base.animationOpacityAmplitude),
    startTime: num(timing.start_time, base.startTime),
    untilEnd: timing.duration === null || timing.duration === undefined,
    durationSeconds: typeof timing.duration === 'number' ? timing.duration : base.durationSeconds,
    timingRepeat: typeof timing.repeat === 'boolean' ? timing.repeat : base.timingRepeat,
    layer
  };
  return { settings, enabled: moving.enabled === true };
}

/** First problem with the moving watermark, or `null`. Image content needs its PNG to be loaded. */
export function movingWatermarkError(settings: MovingWatermarkSettings): string | null {
  if (settings.contentKind === 'text') {
    const text = settings.text.trim();
    if (text.length === 0) return 'The moving watermark needs text. Enter the text or turn the moving watermark off.';
    if (text.length > 1024) return 'Moving watermark text is limited to 1024 characters.';
    if (/[\r\n]/.test(text)) return 'Moving watermark text must be a single line.';
  }
  const inRange = (value: number, range: { min: number; max: number }) => Number.isFinite(value) && value >= range.min && value <= range.max;
  if (!inRange(settings.fontSize, MOVING_LIMITS.fontSize)) return `Moving text size must be between ${MOVING_LIMITS.fontSize.min} and ${MOVING_LIMITS.fontSize.max}.`;
  if (!inRange(settings.scale, MOVING_LIMITS.scale)) return `Moving scale must be between ${MOVING_LIMITS.scale.min} and ${MOVING_LIMITS.scale.max}.`;
  if (!inRange(settings.opacity, MOVING_LIMITS.unit)) return 'Moving opacity must be between 0 and 1.';
  if (!inRange(settings.rotationDegrees, MOVING_LIMITS.rotationDegrees)) return 'Moving rotation must be between -180 and 180 degrees.';
  if (!inRange(settings.segmentSeconds, MOVING_LIMITS.segmentSeconds)) return `Movement interval must be between ${MOVING_LIMITS.segmentSeconds.min} and ${MOVING_LIMITS.segmentSeconds.max} seconds.`;
  if (!inRange(settings.startTime, MOVING_LIMITS.startTime)) return 'Start time must be between 0 and 86400 seconds.';
  if (!settings.untilEnd && !inRange(settings.durationSeconds, MOVING_LIMITS.durationSeconds)) return 'Duration must be between 0.1 and 86400 seconds.';
  if (!/^#[0-9a-fA-F]{6}$/.test(settings.color)) return 'Moving colour must be a #rrggbb value.';
  return null;
}

/** True when the moving layer can be sent to the renderer now (text, or an image whose PNG is loaded). */
export function movingWatermarkReady(settings: MovingWatermarkSettings): boolean {
  return settings.contentKind === 'text' || (settings.imageLoaded && settings.imageAssetId !== null);
}

/** Saved browser preferences: everything except the image bytes, which the user must choose again. */
export function movingSettingsToSaved(settings: MovingWatermarkSettings): Record<string, unknown> {
  const { imageBytes: _bytes, imageLoaded: _loaded, ...rest } = settings;
  return { ...rest };
}

/** Restore saved preferences over the defaults; malformed entries are ignored. */
export function movingSettingsFromSaved(saved: unknown): MovingWatermarkSettings {
  if (!saved || typeof saved !== 'object') return { ...DEFAULT_MOVING_SETTINGS };
  const parsed = movingSettingsFromJson(movingWatermarkJson({ ...DEFAULT_MOVING_SETTINGS, ...(saved as Partial<MovingWatermarkSettings>) }, true));
  if ('error' in parsed) return { ...DEFAULT_MOVING_SETTINGS };
  const source = saved as Partial<MovingWatermarkSettings>;
  return {
    ...parsed.settings,
    contentKind: source.contentKind === 'image' ? 'image' : 'text',
    imageAssetId: typeof source.imageAssetId === 'string' ? source.imageAssetId : null,
    imageLoaded: false,
    imageBytes: null
  };
}
