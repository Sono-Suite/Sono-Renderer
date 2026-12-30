/**
 * Helpers for saving the currently previewed frame as a PNG. Pure functions here are unit-tested in node;
 * the canvas and download calls live in the preview page.
 */

/** File name base from a chart name: only letters, digits, dot, dash and underscore; `sono` when nothing is left. */
export function sanitizeFileBase(name: string | null | undefined): string {
  const cleaned = (name ?? '')
    .replace(/\.[A-Za-z0-9]{1,8}$/, '')
    .replace(/[^A-Za-z0-9._-]+/g, '_')
    .replace(/^[._-]+|[._-]+$/g, '')
    .slice(0, 80);
  return cleaned.length > 0 ? cleaned : 'sono';
}

/** `<chart>-frame<N>-<timestamp>.png`, with safe characters only. The timestamp is UTC, `YYYYMMDDTHHMMSS`. */
export function previewImageFileName(chartName: string | null | undefined, frameIndex: number, now: Date = new Date()): string {
  const pad = (value: number) => String(value).padStart(2, '0');
  const stamp = `${now.getUTCFullYear()}${pad(now.getUTCMonth() + 1)}${pad(now.getUTCDate())}T${pad(now.getUTCHours())}${pad(now.getUTCMinutes())}${pad(now.getUTCSeconds())}`;
  const frame = Number.isInteger(frameIndex) && frameIndex >= 0 ? frameIndex : 0;
  return `${sanitizeFileBase(chartName)}-frame${frame}-${stamp}.png`;
}

/** True when every pixel of an RGB24 buffer is black. A black frame is treated as a failed capture, never saved silently. */
export function rgbIsBlank(rgb: Uint8Array): boolean {
  for (let index = 0; index < rgb.length; index += 1) {
    if (rgb[index] !== 0) return false;
  }
  return true;
}

/** Expand RGB24 to opaque RGBA8 for ImageData. Throws when the buffer size does not match the dimensions. */
export function rgb24ToRgba(rgb: Uint8Array, width: number, height: number): Uint8ClampedArray<ArrayBuffer> {
  if (rgb.length !== width * height * 3) throw new Error('Renderer returned an RGB buffer with the wrong size.');
  const rgba = new Uint8ClampedArray(new ArrayBuffer(width * height * 4));
  for (let source = 0, target = 0; source < rgb.length; source += 3, target += 4) {
    rgba[target] = rgb[source];
    rgba[target + 1] = rgb[source + 1];
    rgba[target + 2] = rgb[source + 2];
    rgba[target + 3] = 255;
  }
  return rgba;
}
