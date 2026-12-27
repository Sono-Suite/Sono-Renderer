/**
 * Browser Replay Touch Visualization (Sonolus 1.1.5 parity).
 *
 * Decodes `playArea` + `touches: { l, t, x, y }` replay streams and renders
 * antialiased semi-transparent grey circular outlines with transparent centers.
 * Mirrors `src/replay_touch.rs`.
 *
 * Never fabricates touches from note data when `touches` is absent.
 */

export interface ReplayTouchOverlayConfig {
  enabled: boolean;
  opacity: number;
  radius: number;
  thickness: number;
}

export function defaultReplayTouchOverlayConfig(): ReplayTouchOverlayConfig {
  return {
    enabled: false,
    opacity: 0.65,
    radius: 28,
    thickness: 4
  };
}

export interface ReplayPlayArea {
  width: number;
  height: number;
}

export interface ReplayTouchPoint {
  startTime: number;
  endTime: number;
  x: number;
  y: number;
}

export interface ReplayTouchTrack {
  playArea: ReplayPlayArea;
  touches: ReplayTouchPoint[];
}

function isFiniteNumber(value: unknown): value is number {
  return typeof value === 'number' && Number.isFinite(value);
}

function isInt32(value: unknown): value is number {
  return Number.isInteger(value) && (value as number) >= -0x80000000 && (value as number) <= 0x7fffffff;
}

/** Matches native `MAX_REPLAY_TOUCH_ENTRIES`. */
export const MAX_REPLAY_TOUCH_SAMPLES = 1_000_000;

/**
 * Decode a Sonolus 1.1.5 replay data JSON object into a touch track.
 * - All four arrays are `Int32`. `l[i]` is the sample count of stroke `i`.
 * - `t` (milliseconds), `x`, `y` (`playArea` units) concatenate all strokes,
 *   delta-encoded with the running value reset for each stroke.
 * - Each pair of consecutive samples yields one interval at the later position.
 * - Returns an empty `touches` array when `touches` is absent or null.
 */
export function decodeReplayTouches(json: Record<string, unknown>): ReplayTouchTrack {
  const rawArea = json.playArea;
  let playArea: ReplayPlayArea = { width: 16, height: 9 };
  let hasPlayArea = false;
  if (rawArea && typeof rawArea === 'object' && !Array.isArray(rawArea)) {
    const areaObj = rawArea as Record<string, unknown>;
    if (
      isFiniteNumber(areaObj.width) &&
      areaObj.width > 0 &&
      isFiniteNumber(areaObj.height) &&
      areaObj.height > 0
    ) {
      playArea = { width: areaObj.width, height: areaObj.height };
      hasPlayArea = true;
    }
  }

  const rawTouches = json.touches;
  if (rawTouches === undefined || rawTouches === null) {
    return { playArea, touches: [] };
  }
  if (typeof rawTouches !== 'object' || Array.isArray(rawTouches)) {
    throw new Error('Invalid replay touches: expected object with l, t, x, y arrays');
  }

  const obj = rawTouches as Record<string, unknown>;
  const { l, t, x, y } = obj;
  if (!Array.isArray(l) || !Array.isArray(t) || !Array.isArray(x) || !Array.isArray(y)) {
    throw new Error('Invalid replay touches: l, t, x, y must all be arrays');
  }
  const samples = t.length;
  if (x.length !== samples || y.length !== samples) {
    throw new Error(`Invalid replay touches: mismatched array lengths (t=${samples}, x=${x.length}, y=${y.length})`);
  }
  if (samples > MAX_REPLAY_TOUCH_SAMPLES || l.length > MAX_REPLAY_TOUCH_SAMPLES) {
    throw new Error(`Invalid replay touches: more than ${MAX_REPLAY_TOUCH_SAMPLES} samples`);
  }
  for (const array of [l, t, x, y]) {
    if (!array.every(isInt32)) {
      throw new Error('Invalid replay touches: every value must be a 32-bit integer');
    }
  }
  const counts = l as number[];
  let total = 0;
  for (const count of counts) {
    if (count < 0) throw new Error(`Invalid replay touches: negative sample count ${count}`);
    total += count;
  }
  if (total !== samples) {
    throw new Error(`Invalid replay touches: mismatched array lengths (sum(l)=${total}, t=${samples})`);
  }
  if (samples > 0 && !hasPlayArea) {
    throw new Error('Invalid replay touches: replay contains touches but no playArea');
  }

  const touches: ReplayTouchPoint[] = [];
  let offset = 0;
  for (const count of counts) {
    let accT = 0;
    let accX = 0;
    let accY = 0;
    for (let i = offset; i < offset + count; i++) {
      const startTime = accT / 1000;
      accT += t[i] as number;
      accX += x[i] as number;
      accY += y[i] as number;
      if (i > offset) touches.push({ startTime, endTime: accT / 1000, x: accX, y: accY });
    }
    offset += count;
  }

  return { playArea, touches };
}

/** Return all touches active at `time` (`startTime <= time < endTime`). */
export function activeTouchesAt(track: ReplayTouchTrack, time: number): ReplayTouchPoint[] {
  if (!Number.isFinite(time) || track.touches.length === 0) return [];
  const active: ReplayTouchPoint[] = [];
  for (const touch of track.touches) {
    if (touch.startTime <= time && time < touch.endTime) {
      active.push(touch);
    }
  }
  return active;
}

/**
 * Map a touch coordinate from centered Sonolus `playArea` space (+Y up) to
 * pixel space (+Y down), stretching each axis independently as Watch does.
 */
export function mapTouchToPx(
  touch: Pick<ReplayTouchPoint, 'x' | 'y'>,
  playArea: ReplayPlayArea,
  width: number,
  height: number
): { x: number; y: number } {
  const safeAreaW = playArea.width > 0 ? playArea.width : 1;
  const safeAreaH = playArea.height > 0 ? playArea.height : 1;
  return {
    x: width * 0.5 + touch.x * (width / safeAreaW),
    y: height * 0.5 - touch.y * (height / safeAreaH)
  };
}

/**
 * Render active replay touch points onto an RGB24 buffer as antialiased
 * semi-transparent grey circular outlines (`[192, 192, 192]`) with transparent
 * centers. Strict no-op when `config.enabled` is `false`.
 */
export function renderReplayTouchesRgb24(
  rgb: Uint8Array | Uint8ClampedArray,
  width: number,
  height: number,
  track: ReplayTouchTrack,
  time: number,
  config: ReplayTouchOverlayConfig
): void {
  if (!config.enabled || width <= 0 || height <= 0 || rgb.length < width * height * 3) {
    return;
  }
  const opacity = Math.max(0, Math.min(1, Number.isFinite(config.opacity) ? config.opacity : 0));
  const radius = Math.max(0, Number.isFinite(config.radius) ? config.radius : 0);
  const thickness = Math.max(0, Number.isFinite(config.thickness) ? config.thickness : 0);
  if (opacity <= 0 || radius <= 0 || thickness <= 0) {
    return;
  }

  const active = activeTouchesAt(track, time);
  if (active.length === 0) return;

  const halfThick = thickness * 0.5;
  const outer = radius + halfThick + 1;
  const stride = width * 3;
  const grey = 192;

  for (const touch of active) {
    const center = mapTouchToPx(touch, track.playArea, width, height);
    const minX = Math.max(0, Math.floor(center.x - outer));
    const maxX = Math.min(width - 1, Math.ceil(center.x + outer));
    const minY = Math.max(0, Math.floor(center.y - outer));
    const maxY = Math.min(height - 1, Math.ceil(center.y + outer));

    for (let py = minY; py <= maxY; py++) {
      const dy = py + 0.5 - center.y;
      const rowOffset = py * stride;
      for (let px = minX; px <= maxX; px++) {
        const dx = px + 0.5 - center.x;
        const dist = Math.hypot(dx, dy);
        const edgeDist = Math.abs(dist - radius) - halfThick;
        if (edgeDist >= 1) continue;
        const coverage = Math.max(0, Math.min(1, 0.5 - edgeDist));
        const a = coverage * opacity;
        if (a <= 0) continue;
        const inv = 1 - a;
        const idx = rowOffset + px * 3;
        rgb[idx] = Math.min(255, Math.max(0, Math.round(rgb[idx] * inv + grey * a)));
        rgb[idx + 1] = Math.min(255, Math.max(0, Math.round(rgb[idx + 1] * inv + grey * a)));
        rgb[idx + 2] = Math.min(255, Math.max(0, Math.round(rgb[idx + 2] * inv + grey * a)));
      }
    }
  }
}

export const MAX_REPLAY_GZIP_UNCOMPRESSED_BYTES = 64 * 1024 * 1024;

/**
 * Decode a gzip-compressed Sonolus 1.1.5 replay data stream using the standard
 * Web `DecompressionStream('gzip')` API with magic-byte validation and a
 * bounded 64 MiB decompressed size cap.
 */
export async function decodeReplayTouchesGzip(
  bytes: Uint8Array,
  maxBytes: number = MAX_REPLAY_GZIP_UNCOMPRESSED_BYTES
): Promise<ReplayTouchTrack> {
  if (bytes.byteLength < 2 || bytes[0] !== 0x1f || bytes[1] !== 0x8b) {
    throw new Error('Invalid replay gzip stream: missing 0x1f 0x8b magic bytes');
  }
  if (typeof DecompressionStream === 'undefined') {
    throw new Error('DecompressionStream is unavailable in this runtime');
  }

  const stream = new Blob([bytes.slice().buffer]).stream().pipeThrough(new DecompressionStream('gzip'));
  const reader = stream.getReader();
  const chunks: Uint8Array[] = [];
  let total = 0;

  try {
    while (true) {
      const { value, done } = await reader.read();
      if (done) break;
      if (!value) continue;
      total += value.byteLength;
      if (total > maxBytes) {
        await reader.cancel('Replay gzip stream exceeded maximum decompressed size');
        throw new Error(`Invalid replay gzip stream: decompressed payload exceeds ${maxBytes} bytes`);
      }
      chunks.push(value);
    }
  } finally {
    reader.releaseLock();
  }

  const merged = new Uint8Array(total);
  let offset = 0;
  for (const chunk of chunks) {
    merged.set(chunk, offset);
    offset += chunk.byteLength;
  }

  const parsed: unknown = JSON.parse(new TextDecoder().decode(merged));
  if (!parsed || typeof parsed !== 'object' || Array.isArray(parsed)) {
    throw new Error('Invalid replay gzip payload: expected top-level JSON object');
  }
  return decodeReplayTouches(parsed as Record<string, unknown>);
}

/** Maximum compressed replay file size accepted by browser file loading (matches native 64 MiB). */
export const MAX_REPLAY_TOUCH_FILE_BYTES = 64 * 1024 * 1024;

/**
 * Load a user-selected gzip Sonolus replay Data File into an authentic touch track.
 * Rejects oversized files before reading them, then reuses the bounded
 * decompression and parsing path of `decodeReplayTouchesGzip`. Never fabricates touches.
 */
export async function decodeReplayTouchesFile(
  file: Blob,
  maxFileBytes: number = MAX_REPLAY_TOUCH_FILE_BYTES
): Promise<ReplayTouchTrack> {
  if (file.size > maxFileBytes) {
    throw new Error(`Invalid replay file: ${file.size} bytes exceeds ${maxFileBytes}-byte limit`);
  }
  const bytes = new Uint8Array(await file.arrayBuffer());
  return decodeReplayTouchesGzip(bytes);
}

export interface ReplayTouchOverlayHandle {
  applyToRgb24(rgb: Uint8Array | Uint8ClampedArray, width: number, height: number, time: number): void;
  setConfig(next: ReplayTouchOverlayConfig): void;
  getConfig(): ReplayTouchOverlayConfig;
}

/**
 * Reusable deterministic post-scene replay touch overlay hook shared by
 * browser preview and export pipelines.
 */
export function createReplayTouchOverlay(
  track: ReplayTouchTrack,
  initialConfig: ReplayTouchOverlayConfig = defaultReplayTouchOverlayConfig()
): ReplayTouchOverlayHandle {
  let config: ReplayTouchOverlayConfig = { ...initialConfig };
  return {
    applyToRgb24(rgb, width, height, time) {
      renderReplayTouchesRgb24(rgb, width, height, track, time, config);
    },
    setConfig(next) {
      config = { ...next };
    },
    getConfig() {
      return { ...config };
    }
  };
}
