import assert from 'node:assert/strict';
import test from 'node:test';
import { advancePreview, createPreviewTimeline, preloadSlice, type PreviewFrameAudio, type PreviewSession } from '../src/lib/renderer/preview-advance.ts';

// FIX-28: resuming after a pause reset the session and evaluated every frame from 0 again.

/** Mimics the core: a forward call reports each new frame, a backward call only the target. */
class FakeSession implements PreviewSession {
  resets = 0;
  calls: number[] = [];
  private at = -1;
  private report: PreviewFrameAudio[] = [];

  reset(): void {
    this.resets++;
    this.at = -1;
  }

  evaluate_frame(frameIndex: number): void {
    this.calls.push(frameIndex);
    const first = frameIndex <= this.at ? frameIndex : this.at + 1;
    this.report = [];
    for (let index = first; index <= frameIndex; index++) {
      this.report.push({ frame_index: index, events: [index], scheduled: [], loop_starts: [], loop_stops: [] });
    }
    this.at = frameIndex;
  }

  frame_audio_events_json(): string {
    return JSON.stringify(this.report);
  }
}

const hooks = { cancelled: () => false, yieldAfter: async () => {} };
const request = (target: number) => ({ target, fps: 60, width: 160, height: 90 });
const frames = (audio: PreviewFrameAudio[]) => audio.map((frame) => frame.frame_index);
const upTo = (last: number) => Array.from({ length: last + 1 }, (_, index) => index);

test('the same or an earlier frame does not reset or replay from zero', async () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  await advancePreview(session, timeline, request(1000), hooks);
  session.calls = [];

  assert.deepEqual(frames(await advancePreview(session, timeline, request(1000), hooks)), upTo(1000));
  assert.deepEqual(frames(await advancePreview(session, timeline, request(400), hooks)), upTo(400));
  assert.deepEqual(session.calls, [1000, 400]);
  assert.equal(session.resets, 1, 'only the first evaluation starts from a clean session');
});

test('forward frames report only new audio', async () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  await advancePreview(session, timeline, request(10), hooks);
  assert.deepEqual(frames(await advancePreview(session, timeline, request(12), hooks)), [11, 12]);
});

test('a cancelled advance keeps its progress and resends the audio it held back', async () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  let yields = 0;
  await assert.rejects(
    advancePreview(session, timeline, request(200), { cancelled: () => yields >= 2, yieldAfter: async () => { yields++; } }),
    /Rendering cancelled/
  );
  const reached = timeline.lastFrame!;
  assert.ok(reached > 0 && reached < 200);
  timeline.resendAudio = true;
  session.calls = [];

  assert.deepEqual(frames(await advancePreview(session, timeline, request(200), hooks)), upTo(200));
  assert.ok(session.calls[0] > reached, 'resumes after the last evaluated frame');
  assert.equal(session.resets, 1);
});

test('a new frame rate starts a clean replay', async () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  await advancePreview(session, timeline, request(50), hooks);
  await advancePreview(session, timeline, { ...request(50), fps: 30 }, hooks);
  assert.equal(session.resets, 2);
});

test('background loading covers the chart, and later frames play each sound once', async () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  await advancePreview(session, timeline, request(20), hooks);
  let saved = 0;
  (session as PreviewSession).save_resume_point = () => { saved++; };
  while (preloadSlice(session, timeline, { limit: 100, width: 160, height: 90 })) { /* next slice */ }

  assert.equal(saved, 1, 'the paused frame is kept before the session moves');
  assert.equal(timeline.lastFrame, 20);
  assert.equal(timeline.coveredTo, 100);
  assert.deepEqual(frames(await advancePreview(session, timeline, request(22), hooks)), [21, 22]);
  assert.deepEqual(frames(await advancePreview(session, timeline, request(90), hooks)), upTo(90).slice(23));
  assert.deepEqual(frames(await advancePreview(session, timeline, request(110), hooks)), upTo(110).slice(91));
  assert.deepEqual(frames(await advancePreview(session, timeline, request(5), hooks)), upTo(5));
  assert.equal(session.resets, 1);
});

test('background loading does nothing without a frame or at another size', () => {
  const session = new FakeSession();
  const timeline = createPreviewTimeline();
  assert.equal(preloadSlice(session, timeline, { limit: 100, width: 160, height: 90 }), false);
  assert.deepEqual(session.calls, []);
});
