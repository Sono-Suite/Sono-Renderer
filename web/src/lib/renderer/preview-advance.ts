/**
 * Exact-frame preview stepping for the renderer worker. A target at or before the last
 * evaluated frame is left to the core, which restores its nearest seek checkpoint.
 * Resetting the session first would discard those checkpoints and replay from frame 0.
 */

export interface PreviewFrameAudio {
  frame_index: number;
  events: unknown[];
  scheduled: unknown[];
  loop_starts: unknown[];
  loop_stops: unknown[];
}

export interface PreviewSession {
  reset(): void;
  evaluate_frame(frameIndex: number, fps: number, width: number, height: number): void;
  frame_audio_events_json(): string;
  /** Keep the frame now held, so coming back to it steps nothing. */
  save_resume_point?(): unknown;
}

export interface PreviewTimeline {
  /** Frame the caller last received; undefined forces a clean replay. */
  lastFrame: number | undefined;
  /** Latest frame whose audio is in `history`. */
  coveredTo: number;
  fps: number;
  aspect: number;
  /** Audio of every evaluated frame up to `coveredTo`, in frame order. */
  history: PreviewFrameAudio[];
  eventCount: number;
  /** Set when a result was cancelled, so the caller may not have received its audio. */
  resendAudio: boolean;
  /** Set while background loading holds the session somewhere other than `lastFrame`. */
  moved: boolean;
}

export const MAX_PREVIEW_AUDIO_EVENTS = 200000;
const CHUNK_FRAMES = 31;
/** A request that arrives during background loading waits for one slice at most. */
export const PRELOAD_SLICE_FRAMES = 8;

export function createPreviewTimeline(): PreviewTimeline {
  return { lastFrame: undefined, coveredTo: 0, fps: 0, aspect: 0, history: [], eventCount: 0, resendAudio: false, moved: false };
}

const eventsIn = (frame: PreviewFrameAudio): number =>
  frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;

/** Evaluate `end` and keep the audio of the frames after `coveredTo`. */
function cover(session: PreviewSession, timeline: PreviewTimeline, end: number, width: number, height: number): void {
  session.evaluate_frame(end, timeline.fps, width, height);
  const after = timeline.history.length === 0 && end === 0 ? -1 : timeline.coveredTo;
  for (const frame of JSON.parse(session.frame_audio_events_json()) as PreviewFrameAudio[]) {
    const count = eventsIn(frame);
    if (!count || frame.frame_index <= after) continue;
    timeline.eventCount += count;
    if (timeline.eventCount > MAX_PREVIEW_AUDIO_EVENTS) throw new Error('Watch audio event count exceeds the browser request limit.');
    timeline.history.push(frame);
  }
  timeline.coveredTo = end;
}

export async function advancePreview(
  session: PreviewSession,
  timeline: PreviewTimeline,
  request: { target: number; fps: number; width: number; height: number },
  hooks: { cancelled: () => boolean; yieldAfter: (frameIndex: number) => Promise<void> }
): Promise<PreviewFrameAudio[]> {
  const { target, fps, width, height } = request;
  const aspect = width / height;
  const assertLive = () => {
    if (hooks.cancelled()) throw new Error('Rendering cancelled.');
  };

  const fresh = timeline.lastFrame === undefined || fps !== timeline.fps || aspect !== timeline.aspect;
  if (fresh) {
    session.reset();
    Object.assign(timeline, createPreviewTimeline(), { fps, aspect });
  }
  const previous = timeline.lastFrame;

  if (fresh || target > timeline.coveredTo) {
    // Stand at the covered frame first: a jump from further back would report only its target.
    if (!fresh && (timeline.moved || previous !== timeline.coveredTo)) {
      assertLive();
      session.evaluate_frame(timeline.coveredTo, fps, width, height);
    }
    for (let next = fresh ? 0 : timeline.coveredTo + 1; next <= target;) {
      assertLive();
      const end = next === 0 ? 0 : Math.min(target, next + CHUNK_FRAMES);
      cover(session, timeline, end, width, height);
      timeline.lastFrame = end;
      timeline.moved = false;
      next = end + 1;
      if (next <= target) await hooks.yieldAfter(end);
    }
  } else {
    assertLive();
    // The core reports only the target frame's audio here; earlier frames come from the history.
    session.evaluate_frame(target, fps, width, height);
  }
  timeline.lastFrame = target;
  timeline.moved = false;
  assertLive();

  // Going back, or after a cancelled result, the caller needs everything up to the target.
  const all = timeline.resendAudio || previous === undefined || target <= previous;
  timeline.resendAudio = false;
  return timeline.history.filter((frame) => frame.frame_index <= target && (all || frame.frame_index > previous!));
}

/**
 * Evaluate one slice ahead toward `limit` while nothing else is going on, so the core
 * holds checkpoints there. Returns whether more remains.
 */
export function preloadSlice(
  session: PreviewSession,
  timeline: PreviewTimeline,
  request: { limit: number; width: number; height: number }
): boolean {
  const { limit, width, height } = request;
  if (timeline.lastFrame === undefined || width / height !== timeline.aspect || timeline.coveredTo >= limit) return false;
  if (!timeline.moved) {
    session.save_resume_point?.();
    if (timeline.coveredTo !== timeline.lastFrame) session.evaluate_frame(timeline.coveredTo, timeline.fps, width, height);
    timeline.moved = true;
  }
  cover(session, timeline, Math.min(limit, timeline.coveredTo + PRELOAD_SLICE_FRAMES), width, height);
  return timeline.coveredTo < limit;
}
