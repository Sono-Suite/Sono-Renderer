/**
 * Pure clock helpers for real-time preview playback in the desktop Svelte shell.
 *
 * Playback position always comes from the wall clock, so a slow native frame
 * causes skipped frames instead of accumulated lag.
 */

/** Preview cadence target. Frames are paced to this interval, never faster. */
export const PREVIEW_FRAME_INTERVAL_MS = 1000 / 30;

/** Playback position in seconds, clamped to `[0, durationSeconds]`. */
export function playbackPosition(
  originSeconds: number,
  startedAtMs: number,
  nowMs: number,
  durationSeconds: number
): number {
  const origin = Number.isFinite(originSeconds) ? Math.max(0, originSeconds) : 0;
  const elapsedSeconds = Math.max(0, (nowMs - startedAtMs) / 1000);
  const position = Number.isFinite(elapsedSeconds) ? origin + elapsedSeconds : origin;
  return Math.min(position, Math.max(0, durationSeconds));
}

/**
 * Milliseconds to wait before the next preview render so frames are paced at
 * `PREVIEW_FRAME_INTERVAL_MS`. Zero when the last render already took longer.
 */
export function msUntilNextFrame(renderStartedAtMs: number, nowMs: number): number {
  const elapsed = nowMs - renderStartedAtMs;
  return Math.max(0, PREVIEW_FRAME_INTERVAL_MS - elapsed);
}

/** Whether playback has reached the end of the chart. */
export function playbackFinished(position: number, durationSeconds: number): boolean {
  return position >= durationSeconds;
}
