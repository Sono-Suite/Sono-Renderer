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
}

export interface PreviewTimeline {
  /** Frame the session currently stands at; undefined forces a clean replay. */
  lastFrame: number | undefined;
  fps: number;
  aspect: number;
  /** Audio of every evaluated frame up to `lastFrame`, in frame order. */
  history: PreviewFrameAudio[];
  eventCount: number;
  /** Set when a result was cancelled, so the caller may not have received its audio. */
  resendAudio: boolean;
}

export const MAX_PREVIEW_AUDIO_EVENTS = 200000;
const CHUNK_FRAMES = 31;

export function createPreviewTimeline(): PreviewTimeline {
  return { lastFrame: undefined, fps: 0, aspect: 0, history: [], eventCount: 0, resendAudio: false };
}

const eventsIn = (frame: PreviewFrameAudio): number =>
  frame.events.length + frame.scheduled.length + frame.loop_starts.length + frame.loop_stops.length;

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

  if (timeline.lastFrame === undefined || fps !== timeline.fps || aspect !== timeline.aspect) {
    session.reset();
    timeline.lastFrame = undefined;
    timeline.history = [];
    timeline.eventCount = 0;
    timeline.resendAudio = false;
    timeline.fps = fps;
    timeline.aspect = aspect;
  } else if (target <= timeline.lastFrame) {
    assertLive();
    // The core reports only the target frame's audio here; earlier frames come from the history.
    session.evaluate_frame(target, fps, width, height);
    timeline.history = timeline.history.filter((frame) => frame.frame_index <= target);
    timeline.eventCount = timeline.history.reduce((sum, frame) => sum + eventsIn(frame), 0);
    timeline.lastFrame = target;
    timeline.resendAudio = false;
    assertLive();
    return timeline.history.slice();
  }

  const added: PreviewFrameAudio[] = [];
  for (let next = timeline.lastFrame === undefined ? 0 : timeline.lastFrame + 1; next <= target;) {
    assertLive();
    const end = next === 0 ? 0 : Math.min(target, next + CHUNK_FRAMES);
    session.evaluate_frame(end, fps, width, height);
    for (const frame of JSON.parse(session.frame_audio_events_json()) as PreviewFrameAudio[]) {
      const count = eventsIn(frame);
      timeline.eventCount += count;
      if (timeline.eventCount > MAX_PREVIEW_AUDIO_EVENTS) throw new Error('Watch audio event count exceeds the browser request limit.');
      if (count) {
        added.push(frame);
        timeline.history.push(frame);
      }
    }
    timeline.lastFrame = end;
    next = end + 1;
    if (next <= target) await hooks.yieldAfter(end);
  }
  assertLive();
  if (!timeline.resendAudio) return added;
  timeline.resendAudio = false;
  return timeline.history.slice();
}
