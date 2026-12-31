import assert from 'node:assert/strict';
import test from 'node:test';
import { EffectClipCache, WatchEffectPlayer } from '../src/lib/renderer/audio-effects.ts';
import type { RendererWorkerClient } from '../src/lib/renderer/client.ts';

class MockSource {
  buffer: AudioBuffer | null = null;
  playbackRate = { value: 1 };
  loop = false;
  onended: (() => void) | null = null;
  starts: number[][] = [];
  stops: number[] = [];
  connect() {}
  start(...values: number[]) { this.starts.push(values); }
  stop(when = 0) { this.stops.push(when); }
}

function setup() {
  const sources: MockSource[] = [];
  const gains: Array<{ gain: { value: number }; connect: () => void }> = [];
  const context = {
    currentTime: 8,
    destination: {},
    decodeAudioData: async () => ({ duration: 2 }),
    createGain: () => {
      const gain = { gain: { value: 1 }, connect() {} };
      gains.push(gain);
      return gain;
    },
    createBufferSource: () => {
      const source = new MockSource();
      sources.push(source);
      return source;
    }
  } as unknown as AudioContext;
  const client = {
    effectClipBindings: async () => [{ id: 4, name: 'tap', available: true }],
    effectClipBytes: async () => new ArrayBuffer(8)
  } as unknown as RendererWorkerClient;
  return { context, client, sources, gains };
}

test('plays real Watch clip events at the chart timeline offset and enforces minimum distance', async () => {
  const { context, client, sources } = setup();
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{
    frame_index: 10,
    time_seconds: 1,
    events: [
      { type: 'play', clip_id: 4, minimum_distance: 0.2, requested_at: 0.8 },
      { type: 'play', clip_id: 4, minimum_distance: 0.2, requested_at: 0.75 }
    ],
    scheduled: [],
    loop_starts: [],
    loop_stops: []
  }], 1);
  assert.equal(sources.length, 1);
  assert.deepEqual(sources[0].starts[0], [8, 0.25]);
});

test('starts and stops looped Watch clips using their requested timeline times', async () => {
  const { context, client, sources } = setup();
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{
    frame_index: 10,
    time_seconds: 1,
    events: [
      { type: 'startLoop', instance_id: 23, clip_id: 4, requested_at: 1 },
      { type: 'stopLoop', instance_id: 23, requested_at: 1.5 }
    ],
    scheduled: [],
    loop_starts: [],
    loop_stops: []
  }], 1.5);
  assert.equal(sources.length, 1);
  assert.equal(sources[0].loop, true);
  assert.deepEqual(sources[0].starts[0], [8, 0.5]);
  assert.deepEqual(sources[0].stops, [8]);
});

test('schedules Watch one-shots and loops on their future chart timestamps', async () => {
  const { context, client, sources } = setup();
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{
    frame_index: 10,
    time_seconds: 1,
    events: [],
    scheduled: [{
      clip_id: 4,
      time: 2,
      minimum_distance: 0,
      requested_at: 1,
      has_required_lead_time: true
    }],
    loop_starts: [{
      instance_id: 25,
      clip_id: 4,
      start_time: 2,
      requested_at: 1,
      has_required_lead_time: true
    }],
    loop_stops: [{
      instance_id: 25,
      end_time: 3,
      requested_at: 1,
      has_required_lead_time: true
    }]
  }], 1.5);
  assert.equal(sources.length, 2);
  assert.deepEqual(sources[0].starts[0], [8.5, 0]);
  assert.equal(sources[1].loop, true);
  assert.deepEqual(sources[1].starts[0], [8.5, 0]);
  assert.deepEqual(sources[1].stops, [9.5]);
});

test('scales Watch effect scheduling, offsets, and loop stops with playback speed', async () => {
  const { context, client, sources } = setup();
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{
    frame_index: 10,
    time_seconds: 1,
    events: [],
    scheduled: [{
      clip_id: 4,
      time: 1,
      minimum_distance: 0,
      requested_at: 0.9,
      has_required_lead_time: false
    }],
    loop_starts: [{
      instance_id: 30,
      clip_id: 4,
      start_time: 2,
      requested_at: 1,
      has_required_lead_time: true
    }],
    loop_stops: [{
      instance_id: 30,
      end_time: 3,
      requested_at: 1,
      has_required_lead_time: true
    }]
  }], 1.5, 2);
  assert.equal(sources.length, 2);
  assert.deepEqual(sources[0].starts[0], [8, 0.5]);
  assert.equal(sources[0].playbackRate.value, 2);
  assert.deepEqual(sources[1].starts[0], [8.25, 0]);
  assert.deepEqual(sources[1].stops, [8.75]);
});

test('ignores Watch clip bindings without audio payloads', async () => {
  const { context, client, sources } = setup();
  const unavailable = {
    ...client,
    effectClipBindings: async () => [{ id: 4, name: 'tap', available: false }]
  } as RendererWorkerClient;
  assert.equal(await WatchEffectPlayer.create(unavailable, context), undefined);
  assert.equal(sources.length, 0);
});

test('sets and clamps the Watch sound effects master volume', async () => {
  const { context, client, gains } = setup();
  const player = await WatchEffectPlayer.create(client, context, context.destination, undefined, 0.4);
  assert.ok(player);
  assert.equal(gains[0].gain.value, 0.4);
  player.setVolume(1.5);
  assert.equal(gains[0].gain.value, 1);
  player.setVolume(-1);
  assert.equal(gains[0].gain.value, 0);
});

test('asynchronous decoding does not shift later scheduled sounds', async () => {
  const { context, client, sources } = setup();
  Object.assign(context, { decodeAudioData: async () => {
    (context as unknown as { currentTime: number }).currentTime += 0.1;
    return { duration: 2 };
  } });
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{ frame_index: 0, time_seconds: 0, events: [], loop_starts: [], loop_stops: [], scheduled: [2, 3].map((time) => ({ clip_id: 4, time, minimum_distance: 0, requested_at: 0, has_required_lead_time: true })) }], 1.5, 2);
  assert.ok(Math.abs(sources[0].starts[0][0] - 8.25) < 1e-9);
  assert.ok(Math.abs(sources[1].starts[0][0] - 8.75) < 1e-9);
});

test('future schedules do not suppress an earlier immediate event', async () => {
  const { context, client, sources } = setup();
  const player = await WatchEffectPlayer.create(client, context);
  assert.ok(player);
  await player.dispatch([{ frame_index: 0, time_seconds: 0, events: [], loop_starts: [], loop_stops: [], scheduled: [{ clip_id: 4, time: 10, minimum_distance: 0.1, requested_at: 0, has_required_lead_time: true }] }], 0);
  await player.dispatch([{ frame_index: 60, time_seconds: 1, events: [{ type: 'play', clip_id: 4, minimum_distance: 0.1, requested_at: 1 }], loop_starts: [], loop_stops: [], scheduled: [] }], 1);
  assert.equal(sources.length, 2);
});

test('warmed clips are decoded once and reused by every later playback', async () => {
  const { context, client } = setup();
  let decodes = 0;
  (context as unknown as { decodeAudioData: () => Promise<unknown> }).decodeAudioData = async () => { decodes += 1; return { duration: 2 }; };
  const clips = new EffectClipCache();
  await clips.warm(client, context);
  for (let play = 0; play < 2; play += 1) {
    const player = await WatchEffectPlayer.create(client, context, context.destination, () => {}, 1, clips);
    assert.ok(player?.warmed);
    await player.preload();
  }
  assert.equal(decodes, 1);
  const fresh = await WatchEffectPlayer.create(client, context, context.destination, () => {}, 1, new EffectClipCache());
  assert.equal(fresh?.warmed, false, 'a new cache, as after a resource change, decodes again');
});
