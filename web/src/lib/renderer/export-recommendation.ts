/**
 * Encoder-preference recommendation for Quick Render (FP-3-15).
 *
 * This is a heuristic from output size and frame rate only. It does not probe
 * the browser's encoders; the export worker still falls back to any encoder
 * the browser accepts, whatever the preference. The reason text is shown to
 * the user so the recommendation is never presented as a measurement.
 */

export type EncoderPreference = 'no-preference' | 'prefer-hardware' | 'prefer-software';

export interface EncoderRecommendation {
  preference: EncoderPreference;
  reason: string;
}

/** Output pixels per second at which hardware encoding is recommended (1920×1080 at 60 fps). */
export const HARDWARE_RECOMMENDATION_PIXELS_PER_SECOND = 1920 * 1080 * 60;

export const ENCODER_PREFERENCE_LABELS: Record<EncoderPreference, string> = {
  'no-preference': 'Automatic',
  'prefer-hardware': 'Prefer hardware',
  'prefer-software': 'Prefer software'
};

export function recommendEncoderPreference(width: number, height: number, fps: number): EncoderRecommendation {
  const pixelsPerSecond = Number(width) * Number(height) * Number(fps);
  if (!Number.isFinite(pixelsPerSecond) || pixelsPerSecond <= 0) {
    return { preference: 'no-preference', reason: 'Output size is not valid yet, so Automatic is kept.' };
  }
  if (pixelsPerSecond >= HARDWARE_RECOMMENDATION_PIXELS_PER_SECOND) {
    return {
      preference: 'prefer-hardware',
      reason: 'This output is at least 1080p at 60 fps, where a hardware encoder usually saves time when the browser provides one.'
    };
  }
  return {
    preference: 'no-preference',
    reason: 'Smaller outputs encode quickly either way, so Automatic is recommended.'
  };
}
