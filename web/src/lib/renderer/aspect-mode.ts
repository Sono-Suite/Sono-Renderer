/**
 * Shared Aspect Mode & Ultra-Experimental Auto-Scaling Foundation.
 *
 * - `'16:9'`: exact `Sono-Overlay` 1920×1080 reference (origin `(960, 540)`, scale `1.0`).
 * - `'4:3'`: exact `Sono-Overlay` 1440×1080 reference (offset `(0, +135)`, scale `0.75`).
 * - `'auto'`: ultra-experimental uniform-scale adaptive layout interpolating
 *   smoothly between `16:9` and `4:3` references with safe clamping for
 *   ultrawide, `16:10`, square, and portrait outputs.
 */

export type AspectMode = '16:9' | '4:3' | 'auto';

export const DEFAULT_ASPECT_MODE: AspectMode = '16:9';

export const AUTO_SCALING_WARNING =
  'ULTRA EXPERIMENTAL — Arbitrary aspect-ratio auto-scaling may produce visual inconsistencies.';

export interface AspectLayout {
  mode: AspectMode;
  referenceWidth: number;
  referenceHeight: number;
  originX: number;
  originY: number;
  offsetX: number;
  offsetY: number;
  scale: number;
  scaleX: number;
  scaleY: number;
  isFourThree: boolean;
  autoScaling: boolean;
  warning?: string;
}

const REF_16_9_WIDTH = 1920;
const REF_4_3_WIDTH = 1440;
const REF_HEIGHT = 1080;
const ASPECT_16_9 = REF_16_9_WIDTH / REF_HEIGHT;
const ASPECT_4_3 = REF_4_3_WIDTH / REF_HEIGHT;

function clamp01(value: number): number {
  if (!Number.isFinite(value)) return 0;
  if (value <= 0) return 0;
  if (value >= 1) return 1;
  return value;
}

/**
 * Compute uniform-scale presentation layout parameters for `(width, height)`
 * under the selected `AspectMode`. Throws on non-finite or non-positive sizes.
 */
export function computeAspectLayout(
  width: number,
  height: number,
  mode: AspectMode = DEFAULT_ASPECT_MODE
): AspectLayout {
  if (!Number.isFinite(width) || width <= 0 || !Number.isFinite(height) || height <= 0) {
    throw new Error(`Invalid dimensions for aspect layout: width=${width}, height=${height}`);
  }

  if (mode === '16:9') {
    const scale = Math.min(width / REF_16_9_WIDTH, height / REF_HEIGHT);
    return {
      mode,
      referenceWidth: REF_16_9_WIDTH,
      referenceHeight: REF_HEIGHT,
      originX: width * 0.5,
      originY: height * 0.5,
      offsetX: 0,
      offsetY: 0,
      scale,
      scaleX: scale,
      scaleY: scale,
      isFourThree: false,
      autoScaling: false
    };
  }

  if (mode === '4:3') {
    const scale = Math.min(width / REF_4_3_WIDTH, height / REF_HEIGHT) * 0.75;
    return {
      mode,
      referenceWidth: REF_4_3_WIDTH,
      referenceHeight: REF_HEIGHT,
      originX: width * 0.5,
      originY: height * 0.5,
      offsetX: 0,
      offsetY: 135,
      scale,
      scaleX: scale,
      scaleY: scale,
      isFourThree: true,
      autoScaling: false
    };
  }

  // Ultra-experimental uniform-scale adaptive layout between 16:9 and 4:3.
  const aspect = width / height;
  const t = clamp01((ASPECT_16_9 - aspect) / (ASPECT_16_9 - ASPECT_4_3));
  const referenceWidth = REF_16_9_WIDTH + (REF_4_3_WIDTH - REF_16_9_WIDTH) * t;
  const offsetY = 135 * t;
  const baseScale = 1.0 + (0.75 - 1.0) * t;
  const fit = Math.min(width / referenceWidth, height / REF_HEIGHT);
  const scale = fit * baseScale;

  return {
    mode: 'auto',
    referenceWidth,
    referenceHeight: REF_HEIGHT,
    originX: width * 0.5,
    originY: height * 0.5,
    offsetX: 0,
    offsetY,
    scale,
    scaleX: scale,
    scaleY: scale,
    isFourThree: aspect <= ASPECT_4_3 + 1e-4,
    autoScaling: true,
    warning: AUTO_SCALING_WARNING
  };
}
