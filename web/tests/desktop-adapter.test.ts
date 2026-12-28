import test from 'node:test';
import assert from 'node:assert/strict';
import {
  API_PROTOCOL_VERSION,
  assertCompleteAdapter,
  isApiError,
  type RenderConfigPayload,
  type RendererApiEvent,
  type RendererCapabilities
} from '../src/lib/renderer/api-contract.ts';
import {
  createDesktopRendererAdapter,
  decodeCapturedFrameWire,
  DESKTOP_WATERMARK_TEXT_MAX_LENGTH,
  desktopWatermarkTextProblem,
  isTrustedDesktopOrigin,
  parseDesktopIpcMessage,
  type DesktopIpcRequest,
  type DesktopIpcTransport,
  type DesktopPreviewPlayState
} from '../src/lib/renderer/desktop-adapter.ts';
import type { ChartPresentationConfig } from '../src/lib/renderer/chart-presentation.ts';

function sampleConfig(): RenderConfigPayload {
  return {
    protocolVersion: API_PROTOCOL_VERSION,
    backend: 'wgpu',
    executionMode: 'interpreter',
    width: 1920,
    height: 1080,
    fps: 60,
    startTime: 0,
    duration: 10,
    wholeChart: true,
    videoCrf: 18,
    playbackSpeed: 1,
    audioSpeedMode: 'preserve-pitch',
    hudMode: 'faithful',
    bgmVolume: 1,
    sfxVolume: 1,
    mvEnabled: true,
    mvBackground: 100,
    hwMvDecode: true,
    hwVideoEncode: true,
    experimentalVmEnabled: false
  };
}

function createMockTransport(origin = 'sono://app') {
  const sent: DesktopIpcRequest[] = [];
  const transport: DesktopIpcTransport = {
    origin,
    postMessage(raw: string) {
      sent.push(JSON.parse(raw) as DesktopIpcRequest);
    }
  };
  return { transport, sent };
}

test('isTrustedDesktopOrigin allows bundled origins and rejects untrusted origins', () => {
  assert.equal(isTrustedDesktopOrigin('sono:'), true);
  assert.equal(isTrustedDesktopOrigin('sono://app'), true);
  assert.equal(isTrustedDesktopOrigin('http://sono.localhost'), true);
  assert.equal(isTrustedDesktopOrigin('https://sono.localhost'), true);
  assert.equal(isTrustedDesktopOrigin('https://evil.example'), false);
  assert.equal(isTrustedDesktopOrigin('http://localhost:3000'), false);
  assert.equal(isTrustedDesktopOrigin(''), false);

  const { transport } = createMockTransport('https://untrusted.example');
  assert.throws(
    () => createDesktopRendererAdapter(transport),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
});

test('desktop adapter passes assertCompleteAdapter and correlates out-of-order replies', async () => {
  const { transport, sent } = createMockTransport('http://sono.localhost');
  const adapter = createDesktopRendererAdapter(transport);
  assert.doesNotThrow(() => assertCompleteAdapter(adapter));

  const caps: RendererCapabilities = {
    protocolVersion: API_PROTOCOL_VERSION,
    rendererVersion: '1.2.0',
    platform: 'desktop',
    backends: ['cpu', 'wgpu'],
    executionModes: ['interpreter', 'sono-gcc'],
    hudModes: ['faithful', 'fast'],
    hwMvDecode: true,
    hwVideoEncode: true,
    directNvenc: true,
    filesystemAccess: true,
    experimentalVm: false,
    additiveParticles: true,
    chartPresentation: true,
    watermark: true,
    maxResolution: { width: 8192, height: 8192 },
    maxFps: 240
  };

  const p1 = adapter.getCapabilities();
  const p2 = adapter.previewSeek(4.5);
  assert.equal(sent.length, 2);
  assert.equal(sent[0].id, 1);
  assert.equal(sent[1].id, 2);

  // Reply out of order: id=2 first, id=1 second.
  adapter.handleIncomingMessage(
    JSON.stringify({
      protocolVersion: API_PROTOCOL_VERSION,
      kind: 'response',
      id: 2,
      ok: true,
      result: { initialized: true, playing: false, stage: 'gameplay', currentTimeSeconds: 4.5, width: 1280, height: 720 }
    })
  );
  adapter.handleIncomingMessage(
    JSON.stringify({
      protocolVersion: API_PROTOCOL_VERSION,
      kind: 'response',
      id: 1,
      ok: true,
      result: caps
    })
  );

  assert.equal((await p2).currentTimeSeconds, 4.5);
  const discovered = await p1;
  assert.equal(discovered.platform, 'desktop');
  assert.equal(discovered.filesystemAccess, true);
  assert.equal(discovered.directNvenc, true);
  assert.equal(discovered.hwMvDecode, true);
  assert.equal(discovered.hwVideoEncode, true);
  adapter.dispose();
});

test('parseDesktopIpcMessage and handleIncomingMessage reject malformed and unexpected envelopes', () => {
  assert.throws(
    () => parseDesktopIpcMessage('{not json'),
    (err: unknown) => isApiError(err) && err.code === 'internal_error'
  );
  assert.throws(
    () => parseDesktopIpcMessage(JSON.stringify({ protocolVersion: 99, kind: 'response', id: 1, ok: true })),
    (err: unknown) => isApiError(err) && err.code === 'internal_error'
  );
  assert.throws(
    () => parseDesktopIpcMessage(JSON.stringify({ protocolVersion: 1, kind: 'response', id: 1, ok: false, error: 'bad' })),
    (err: unknown) => isApiError(err) && err.code === 'internal_error'
  );

  const { transport } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const events: RendererApiEvent[] = [];
  adapter.subscribe((e) => events.push(e));

  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: 999, ok: true, result: null })
  );
  adapter.handleIncomingMessage('corrupt');
  assert.equal(events.length, 2);
  assert.equal(events[0].event, 'error');
  assert.equal(events[1].event, 'error');
  adapter.dispose();
});

test('desktop adapter handles export event ordering, cancellation, interface switch, and restart', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const events: RendererApiEvent[] = [];
  adapter.subscribe((e) => events.push(e));

  const submitPromise = adapter.submitExport({ config: sampleConfig(), output: { kind: 'path_token', token: 'path-1' } });
  assert.equal(sent[0].method, 'submitExport');
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[0].id, ok: true, result: { jobId: 'job-7' } })
  );
  assert.deepEqual(await submitPromise, { jobId: 'job-7' });

  for (const event of [
    { protocolVersion: 1, event: 'started', jobId: 'job-7', width: 1920, height: 1080, fps: 60 },
    { protocolVersion: 1, event: 'progress', jobId: 'job-7', phase: 'rendering', completedFrames: 10, totalFrames: 60, percentage: 16.7, elapsedSeconds: 0.2, framesPerSecond: 50, etaSeconds: 1.0 },
    { protocolVersion: 1, event: 'cancelled', jobId: 'job-7', completedFrames: 10 }
  ]) {
    adapter.handleIncomingMessage(JSON.stringify({ protocolVersion: 1, kind: 'event', event }));
  }
  assert.deepEqual(
    events.map((e) => e.event),
    ['started', 'progress', 'cancelled']
  );

  const cancelPromise = adapter.cancelExport('job-7');
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[1].id, ok: true, result: { cancelled: true } })
  );
  assert.deepEqual(await cancelPromise, { cancelled: true });

  const switchPromise = adapter.requestInterfaceSwitch('native');
  assert.equal(sent[2].method, 'requestInterfaceSwitch');
  assert.deepEqual(sent[2].params, { target: 'native' });
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[2].id, ok: true, result: null })
  );
  await switchPromise;

  const restartPromise = adapter.restartApplication();
  assert.equal(sent[3].method, 'restartApplication');
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[3].id, ok: true, result: null })
  );
  await restartPromise;

  adapter.dispose();
});

test('desktop adapter times out unanswered requests with typed recoverable error', async () => {
  const { transport } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport, { timeoutMs: 15 });

  await assert.rejects(
    () => adapter.getDiagnostics(),
    (err: unknown) => isApiError(err) && err.code === 'internal_error' && err.recoverable === true
  );
  adapter.dispose();
});

test('desktop captureFrame decodes bounded base64 RGB24 into the shared CapturedFrame contract', async () => {
  const { transport, sent } = createMockTransport('http://sono.localhost');
  const adapter = createDesktopRendererAdapter(transport);
  const pending = adapter.captureFrame();
  assert.equal(sent[0].method, 'captureFrame');
  // 2x1 RGB24 image: red then green pixel.
  const bytes = Buffer.from([255, 0, 0, 0, 255, 0]).toString('base64');
  adapter.handleIncomingMessage(
    JSON.stringify({
      protocolVersion: 1,
      kind: 'response',
      id: sent[0].id,
      ok: true,
      result: { width: 2, height: 1, timeSeconds: 1.5, stage: 'gameplay', format: 'rgb24', encoding: 'base64', bytes }
    })
  );
  const frame = await pending;
  assert.equal(frame.format, 'rgb24');
  assert.equal(frame.width, 2);
  assert.equal(frame.height, 1);
  assert.equal(frame.timeSeconds, 1.5);
  assert.equal(frame.stage, 'gameplay');
  assert.deepEqual(Array.from(frame.bytes), [255, 0, 0, 0, 255, 0]);
  adapter.dispose();
});

test('decodeCapturedFrameWire rejects malformed or size-mismatched captures with typed errors', () => {
  const base = { width: 1, height: 1, timeSeconds: 0, stage: 'intro', format: 'rgb24', encoding: 'base64' };
  const bad: unknown[] = [
    null,
    { ...base, width: 0 },
    { ...base, timeSeconds: -1 },
    { ...base, stage: 'outro' },
    { ...base, format: 'png' },
    { ...base, bytes: Buffer.from([1, 2]).toString('base64') },
    { ...base, bytes: 42 }
  ];
  for (const value of bad) {
    assert.throws(
      () => decodeCapturedFrameWire(value),
      (err: unknown) => isApiError(err) && err.code === 'internal_error' && err.recoverable === false,
      JSON.stringify(value)
    );
  }
  const ok = decodeCapturedFrameWire({ ...base, bytes: Buffer.from([9, 8, 7]).toString('base64') });
  assert.deepEqual(Array.from(ok.bytes), [9, 8, 7]);
});

test('desktop adapter sends only path tokens over IPC and rejects browser File handles', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const loadPromise = adapter.loadChartResources({
    level: { kind: 'path_token', token: 'path-2', label: 'chart.json' },
    engine: { kind: 'path_token', token: 'path-3' }
  });
  assert.equal(sent[0].method, 'loadChartResources');
  assert.deepEqual(sent[0].params, {
    level: { kind: 'path_token', token: 'path-2' },
    engine: { kind: 'path_token', token: 'path-3' }
  });
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[0].id, ok: true, result: { chartId: 'chart.json', durationSeconds: 0, warnings: [] } })
  );
  assert.equal((await loadPromise).chartId, 'chart.json');

  const file = new File(['{}'], 'chart.json');
  await assert.rejects(
    adapter.loadChartResources({ level: { kind: 'file', file } }),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  await assert.rejects(
    adapter.loadChartResources({ level: undefined as unknown as { kind: 'path_token'; token: string } }),
    (err: unknown) => isApiError(err) && err.code === 'invalid_argument'
  );
  await assert.rejects(
    adapter.submitExport({ config: sampleConfig() }),
    (err: unknown) => isApiError(err) && err.code === 'invalid_argument'
  );
  // Only the one successful load request above was sent over the transport.
  assert.equal(sent.length, 1);
  adapter.dispose();
});

test('desktop pickPath returns an opaque token for a selection and a cancelled marker otherwise', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const picked = adapter.pickPath('output');
  assert.equal(sent[0].method, 'pickPath');
  assert.deepEqual(sent[0].params, { purpose: 'output' });
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[0].id, ok: true, result: { cancelled: false, token: 'path-9', label: 'out.mp4' } })
  );
  assert.deepEqual(await picked, { cancelled: false, handle: { kind: 'path_token', token: 'path-9', label: 'out.mp4' } });

  const cancelled = adapter.pickPath('level');
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[1].id, ok: true, result: { cancelled: true } })
  );
  assert.deepEqual(await cancelled, { cancelled: true });

  const bad = adapter.pickPath('engine');
  adapter.handleIncomingMessage(
    JSON.stringify({ protocolVersion: 1, kind: 'response', id: sent[2].id, ok: true, result: { cancelled: false } })
  );
  await assert.rejects(bad, (err: unknown) => isApiError(err) && err.code === 'internal_error');
  adapter.dispose();
});

function replyOk(adapter: ReturnType<typeof createDesktopRendererAdapter>, id: number, result: unknown) {
  adapter.handleIncomingMessage(JSON.stringify({ protocolVersion: 1, kind: 'response', id, ok: true, result }));
}

test('desktop pickPath accepts the replay purpose and sends only the purpose', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const picked = adapter.pickPath('replay');
  assert.deepEqual(sent[0].params, { purpose: 'replay' });
  replyOk(adapter, sent[0].id, { cancelled: false, token: 'path-4', label: 'replay.gz' });
  assert.deepEqual(await picked, { cancelled: false, handle: { kind: 'path_token', token: 'path-4', label: 'replay.gz' } });
  adapter.dispose();
});

test('desktop setReplayTouch forwards tokens, clears on null and rejects browser File handles', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const set = adapter.setReplayTouch({ enabled: true, opacity: 0.5, replayPath: { kind: 'path_token', token: 'path-4' } });
  assert.equal(sent[0].method, 'setReplayTouch');
  assert.deepEqual(sent[0].params, { enabled: true, opacity: 0.5, replayPath: { kind: 'path_token', token: 'path-4' } });
  replyOk(adapter, sent[0].id, undefined);
  await set;

  const clear = adapter.setReplayTouch({ replayPath: null });
  assert.deepEqual(sent[1].params, { replayPath: null });
  replyOk(adapter, sent[1].id, undefined);
  await clear;

  const untouched = adapter.setReplayTouch({ opacity: 0.2 });
  assert.deepEqual(sent[2].params, { opacity: 0.2 });
  replyOk(adapter, sent[2].id, undefined);
  await untouched;

  await assert.rejects(
    adapter.setReplayTouch({ replayPath: { kind: 'file', file: {} as never } as never }),
    (err: unknown) => isApiError(err) && err.code === 'unsupported_capability'
  );
  assert.equal(sent.length, 3);
  adapter.dispose();
});

test('desktop setPreviewAudio sends only a boolean and previewPlay returns the audio outcome', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const off = adapter.setPreviewAudio(false);
  assert.equal(sent[0].method, 'setPreviewAudio');
  assert.deepEqual(sent[0].params, { enabled: false });
  replyOk(adapter, sent[0].id, { enabled: false });
  await off;

  await assert.rejects(
    adapter.setPreviewAudio('yes' as unknown as boolean),
    (err: unknown) => isApiError(err) && err.code === 'invalid_argument'
  );
  assert.equal(sent.length, 1, 'a non-boolean must not reach the native shell');

  const played = adapter.previewPlay();
  assert.equal(sent[1].method, 'previewPlay');
  replyOk(adapter, sent[1].id, {
    initialized: true,
    playing: true,
    stage: 'gameplay',
    currentTimeSeconds: 1,
    width: 320,
    height: 180,
    audio: { state: 'unavailable', message: 'this chart has no background music file' }
  });
  const state = await played;
  assert.equal(state.playing, true);
  assert.deepEqual((state as DesktopPreviewPlayState).audio, { state: 'unavailable', message: 'this chart has no background music file' });
  adapter.dispose();
});

test('desktop applyProfile sends only the id and rejects empty ids', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const applied = adapter.applyProfile('profile-1');
  assert.deepEqual(sent[0].params, { id: 'profile-1' });
  replyOk(adapter, sent[0].id, { applied: true, id: 'profile-1', name: 'Default' });
  await applied;
  await assert.rejects(adapter.applyProfile('   '), (err: unknown) => isApiError(err) && err.code === 'invalid_argument');
  assert.equal(sent.length, 1);
  adapter.dispose();
});

test('desktop listProfiles decodes native summaries and saveProfile sends only the name', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const listed = adapter.listProfiles();
  replyOk(adapter, sent[0].id, [
    { id: 'p1', name: 'Main', updatedUnixTimeMs: '1767225600000', config: { level: null, width: 1920 } }
  ]);
  const profiles = await listed;
  assert.equal(profiles.length, 1);
  assert.equal(profiles[0].id, 'p1');
  assert.equal(profiles[0].updatedAtIso, '2026-01-01T00:00:00.000Z');
  assert.equal(JSON.stringify(profiles[0]).includes('C:/'), false);

  const saved = adapter.saveProfile({
    id: '',
    name: 'Copy',
    updatedAtIso: '',
    config: { ...sampleConfig(), backend: 'wgpu' }
  });
  assert.deepEqual(sent[1].params, { name: 'Copy' });
  replyOk(adapter, sent[1].id, { id: 'p2', name: 'Copy', updatedUnixTimeMs: 'nope', config: {} });
  const copy = await saved;
  assert.equal(copy.id, 'p2');
  assert.equal(copy.updatedAtIso, '');

  const malformed = adapter.listProfiles();
  replyOk(adapter, sent[2].id, { not: 'an array' });
  await assert.rejects(malformed, (err: unknown) => isApiError(err) && err.code === 'internal_error');
  adapter.dispose();
});

test('desktop setPresentation and setWatermark pass shell summaries through unchanged', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const presentation = {
    enabled: true,
    introEnabled: true,
    resultsEnabled: true,
    onlyOnFullChart: true,
    metadataOverrides: {},
    style: {},
    intro: { durationSeconds: 5, transitionSeconds: 0 },
    results: { durationSeconds: 380 / 60, transitionSeconds: 0 },
    resultsSource: 'auto',
    aspectMode: '16:9'
  } as unknown as ChartPresentationConfig;

  const pres = adapter.setPresentation(presentation);
  assert.equal(sent[0].method, 'setPresentation');
  assert.deepEqual(sent[0].params, presentation);
  replyOk(adapter, sent[0].id, undefined);
  await pres;

  const wm = adapter.setWatermark({ enabled: false, mode: 'default', opacity: 0.5 });
  assert.deepEqual(sent[1].params, { enabled: false, mode: 'default', opacity: 0.5 });
  replyOk(adapter, sent[1].id, undefined);
  await wm;
  adapter.dispose();
});

test('desktop getWatermarkState reads the native mode and moving text, including a loaded custom-only state', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const read = adapter.getWatermarkState();
  assert.equal(sent[0].method, 'getSettings');
  replyOk(adapter, sent[0].id, {
    watermark: { enabled: true, mode: 'custom_only', attribution: { enabled: false }, moving: { enabled: true, content: { kind: 'text', text: 'Loaded' } } }
  });
  assert.deepEqual(await read, { mode: 'custom_only', text: 'Loaded' });

  const image = adapter.getWatermarkState();
  replyOk(adapter, sent[1].id, { watermark: { enabled: true, mode: 'default', moving: { content: { kind: 'image' } } } });
  assert.deepEqual(await image, { mode: 'default', text: '' });
  adapter.dispose();
});

test('desktop getWatermarkState rejects a settings payload without a known watermark mode', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const missing = adapter.getWatermarkState();
  replyOk(adapter, sent[0].id, { watermark: { enabled: true } });
  await assert.rejects(missing, (err: unknown) => isApiError(err) && err.code === 'internal_error');

  const unknownMode = adapter.getWatermarkState();
  replyOk(adapter, sent[1].id, { watermark: { mode: 'invisible' } });
  await assert.rejects(unknownMode, (err: unknown) => isApiError(err) && err.code === 'internal_error');
  adapter.dispose();
});

test('desktop setWatermark with only text keeps the native mode (no mode sent)', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);
  const wm = adapter.setWatermark({ enabled: true, text: 'Edited' });
  assert.deepEqual(sent[0].params, { enabled: true, text: 'Edited' });
  replyOk(adapter, sent[0].id, undefined);
  await wm;
  adapter.dispose();
});

test('desktop watermark text validation matches the native renderer limits', () => {
  assert.equal(desktopWatermarkTextProblem('  Sono  '), null);
  assert.equal(desktopWatermarkTextProblem('   '), 'The moving watermark needs text.');
  assert.match(desktopWatermarkTextProblem('a\nb') ?? '', /single line/);
  assert.equal(desktopWatermarkTextProblem('x'.repeat(DESKTOP_WATERMARK_TEXT_MAX_LENGTH)), null);
  assert.match(desktopWatermarkTextProblem('x'.repeat(DESKTOP_WATERMARK_TEXT_MAX_LENGTH + 1)) ?? '', /limited to 1024/);
});

function acquireEvent(acquisitionId: string, payload: Record<string, unknown>) {
  return JSON.stringify({
    protocolVersion: 1,
    kind: 'event',
    event: { protocolVersion: 1, event: 'acquireChart', acquisitionId, ...payload }
  });
}

const sekaiBestAcquired = {
  chartId: 'sekai-best-123',
  source: { id: 'sekai_best' },
  levelInfoUrl: 'https://example.invalid/info',
  fetched: true,
  paths: {
    level: { kind: 'path_token', token: 'path-10', label: 'level.json' },
    bgm: { kind: 'path_token', token: 'path-11', label: 'bgm.mp3' },
    infoJson: { kind: 'path_token', token: 'path-12', label: 'info.json' }
  }
};

test('desktop acquireChart awaits the acquireChart event and returns path-token handles only', async () => {
  const { transport, sent } = createMockTransport('sono://app');
  const adapter = createDesktopRendererAdapter(transport);

  const acquired = adapter.acquireChart({ chartId: ' sekai-best-123 ', fetch: true });
  assert.equal(sent[0].method, 'acquireChart');
  assert.deepEqual(sent[0].params, { chartId: 'sekai-best-123', fetch: true });
  replyOk(adapter, sent[0].id, { acquisitionId: 'acquire-1', status: 'started' });
  adapter.handleIncomingMessage(acquireEvent('acquire-1', { ok: true, result: sekaiBestAcquired }));
  const result = await acquired;
  assert.equal(result.paths?.level.token, 'path-10');
  assert.equal(result.paths?.bgm?.token, 'path-11');
  assert.equal(result.paths?.cover, undefined);
  assert.equal(JSON.stringify(result).includes('C:'), false);

  // An event that arrives before its response is kept and used.
  const early = adapter.acquireChart({ chartId: 'sekai-best-123', fetch: true });
  adapter.handleIncomingMessage(acquireEvent('acquire-2', { ok: true, result: sekaiBestAcquired }));
  replyOk(adapter, sent[1].id, { acquisitionId: 'acquire-2', status: 'started' });
  assert.equal((await early).paths?.level.token, 'path-10');

  // A failed download rejects with the native error code.
  const failed = adapter.acquireChart({ chartId: 'sekai-best-123', fetch: true });
  replyOk(adapter, sent[2].id, { acquisitionId: 'acquire-3', status: 'started' });
  adapter.handleIncomingMessage(
    acquireEvent('acquire-3', { ok: false, error: { code: 'io_error', message: 'offline', recoverable: true } })
  );
  await assert.rejects(failed, (err: unknown) => isApiError(err) && err.code === 'io_error');

  // Non-fetch resolves directly from the response, with no event.
  const noFetch = adapter.acquireChart({ chartId: 'sekai-best-123', fetch: false });
  replyOk(adapter, sent[3].id, { chartId: 'sekai-best-123', source: {}, levelInfoUrl: 'x', fetched: false });
  assert.equal((await noFetch).paths, undefined);

  // Malformed results are rejected, and empty IDs never reach IPC.
  const malformed = adapter.acquireChart({ chartId: 'sekai-best-123', fetch: false });
  replyOk(adapter, sent[4].id, { chartId: 'sekai-best-123', source: {}, levelInfoUrl: 'x', fetched: true, paths: {} });
  await assert.rejects(malformed, (err: unknown) => isApiError(err) && err.code === 'invalid_argument');
  await assert.rejects(adapter.acquireChart({ chartId: '   ', fetch: false }), (err: unknown) => isApiError(err) && err.code === 'invalid_argument');
  assert.equal(sent.length, 5);
  adapter.dispose();
});
