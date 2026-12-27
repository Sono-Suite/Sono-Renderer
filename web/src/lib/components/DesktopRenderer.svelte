<script lang="ts">
  /**
   * Experimental desktop renderer panel. Mounted only inside the native Wry
   * shell (`window.ipc` present). Every render, preview frame, and export runs
   * in the native backend through `DesktopAdapter`; this component never
   * constructs the browser WASM worker. Features the desktop shell does not
   * implement are listed as unavailable rather than simulated.
   */
  import { onDestroy, onMount } from 'svelte';
  import {
    createDesktopRendererAdapter,
    type DesktopPathHandle,
    type DesktopPickPurpose,
    type DesktopRendererAdapter
  } from '$lib/renderer/desktop-adapter';
  import { createWryDesktopTransport, isDesktopShellScope } from '$lib/renderer/desktop-transport';
  import { defaultSettingValue } from '$lib/renderer/settings-schema';
  import {
    API_PROTOCOL_VERSION,
    isApiError,
    type CapturedFrame,
    type ChartLoadResult,
    type RenderConfigPayload,
    type RendererApiEvent
  } from '$lib/renderer/api-contract';

  type ExportView = {
    jobId: string;
    state: 'running' | 'completed' | 'cancelled' | 'error';
    phase: string;
    completedFrames: number;
    totalFrames: number;
    percentage: number;
    message: string;
  };

  /** Preview is one native CPU render per seek step; playback is not real-time. */
  const PREVIEW_WIDTH = 1920;
  const PREVIEW_HEIGHT = 1080;
  const STEP_SECONDS = 1 / 60;
  const UNAVAILABLE_FEATURES = [
    'Replay visualization',
    'Chart presentation (4:3, interactive, endings)',
    'Watermark editing and saved profiles',
    'Music, MV, and background in preview (export uses native defaults)',
    'Preview audio',
    'Browser codecs (WebCodecs / ffmpeg pipelines)',
    'Real-time playback'
  ];

  let adapter: DesktopRendererAdapter | undefined;
  let detachReceiver: (() => void) | undefined;
  let unsubscribe: (() => void) | undefined;
  let connected = $state(false);
  let status = $state('Connecting to the native renderer…');
  let error = $state('');
  let level = $state<DesktopPathHandle | null>(null);
  let engine = $state<DesktopPathHandle | null>(null);
  let resources = $state<DesktopPathHandle | null>(null);
  let output = $state<DesktopPathHandle | null>(null);
  let chart = $state<ChartLoadResult | null>(null);
  let previewReady = $state(false);
  let playing = $state(false);
  let timeSeconds = $state(0);
  let durationSeconds = $state(10);
  let exportJob = $state<ExportView | null>(null);
  let canvas = $state<HTMLCanvasElement | undefined>(undefined);

  let renderGeneration = 0;
  let playToken = 0;
  let queue: Promise<unknown> = Promise.resolve();

  /** Serialize IPC preview calls so a seek and its capture cannot interleave with another seek. */
  function enqueue<T>(task: () => Promise<T>): Promise<T> {
    const run = queue.then(task);
    queue = run.catch(() => undefined);
    return run;
  }

  function messageOf(reason: unknown): string {
    if (isApiError(reason)) return reason.message;
    return reason instanceof Error ? reason.message : String(reason);
  }

  function requireAdapter(): DesktopRendererAdapter {
    if (!adapter) throw new Error('Native renderer is not connected');
    return adapter;
  }

  function playbackConfig(): RenderConfigPayload {
    return {
      protocolVersion: API_PROTOCOL_VERSION,
      backend: 'cpu',
      executionMode: defaultSettingValue<RenderConfigPayload['executionMode']>('executionMode'),
      width: 1920,
      height: 1080,
      fps: defaultSettingValue<number>('fps'),
      startTime: 0,
      duration: Math.max(0.1, durationSeconds),
      wholeChart: false,
      videoCrf: defaultSettingValue<number>('videoCrf'),
      playbackSpeed: 1,
      audioSpeedMode: 'preserve-pitch',
      hudMode: 'faithful',
      bgmVolume: defaultSettingValue<number>('bgmVolume'),
      sfxVolume: defaultSettingValue<number>('sfxVolume'),
      mvEnabled: false,
      mvBackground: 100,
      hwMvDecode: false,
      hwVideoEncode: false,
      experimentalVmEnabled: defaultSettingValue<boolean>('experimentalVmEnabled')
    };
  }

  function drawFrame(frame: CapturedFrame) {
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    canvas.width = frame.width;
    canvas.height = frame.height;
    const image = ctx.createImageData(frame.width, frame.height);
    const rgb = frame.bytes;
    const rgba = image.data;
    for (let i = 0, n = frame.width * frame.height; i < n; i++) {
      rgba[i * 4] = rgb[i * 3];
      rgba[i * 4 + 1] = rgb[i * 3 + 1];
      rgba[i * 4 + 2] = rgb[i * 3 + 2];
      rgba[i * 4 + 3] = 255;
    }
    ctx.putImageData(image, 0, 0);
  }

  function renderAt(seconds: number): Promise<void> {
    const generation = ++renderGeneration;
    return enqueue(async () => {
      const api = requireAdapter();
      await api.previewSeek(seconds);
      const frame = await api.captureFrame();
      if (generation === renderGeneration) {
        drawFrame(frame);
        timeSeconds = frame.timeSeconds;
      }
    });
  }

  async function pick(purpose: DesktopPickPurpose): Promise<DesktopPathHandle | null> {
    error = '';
    try {
      const picked = await requireAdapter().pickPath(purpose);
      return picked.cancelled ? null : picked.handle;
    } catch (reason) {
      error = messageOf(reason);
      return null;
    }
  }

  async function pickLevel() {
    const handle = await pick('level');
    if (handle) {
      level = handle;
      chart = null;
      previewReady = false;
    }
  }

  async function pickEngine() {
    const handle = await pick('engine');
    if (handle) engine = handle;
  }

  async function pickResources() {
    const handle = await pick('resources');
    if (handle) resources = handle;
  }

  async function pickOutput() {
    const handle = await pick('output');
    if (handle) output = handle;
  }

  async function loadChart() {
    if (!level) return;
    error = '';
    status = 'Loading chart in the native renderer…';
    try {
      const api = requireAdapter();
      playing = false;
      chart = await api.loadChartResources({
        level,
        engine: engine ?? undefined,
        resources: resources ?? undefined
      });
      await api.setSettings(playbackConfig());
      await api.previewInit({ width: PREVIEW_WIDTH, height: PREVIEW_HEIGHT, stage: 'gameplay', initialTimeSeconds: 0 });
      previewReady = true;
      timeSeconds = 0;
      await renderAt(0);
      status = 'Chart loaded. Preview renders natively on each seek step.';
    } catch (reason) {
      error = messageOf(reason);
      status = 'Chart load failed.';
    }
  }

  async function seek(seconds: number) {
    if (!previewReady) return;
    if (playing) await stopPlayback();
    const clamped = Math.min(Math.max(0, seconds), durationSeconds);
    try {
      await renderAt(clamped);
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function stopPlayback() {
    playing = false;
    playToken++;
    try {
      await requireAdapter().previewPause();
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function togglePlayback() {
    if (!previewReady) return;
    if (playing) {
      await stopPlayback();
      return;
    }
    const token = ++playToken;
    playing = true;
    error = '';
    try {
      await requireAdapter().previewPlay();
      const origin = timeSeconds;
      const started = performance.now();
      while (playing && token === playToken) {
        const elapsed = (performance.now() - started) / 1000;
        const next = Math.min(durationSeconds, origin + elapsed);
        await renderAt(next);
        if (next >= durationSeconds) break;
      }
    } catch (reason) {
      error = messageOf(reason);
    } finally {
      if (token === playToken) {
        playing = false;
        await requireAdapter().previewPause().catch(() => undefined);
      }
    }
  }

  async function startExport() {
    if (!output || !chart) return;
    error = '';
    try {
      const api = requireAdapter();
      const config = playbackConfig();
      await api.setSettings(config);
      const { jobId } = await api.submitExport({ output, config });
      exportJob = {
        jobId,
        state: 'running',
        phase: 'preparation',
        completedFrames: 0,
        totalFrames: 0,
        percentage: 0,
        message: 'Export started'
      };
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function cancelExport() {
    if (!exportJob || exportJob.state !== 'running') return;
    try {
      await requireAdapter().cancelExport(exportJob.jobId);
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  function onRendererEvent(event: RendererApiEvent) {
    if (!exportJob) return;
    switch (event.event) {
      case 'started':
        exportJob = { ...exportJob, jobId: event.jobId, message: 'Rendering…' };
        break;
      case 'progress':
        if (event.jobId !== exportJob.jobId) return;
        exportJob = {
          ...exportJob,
          phase: event.phase,
          completedFrames: event.completedFrames,
          totalFrames: event.totalFrames,
          percentage: event.percentage,
          message: `${Math.round(event.percentage)}%`
        };
        break;
      case 'completed':
        if (event.jobId !== exportJob.jobId) return;
        exportJob = { ...exportJob, state: 'completed', percentage: 100, message: `Saved ${event.submittedFrames} frames` };
        break;
      case 'cancelled':
        if (event.jobId !== exportJob.jobId) return;
        exportJob = { ...exportJob, state: 'cancelled', message: `Cancelled after ${event.completedFrames} frames` };
        break;
      case 'error':
        if (event.jobId !== undefined && event.jobId !== exportJob.jobId) return;
        exportJob = { ...exportJob, state: 'error', message: event.error.message };
        break;
      case 'warning':
        error = event.message;
        break;
      default:
        break;
    }
  }

  onMount(() => {
    if (!isDesktopShellScope(window)) return;
    try {
      const wry = createWryDesktopTransport(window);
      adapter = createDesktopRendererAdapter(wry.transport);
      detachReceiver = wry.attach(adapter.handleIncomingMessage);
      unsubscribe = adapter.subscribe(onRendererEvent);
      connected = true;
      void adapter
        .getCapabilities()
        .then(() => {
          status = 'Native renderer connected. Choose a chart level to begin.';
        })
        .catch((reason: unknown) => {
          error = messageOf(reason);
          status = 'Native renderer did not respond.';
        });
    } catch (reason) {
      error = messageOf(reason);
      status = 'Desktop IPC could not be started.';
    }
  });

  onDestroy(() => {
    playToken++;
    playing = false;
    unsubscribe?.();
    detachReceiver?.();
    adapter?.dispose();
    adapter = undefined;
    connected = false;
  });
</script>

<section class="mx-auto flex w-full max-w-5xl flex-col gap-4 px-3 py-4 text-slate-900 sm:px-5 dark:text-slate-100" aria-label="Native desktop renderer">
  <header class="flex flex-col gap-1">
    <h1 class="text-xl font-semibold">Sono-Renderer (native desktop, experimental)</h1>
    <p class="text-sm text-slate-600 dark:text-slate-400" role="status">{status}</p>
    {#if error}
      <p class="text-sm text-red-600 dark:text-red-400" role="alert">{error}</p>
    {/if}
  </header>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700">
    <h2 class="font-medium">Chart</h2>
    <div class="flex flex-wrap items-center gap-2">
      <button type="button" class="rounded bg-slate-800 px-3 py-1 text-white disabled:opacity-50" onclick={pickLevel} disabled={!connected}>Choose level…</button>
      <span class="text-sm">{level?.label ?? 'No level selected'}</span>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickEngine} disabled={!connected}>Engine (optional)…</button>
      <span class="text-sm text-slate-600 dark:text-slate-400">{engine?.label ?? 'default engine'}</span>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickResources} disabled={!connected}>Resources (optional)…</button>
      <span class="text-sm text-slate-600 dark:text-slate-400">{resources?.label ?? 'default resources'}</span>
      <button type="button" class="rounded bg-emerald-700 px-3 py-1 text-white disabled:opacity-50" onclick={loadChart} disabled={!level || !connected}>Load chart</button>
    </div>
    {#if chart}
      <p class="text-sm">Loaded: {chart.title ?? chart.chartId}</p>
      {#each chart.warnings as warning}
        <p class="text-xs text-amber-700 dark:text-amber-300">{warning}</p>
      {/each}
    {/if}
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700">
    <h2 class="font-medium">Preview</h2>
    <canvas bind:this={canvas} class="w-full max-w-[1280px] rounded bg-black" aria-label="Native preview frame"></canvas>
    <div class="flex flex-wrap items-center gap-2">
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={() => seek(timeSeconds - STEP_SECONDS)} disabled={!previewReady}>Step back</button>
      <button type="button" class="rounded bg-slate-800 px-3 py-1 text-white disabled:opacity-50" onclick={togglePlayback} disabled={!previewReady}>{playing ? 'Pause' : 'Play'}</button>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={() => seek(timeSeconds + STEP_SECONDS)} disabled={!previewReady}>Step forward</button>
      <label class="flex items-center gap-1 text-sm">
        Duration (s)
        <input type="number" min="0.1" step="0.5" class="w-24 rounded border px-2 py-1 text-slate-900" bind:value={durationSeconds} disabled={playing} />
      </label>
      <span class="text-sm tabular-nums">{timeSeconds.toFixed(2)} s</span>
    </div>
    <input type="range" class="w-full" min="0" max={durationSeconds} step="0.01" value={timeSeconds} disabled={!previewReady || playing} aria-label="Seek" oninput={(event) => seek(Number((event.currentTarget as HTMLInputElement).value))} />
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700">
    <h2 class="font-medium">Export</h2>
    <div class="flex flex-wrap items-center gap-2">
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickOutput} disabled={!connected}>Output file…</button>
      <span class="text-sm">{output?.label ?? 'No output chosen'}</span>
      <button type="button" class="rounded bg-slate-800 px-3 py-1 text-white disabled:opacity-50" onclick={startExport} disabled={!output || !chart || !connected || exportJob?.state === 'running'}>Export (1920×1080, 60 fps, CPU)</button>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={cancelExport} disabled={exportJob?.state !== 'running'}>Cancel</button>
    </div>
    {#if exportJob}
      <progress class="w-full" max="100" value={exportJob.percentage}></progress>
      <p class="text-sm" role="status">{exportJob.state} · {exportJob.phase} · {exportJob.message}</p>
    {/if}
  </section>

  <section class="rounded border border-slate-300 p-3 text-sm dark:border-slate-700">
    <h2 class="mb-1 font-medium">Unavailable in this desktop shell</h2>
    <ul class="list-disc pl-5 text-slate-600 dark:text-slate-400">
      {#each UNAVAILABLE_FEATURES as feature}
        <li>{feature}</li>
      {/each}
    </ul>
  </section>
</section>
