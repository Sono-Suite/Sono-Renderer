<script lang="ts">
  import RangeField from './RangeField.svelte';
  import LoadingStatus from './LoadingStatus.svelte';
  import { createLoadingTasks } from './loading-tasks';
  /**
   * Experimental desktop renderer panel. Mounted only inside the native Wry
   * shell (`window.ipc` present). Every render, preview frame, and export runs
   * in the native backend through `DesktopAdapter`; this component never
   * constructs the browser WASM worker. Features the desktop shell does not
   * implement are listed as unavailable rather than simulated.
   */
  import { onDestroy, onMount } from 'svelte';
  import BuildInfoFooter from '$lib/components/BuildInfoFooter.svelte';
  import {
    createDesktopRendererAdapter,
    DESKTOP_WATERMARK_TEXT_MAX_LENGTH,
    type DesktopPathHandle,
    type DesktopPickPurpose,
    type DesktopPreviewAudioStatus,
    desktopWatermarkTextProblem,
    type DesktopRendererAdapter,
    type DesktopReplayTouchConfig
  } from '$lib/renderer/desktop-adapter';
  import type { WatermarkModeId } from '$lib/renderer/api-contract';
  import { createWryDesktopTransport, isDesktopShellScope } from '$lib/renderer/desktop-transport';
  import { defaultSettingValue } from '$lib/renderer/settings-schema';
  import {
    PLAYBACK_SPEED_PRESETS,
    type AudioSpeedMode,
    type HudRenderMode
  } from '$lib/renderer/export-types';
  import {
    msUntilNextFrame,
    playbackFinished,
    playbackPosition
  } from '$lib/renderer/desktop-playback';
  import {
    defaultChartPresentationConfig,
    MAX_STAGE_DURATION_SECONDS,
    type ChartPresentationConfig
  } from '$lib/renderer/chart-presentation';
  import {
    API_PROTOCOL_VERSION,
    isApiError,
    type CapturedFrame,
    type ChartLoadResult,
    type RenderConfigPayload,
    type RenderProfile,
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
    /** Native estimate in seconds; null until frames have been rendered. */
    etaSeconds: number | null;
    framesPerSecond: number;
  };

  /** Preview is one native CPU render per seek step; playback is not real-time. */
  const PREVIEW_WIDTH = 1920;
  const PREVIEW_HEIGHT = 1080;
  const STEP_SECONDS = 1 / 60;
  const UNAVAILABLE_FEATURES = [
    'Chart presentation 4:3 and auto aspect modes (16:9 only)',
    'Watermark text, font and moving-mark editing (attribution is fixed)',
    'Applying a profile does not re-read the controls on this panel',
    'Automatic chart duration (enter the export duration manually)',
    'Music, MV, and background in preview (export uses native defaults)',
    'Preview audio plays background music only (no sound effects), starts from the preview position and is not locked to frames',
    'Browser codecs (WebCodecs / ffmpeg pipelines)',
    'Real-time playback: preview frames are paced by rendering, not by a sample clock'
  ];

  let adapter: DesktopRendererAdapter | undefined;
  let detachReceiver: (() => void) | undefined;
  let unsubscribe: (() => void) | undefined;
  let connected = $state(false);
  let status = $state('Connecting to the native renderer…');
  let nativeRendererVersion = $state<string | null>(null);
  let error = $state('');
  // Slow actions report here; the spinner sits next to the section that started them.
  const loading = createLoadingTasks();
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
  /** Chart presentation summary sent via `setPresentation`; defaults match the native defaults (disabled). */
  let presentation = $state<ChartPresentationConfig>(defaultChartPresentationConfig());
  let replayFile = $state<DesktopPathHandle | null>(null);
  let replayEnabled = $state(false);
  let previewAudioEnabled = $state(true);
  let previewAudioNote = $state('');
  // The mode and moving text are read from the native configuration on connect, so a saved
  // configuration is shown as it is. The shell offers the same three official modes as the native
  // GUI; a loaded custom-only configuration is shown as its current state and replaced only by a choice.
  let watermarkMode = $state<WatermarkModeId>('default');
  let watermarkText = $state('');
  let profiles = $state<RenderProfile[]>([]);
  let profileName = $state('My profile');
  let chartId = $state('');
  // Export and playback settings the shell exposes; sent through `setSettings` and validated natively.
  let backend = $state<'cpu' | 'wgpu'>('cpu');
  let outputWidth = $state(1920);
  let outputHeight = $state(1080);
  let hudMode = $state<HudRenderMode>('faithful');
  let playbackSpeed = $state(1);
  let audioSpeedMode = $state<AudioSpeedMode>('preserve-pitch');
  let selectedProfileId = $state('');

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
      backend,
      executionMode: defaultSettingValue<RenderConfigPayload['executionMode']>('executionMode'),
      width: outputWidth,
      height: outputHeight,
      fps: defaultSettingValue<number>('fps'),
      startTime: 0,
      duration: Math.max(0.1, durationSeconds),
      wholeChart: false,
      videoCrf: defaultSettingValue<number>('videoCrf'),
      playbackSpeed,
      audioSpeedMode,
      hudMode,
      bgmVolume: defaultSettingValue<number>('bgmVolume'),
      sfxVolume: defaultSettingValue<number>('sfxVolume'),
      mvEnabled: false,
      mvBackground: 100,
      hwMvDecode: true,
      hwVideoEncode: true,
      experimentalVmEnabled: defaultSettingValue<boolean>('experimentalVmEnabled')
    };
  }

  /** Export button label derived from the configuration that `startExport` submits, so it cannot drift from the real settings. */
  function exportButtonLabel(): string {
    const config = playbackConfig();
    return `Export (${config.width}×${config.height}, ${config.fps} fps, ${config.backend.toUpperCase()})`;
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
    return enqueue(() =>
      // Playback calls this every frame; the spinner's delay keeps quick frames from flickering.
      loading.run('seek', 'Rendering preview…', async () => {
        const api = requireAdapter();
        await api.previewSeek(seconds);
        const frame = await api.captureFrame();
        if (generation === renderGeneration) {
          drawFrame(frame);
          timeSeconds = frame.timeSeconds;
        }
      })
    );
  }

  async function pick(purpose: DesktopPickPurpose): Promise<DesktopPathHandle | null> {
    error = '';
    try {
      const picked = await loading.run('pick', 'Opening file picker…', () => requireAdapter().pickPath(purpose));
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

  /** Download a chart by prefixed ID or Sonolus level URL; the acquired level becomes the chart. */
  async function acquireChartById() {
    const id = chartId.trim();
    if (!id) {
      error = 'Enter a chart ID or Sonolus level URL';
      return;
    }
    error = '';
    status = 'Acquiring chart in the native renderer…';
    try {
      const acquired = await loading.run('chart', 'Downloading chart…', () => requireAdapter().acquireChart({ chartId: id, fetch: true }));
      if (!acquired.paths) {
        status = `Chart ${acquired.chartId} resolved; nothing was downloaded.`;
        return;
      }
      level = acquired.paths.level;
      chart = null;
      previewReady = false;
      const notes = (acquired.warnings ?? []).join(' ');
      status = `Acquired ${acquired.chartId}. Press Load chart to preview it.${notes ? ` ${notes}` : ''}`;
    } catch (reason) {
      error = messageOf(reason);
      status = 'Chart acquisition failed.';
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

  /** Push the current presentation summary; native code keeps paths and layout. */
  async function savePresentation() {
    error = '';
    try {
      await requireAdapter().setPresentation($state.snapshot(presentation));
      status = 'Chart presentation settings updated.';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  function setStageSeconds(stage: 'intro' | 'results', raw: number) {
    if (!Number.isFinite(raw)) {
      error = `${stage} length must be a number`;
      return;
    }
    presentation[stage].durationSeconds = Math.min(Math.max(0, raw), MAX_STAGE_DURATION_SECONDS);
    void savePresentation();
  }

  async function saveReplay(config: DesktopReplayTouchConfig) {
    error = '';
    try {
      await requireAdapter().setReplayTouch(config);
      status = 'Replay touch settings updated.';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function chooseReplay() {
    const handle = await pick('replay');
    if (!handle) return;
    replayFile = handle;
    replayEnabled = true;
    await saveReplay({ enabled: true, replayPath: handle });
  }

  async function setPreviewAudioEnabled(enabled: boolean) {
    error = '';
    previewAudioEnabled = enabled;
    try {
      await requireAdapter().setPreviewAudio(enabled);
      if (!enabled) previewAudioNote = '';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  /** Human-readable outcome of the background-music preview; empty while audio is playing. */
  function previewAudioNoteOf(audio: DesktopPreviewAudioStatus | undefined): string {
    if (!audio || audio.state === 'playing') return '';
    if (audio.state === 'off') return '';
    return audio.message ? `Preview audio not playing: ${audio.message}.` : 'Preview audio not playing.';
  }

  async function clearReplay() {
    replayFile = null;
    replayEnabled = false;
    await saveReplay({ enabled: false, replayPath: null });
  }

  async function setWatermark(mode: 'default' | 'custom_with_default' | 'custom_only' | 'none') {
    error = '';
    try {
      await requireAdapter().setWatermark({ enabled: mode !== 'none', mode });
      watermarkMode = mode;
      status = 'Watermark settings updated.';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  /** Saves the moving text without a mode, so the native switches (including a loaded custom-only state) are kept. */
  async function saveWatermarkText(text: string) {
    error = '';
    const problem = desktopWatermarkTextProblem(text);
    if (problem) {
      error = problem;
      return;
    }
    try {
      const trimmed = text.trim();
      await requireAdapter().setWatermark({ enabled: watermarkMode !== 'none', text: trimmed });
      watermarkText = trimmed;
      status = 'Watermark text updated.';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function loadWatermarkState(adapterToRead: DesktopRendererAdapter) {
    try {
      const state = await adapterToRead.getWatermarkState();
      watermarkMode = state.mode;
      watermarkText = state.text;
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function refreshProfiles() {
    try {
      profiles = await requireAdapter().listProfiles();
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function saveCurrentProfile() {
    error = '';
    try {
      const saved = await requireAdapter().saveProfile({
        id: '',
        name: profileName.trim(),
        updatedAtIso: '',
        config: playbackConfig()
      });
      selectedProfileId = saved.id;
      await refreshProfiles();
      status = `Saved profile "${saved.name}".`;
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function applySelectedProfile() {
    if (!selectedProfileId) return;
    error = '';
    try {
      await requireAdapter().applyProfile(selectedProfileId);
      status = 'Profile applied to the native renderer.';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function deleteSelectedProfile() {
    if (!selectedProfileId) return;
    error = '';
    try {
      await requireAdapter().deleteProfile(selectedProfileId);
      selectedProfileId = '';
      await refreshProfiles();
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  async function loadChart() {
    if (!level) return;
    error = '';
    status = 'Loading chart in the native renderer…';
    try {
      const api = requireAdapter();
      playing = false;
      const chartLevel = level;
      chart = await loading.run('chart', 'Loading chart…', () => api.loadChartResources({
        level: chartLevel,
        engine: engine ?? undefined,
        resources: resources ?? undefined
      }));
      if (chart.durationSeconds > 0) durationSeconds = chart.durationSeconds;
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
      const playResult = await requireAdapter().previewPlay();
      previewAudioNote = previewAudioNoteOf(playResult.audio);
      // Position comes from the wall clock, so slow native renders skip frames
      // rather than lagging; renders are paced to the preview frame interval.
      const origin = timeSeconds;
      const started = performance.now();
      while (playing && token === playToken) {
        const renderStarted = performance.now();
        const next = playbackPosition(origin, started, renderStarted, durationSeconds);
        await renderAt(next);
        if (playbackFinished(next, durationSeconds)) break;
        const wait = msUntilNextFrame(renderStarted, performance.now());
        if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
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
    const endStart = loading.begin('export', 'Starting export…');
    try {
      const api = requireAdapter();
      const config = playbackConfig();
      await api.setSettings(config);
      const { jobId } = await api.submitExport({ output, config });
      // The native side consumes an output choice on submit; a new export needs a new save dialog.
      output = null;
      exportJob = {
        jobId,
        state: 'running',
        phase: 'preparation',
        completedFrames: 0,
        totalFrames: 0,
        percentage: 0,
        message: 'Export started',
        etaSeconds: null,
        framesPerSecond: 0
      };
    } catch (reason) {
      error = messageOf(reason);
    } finally {
      endStart();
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
          etaSeconds: event.etaSeconds,
          framesPerSecond: event.framesPerSecond,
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
          void refreshProfiles();
          if (adapter) void loadWatermarkState(adapter);
          void adapter?.getDiagnostics()
            .then((diagnostics) => { nativeRendererVersion = diagnostics.rendererVersion ?? null; })
            .catch(() => { nativeRendererVersion = null; });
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
    <p class="text-sm text-slate-600 dark:text-slate-400">Only fetch and render charts that are yours or that you have permission to use.</p>
    <div class="flex flex-wrap items-center gap-2">
      <button type="button" class="rounded bg-slate-800 px-3 py-1 text-white disabled:opacity-50" onclick={pickLevel} disabled={!connected}>Choose level…</button>
      <span class="text-sm">{level?.label ?? 'No level selected'}</span>
      <input type="text" class="w-64 rounded border px-2 py-1 text-sm text-slate-900 dark:bg-slate-900 dark:text-slate-100" placeholder="Chart ID or Sonolus level URL" aria-label="Chart ID or Sonolus level URL" bind:value={chartId} disabled={!connected} />
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={acquireChartById} disabled={!connected || !chartId.trim()}>Acquire chart</button>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickEngine} disabled={!connected}>Engine (optional)…</button>
      <span class="text-sm text-slate-600 dark:text-slate-400">{engine?.label ?? 'default engine'}</span>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickResources} disabled={!connected}>Resources (optional)…</button>
      <span class="text-sm text-slate-600 dark:text-slate-400">{resources?.label ?? 'default resources'}</span>
      <button type="button" class="rounded bg-emerald-700 px-3 py-1 text-white disabled:opacity-50" onclick={loadChart} disabled={!level || !connected}>Load chart</button>
      <LoadingStatus class="basis-full" task={$loading.chart ?? $loading.pick} />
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
        <input type="number" min="0.1" step="0.5" class="w-24 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" bind:value={durationSeconds} disabled={playing} />
      </label>
      <label class="flex items-center gap-2 text-sm">
        <input type="checkbox" checked={previewAudioEnabled} disabled={!connected} onchange={(event) => setPreviewAudioEnabled((event.currentTarget as HTMLInputElement).checked)} />
        Preview audio (background music)
      </label>
    </div>
    {#if previewAudioNote}
      <p class="text-sm text-amber-700 dark:text-amber-400" role="status">{previewAudioNote}</p>
    {/if}
    <LoadingStatus task={$loading.seek} />
    <RangeField class="w-full" label="Seek" unit="s" min={0} max={durationSeconds} step={0.01} value={timeSeconds} disabled={!previewReady || playing} aria-label="Seek" oninput={(event) => seek(Number((event.currentTarget as HTMLInputElement).value))} />
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700">
    <h2 class="font-medium">Export</h2>
    <div class="flex flex-wrap items-center gap-2">
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={pickOutput} disabled={!connected}>Output file…</button>
      <span class="text-sm">{output?.label ?? 'No output chosen (each export needs a new choice)'}</span>
      <LoadingStatus class="basis-full" task={$loading.export ?? $loading.pick} />
      <button type="button" class="rounded bg-slate-800 px-3 py-1 text-white disabled:opacity-50" onclick={startExport} disabled={!output || !chart || !connected || exportJob?.state === 'running'} title="Fixed settings for this shell; the label is derived from the exact configuration submitted">{exportButtonLabel()}</button>
      <button type="button" class="rounded border px-3 py-1 text-sm disabled:opacity-50" onclick={cancelExport} disabled={exportJob?.state !== 'running'}>Cancel</button>
    </div>
    {#if exportJob}
      <progress class="w-full" max="100" value={exportJob.percentage}></progress>
      <p class="text-sm" role="status">{exportJob.state} · {exportJob.phase} · {exportJob.message}{exportJob.state === 'running' && exportJob.framesPerSecond > 0 ? ` · ${exportJob.framesPerSecond.toFixed(1)} fps` : ''}{exportJob.state === 'running' && exportJob.etaSeconds !== null ? ` · ETA ${Math.ceil(exportJob.etaSeconds)} s` : ''}</p>
    {/if}
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700" aria-label="Presentation, replay and watermark">
    <h2 class="font-medium">Presentation, replay and watermark</h2>
    <label class="flex items-center gap-2 text-sm">
      <input type="checkbox" bind:checked={presentation.enabled} onchange={savePresentation} disabled={!connected} />
      Enable chart presentation (intro and ending screens; off by default)
    </label>
    <div class="flex flex-wrap items-center gap-4 pl-6 text-sm">
      <label class="flex items-center gap-2">
        <input type="checkbox" bind:checked={presentation.introEnabled} onchange={savePresentation} disabled={!presentation.enabled} />
        Intro
      </label>
      <label class="flex items-center gap-1">
        Intro length (s)
        <input type="number" min="0" max={MAX_STAGE_DURATION_SECONDS} step="0.1" class="w-24 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" value={presentation.intro.durationSeconds} disabled={!presentation.enabled || !presentation.introEnabled} onchange={(event) => setStageSeconds('intro', Number((event.currentTarget as HTMLInputElement).value))} />
      </label>
      <label class="flex items-center gap-2">
        <input type="checkbox" bind:checked={presentation.resultsEnabled} onchange={savePresentation} disabled={!presentation.enabled} />
        Ending (results)
      </label>
      <label class="flex items-center gap-1">
        Ending length (s)
        <input type="number" min="0" max={MAX_STAGE_DURATION_SECONDS} step="0.1" class="w-24 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" value={presentation.results.durationSeconds} disabled={!presentation.enabled || !presentation.resultsEnabled} onchange={(event) => setStageSeconds('results', Number((event.currentTarget as HTMLInputElement).value))} />
      </label>
      <label class="flex items-center gap-2">
        <input type="checkbox" bind:checked={presentation.onlyOnFullChart} onchange={savePresentation} disabled={!presentation.enabled} />
        Only on full-chart exports
      </label>
    </div>
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <label class="flex items-center gap-2">
        <input type="checkbox" checked={replayEnabled} disabled={!connected} onchange={(event) => saveReplay({ enabled: (event.currentTarget as HTMLInputElement).checked })} />
        Replay touch visualization
      </label>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={chooseReplay} disabled={!connected}>Replay file…</button>
      <span>{replayFile?.label ?? 'no replay file'}</span>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={clearReplay} disabled={!replayFile}>Clear replay</button>
    </div>
    <div class="flex flex-wrap items-center gap-3 text-sm" aria-label="Replay overlay style">
      <label class="flex items-center gap-1">
        Opacity (0–1)
        <input type="number" min="0" max="1" step="0.05" value={0.65} class="w-20 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" disabled={!connected} onchange={(event) => saveReplay({ opacity: Number((event.currentTarget as HTMLInputElement).value) })} />
      </label>
      <label class="flex items-center gap-1">
        Radius (px)
        <input type="number" min="0.1" max="1024" step="0.5" value={28} class="w-20 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" disabled={!connected} onchange={(event) => saveReplay({ radius: Number((event.currentTarget as HTMLInputElement).value) })} />
      </label>
      <label class="flex items-center gap-1">
        Thickness (px)
        <input type="number" min="0.1" max="256" step="0.5" value={4} class="w-20 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" disabled={!connected} onchange={(event) => saveReplay({ thickness: Number((event.currentTarget as HTMLInputElement).value) })} />
      </label>
    </div>
    <label class="flex items-center gap-2 text-sm">
      <span>Watermark</span>
      <select value={watermarkMode} disabled={!connected} onchange={(event) => setWatermark((event.currentTarget as HTMLSelectElement).value as 'default' | 'custom_with_default' | 'custom_only' | 'none')}>
        <option value="default">Default Sono-Renderer watermark</option>
        <option value="custom_with_default">Custom watermark alongside the Sono-Renderer watermark</option>
        <option value="custom_only">Custom watermark only (hide the Sono-Renderer watermark)</option>
        <option value="none">No watermark</option>
      </select>
    </label>
    {#if watermarkMode === 'custom_with_default' || watermarkMode === 'custom_only'}
      <label class="flex flex-wrap items-center gap-2 pl-6 text-sm">
        <span>Custom watermark text</span>
        <input type="text" class="min-w-0 flex-1 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" maxlength={DESKTOP_WATERMARK_TEXT_MAX_LENGTH} value={watermarkText} disabled={!connected} onchange={(event) => saveWatermarkText((event.currentTarget as HTMLInputElement).value)} />
      </label>
    {/if}
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700" aria-label="Output and playback settings">
    <h2 class="font-medium">Output and playback</h2>
    <div class="flex flex-wrap items-center gap-3 text-sm">
      <label class="flex items-center gap-1">
        <span>Backend</span>
        <select bind:value={backend} disabled={!connected}>
          <option value="cpu">CPU (deterministic)</option>
          <option value="wgpu">GPU (wgpu)</option>
        </select>
      </label>
      <label class="flex items-center gap-1">
        <span>Width</span>
        <input type="number" min="2" max="8192" step="2" class="w-24 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" bind:value={outputWidth} disabled={!connected} />
      </label>
      <label class="flex items-center gap-1">
        <span>Height</span>
        <input type="number" min="2" max="8192" step="2" class="w-24 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" bind:value={outputHeight} disabled={!connected} />
      </label>
      <label class="flex items-center gap-1">
        <span>HUD</span>
        <select bind:value={hudMode} disabled={!connected}>
          <option value="faithful">Faithful HUD (default)</option>
          <option value="fast">Fast HUD (experimental)</option>
        </select>
      </label>
      <label class="flex items-center gap-1">
        <span>Playback speed</span>
        <select bind:value={playbackSpeed} disabled={!connected}>
          {#each PLAYBACK_SPEED_PRESETS as preset}
            <option value={preset}>{preset}×</option>
          {/each}
        </select>
      </label>
      <label class="flex items-center gap-1">
        <span>Audio speed</span>
        <select bind:value={audioSpeedMode} disabled={!connected}>
          <option value="preserve-pitch">Preserve pitch (default)</option>
          <option value="pitch-shift">Pitch shift</option>
          <option value="mute">Mute</option>
        </select>
      </label>
    </div>
    <p class="text-xs text-slate-600 dark:text-slate-400">Changes apply to the next export; the native side validates each value and reports rejections here.</p>
  </section>

  <section class="flex flex-col gap-2 rounded border border-slate-300 p-3 dark:border-slate-700" aria-label="Saved profiles">
    <h2 class="font-medium">Profiles</h2>
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <label class="flex items-center gap-1">
        Name
        <input type="text" class="w-48 rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" bind:value={profileName} disabled={!connected} />
      </label>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={saveCurrentProfile} disabled={!connected}>Save current settings</button>
    </div>
    <div class="flex flex-wrap items-center gap-2 text-sm">
      <select class="rounded border px-2 py-1 text-slate-900 dark:bg-slate-900 dark:text-slate-100" bind:value={selectedProfileId} disabled={!connected} aria-label="Saved profile">
        <option value="">Select a profile…</option>
        {#each profiles as profile (profile.id)}
          <option value={profile.id}>{profile.name}</option>
        {/each}
      </select>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={applySelectedProfile} disabled={!selectedProfileId}>Apply</button>
      <button type="button" class="rounded border px-3 py-1 disabled:opacity-50" onclick={deleteSelectedProfile} disabled={!selectedProfileId}>Delete</button>
    </div>
  </section>

  <section class="rounded border border-slate-300 p-3 text-sm dark:border-slate-700">
    <h2 class="mb-1 font-medium">Unavailable in this desktop shell</h2>
    <ul class="list-disc pl-5 text-slate-600 dark:text-slate-400">
      {#each UNAVAILABLE_FEATURES as feature}
        <li>{feature}</li>
      {/each}
    </ul>
  </section>
  <BuildInfoFooter surface="desktop" nativeRendererVersion={nativeRendererVersion} />
</section>
