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
  isTrustedDesktopOrigin,
  parseDesktopIpcMessage,
  type DesktopIpcRequest,
  type DesktopIpcTransport
} from '../src/lib/renderer/desktop-adapter.ts';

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
    rendererVersion: '1.1.2',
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

  const submitPromise = adapter.submitExport({ config: sampleConfig() });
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
