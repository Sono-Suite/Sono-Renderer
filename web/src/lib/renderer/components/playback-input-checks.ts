/**
 * Validation for the frame-number and playback-speed inputs. Each check returns the value to use and,
 * when the typed value was changed, a plain-language problem to show in the status line, so a clamp
 * is never silent.
 */

import { DEFAULT_PLAYBACK_SPEED, MAX_PLAYBACK_SPEED, MIN_PLAYBACK_SPEED } from '../export-types.ts';

export const MAX_FRAME_NUMBER = 1_000_000;

export interface InputCheck {
  /** The value the page should use. */
  value: number;
  /** Visible explanation when the typed value was changed, otherwise `null`. */
  problem: string | null;
}

export function checkFrameNumber(raw: unknown): InputCheck {
  const parsed = Number(raw);
  if (!Number.isFinite(parsed)) {
    return { value: 0, problem: `Frame number must be a whole number from 0 to ${MAX_FRAME_NUMBER.toLocaleString('en-US')}. Frame 0 is set.` };
  }
  if (parsed < 0) {
    return { value: 0, problem: `Frame numbers start at 0. ${String(raw)} was set to 0.` };
  }
  if (parsed > MAX_FRAME_NUMBER) {
    return { value: MAX_FRAME_NUMBER, problem: `Frame numbers go up to ${MAX_FRAME_NUMBER.toLocaleString('en-US')}. ${String(raw)} was set to ${MAX_FRAME_NUMBER}.` };
  }
  const whole = Math.trunc(parsed);
  if (whole !== parsed) {
    return { value: whole, problem: `Frame numbers are whole numbers. ${String(raw)} was set to ${whole}.` };
  }
  return { value: whole, problem: null };
}

export function checkPlaybackSpeed(raw: unknown): InputCheck {
  const parsed = Number(raw);
  if (!Number.isFinite(parsed) || parsed <= 0) {
    return { value: DEFAULT_PLAYBACK_SPEED, problem: `Playback speed must be above 0. It was set to ${DEFAULT_PLAYBACK_SPEED}×.` };
  }
  if (parsed < MIN_PLAYBACK_SPEED) {
    return { value: MIN_PLAYBACK_SPEED, problem: `Playback speed is at least ${MIN_PLAYBACK_SPEED.toFixed(4)}×. It was set to that.` };
  }
  if (parsed > MAX_PLAYBACK_SPEED) {
    return { value: MAX_PLAYBACK_SPEED, problem: `Playback speed is at most ${MAX_PLAYBACK_SPEED}×. It was set to that.` };
  }
  return { value: parsed, problem: null };
}
