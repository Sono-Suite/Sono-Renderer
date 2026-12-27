/**
 * Browser Replay Touch Visualization (Sonolus 1.1.5 parity).
 *
 * Decodes authentic `playArea` + `touches: { l, t, x, y }` replay streams
 * (`t`, `x`, `y` delta-encoded; `l` raw lifetime) and renders antialiased
 * semi-transparent grey circular outlines with transparent centers.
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
  lifetime: number;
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

/**
 * Decode a Sonolus 1.1.5 replay data JSON object into an authentic touch track.
 * - `t`, `x`, `y` are cumulative delta-encoded arrays.
 * - `l` is raw per-touch lifetime in seconds.
 * - Throws on mismatched array lengths or non-finite numeric entries.
 * - Returns an empty `touches` array when `touches` is absent or null.
 */
export function decodeReplayTouches(json: Record<string, unknown>): ReplayTouchTrack {
  const rawArea = json.playArea;
  let playArea: ReplayPlayArea = { width: 16, height: 9 };
  if (rawArea && typeof rawArea === 'object' && !Array.isArray(rawArea)) {
    const areaObj = rawArea as Record<string, unknown>;
    if (
      isFiniteNumber(areaObj.width) &&
      areaObj.width > 0 &&
      isFiniteNumber(areaObj.height) &&
      areaObj.height > 0
    ) {
      playArea = { width: areaObj.width, height: areaObj.height };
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
  const len = l.length;
  if (t.length !== len || x.length !== len || y.length !== len) {
    throw new Error(
      `Invalid replay touches: mismatched array lengths (l=${l.length}, t=${t.length}, x=${x.length}, y=${y.length})`
    );
  }

  let accT = 0;
  let accX = 0;
  let accY = 0;
  const touches: ReplayTouchPoint[] = new Array(len);
  for (let i = 0; i < len; i++) {
    const li = l[i];
    const dt = t[i];
    const dx = x[i];
    const dy = y[i];
    if (!isFiniteNumber(li) || !isFiniteNumber(dt) || !isFiniteNumber(dx) || !isFiniteNumber(dy)) {
      throw new Error(`Invalid replay touches: non-finite value at index ${i}`);
    }
    accT += dt;
    accX += dx;
    accY += dy;
    touches[i] = {
      startTime: accT,
      lifetime: Math.max(0, li),
      x: accX,
      y: accY
    };
  }

  return { playArea, touches };
}

/** Return all touches active at `time` (`startTime <= time <= startTime + lifetime`). */
export function activeTouchesAt(track: ReplayTouchTrack, time: number): ReplayTouchPoint[] {
  if (!Number.isFinite(time) || track.touches.length === 0) return [];
  const active: ReplayTouchPoint[] = [];
  for (const touch of track.touches) {
    if (touch.startTime <= time && time <= touch.startTime + touch.lifetime) {
      active.push(touch);
    }
  }
  return active;
}

/**
 * Map a touch coordinate from centered Sonolus `playArea` space (+Y up) to
 * pixel space (+Y down) using centered aspect-ratio-preserving scaling.
 */
export function mapTouchToPx(
  touch: Pick<ReplayTouchPoint, 'x' | 'y'>,
  playArea: ReplayPlayArea,
  width: number,
  height: number
): { x: number; y: number } {
  const safeAreaW = playArea.width > 0 ? playArea.width : 1;
  const safeAreaH = playArea.height > 0 ? playArea.height : 1;
  const scale = Math.min(width / safeAreaW, height / safeAreaH);
  return {
    x: width * 0.5 + touch.x * scale,
    y: height * 0.5 - touch.y * scale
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
