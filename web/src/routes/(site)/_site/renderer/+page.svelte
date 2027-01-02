<script lang="ts">
  import { base } from '$app/paths';
  import { previewImageFileName, rgb24ToRgba, rgbIsBlank } from '$lib/renderer/preview-image';
  import { onMount, untrack } from 'svelte';
  import { COMPILED_LOGIC_FAULT } from '$lib/renderer/compiled-logic';
  import { RendererWorkerClient, type RendererSummary, type RenderedPixels } from '$lib/renderer/client';
  import {
    checkForNseUpdates,
    loadBundledNseAssets,
    loadBundledPresentationAsset,
    resetBundledSkinOverride,
    updateNextSekaiSkin,
    type NseDefaultsVersions,
    type NseUpdateCheckResult
  } from '$lib/renderer/bundled-assets';
  import { WatchEffectPlayer, EffectClipCache, detectPreviewAudioRateRange, trySetPlaybackRate } from '$lib/renderer/audio-effects';
  import { exportManager } from '$lib/renderer/export-manager';
  import { defaultReplayTouchOverlayConfig, type ReplayTouchTrack } from '$lib/renderer/replay-touch';
  import { defaultSettingValue, validateSettingValue } from '$lib/renderer/settings-schema';
  import { defaultChartPresentationConfig, effectiveIntroFrames, effectiveResultsFrames } from '$lib/renderer/chart-presentation';
  import {
    DEFAULT_PLAYBACK_SPEED,
    MAX_PLAYBACK_SPEED,
    MIN_PLAYBACK_SPEED,
    PLAYBACK_SPEED_PRESETS,
    type AudioSpeedMode,
    type ExportSettings,
    type ExportTelemetry,
    type ExportResult
  } from '$lib/renderer/export-types';
  import { estimatePcmBytes, LARGE_PCM_WARNING_BYTES } from '$lib/renderer/offline-audio';
  import ExperimentsPanel from '$lib/components/ExperimentsPanel.svelte';
  import DesktopRenderer from '$lib/components/DesktopRenderer.svelte';
  import BuildInfoFooter from '$lib/components/BuildInfoFooter.svelte';
  import { isDesktopShellScope } from '$lib/renderer/desktop-transport';
  import type { AspectMode } from '$lib/renderer/aspect-mode';
  import { blockingChecks, buildPreflight, buildRenderSummary, canStartRender, type QuickRenderInput } from '$lib/renderer/components/quick-render-preflight';
  import { checkFrameNumber, checkPlaybackSpeed } from '$lib/renderer/components/playback-input-checks';
  import { watermarkMasterEnabled, watermarkModeFromSwitches, watermarkModeSwitches, watermarkModeLabel, type WatermarkModeId, watermarkRuntimeConfigJson, watermarkSwitchesFromSavedPrefs, watermarkFontSizeFromSavedPrefs, WATERMARK_SIZE_REVISION, watermarkRuntimeError, watermarkRuntimeIsDefault, type WatermarkRuntimeSettings } from '$lib/renderer/components/watermark-runtime';
  import { defaultExportContainer, CONTAINER_REVISION, savedExportContainer } from '$lib/renderer/export-defaults';
  import QuickRenderPanel from '$lib/renderer/components/QuickRenderPanel.svelte';
  import RangeField from '$lib/components/RangeField.svelte';
  import LoadingStatus from '$lib/components/LoadingStatus.svelte';
  import MovingWatermarkControls from '$lib/components/MovingWatermarkControls.svelte';
  import { MOVING_IMAGE_MAX_BYTES, movingSettingsFromJson, movingSettingsFromSaved, movingSettingsToSaved, type MovingWatermarkSettings } from '$lib/renderer/components/moving-watermark';
  import { createLoadingTasks } from '$lib/components/loading-tasks';
  import { outputFrameRates, outputPresets, outputSizes } from '$lib/renderer/output-presets';
  import {
    OPTIONAL_RESOURCE_CATEGORIES, RESOURCE_CATEGORIES, RESOURCE_LABELS, RESOURCE_NEXT_SEKAI_DEFAULT, RESOURCE_NONE, readResourceCatalog, resolveResourceSelection,
    resourceFallbackNotices, resourceSelectionKey, resourceSelectionProblems, type EngineResourceDefaults, type ResourceCatalog, type ResourceCategory, type ResourceSelection
  } from '$lib/renderer/resource-archive';
  import { PJSEKAI_BACKGROUND_DEFAULT_VERSION, PJSEKAI_JACKET_ACCEPT, pjsekaiBackgroundAllowed, pjsekaiBackgroundKey, type PjsekaiBackgroundVersion } from '$lib/renderer/pjsekai-background';

  /**
   * What the preview renderer holds right now. An entry is dropped before its load starts and
   * set when it succeeds, so choosing a file reloads only what differs and a failure reloads it.
   */
  type WorkerFiles = { engine?: File; level?: File; resources?: { file: File; choices: string; pjsekai: string }; optionsSaved?: boolean };
  type EngineOption = {
    type?: string;
    name?: string;
    title?: string;
    description?: string;
    category?: string;
    def: number;
    min?: number;
    max?: number;
    step?: number;
    values?: unknown[];
  };

  let canvas = $state<HTMLCanvasElement | undefined>(undefined);
  let previewCanvas = $state<HTMLCanvasElement | undefined>(undefined);
  let previewContainer = $state<HTMLDivElement | undefined>(undefined);
  let audioPlayer = $state<HTMLAudioElement | undefined>(undefined);
  let client: RendererWorkerClient | undefined;
  let previewCanvasTransferred = false;
  let previewCanvasAttached = false;
  let usingDirectPreview = $state(false);
  let previewFpsMode = $state<'display' | '30' | '60' | '120' | 'uncapped'>('display');
  let isFullscreen = $state(false);
  let activeEffectPlayer: WatchEffectPlayer | undefined;
  let activeBgmGain: GainNode | undefined;
  let activeBgmSource: AudioBufferSourceNode | undefined;
  let bgmDecodeCache: { file: File; buffer: AudioBuffer } | null = null;
  let liveClockAnchor: { contextTime: number; chartTime: number; rate: number } | null = null;
  let wallClockAnchor: { perfTime: number; chartTime: number; rate: number } | null = null;
  let liveAudioContext: AudioContext | undefined;
  let engineFile = $state<File | null>(null);
  let bundledEngineFile = $state<File | null>(null);
  let bundledSkinFile = $state<File | null>(null);
  let bundledDefaultsFile = $state<File | null>(null);
  let bundledEngineVersion = $state('');
  let bundledSkinVersion = $state<number | null>(null);
  let bundledDefaultsVersions = $state<NseDefaultsVersions | null>(null);
  let bundledSkinSource = $state<'bundled' | 'updated-cache'>('bundled');
  let updateChecking = $state(false);
  let skinUpdating = $state(false);
  let updateStatus = $state('');
  let updateCheck = $state<NseUpdateCheckResult | null>(null);
  let bundledPresentationFile = $state<File | null>(null);
  let bundledPresentationPromise: Promise<File> | null = null;
  let engineSelectionGeneration = 0;
  let levelFile = $state<File | null>(null);
  let resourcesFile = $state<File | null>(null);
  // Custom archive: item lists read from the archive directory, and one choice per category.
  let resourceCatalog = $state<ResourceCatalog | null>(null);
  /** Engine metadata defaults the current selection was resolved against (for the fallback notices). */
  let resourceEngineDefaults = $state<EngineResourceDefaults>({});
  let resourceCatalogError = $state('');
  let resourceSelection = $state<ResourceSelection>({ skins: null, backgrounds: null, effects: null, particles: null });
  /** Notices for every automatic resource fallback in the current selection; empty when the user chose everything. */
  // Notices are hidden only for the normal case: the bundled engine with no custom archive (its defaults are not a fallback).
  const resourceNotices = $derived(resourceCatalog && (resourcesFile || engineFile !== bundledEngineFile) ? resourceFallbackNotices(resourceCatalog, resourceEngineDefaults, resourceSelection) : []);
  let resourceCatalogGeneration = 0;
  let presentationFile = $state<File | null>(null);
  let mvFile = $state<File | null>(null);
  let mvUrl = $state('');
  let mvEnabled = $state(false);
  let mvBrightness = $state(100);
  let mvFollowRuntimeBackground = $state(false);
  /** Opt-in generated background: off by default, and only with the Next SEKAI default background. */
  let pjsekaiSupported = $state(false);
  let pjsekaiBackgroundEnabled = $state(false);
  // Look of the generated background: v3 (new UI, default) or v1 (old UI). Persisted; changing it reloads the preview.
  let pjsekaiBackgroundVersion = $state<PjsekaiBackgroundVersion>(PJSEKAI_BACKGROUND_DEFAULT_VERSION);
  let pjsekaiJacketFile = $state<File | null>(null);
  /** Settings that differ from their defaults, listed near Export so an accidental change is visible before rendering. */
  const changedFromDefault = $derived.by(() => {
    const items: string[] = [];
    if (Number(mvBrightness) !== 100) items.push(`MV brightness ${mvBrightness}%`);
    if (Number(watermarkFontSize) !== defaultSettingValue<number>('watermarkFontSize')) items.push(`attribution font size ${watermarkFontSize}`);
    if (Number(watermarkOpacity) !== defaultSettingValue<number>('watermarkOpacity')) items.push(`attribution opacity ${Math.round(Number(watermarkOpacity) * 100)}%`);
    if (Number(bgmVolume) !== defaultSettingValue<number>('bgmVolume')) items.push(`background music volume ${Math.round(Number(bgmVolume) * 100)}%`);
    if (Number(sfxVolume) !== defaultSettingValue<number>('sfxVolume')) items.push(`Watch SFX volume ${Math.round(Number(sfxVolume) * 100)}%`);
    engineOptions.forEach((option, index) => {
      if (option.type !== 'slider' || optionValues[index] === undefined) return;
      if (Number(optionValues[index]) !== Number(option.def)) items.push(`${localizeOptionText(option.title ?? option.name ?? 'option')} ${optionValues[index]}`);
    });
    return items;
  });
  const activePjsekaiJacket = $derived(pjsekaiSupported && pjsekaiBackgroundEnabled && pjsekaiBackgroundAllowed(resourceSelection.backgrounds) ? pjsekaiJacketFile : null);
  let configuredMvFile: File | null = null;
  let configuredMvUrl = '';
  let configuredMv = false;
  let configuredMvOptions = '';
  let loadedPresentation: File | null = null;
  let hudEnabled = $state(defaultSettingValue<boolean>('hudEnabled'));
  let hudRenderMode = $state<'faithful' | 'fast'>('faithful');
  let aspectMode = $state<AspectMode>(defaultSettingValue<AspectMode>('aspectMode'));
  let experimentalHalfResolutionBlur = $state(defaultSettingValue<boolean>('experimentalHalfResolutionBlur'));
  let replayTouchEnabled = $state(defaultSettingValue<boolean>('replayTouchEnabled'));
  let replayTouchFile = $state<File | null>(null);
  // Decoded track is large and immutable: keep it out of deep reactive proxies.
  let replayTouchTrack = $state.raw<ReplayTouchTrack | null>(null);
  let replayTouchFileError = $state('');
  let replayTouchLoadToken = 0;
  let replayTouchAppliedKey = '';
  const replayTouchOverlayActive = $derived(replayTouchEnabled && replayTouchFile !== null);
  async function chooseReplayTouchFile(file: File | null): Promise<void> {
    const token = ++replayTouchLoadToken;
    replayTouchFile = file;
    replayTouchTrack = null;
    replayTouchFileError = '';
    if (!file) return;
    const endReplay = loading.begin('replay', 'Reading replay file…');
    try {
      if (!client) throw new Error('The renderer is still starting. Choose the replay file again in a moment.');
      const track = await client.loadReplayTouchFile(file);
      if (token !== replayTouchLoadToken) return;
      if (track.touches.length === 0) throw new Error('the file contains no touch data, so no touch rings can be drawn');
      replayTouchTrack = track;
    } catch (cause) {
      if (token !== replayTouchLoadToken) return;
      replayTouchFile = null;
      replayTouchFileError = `Replay file rejected: ${cause instanceof Error ? cause.message : String(cause)}`;
    } finally {
      endReplay();
    }
  }
  // Keeps the preview overlay in step with the experiment toggle and decoded track; a cleared file detaches the track.
  $effect(() => {
    const enabled = replayTouchEnabled;
    const track = replayTouchTrack;
    const key = `${enabled}:${track ? 'track' : 'none'}`;
    if (key === replayTouchAppliedKey) return;
    replayTouchAppliedKey = key;
    untrack(() => {
      if (!client) return;
      client.setReplayTouchConfig({ ...defaultReplayTouchOverlayConfig(), enabled });
      client.setReplayTouchTrack(enabled && track ? track : null);
      if (engineFile && levelFile && effectiveResourcesFile() && !busy && !playing) void renderFrame();
    });
  });
  function resetExperimentDefaults(): void {
    aspectMode = defaultSettingValue<AspectMode>('aspectMode');
    experimentalHalfResolutionBlur = defaultSettingValue<boolean>('experimentalHalfResolutionBlur');
    hudRenderMode = defaultSettingValue<boolean>('fastHud') ? 'fast' : 'faithful';
    replayTouchEnabled = defaultSettingValue<boolean>('replayTouchEnabled');
    persistRenderSettings();
  }
  let watermarkEnabled = $state(defaultSettingValue<boolean>('watermarkEnabled'));
  let watermarkMovingEnabled = $state(defaultSettingValue<boolean>('watermarkMovingEnabled'));
  // Moving watermark controls (text, image, movement, timing, layer). The image bytes are kept in memory only.
  let movingSettings = $state<MovingWatermarkSettings>(movingSettingsFromSaved(undefined));
  let watermarkNotice = $state('');
  let watermarkFontSize = $state(defaultSettingValue<number>('watermarkFontSize'));
  let watermarkOpacity = $state(defaultSettingValue<number>('watermarkOpacity'));
  // null until the worker reports whether this renderer bundle exports the watermark config setter.
  let watermarkRuntimeSupported = $state<boolean | null>(null);
  // `watermarkEnabled` is the attribution switch; the renderer's master switch is on whenever either layer is.
  const watermarkMasterOn = $derived(watermarkMasterEnabled(watermarkEnabled, watermarkMovingEnabled));
  const watermarkSettings = $derived<WatermarkRuntimeSettings>({
    enabled: watermarkMasterOn,
    attributionEnabled: watermarkEnabled,
    attributionFontSize: Number(watermarkFontSize),
    attributionOpacity: Number(watermarkOpacity),
    movingEnabled: watermarkMovingEnabled,
    movingText: movingSettings.text,
    moving: movingSettings
  });
  const watermarkControlsError = $derived(watermarkRuntimeError(watermarkSettings));
  let mediaRecorderSupported = $state(true);
  let advancedOpen = $state(false);
  let exportAdvancedOpen = $state(false);
  let resetConfirmOpen = $state(false);
  let animateScore = $state(true);
  let presentationDuration = $state(180);
  let backendMode = $state<'auto' | 'cpu' | 'webgpu'>(defaultSettingValue<'auto' | 'cpu' | 'webgpu'>('backend'));
  let backendDiagnostic = $state('');
  let presentationState = $state<RenderedPixels['presentationState']>(null);
  let frameTimings = $state<RenderedPixels['timings']>();
  let audioFile = $state<File | null>(null);
  let audioUrl = $state<string | null>(null);
  let status = $state('Choose a Level to begin.');
  let error = $state('');
  let warning = $state('');
  let engineLoadError = $state('');
  let busy = $state(false);
  /** True once a frame (gameplay, stage or direct WebGPU) has been shown for the loaded files. */
  let previewFrameShown = $state(false);
  let imageSaving = $state(false);
  // Slow actions report here; each control shows the entry under its own key (see LoadingStatus).
  const loading = createLoadingTasks();
  const chipClass = 'min-h-10 rounded-lg border border-slate-400 px-3 py-1 text-xs font-semibold disabled:opacity-50 aria-pressed:border-cyan-900 aria-pressed:bg-cyan-900 aria-pressed:text-white dark:border-slate-600';
  /** Work with no control of its own on screen; shown in the status line under the preview. */
  const statusAreaKeys = ['init', 'bundled', 'presentation'];
  let endExportStart: (() => void) | null = null;
  /** The renderer worker, for use inside loading tasks where TypeScript cannot narrow `client`. */
  function worker(): RendererWorkerClient {
    if (!client) throw new Error('Renderer worker is not ready.');
    return client;
  }
  let playing = $state(false);
  let exporting = $state(false);
  let exportSeconds = $state(10);
  let exportMode = $state<'offline' | 'recording'>('offline');
  let exportStart = $state(0);
  let exportEnd = $state(10);
  let exportBitrate = $state(6000000);
  let exportContainer = $state<'webm' | 'mp4'>('webm');
  let exportCodec = $state<'vp9' | 'vp8' | 'avc'>('vp9');
  // False while the container follows this browser's default.
  let exportContainerChosen = false;
  let exportPipeline = $state<ExportSettings['pipeline']>('direct');
  let ffmpegInputLimitMiB = $state(128);
  let exportAudio = $state(true);
  let exportAudioBitrate = $state(128000);
  let exportHardware = $state<ExportSettings['hardwareAcceleration']>(defaultSettingValue<ExportSettings['hardwareAcceleration']>('exportHardware'));
  let exportCrf = $state(defaultSettingValue<number>('videoCrf'));
  let entireChart = $state(false);
  let leadIn = $state(0);
  let endingTail = $state(2);
  let exportTelemetry = $state<ExportTelemetry>();
  let exportOptionsOpen = $state(false);
  let chartSectionOpen = $state(true);
  let engineDetailsOpen = $state(false);
  let engineSettingsOpen = $state(true);
  let resourcesDetailsOpen = $state(false);
  let mvDetailsOpen = $state(false);
  let previewSectionOpen = $state(true);
  let perfSectionOpen = $state(false);
  let moreLookOpen = $state(false);
  let optInDirectPreview = $state(true);
  let optInRenderPrefetch = $state(true);
  let optInCompiledFastPath = $state(true);
  let optInCompiledLogic = $state(false);
  let compiledCallbacks = $state(0);
  // Compilation finishes in the background, so its state is read while the option is on.
  $effect(() => {
    compiledCallbacks = 0;
    if (!optInCompiledLogic) return;
    const timer = setInterval(() => {
      void client?.compiledLogicCallbacks().then((count) => { compiledCallbacks = count; }).catch(() => {});
    }, 1000);
    return () => clearInterval(timer);
  });
  let lastExport = $state<ExportResult>();
  let streamToFile = $state(false);
  let savePickerSupported = $state(false);
  let webCodecsSupported = $state(true);
  let audioDurationSeconds = $state<number | null>(null);
  let frameGeneration = 0;
  let frameIndex = $state(0);
  // Preview player: where the scrubber is being dragged to, and volume for the preview only (not the export).
  let scrubFrame = $state<number | null>(null);
  let scrubPending: number | null = null;
  let scrubDraining = false;
  let scrubHeld = false;
  let scrubResume = $state(false);
  let previewVolume = $state(1);
  let previewMuted = $state(false);
  let previewMaster: GainNode | undefined;
  let controlsActive = $state(false);
  let controlsTimer: number | undefined;
  let customSize = $state(false);
  let customRate = $state(false);
  let fps = $state(defaultSettingValue<number>('fps'));
  let playbackSpeed = $state(DEFAULT_PLAYBACK_SPEED);
  let audioSpeedMode = $state<AudioSpeedMode>('preserve-pitch');
  const previewAudioRateRange = detectPreviewAudioRateRange();
  const isFirefox = typeof navigator !== 'undefined' && /firefox/i.test(navigator.userAgent);
  const previewAudioMuted = $derived.by(() => {
    const rate = currentPlaybackRate();
    return rate < previewAudioRateRange.min || rate > previewAudioRateRange.max;
  });
  const speedEstimate = $derived.by(() => {
    const safeFps = Math.max(1, Math.min(240, Math.trunc(Number(fps) || 60)));
    const speed = currentPlaybackRate();
    const startSec = entireChart ? 0 : Math.max(0, Number(exportStart) || 0);
    const endSec = entireChart
      ? (audioDurationSeconds && Number.isFinite(audioDurationSeconds) && audioDurationSeconds > 0
        ? audioDurationSeconds
        : Math.max(startSec + 1, Number(presentationDuration) || 10))
      : Math.max(startSec + 0.001, Number(exportEnd) || startSec + 10);
    const chartDuration = Math.max(0, endSec - startSec);
    const frames = speed === 1
      ? Math.max(1, Math.ceil(endSec * safeFps - 1e-8) - Math.ceil(startSec * safeFps - 1e-8))
      : Math.max(1, Math.ceil((chartDuration * safeFps) / speed - 1e-10));
    const outputDuration = frames / safeFps;
    const deltaWatch = speed / safeFps;
    const pcmBytes = estimatePcmBytes(outputDuration);
    return { frames, outputDuration, deltaWatch, pcmBytes, largePcm: audioSpeedMode !== 'mute' && pcmBytes > LARGE_PCM_WARNING_BYTES };
  });
  let bgmVolume = $state(defaultSettingValue<number>('bgmVolume'));
  let sfxVolume = $state(defaultSettingValue<number>('sfxVolume'));
  let width = $state(defaultSettingValue<number>('width'));
  let height = $state(defaultSettingValue<number>('height'));
  const sizeChoice = $derived(customSize ? 'custom' : (outputSizes.find((size) => size.width === width && size.height === height)?.name ?? 'custom'));
  const showControls = $derived(!playing || controlsActive);
  const rateChoice = $derived(!customRate && outputFrameRates.some((rate) => rate === fps) ? String(fps) : 'custom');
  let bgmOffset = $state(0);
  let engineOptions = $state<EngineOption[]>([]);
  let optionValues = $state<number[]>([]);
  // Index of the engine's Note Speed option (shown in section 3), or -1.
  const noteSpeedIndex = $derived(engineOptions.findIndex(isNoteSpeedOption));
  let engineOptionsLoading = $state(false);
  let configuredEngineFile = $state<File | null>(null);
  const playerReady = $derived(!engineOptionsLoading && Boolean(engineFile && levelFile && (resourcesFile ?? bundledDefaultsFile)));
  let resourcesInput = $state<HTMLInputElement | null>(null);
  let presentationInput = $state<HTMLInputElement | null>(null);
  let summary = $state<RendererSummary | null>(null);
  let held: WorkerFiles = {};
  /** Every engine load goes through here: a new engine drops everything that was built for the old one. */
  async function holdEngine(file: File): Promise<void> {
    if (held.engine === file) return;
    held = {};
    await worker().loadEngine(file);
    held.engine = file;
  }
  let playbackRun = 0;
  let restartPlayback = false;
  let cancelExport = false;

  const PREFS_KEY = 'sono-renderer-browser-prefs-v1';

  // Quick Render preflight and summary: one source of truth for the Export button and the readiness panel.
  const quickRenderInput = $derived<QuickRenderInput>({
    levelName: levelFile?.name ?? null,
    engineName: engineFile?.name ?? null,
    usingBundledEngine: Boolean(engineFile && engineFile === bundledEngineFile),
    engineLoading: engineOptionsLoading,
    engineLoadError,
    resourcesAvailable: Boolean(effectiveResourcesFile()),
    usingBundledResources: !resourcesFile && Boolean(engineFile && engineFile === bundledEngineFile && bundledDefaultsFile),
    resourceChoiceProblems: resourceChoiceProblems(),
    resourceFallbackNotes: resourceNotices,
    width: Number(width),
    height: Number(height),
    fps: Number(fps),
    entireChart,
    start: Number(exportStart),
    end: Number(exportEnd),
    entireChartSeconds: exportMode === 'recording' ? Number(exportSeconds) : (audioDurationSeconds ?? 0),
    exportMode,
    webCodecsSupported,
    mediaRecorderSupported,
    recordingSeconds: Number(exportSeconds),
    container: exportContainer,
    pipeline: exportPipeline,
    streamToFile,
    savePickerSupported,
    mvEnabled,
    mvSourceSelected: Boolean(mvFile || mvUrl.trim()),
    replayTouchEnabled,
    replayTouchFileSelected: replayTouchFile !== null,
    replayTouchReady: replayTouchTrack !== null,
    replayTouchError: replayTouchFileError,
    watermarkError: watermarkControlsError,
    audioFileName: audioFile?.name ?? null,
    audioSpeedMode,
    playbackSpeed: currentPlaybackRate(),
    watermarkEnabled: watermarkMasterOn,
    watermarkAttributionEnabled: watermarkEnabled,
    watermarkMovingEnabled,
    backendMode,
    busy,
    exporting,
    exportHardware
  });
  const preflight = $derived(buildPreflight(quickRenderInput));
  const renderReady = $derived(canStartRender(preflight));
  const renderSummary = $derived(buildRenderSummary(quickRenderInput));

  // Optional intro and results stages (off by default). The same config feeds preview and export.
  let stageIntroOn = $state(false);
  let stageResultsOn = $state(false);
  let stageIntroSeconds = $state(2);
  let stageResultsSeconds = $state(3);
  const stageConfig = $derived.by(() => {
    const base = defaultChartPresentationConfig();
    return {
      ...base,
      enabled: stageIntroOn || stageResultsOn,
      introEnabled: stageIntroOn,
      resultsEnabled: stageResultsOn,
      onlyOnFullChart: false,
      intro: { ...base.intro, durationSeconds: Math.max(0, Number(stageIntroSeconds) || 0) },
      results: { ...base.results, durationSeconds: Math.max(0, Number(stageResultsSeconds) || 0) }
    };
  });
  const stageSettingsJson = $derived(stageIntroOn || stageResultsOn ? JSON.stringify(stageConfig) : undefined);
  const stageFps = $derived(Math.max(1, Math.trunc(Number(fps) || 60)));
  const stageIntroFrames = $derived(stageIntroOn ? effectiveIntroFrames(stageConfig, stageFps, false) : 0);
  const stageResultsFrames = $derived(stageResultsOn ? effectiveResultsFrames(stageConfig, stageFps, false) : 0);
  const stagesActive = $derived(stageIntroFrames + stageResultsFrames > 0);

  const chartFrameCount = $derived.by(() => {
    const safeFps = Math.max(1, Math.trunc(Number(fps) || 60));
    const knownSeconds =
      audioDurationSeconds && Number.isFinite(audioDurationSeconds) && audioDurationSeconds > 0
        ? audioDurationSeconds
        : !entireChart && Number.isFinite(Number(exportEnd)) && Number(exportEnd) > 0
          ? Number(exportEnd)
          : Number.isFinite(Number(presentationDuration)) && Number(presentationDuration) > 0
            ? Number(presentationDuration)
            : 180;
    return Math.min(1_000_000, Math.max(safeFps, Math.ceil(knownSeconds * safeFps)));
  });
  // Timeline length: intro stage, then chart frames, then results stage (stages add nothing when off).
  const seekMax = $derived(Math.min(1_000_000, Math.max(chartFrameCount + stageIntroFrames + stageResultsFrames, validFrame(frameIndex))));

  function deriveDownloadFilename(ext: string): string {
    const raw = levelFile?.name ?? '';
    const stripped = raw
      .replace(/\.(leveldata\.json|json\.gz|json|gz|zip|nsld)$/i, '')
      .replace(/[<>:"/\\|?*\u0000-\u001f]+/g, '_')
      .replace(/\s+/g, ' ')
      .trim()
      .replace(/^\.+|\.+$/g, '');
    const stem = stripped || 'sono-renderer-offline';
    return `${stem}.${ext}`;
  }

  async function applyDefaultContainer() {
    const container = await defaultExportContainer();
    if (exportContainerChosen || exporting) return;
    exportContainer = container;
    exportCodec = container === 'mp4' ? 'avc' : 'vp9';
  }

  function persistRenderSettings() {
    try {
      localStorage.setItem(
        PREFS_KEY,
        JSON.stringify({
          width: Number(width),
          height: Number(height),
          fps: Number(fps),
          backendMode,
          hudEnabled,
          hudRenderMode,
          watermarkEnabled,
          watermarkAttributionEnabled: watermarkEnabled,
          watermarkMovingEnabled,
          watermarkText: movingSettings.text,
          watermarkMoving: movingSettingsToSaved(movingSettings),
          watermarkFontSize: Number(watermarkFontSize),
          watermarkSizeRevision: WATERMARK_SIZE_REVISION,
          watermarkOpacity: Number(watermarkOpacity),
          pjsekaiBackgroundVersion,
          animateScore,
          exportContainer,
          exportContainerChosen,
          exportContainerRevision: CONTAINER_REVISION,
          exportCodec,
          exportBitrate: Number(exportBitrate),
          exportAudio,
          exportAudioBitrate: Number(exportAudioBitrate),
          exportHardware,
          exportPipeline,
          exportCrf: Number(exportCrf),
          entireChart,
          bgmVolume: Number(bgmVolume),
          sfxVolume: Number(sfxVolume),
          playbackSpeed: Number(playbackSpeed),
          audioSpeedMode,
          previewFpsMode,
          optInDirectPreview,
          optInRenderPrefetch,
          optInCompiledFastPath,
          optInCompiledLogic
        })
      );
    } catch { /* Storage can be disabled; the current page setting still works. */ }
  }

  // Native Wry shell (window.ipc present): render the desktop component instead and never construct the browser worker.
  let desktopShell = $state(false);

  onMount(() => {
    if (isDesktopShellScope(window)) {
      desktopShell = true;
      return;
    }
    savePickerSupported = typeof (window as unknown as { showSaveFilePicker?: unknown }).showSaveFilePicker === 'function';
    webCodecsSupported = typeof VideoEncoder !== 'undefined';
    if (!webCodecsSupported) {
      exportMode = 'recording';
    }
    try {
      const saved = localStorage.getItem('sono-renderer-browser-mv-v1');
      if (saved) {
        const value = JSON.parse(saved) as { enabled?: unknown; brightness?: unknown; followRuntimeBackground?: unknown; ffmpegInputLimitMiB?: unknown };
        if (typeof value.enabled === 'boolean') mvEnabled = value.enabled;
        if (typeof value.brightness === 'number' && Number.isFinite(value.brightness)) mvBrightness = Math.max(0, Math.min(200, value.brightness));
        if (typeof value.followRuntimeBackground === 'boolean') mvFollowRuntimeBackground = value.followRuntimeBackground;
        if (typeof value.ffmpegInputLimitMiB === 'number' && Number.isInteger(value.ffmpegInputLimitMiB)) ffmpegInputLimitMiB = Math.max(1, Math.min(1024, value.ffmpegInputLimitMiB));
      }
    } catch { /* An invalid preference does not prevent the renderer from opening. */ }
    try {
      const savedPrefs = localStorage.getItem(PREFS_KEY);
      if (savedPrefs) {
        const p = JSON.parse(savedPrefs) as Record<string, unknown>;
        if (validateSettingValue('width', p.width) === null) width = p.width as number;
        if (validateSettingValue('height', p.height) === null) height = p.height as number;
        if (validateSettingValue('fps', p.fps) === null) fps = p.fps as number;
        if (validateSettingValue('backend', p.backendMode) === null) backendMode = p.backendMode as typeof backendMode;
        if (typeof p.hudEnabled === 'boolean') hudEnabled = p.hudEnabled;
        if (p.hudRenderMode === 'faithful' || p.hudRenderMode === 'fast') hudRenderMode = p.hudRenderMode;
        const watermarkSwitches = watermarkSwitchesFromSavedPrefs(p, { attributionEnabled: watermarkEnabled, movingEnabled: watermarkMovingEnabled });
        watermarkEnabled = watermarkSwitches.attributionEnabled;
        watermarkMovingEnabled = watermarkSwitches.movingEnabled;
        if (p.watermarkMoving !== undefined) movingSettings = movingSettingsFromSaved(p.watermarkMoving);
        else if (validateSettingValue('watermarkText', p.watermarkText) === null) movingSettings = { ...movingSettings, text: p.watermarkText as string };
        const savedFontSize = watermarkFontSizeFromSavedPrefs(p);
        if (validateSettingValue('watermarkFontSize', savedFontSize) === null) watermarkFontSize = savedFontSize as number;
        if (validateSettingValue('watermarkOpacity', p.watermarkOpacity) === null) watermarkOpacity = p.watermarkOpacity as number;
        if (p.pjsekaiBackgroundVersion === 'v1' || p.pjsekaiBackgroundVersion === 'v3') pjsekaiBackgroundVersion = p.pjsekaiBackgroundVersion;
        if (typeof p.animateScore === 'boolean') animateScore = p.animateScore;
        const savedContainer = savedExportContainer(p);
        if (savedContainer) {
          exportContainer = savedContainer;
          exportContainerChosen = true;
          if (p.exportCodec === 'vp9' || p.exportCodec === 'vp8' || p.exportCodec === 'avc') exportCodec = p.exportCodec;
        }
        if (typeof p.exportBitrate === 'number' && Number.isFinite(p.exportBitrate) && p.exportBitrate >= 100000) exportBitrate = p.exportBitrate;
        if (typeof p.exportAudio === 'boolean') exportAudio = p.exportAudio;
        if (typeof p.exportAudioBitrate === 'number' && Number.isFinite(p.exportAudioBitrate)) exportAudioBitrate = p.exportAudioBitrate;
        if (validateSettingValue('exportHardware', p.exportHardware) === null) exportHardware = p.exportHardware as typeof exportHardware;
        if (p.exportPipeline === 'direct' || p.exportPipeline === 'ffmpeg-remux' || p.exportPipeline === 'ffmpeg-audio' || p.exportPipeline === 'ffmpeg-software') exportPipeline = p.exportPipeline;
        if (validateSettingValue('videoCrf', p.exportCrf) === null) exportCrf = p.exportCrf as number;
        if (typeof p.entireChart === 'boolean') entireChart = p.entireChart;
        if (typeof p.bgmVolume === 'number' && Number.isFinite(p.bgmVolume)) bgmVolume = Math.max(0, Math.min(1, p.bgmVolume));
        if (typeof p.sfxVolume === 'number' && Number.isFinite(p.sfxVolume)) sfxVolume = Math.max(0, Math.min(1, p.sfxVolume));
        if (typeof p.playbackSpeed === 'number' && Number.isFinite(p.playbackSpeed) && p.playbackSpeed >= MIN_PLAYBACK_SPEED && p.playbackSpeed <= MAX_PLAYBACK_SPEED) playbackSpeed = p.playbackSpeed;
        if (p.audioSpeedMode === 'preserve-pitch' || p.audioSpeedMode === 'pitch-shift' || p.audioSpeedMode === 'mute') audioSpeedMode = p.audioSpeedMode;
        if (p.previewFpsMode === 'display' || p.previewFpsMode === '30' || p.previewFpsMode === '60' || p.previewFpsMode === '120' || p.previewFpsMode === 'uncapped') previewFpsMode = p.previewFpsMode;
        if (typeof p.optInDirectPreview === 'boolean') optInDirectPreview = p.optInDirectPreview;
        if (typeof p.optInRenderPrefetch === 'boolean') optInRenderPrefetch = p.optInRenderPrefetch;
        if (typeof p.optInCompiledFastPath === 'boolean') optInCompiledFastPath = p.optInCompiledFastPath;
        if (typeof p.optInCompiledLogic === 'boolean') optInCompiledLogic = p.optInCompiledLogic;
      }
    } catch { /* An invalid preference does not prevent the renderer from opening. */ }
    void applyDefaultContainer();
    mediaRecorderSupported = typeof MediaRecorder !== 'undefined' && typeof HTMLCanvasElement !== 'undefined' && typeof HTMLCanvasElement.prototype.captureStream === 'function';
    client = new RendererWorkerClient(base);
    if (optInCompiledLogic) void client.setCompiledLogic(true).catch(() => {});
    void client.watermarkConfigSupported().then((supported) => { watermarkRuntimeSupported = supported; }, () => { watermarkRuntimeSupported = false; });
    void client.pjsekaiBackgroundSupported().then((supported) => { pjsekaiSupported = supported; }, () => { pjsekaiSupported = false; });
    void loading.run('init', 'Starting renderer…', () => client?.ready).catch(() => {});
    void loadBundledNse(engineSelectionGeneration);
    client.onProgress = showReplayProgress;
    client.ready
      .then(() => { if (!exportManager.state.running && !exportManager.state.result && !bundledEngineFile) status = 'Ready. Files stay in your browser.'; })
      .catch((reason: unknown) => {
        error = messageOf(reason);
        status = 'Renderer initialization failed.';
      });
    const unsubscribe = exportManager.subscribe((job) => {
      const hasNewResult = Boolean(job.result && !lastExport);
      lastExport = job.result;
      const wasExporting = exporting;
      exporting = job.running;
      if ((job.running && !wasExporting) || hasNewResult) exportOptionsOpen = true;
      if (job.running && endExportStart) { endExportStart(); endExportStart = null; }
      if (job.running) { busy = true; exportTelemetry = job.telemetry; if (job.telemetry) status = `${job.telemetry.phase}: workflow step ${job.telemetry.workflowStep}/${job.telemetry.workflowSteps}; rendered ${job.telemetry.frames}/${job.telemetry.totalFrames} frames`; }
      else if (wasExporting) { busy = false; if (job.error) error = job.error; }
      if (job.result) { exportTelemetry = job.result.telemetry; status = `Saved offline ${job.result.extension === 'webm' ? 'WebM' : 'MP4'}: ${job.result.frames} frames, ${job.result.duration.toFixed(3)} seconds.`; }
    });
    const suspended = () => { if (document.hidden) { pausePreview(); if (exportMode === 'recording') cancelExport = true; } };
    const onFullscreenChange = () => { isFullscreen = Boolean(document.fullscreenElement && document.fullscreenElement === previewContainer); };
    document.addEventListener('visibilitychange', suspended);
    document.addEventListener('fullscreenchange', onFullscreenChange);
    return () => {
      document.removeEventListener('visibilitychange', suspended);
      document.removeEventListener('fullscreenchange', onFullscreenChange);
      unsubscribe();
      pausePreview();
      client?.dispose();
      if (audioUrl) URL.revokeObjectURL(audioUrl);
    };
  });

  function chooseFile(event: Event, kind: 'engine' | 'level' | 'resources') {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    if (kind === 'engine') {
      engineSelectionGeneration += 1;
      engineFile = file;
      engineOptions = [];
      optionValues = [];
      configuredEngineFile = null;
      engineOptionsLoading = false;
      engineLoadError = '';
      if (file) void loadSelectedEngineOptions(file, engineSelectionGeneration);
    }
    if (kind === 'level') levelFile = file;
    if (kind === 'resources') {
      resourcesFile = file;
      void readArchiveChoices();
    }
    previewFrameShown = false;
    error = '';
    warning = '';
    summary = null;
  }

  function effectivePresentationFile(): File | null {
    if (presentationFile) return presentationFile;
    return engineFile && engineFile === bundledEngineFile ? bundledPresentationFile : null;
  }

  /** The archive whose items the choices use: the custom archive, else the bundled Next SEKAI defaults for any engine. */
  function effectiveResourcesFile(): File | null {
    return resourcesFile ?? bundledDefaultsFile;
  }

  /** Bundled Next SEKAI defaults and engine, for categories chosen as "Next SEKAI default". Undefined when not loaded. */
  function bundledNextSekai(): { defaults: File; engine: File } | undefined {
    return bundledDefaultsFile && bundledEngineFile ? { defaults: bundledDefaultsFile, engine: bundledEngineFile } : undefined;
  }

  /**
   * A renderer that faulted in compiled chart logic cannot be used again. Start a fresh one with
   * the setting off; the selected files load into it on the next frame.
   */
  async function replaceFaultedRenderer() {
    optInCompiledLogic = false;
    persistRenderSettings();
    client?.dispose();
    client = new RendererWorkerClient(base);
    client.onProgress = showReplayProgress;
    held = {};
    loadedPresentation = null;
    configuredMv = false;
    configuredMvFile = null;
    configuredMvUrl = '';
    configuredMvOptions = '';
    effectClips = new EffectClipCache();
    await client.ready;
    if (bundledSkinFile) await client.loadNextSekaiSkin(bundledSkinFile);
    warning = 'Compiled chart logic stopped the renderer, so it was turned off and the renderer restarted.';
  }

  function showReplayProgress({ frameIndex, target }: { frameIndex: number; target: number }) {
    status = `Replaying Watch: frame ${frameIndex} of ${target}…`;
  }

  async function loadBundledNse(selectionGeneration: number) {
    try {
      const renderer = worker();
      const assets = await loading.run('bundled', 'Loading bundled Next SEKAI…', async () => {
        const loaded = await loadBundledNseAssets(base);
        await renderer.loadNextSekaiSkin(loaded.skinFile);
        held.resources = undefined;
        return loaded;
      });
      bundledSkinFile = assets.skinFile;
      bundledDefaultsFile = assets.defaultsFile;
      bundledEngineFile = assets.engineFile;
      bundledEngineVersion = assets.engineVersion;
      bundledSkinVersion = assets.skinVersion;
      bundledDefaultsVersions = assets.defaultsVersions;
      bundledSkinSource = assets.skinSource;
      void readArchiveChoices();
      if (selectionGeneration === engineSelectionGeneration && !engineFile) {
        engineFile = assets.engineFile;
        await loadSelectedEngineOptions(assets.engineFile, selectionGeneration);
        if (selectionGeneration !== engineSelectionGeneration || engineFile !== assets.engineFile) return;
        error = '';
        const sourceLabel = assets.skinSource === 'updated-cache' ? 'cached update' : 'bundled';
        const defaultsLabel = assets.defaultsFile ? ', SFX/particles/background' : '';
        status = `Verified bundled Next SEKAI Engine ${assets.engineVersion}, NxSk item v${assets.skinVersion} (${sourceLabel})${defaultsLabel}.`;
      }
    } catch (reason) {
      if (selectionGeneration === engineSelectionGeneration && !engineFile) {
        const message = `The bundled Next SEKAI engine and skin could not be loaded or verified (${messageOf(reason)}). Choose an external engine ZIP to continue.`;
        engineLoadError = message;
        error = message;
      }
    }
  }

  async function loadSelectedEngineOptions(file: File, selectionGeneration: number) {
    if (!client) {
      engineOptionsLoading = false;
      return;
    }
    engineOptionsLoading = true;
    engineLoadError = '';
    try {
      await client.ready;
      if (selectionGeneration !== engineSelectionGeneration) return;
      await inTurn(() => loading.run('engine', 'Loading engine…', () => holdEngine(file)));
      const options = parseEngineOptions(await client.engineConfiguration());
      if (selectionGeneration !== engineSelectionGeneration || engineFile !== file) return;
      engineOptions = options;
      optionValues = options.map((option) => option.def);
      configuredEngineFile = file;
      await refreshResourceSelection();
      await saveOptionValues();
      if (held.engine === file) held.optionsSaved = true;
    } catch (reason) {
      if (selectionGeneration === engineSelectionGeneration && engineFile === file) {
        engineOptions = [];
        configuredEngineFile = null;
        const message = `Could not load engine settings (${messageOf(reason)}).`;
        engineLoadError = message;
        error = message;
      }
    } finally {
      if (selectionGeneration === engineSelectionGeneration) engineOptionsLoading = false;
      // The engine's default names change the resolved choices, so re-resolve them for the loaded engine.
      if (resourceCatalog && selectionGeneration === engineSelectionGeneration) void refreshResourceSelection();
    }
  }

  async function handleCheckForUpdates() {
    if (updateChecking || skinUpdating) return;
    updateChecking = true;
    updateStatus = 'Checking npm registry and Sonolus server for updates…';
    try {
      const result = await loading.run('update', 'Checking for updates…', () => checkForNseUpdates(base));
      updateCheck = result;
      const parts: string[] = [];
      if (result.engine.ok) {
        if (result.engine.updateAvailable) {
          parts.push(`Engine update available: ${result.engine.localVersion ?? 'unknown'} → ${result.engine.latestVersion}.`);
        } else {
          parts.push(`Engine ${result.engine.localVersion ?? result.engine.latestVersion} is up to date.`);
        }
      } else {
        parts.push(
          result.engine.corsOrNetworkError
            ? 'Engine check unavailable (offline or blocked by CORS).'
            : `Engine check failed: ${result.engine.error}.`
        );
      }
      if (result.skin.ok) {
        if (result.skin.updateAvailable) {
          const reason = result.skin.localVersion !== null && result.skin.remoteVersion === result.skin.localVersion
            ? 'content hashes changed'
            : `v${result.skin.localVersion ?? '?'} → v${result.skin.remoteVersion}`;
          parts.push(`Skin update available (${reason}).`);
        } else {
          parts.push(`Skin v${result.skin.localVersion ?? result.skin.remoteVersion} is up to date.`);
        }
      } else {
        parts.push(
          result.skin.corsOrNetworkError
            ? 'Skin check unavailable (offline or blocked by CORS).'
            : `Skin check failed: ${result.skin.error}.`
        );
      }
      updateStatus = parts.join(' ');
    } finally {
      updateChecking = false;
    }
  }

  async function handleUpdateSkin() {
    if (skinUpdating || updateChecking) return;
    skinUpdating = true;
    updateStatus = 'Downloading and SHA-1 verifying updated Next SEKAI Skin…';
    try {
      const updated = await loading.run('update', 'Downloading and verifying skin…', () => updateNextSekaiSkin(base));
      if (client) await loading.run('update', 'Loading skin…', () => worker().loadNextSekaiSkin(updated.skinFile));
      bundledSkinFile = updated.skinFile;
      bundledSkinVersion = updated.version;
      bundledSkinSource = 'updated-cache';
      updateCheck = updateCheck
        ? {
            ...updateCheck,
            skin: {
              ...updateCheck.skin,
              localVersion: updated.version,
              hashesMatch: true,
              updateAvailable: false
            }
          }
        : null;
      held.resources = undefined;
      updateStatus = `Updated and verified Next SEKAI Skin v${updated.version} (stored offline in browser cache).`;
    } catch (reason) {
      updateStatus = `Skin update failed (${messageOf(reason)}). Pre-bundled skin remains active.`;
    } finally {
      skinUpdating = false;
    }
  }

  async function handleResetSkinToBundled() {
    if (skinUpdating || updateChecking) return;
    skinUpdating = true;
    updateStatus = 'Restoring pre-bundled Next SEKAI Skin…';
    try {
      await loading.run('update', 'Restoring bundled skin…', async () => {
        await resetBundledSkinOverride(base);
        await loadBundledNse(engineSelectionGeneration);
      });
      updateCheck = null;
      held.resources = undefined;
      updateStatus = `Reset to pre-bundled Next SEKAI Skin${bundledSkinVersion ? ` v${bundledSkinVersion}` : ''}.`;
    } catch (reason) {
      updateStatus = `Could not reset skin override (${messageOf(reason)}).`;
    } finally {
      skinUpdating = false;
    }
  }

  async function loadBundledPresentation(): Promise<File> {
    if (bundledPresentationFile) return bundledPresentationFile;
    if (bundledPresentationPromise) return bundledPresentationPromise;
    if (!bundledEngineFile || engineFile !== bundledEngineFile) throw new Error('The bundled presentation pack is only the default for the bundled Next SEKAI Engine.');
    const promise = loading.run('presentation', 'Loading bundled presentation…', () => loadBundledPresentationAsset(base).then((asset) => asset.presentationFile));
    bundledPresentationPromise = promise;
    try {
      bundledPresentationFile = await promise;
      return bundledPresentationFile;
    } catch (reason) {
      bundledPresentationPromise = null;
      throw reason;
    }
  }

  function useBundledNse() {
    if (!bundledEngineFile || !bundledSkinFile) return;
    engineSelectionGeneration += 1;
    engineFile = bundledEngineFile;
    engineOptions = [];
    optionValues = [];
    configuredEngineFile = null;
    engineOptionsLoading = false;
    engineLoadError = '';
    void loadSelectedEngineOptions(bundledEngineFile, engineSelectionGeneration);
    error = '';
    summary = null;
  }

  async function resetEngineOptionsToDefaults() {
    if (!engineOptions.length) return;
    optionValues = engineOptions.map((option) => option.def);
    await saveOptionValues();
    if (engineFile && levelFile && effectiveResourcesFile() && !busy && !playing) void renderFrame();
  }

  function resetPresentationOverride() {
    presentationFile = null;
    if (presentationInput) presentationInput.value = '';
  }

  function chooseAudio(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    audioFile = input.files?.[0] ?? null;
    audioDurationSeconds = null;
    bgmDecodeCache = null;
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = audioFile ? URL.createObjectURL(audioFile) : null;
    error = '';
  }

  async function ensurePreviewCanvasAttached(): Promise<boolean> {
    if (!optInDirectPreview || !client || backendMode === 'cpu' || !previewCanvas) return false;
    if (previewCanvasAttached) return true;
    if (typeof previewCanvas.transferControlToOffscreen !== 'function') return false;
    if (!previewCanvasTransferred) {
      try {
        const offscreen = previewCanvas.transferControlToOffscreen();
        previewCanvasTransferred = true;
        const reply = await client.attachPreviewCanvas(offscreen);
        previewCanvasAttached = reply.attached;
        if (!reply.attached && reply.reason) backendDiagnostic = reply.reason;
        return reply.attached;
      } catch (reason) {
        backendDiagnostic = `Direct preview canvas unavailable: ${messageOf(reason)}`;
        return false;
      }
    }
    return false;
  }

  function updateLiveBgmVolume() {
    if (audioPlayer) audioPlayer.volume = bgmVolume;
    if (activeBgmGain) activeBgmGain.gain.value = bgmVolume;
  }

  function updateLiveSfxVolume() {
    activeEffectPlayer?.setVolume(sfxVolume);
  }

  async function toggleFullscreen() {
    if (!previewContainer) return;
    try {
      if (document.fullscreenElement === previewContainer) {
        await document.exitFullscreen();
      } else {
        await previewContainer.requestFullscreen();
      }
    } catch (reason) {
      error = `Fullscreen failed: ${messageOf(reason)}`;
    }
  }

  async function restartFromBeginning() {
    if (engineOptionsLoading) return;
    const wasPlaying = playing;
    if (wasPlaying) {
      restartPlayback = true;
      playing = false;
      playbackRun++;
      client?.cancelPending();
      frameIndex = 0;
      summary = null;
      return;
    }
    frameIndex = 0;
    summary = null;
    if (engineFile && levelFile && effectiveResourcesFile() && !busy) {
      await renderFrame();
    }
  }

  function unsetResourceSelection(): ResourceSelection {
    return { skins: null, backgrounds: null, effects: null, particles: null };
  }

  function resetResourceChoices() {
    resourceCatalog = null;
    resourceCatalogError = '';
    resourceSelection = unsetResourceSelection();
    resourceCatalogGeneration += 1;
  }

  /** Read the item list of the active archive (its directory only), then preselect the choices. */
  async function readArchiveChoices() {
    resetResourceChoices();
    const file = effectiveResourcesFile();
    if (!file) return;
    const generation = resourceCatalogGeneration;
    try {
      const catalog = await loading.run('resources', 'Reading resource archive…', () => readResourceCatalog(file));
      if (generation !== resourceCatalogGeneration) return;
      resourceCatalog = catalog;
      await refreshResourceSelection();
    } catch (reason) {
      if (generation !== resourceCatalogGeneration) return;
      resourceCatalogError = `Could not read the resource archive (${messageOf(reason)}).`;
    }
  }

  /** Re-resolve the choices from the archive and the loaded engine's defaults. A valid user choice is kept. */
  async function refreshResourceSelection() {
    if (!resourceCatalog) return;
    let defaults: EngineResourceDefaults = {};
    if (client && engineFile && configuredEngineFile === engineFile) {
      try {
        defaults = await client.engineResourceDefaults();
      } catch {
        defaults = {};
      }
    }
    // The bundled skin and the bundled defaults are offered whenever they are loaded, with any engine.
    resourceCatalog = { ...resourceCatalog, bundledSkin: Boolean(bundledSkinFile), bundledDefaults: Boolean(bundledDefaultsFile && bundledEngineFile) };
    resourceEngineDefaults = defaults;
    resourceSelection = resolveResourceSelection(resourceCatalog, defaults, resourceSelection);
  }

  /** Why the selection cannot render yet. Empty when every category has a valid choice. */
  function resourceChoiceProblems(): string[] {
    if (!effectiveResourcesFile()) return ['Choose a resource archive, or load the bundled Next SEKAI defaults.'];
    if (resourceCatalogError) return [resourceCatalogError];
    if (!resourceCatalog) return ['Reading the resource archive…'];
    return resourceSelectionProblems(resourceCatalog, resourceSelection);
  }

  /** A plain copy of the current choices, safe to send to the worker. */
  function resourceSelectionSnapshot(): ResourceSelection {
    return { skins: resourceSelection.skins, backgrounds: resourceSelection.backgrounds, effects: resourceSelection.effects, particles: resourceSelection.particles };
  }

  // The generated image replaces the Next SEKAI default background, so turning it on selects that.
  function onPjsekaiToggle() {
    if (pjsekaiBackgroundEnabled && !pjsekaiBackgroundAllowed(resourceSelection.backgrounds)) {
      chooseResourceItem('backgrounds', RESOURCE_NEXT_SEKAI_DEFAULT);
    }
  }

  function chooseResourceItem(category: ResourceCategory, value: string) {
    resourceSelection = { ...resourceSelection, [category]: value || null };
    if (category === 'backgrounds' && !pjsekaiBackgroundAllowed(value)) pjsekaiBackgroundEnabled = false;
    summary = null;
    error = '';
  }

  function clearResourceOverrides() {
    resourcesFile = null;
    if (resourcesInput) resourcesInput.value = '';
    void readArchiveChoices();
    summary = null;
    error = '';
  }

  function persistMvSettings() {
    try { localStorage.setItem('sono-renderer-browser-mv-v1', JSON.stringify({ enabled: mvEnabled, brightness: Number(mvBrightness), followRuntimeBackground: mvFollowRuntimeBackground, ffmpegInputLimitMiB: Number(ffmpegInputLimitMiB) })); }
    catch { /* Storage can be disabled; the current page setting still works. */ }
  }

  function chooseMv(event: Event) {
    mvFile = (event.currentTarget as HTMLInputElement).files?.[0] ?? null;
    if (mvFile) mvUrl = '';
    error = '';
    refreshMvPreview();
  }

  // Explains the readiness state in the status line; the panel itself is always visible.
  function checkInputs() {
    const blocking = blockingChecks(preflight);
    status = blocking.length === 0
      ? 'Ready to render. Choose Export when you are ready.'
      : `${blocking.length} item${blocking.length === 1 ? '' : 's'} to fix before rendering. First: ${blocking[0].message}`;
  }

  function refreshWatermarkPreview() {
    persistRenderSettings();
    if (engineFile && levelFile && effectiveResourcesFile() && !busy && !playing) void renderFrame();
  }

  /** PNG for the moving image watermark. The renderer gets it now when it is ready, and again before every render. */
  async function pickMovingImage(file: File) {
    watermarkNotice = '';
    if (file.type && file.type !== 'image/png') { watermarkNotice = 'Choose a PNG image.'; return; }
    if (file.size > MOVING_IMAGE_MAX_BYTES) { watermarkNotice = 'The image is larger than 8 MB.'; return; }
    const bytes = await file.arrayBuffer();
    const previousId = movingSettings.imageAssetId;
    try {
      if (client && watermarkRuntimeSupported) await loading.run('watermark', 'Loading watermark image…', () => client!.insertWatermarkAsset(file.name, bytes.slice(0)));
    } catch (reason) {
      watermarkNotice = messageOf(reason);
      return;
    }
    movingSettings = { ...movingSettings, contentKind: 'image', imageAssetId: file.name, imageBytes: bytes, imageLoaded: true };
    // A different file replaces the previous image in the renderer, which frees its bitmap.
    if (previousId && previousId !== file.name && client) void client.removeWatermarkAsset(previousId).catch(() => {});
    refreshWatermarkPreview();
  }

  async function removeMovingImage() {
    const id = movingSettings.imageAssetId;
    movingSettings = { ...movingSettings, contentKind: 'text', imageAssetId: null, imageBytes: null, imageLoaded: false };
    if (id && client) await client.removeWatermarkAsset(id).catch(() => {});
    refreshWatermarkPreview();
  }

  /** Downloads the current watermark as a profile in the desktop JSON format (schema 1). */
  async function exportWatermarkProfile() {
    watermarkNotice = '';
    try {
      const configJson = watermarkRuntimeConfigJson(watermarkSettings, { profile: true });
      const json = await loading.run('watermark', 'Preparing watermark profile…', () => client!.watermarkProfileJson(configJson));
      const url = URL.createObjectURL(new Blob([json], { type: 'application/json' }));
      const link = document.createElement('a');
      link.href = url;
      link.download = 'sono-watermark-profile.json';
      link.click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      watermarkNotice = movingSettings.contentKind === 'image' && movingSettings.imageAssetId
        ? `Exported. The profile names the image "${movingSettings.imageAssetId}"; keep that PNG beside the profile file.`
        : 'Exported watermark profile.';
    } catch (reason) {
      watermarkNotice = messageOf(reason);
    }
  }

  /** Loads a profile. The renderer validates format and schema; an image it names must be picked again. */
  async function importWatermarkProfile(file: File) {
    watermarkNotice = '';
    try {
      const bytes = await file.arrayBuffer();
      const configJson = await loading.run('watermark', 'Reading watermark profile…', () => client!.watermarkConfigJsonFromProfile(bytes));
      const config = JSON.parse(configJson) as { enabled?: boolean; attribution?: { enabled?: boolean; font_size?: number; opacity?: number }; moving?: unknown };
      const parsed = movingSettingsFromJson(config.moving);
      if ('error' in parsed) throw new Error(parsed.error);
      const switches = watermarkModeSwitches(watermarkModeFromSwitches(config.enabled !== false, parsed.enabled, config.attribution?.enabled !== false));
      watermarkEnabled = switches.attributionEnabled;
      watermarkMovingEnabled = switches.movingEnabled;
      if (typeof config.attribution?.font_size === 'number') watermarkFontSize = config.attribution.font_size;
      if (typeof config.attribution?.opacity === 'number') watermarkOpacity = config.attribution.opacity;
      const imageKept = parsed.settings.contentKind === 'image' && movingSettings.imageBytes !== null && movingSettings.imageAssetId === parsed.settings.imageAssetId;
      movingSettings = { ...parsed.settings, imageLoaded: imageKept, imageBytes: imageKept ? movingSettings.imageBytes : null };
      watermarkNotice = parsed.settings.contentKind === 'image' && !imageKept
        ? `This profile draws the image "${parsed.settings.imageAssetId}". Choose that PNG with the image picker to show it.`
        : 'Watermark profile imported.';
      refreshWatermarkPreview();
    } catch (reason) {
      watermarkNotice = messageOf(reason);
    }
  }

  /** The watermark mode the two stored switches select. A loaded custom-only state is reported, not offered. */
  const watermarkModeSelection = $derived<WatermarkModeId>(watermarkModeFromSwitches(watermarkMasterOn, watermarkMovingEnabled, watermarkEnabled));

  /** Applies one of the three supported modes (default, custom with default, none); this replaces a loaded custom-only state. */
  function setWatermarkMode(mode: string) {
    const switches = mode === 'custom_with_default'
      ? { attribution: true, moving: true }
      : mode === 'custom_only' ? { attribution: false, moving: true }
      : mode === 'none' ? { attribution: false, moving: false } : { attribution: true, moving: false };
    watermarkEnabled = switches.attribution;
    watermarkMovingEnabled = switches.moving;
    refreshWatermarkPreview();
  }

  // Restores every browser setting to its schema default. Loaded files, the bundled engine and
  // remote URLs are inputs, not settings, so they are kept.
  async function resetAllSettings() {
    width = defaultSettingValue<number>('width');
    height = defaultSettingValue<number>('height');
    fps = defaultSettingValue<number>('fps');
    backendMode = defaultSettingValue<'auto' | 'cpu' | 'webgpu'>('backend');
    hudEnabled = defaultSettingValue<boolean>('hudEnabled');
    hudRenderMode = defaultSettingValue<boolean>('fastHud') ? 'fast' : 'faithful';
    animateScore = true;
    presentationDuration = 180;
    watermarkEnabled = defaultSettingValue<boolean>('watermarkEnabled');
    watermarkMovingEnabled = defaultSettingValue<boolean>('watermarkMovingEnabled');
    movingSettings = movingSettingsFromSaved(undefined);
    watermarkNotice = '';
    watermarkFontSize = defaultSettingValue<number>('watermarkFontSize');
    watermarkOpacity = defaultSettingValue<number>('watermarkOpacity');
    bgmVolume = defaultSettingValue<number>('bgmVolume');
    sfxVolume = defaultSettingValue<number>('sfxVolume');
    playbackSpeed = DEFAULT_PLAYBACK_SPEED;
    audioSpeedMode = 'preserve-pitch';
    previewFpsMode = 'display';
    optInDirectPreview = true;
    optInRenderPrefetch = true;
    optInCompiledFastPath = true;
    optInCompiledLogic = false;
    void client?.setCompiledLogic(false).catch(() => {});
    exportContainerChosen = false;
    exportContainer = 'webm';
    exportCodec = 'vp9';
    void applyDefaultContainer();
    exportBitrate = 6000000;
    exportAudio = true;
    exportAudioBitrate = 128000;
    exportHardware = defaultSettingValue<ExportSettings['hardwareAcceleration']>('exportHardware');
    exportCrf = defaultSettingValue<number>('videoCrf');
    exportPipeline = 'direct';
    ffmpegInputLimitMiB = 128;
    streamToFile = false;
    entireChart = false;
    leadIn = 0;
    endingTail = 2;
    exportStart = 0;
    exportEnd = 10;
    exportSeconds = 10;
    exportMode = webCodecsSupported ? 'offline' : 'recording';
    aspectMode = defaultSettingValue<AspectMode>('aspectMode');
    experimentalHalfResolutionBlur = defaultSettingValue<boolean>('experimentalHalfResolutionBlur');
    replayTouchEnabled = defaultSettingValue<boolean>('replayTouchEnabled');
    mvEnabled = false;
    mvBrightness = 100;
    mvFollowRuntimeBackground = false;
    persistRenderSettings();
    persistMvSettings();
    resetConfirmOpen = false;
    if (engineOptions.length > 0) await resetEngineOptionsToDefaults();
    error = '';
    warning = '';
    status = 'All settings were reset to their defaults. Your loaded files were kept.';
  }

  function refreshMvPreview() {
    persistMvSettings();
    if (engineFile && levelFile && effectiveResourcesFile() && !busy && !playing) void renderFrame();
  }

  function ensureMvConfigured() {
    return inTurn(configureMv);
  }

  async function configureMv() {
    if (!client) throw new Error('Renderer worker is not ready.');
    const remote = mvUrl.trim();
    if (mvEnabled && mvFile) {
      if (!configuredMv || configuredMvFile !== mvFile) {
        await loading.run('mv', 'Loading background video…', () => worker().loadMv(mvFile!));
        configuredMvFile = mvFile;
        configuredMvUrl = '';
        configuredMv = true;
      }
    } else if (mvEnabled && remote) {
      if (!configuredMv || configuredMvUrl !== remote) {
        await loading.run('mv', 'Loading video from URL…', () => worker().loadMv(remote));
        configuredMvFile = null;
        configuredMvUrl = remote;
        configuredMv = true;
      }
    } else if (configuredMv && (!mvEnabled || (!mvFile && !remote))) {
      await client.clearMv();
      configuredMvFile = null;
      configuredMvUrl = '';
      configuredMv = false;
      configuredMvOptions = '';
    }
    const options = JSON.stringify([mvEnabled, Number(mvBrightness), mvEnabled && mvFollowRuntimeBackground, bgmOffset]);
    if (configuredMvOptions !== options) {
      await client.setMvOptions(mvEnabled, Number(mvBrightness), mvEnabled && mvFollowRuntimeBackground, bgmOffset);
      configuredMvOptions = options;
    }
  }

  /** Load whatever changed into the renderer. Each step shows its own spinner; the whole step is 'preview'. */
  function ensureFilesLoaded() {
    return inTurn(() => loading.run('preview', 'Preparing preview…', prepareFiles));
  }

  let loadQueue: Promise<unknown> = Promise.resolve();
  /** Run loads one at a time, so that an older choice of files never lands on top of a newer one. */
  function inTurn<T>(task: () => Promise<T>): Promise<T> {
    const start = () => task();
    const run = loadQueue.then(start, start);
    loadQueue = run.catch(() => undefined);
    return run;
  }

  /** A newer choice of files replaced the one being loaded; the next load picks it up. */
  class SupersededLoad extends Error {}

  /**
   * Load files as soon as they are chosen, and show the frame, so that Play has nothing to wait
   * for. Nothing is disabled meanwhile: choosing again drops what is left of the older load.
   */
  async function preloadFiles(superseded: () => boolean) {
    if (superseded() || playing || busy || exporting) return;
    error = '';
    try {
      // Decoding runs off the main thread, so it goes alongside the worker's loading.
      // A failure is left for Play to report.
      if (audioFile && typeof OfflineAudioContext !== 'undefined') void decodeBgm(audioFile).catch(() => undefined);
      await ensureFilesLoaded();
      if (superseded() || playing) return;
      await ensureMvConfigured();
      if (superseded() || playing || busy || exporting || stagesActive) return;
      if (backendMode !== 'cpu' && (await ensurePreviewCanvasAttached())) await presentDirectPreview(validFrame(frameIndex));
      if (superseded() || playing) return;
      status = 'Ready to play.';
      preloadPreview();
    } catch (reason) {
      // A dropped or cancelled load is not a fault. Play reports anything that stays wrong.
      if (superseded() || playing || reason instanceof SupersededLoad || (reason as Error)?.name === 'AbortError') return;
      error = messageOf(reason);
    }
  }

  let bgmDecoding: { file: File; done: Promise<AudioBuffer> } | null = null;

  /**
   * The decoded music, decoded once however many callers ask. An offline context needs no user
   * gesture, so it is ready before Play.
   */
  function decodeBgm(music: File): Promise<AudioBuffer> {
    if (bgmDecodeCache?.file === music) return Promise.resolve(bgmDecodeCache.buffer);
    if (bgmDecoding?.file === music) return bgmDecoding.done;
    const done = loading.run('bgm', 'Decoding music…', async () => {
      const buffer = await new OfflineAudioContext(2, 1, 48000).decodeAudioData(await music.arrayBuffer());
      if (audioFile === music) bgmDecodeCache = { file: music, buffer };
      return buffer;
    });
    bgmDecoding = { file: music, done };
    void done.catch(() => { if (bgmDecoding?.done === done) bgmDecoding = null; });
    return done;
  }

  let preloadRequest = 0;
  $effect(() => {
    // Read every input that changes what has to be loaded.
    const ready = Boolean(engineFile && levelFile && effectiveResourcesFile());
    void [presentationFile, audioFile, mvFile, mvEnabled, resourceSelectionKey(resourceSelection), pjsekaiBackgroundKey(activePjsekaiJacket, pjsekaiBackgroundVersion)];
    const request = ++preloadRequest;
    if (!ready) return;
    // A short wait folds several quick choices into one load.
    const timer = setTimeout(() => untrack(() => void preloadFiles(() => request !== preloadRequest)), 150);
    return () => clearTimeout(timer);
  });

  /** Name the step the preview is on, so the status under the preview says what it is waiting for. */
  function previewStep(message: string) {
    loading.update('preview', message);
  }

  /** Decoded SFX of the loaded resources, shared by every playback. */
  let effectClips = new EffectClipCache();

  /** Decode the SFX as soon as their resources load, so that Play does not wait for it. */
  async function warmEffectClips() {
    if (!client || sfxVolume <= 0 || typeof OfflineAudioContext === 'undefined') return;
    previewStep('Decoding sound effects…');
    try {
      // An offline context decodes without a user gesture; playback resamples if the device differs.
      await effectClips.warm(client, new OfflineAudioContext(2, 1, 48000));
    } catch {
      // Playback decodes on demand and reports the clip that fails.
    }
  }

  async function prepareFiles() {
    const engine = engineFile;
    const level = levelFile;
    const activeResources = effectiveResourcesFile();
    if (!client || !engine || !level || !activeResources) {
      throw new Error('Choose an engine package, LevelData file, and SCP resource archive first.');
    }
    const stillChosen = () => {
      if (engine !== engineFile || level !== levelFile || activeResources !== effectiveResourcesFile()) throw new SupersededLoad('A newer file was chosen.');
    };
    stillChosen();
    const resourceKey = resourceSelectionKey(resourceSelection);
    const pjsekaiKey = pjsekaiBackgroundKey(activePjsekaiJacket, pjsekaiBackgroundVersion);
    const engineChanged = held.engine !== engine;
    const levelChanged = engineChanged || held.level !== level;
    const resourcesChanged = engineChanged || held.resources?.file !== activeResources || held.resources?.choices !== resourceKey || held.resources?.pjsekai !== pjsekaiKey;

    if (engineChanged || levelChanged || resourcesChanged || !held.optionsSaved) {
      status = 'Loading selected files into the local renderer...';
      if (engineChanged) {
        previewStep('Loading engine…');
        const endEngine = loading.begin('engine', 'Loading engine…');
        try {
          await holdEngine(engine);
        } finally {
          endEngine();
        }
        stillChosen();
      }
      if (configuredEngineFile !== engine) {
        const options = parseEngineOptions(await client.engineConfiguration());
        stillChosen();
        engineOptions = options;
        optionValues = options.map((option) => option.def);
        configuredEngineFile = engine;
      }
      if (levelChanged) {
        previewStep('Loading level…');
        const endLevel = loading.begin('level', 'Loading level…');
        held.level = undefined;
        try {
          await client.loadLevel(level);
        } catch (reason) {
          // Name the file as the cause; the level stays unheld, so the next attempt retries.
          throw new Error(`The level file "${level.name}" is not valid LevelData: ${messageOf(reason)}`);
        } finally {
          endLevel();
        }
        held.level = level;
        bgmOffset = await client.bgmOffsetSeconds();
      }
      stillChosen();
      if (resourcesChanged) {
        previewStep('Loading resources…');
        await refreshResourceSelection();
        const problems = resourceChoiceProblems();
        if (problems.length > 0) throw new Error(problems.join(' '));
        effectClips = new EffectClipCache();
        const endResources = loading.begin('resources', activePjsekaiJacket ? 'Loading resources and background image…' : 'Loading resources…');
        held.resources = undefined;
        try {
          await client.loadResources(activeResources, '', resourceSelectionSnapshot(), bundledNextSekai());
          if (activePjsekaiJacket) await client.setPjsekaiBackground(activePjsekaiJacket, pjsekaiBackgroundVersion);
        } finally {
          endResources();
        }
        held.resources = { file: activeResources, choices: resourceSelectionKey(resourceSelection), pjsekai: pjsekaiKey };
      }
      stillChosen();
      if (!held.optionsSaved) {
        await saveOptionValues();
        held.optionsSaved = true;
      }
      if (resourcesChanged) await warmEffectClips();
    }
    let activePresentation = presentationFile;
    if (!activePresentation && bundledEngineFile && engine === bundledEngineFile) {
      activePresentation = await loadBundledPresentation();
    }
    if (activePresentation && loadedPresentation !== activePresentation) {
      status = activePresentation === bundledPresentationFile ? 'Loading bundled Next SEKAI presentation assets…' : 'Loading local presentation assets…';
      previewStep('Loading presentation…');
      await loading.run('presentation', 'Loading presentation…', () => client!.loadPresentation(activePresentation!));
      loadedPresentation = activePresentation;
    }
    if (loadedPresentation) await client.setPresentationOptions(!!activePresentation && hudEnabled, animateScore, Number(presentationDuration), hudRenderMode === 'fast');
    await client.asAdapter().setWatermark({
      enabled: watermarkMasterOn,
      mode: watermarkModeFromSwitches(watermarkMasterOn, watermarkMovingEnabled, watermarkEnabled),
      showAttribution: watermarkEnabled
    });
    const watermarkProblem = watermarkRuntimeError(watermarkSettings);
    if (watermarkProblem) throw new Error(watermarkProblem);
    if (watermarkRuntimeSupported === null) watermarkRuntimeSupported = await client.watermarkConfigSupported();
    if (watermarkRuntimeSupported) {
      // The Noto Sans JP font is fetched only when moving text is on; a PNG image is handed to the renderer first.
      if (watermarkMovingEnabled && movingSettings.contentKind === 'text') await loading.run('watermark', 'Loading Noto Sans JP for moving text…', () => client!.ensureChartFont());
      if (watermarkMovingEnabled && movingSettings.contentKind === 'image' && movingSettings.imageLoaded && movingSettings.imageBytes && movingSettings.imageAssetId) {
        await loading.run('watermark', 'Loading watermark image…', () => client!.insertWatermarkAsset(movingSettings.imageAssetId!, movingSettings.imageBytes!.slice(0)));
      }
      await client.setWatermarkConfigJson(watermarkRuntimeConfigJson(watermarkSettings));
    } else if (!watermarkRuntimeIsDefault(watermarkSettings)) {
      warning = 'Watermark text and size settings are not applied: this renderer build predates them. Rebuild the renderer WASM to enable them.';
    }
    client.setReplayTouchConfig({
      enabled: replayTouchEnabled,
      opacity: 0.65,
      radius: 28,
      thickness: 4
    });
  }

  async function drawFrame(
    target: number,
    effectPlayer?: WatchEffectPlayer,
    audioTimeline = target / fps,
    audioPlaybackRate = 1,
    composeStages = false
  ): Promise<RenderedPixels | undefined> {
    validateRenderSettings();
    if (!client) throw new Error('Renderer worker is not ready.');
    if (!canvas) throw new Error('The renderer canvas is not available.');
    await ensureFilesLoaded();
    await ensureMvConfigured();
    const generation = frameGeneration;
    client.backend = backendMode;
    client.diagnostics = !optInCompiledFastPath;
    usingDirectPreview = false;
    if (composeStages && stagesActive) {
      // Timeline: intro stage, then chart frames, then results stage. Stage frames have no audio events.
      const introEnd = stageIntroFrames;
      const chartEnd = introEnd + chartFrameCount;
      if (target < introEnd) {
        await drawStageFrame('intro', target, introEnd);
        return undefined;
      }
      if (target >= chartEnd) {
        await drawStageFrame('results', target - chartEnd, stageResultsFrames);
        return undefined;
      }
    }
    const chartTarget = composeStages ? target - stageIntroFrames : target;
    const frame = await client.renderFrame(chartTarget, fps, width, height);
    if (generation !== frameGeneration) {
      frame.bitmap?.close();
      throw new DOMException('Rendering cancelled.', 'AbortError');
    }
    const presentationStarted = performance.now();
    if (canvas.width !== frame.width) canvas.width = frame.width;
    if (canvas.height !== frame.height) canvas.height = frame.height;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('This browser could not create a 2D canvas context.');
    if (frame.bitmap) {
      try {
        context.drawImage(frame.bitmap, 0, 0);
      } finally {
        frame.bitmap.close();
      }
    } else if (frame.rgb) {
      const rgb = new Uint8Array(frame.rgb);
      if (rgb.length !== frame.width * frame.height * 3) {
        throw new Error('Renderer returned an RGB buffer with the wrong size.');
      }
      const rgba = new Uint8ClampedArray(frame.width * frame.height * 4);
      for (let source = 0, target = 0; source < rgb.length; source += 3, target += 4) {
        rgba[target] = rgb[source];
        rgba[target + 1] = rgb[source + 1];
        rgba[target + 2] = rgb[source + 2];
        rgba[target + 3] = 255;
      }
      context.putImageData(new ImageData(rgba, frame.width, frame.height), 0, 0);
    } else {
      throw new Error('Renderer returned neither an ImageBitmap nor RGB pixels.');
    }
    frameIndex = frame.summary.frame_index + (composeStages ? stageIntroFrames : 0);
    summary = frame.summary;
    previewFrameShown = true;
    presentationState = frame.presentationState;
    frameTimings = frame.timings ? { ...frame.timings, presentationMs: performance.now() - presentationStarted } : undefined;
    backendDiagnostic = frame.backendReason ?? (frame.backend === 'webgpu' ? `WebGPU adapter: ${frame.adapterInfo}` : 'CPU renderer selected.');
    status = `Rendered frame ${frame.summary.frame_index} at ${frame.summary.time_seconds.toFixed(3)} seconds using ${compiledCallbacks ? 'compiled chart logic' : 'the Watch interpreter'} and ${frame.backend === 'webgpu' ? 'WebGPU' : 'CPU'} rasterizer.`;
    if (effectPlayer) await effectPlayer.dispatch(frame.audioEvents, audioTimeline, audioPlaybackRate);
    return frame;
  }

  // Paints one intro or results stage frame at the current preview size. The stage uses a black base, as in export.
  async function drawStageFrame(stage: 'intro' | 'results', localFrame: number, totalFrames: number) {
    if (!client) throw new Error('Renderer worker is not ready.');
    if (!canvas) throw new Error('The renderer canvas is not available.');
    const w = Number(width);
    const h = Number(height);
    // The worker must hold the same stage config as export before it renders a stage (the font loads once per session).
    if (stageSettingsJson) await client.setChartPresentationJson(stageSettingsJson);
    const rgb = await client.renderChartStage(stage, w, h, localFrame / stageFps, totalFrames / stageFps);
    if (rgb.length !== w * h * 3) throw new Error('The chart stage renderer returned an RGB buffer with the wrong size.');
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
    const context = canvas.getContext('2d');
    if (!context) throw new Error('This browser could not create a 2D canvas context.');
    const rgba = new Uint8ClampedArray(w * h * 4);
    for (let source = 0, target = 0; source < rgb.length; source += 3, target += 4) {
      rgba[target] = rgb[source];
      rgba[target + 1] = rgb[source + 1];
      rgba[target + 2] = rgb[source + 2];
      rgba[target + 3] = 255;
    }
    context.putImageData(new ImageData(rgba, w, h), 0, 0);
    summary = null;
    presentationState = null;
    frameTimings = undefined;
    backendDiagnostic = 'Chart stage preview (composed from the renderer worker, not gameplay).';
    status = `Previewing the ${stage} stage: frame ${localFrame + 1} of ${totalFrames}.`;
    previewFrameShown = true;
  }

  /** PNG of the frame on screen. The 2D canvas is read as shown; the WebGPU canvas cannot be read back, so that frame is re-rendered on the CPU path. */
  async function capturePreviewPng(shownFrame: number): Promise<Blob> {
    if (!client) throw new Error('Renderer worker is not ready.');
    const w = Number(width);
    const h = Number(height);
    const output = document.createElement('canvas');
    if (usingDirectPreview) {
      const frame = await client.renderFrame(shownFrame, fps, w, h, undefined, true);
      output.width = frame.width;
      output.height = frame.height;
      const context = output.getContext('2d');
      if (!context) throw new Error('This browser could not create a 2D canvas context.');
      if (frame.bitmap) {
        try {
          context.drawImage(frame.bitmap, 0, 0);
        } finally {
          frame.bitmap.close();
        }
      } else if (frame.rgb) {
        const rgb = new Uint8Array(frame.rgb);
        if (rgbIsBlank(rgb)) throw new Error('the captured frame is blank, so nothing was saved');
        context.putImageData(new ImageData(rgb24ToRgba(rgb, frame.width, frame.height), frame.width, frame.height), 0, 0);
      } else {
        throw new Error('Renderer returned neither an ImageBitmap nor RGB pixels.');
      }
    } else {
      if (!canvas || canvas.width === 0 || canvas.height === 0) throw new Error('no frame is on the preview canvas yet');
      output.width = canvas.width;
      output.height = canvas.height;
      const context = output.getContext('2d');
      if (!context) throw new Error('This browser could not create a 2D canvas context.');
      context.drawImage(canvas, 0, 0);
    }
    const pixels = output.getContext('2d')?.getImageData(0, 0, output.width, output.height).data;
    if (!pixels) throw new Error('the captured frame could not be read');
    let blank = true;
    for (let index = 0; index < pixels.length && blank; index += 4) {
      if (pixels[index] !== 0 || pixels[index + 1] !== 0 || pixels[index + 2] !== 0) blank = false;
    }
    if (blank) throw new Error('the captured frame is blank, so nothing was saved');
    return await new Promise<Blob>((resolve, reject) => {
      output.toBlob((blob) => (blob ? resolve(blob) : reject(new Error('the browser could not encode the PNG'))), 'image/png');
    });
  }

  /** Saves the frame currently previewed as a PNG at preview resolution. Playback state and position are not changed. */
  async function downloadPreviewImage() {
    if (!previewFrameShown || engineOptionsLoading || (busy && !playing) || imageSaving) return;
    imageSaving = true;
    error = '';
    try {
      const shownFrame = summary?.frame_index ?? frameIndex;
      const blob = await loading.run('image', 'Saving image…', () => capturePreviewPng(shownFrame), { blocking: true });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = previewImageFileName(levelFile?.name, shownFrame);
      document.body.append(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 5000);
      status = `Saved the previewed frame as ${link.download}.`;
    } catch (reason) {
      const message = `Could not save the preview image: ${messageOf(reason)}`;
      error = message;
      status = message;
    } finally {
      imageSaving = false;
    }
  }

  async function presentDirectPreview(
    target: number,
    effectPlayer?: WatchEffectPlayer,
    audioTimeline = target / fps,
    audioPlaybackRate = 1
  ): Promise<boolean> {
    if (!client || stagesActive) return false;
    client.backend = backendMode;
    client.diagnostics = !optInCompiledFastPath;
    const generation = frameGeneration;
    const result = await client.presentPreviewFrame(target, fps, width, height);
    if (generation !== frameGeneration) {
      throw new DOMException('Rendering cancelled.', 'AbortError');
    }
    if (!result.presented || !result.summary) {
      if (result.reason) backendDiagnostic = result.reason;
      usingDirectPreview = false;
      return false;
    }
    usingDirectPreview = true;
    previewFrameShown = true;
    frameIndex = result.summary.frame_index;
    summary = result.summary;
    presentationState = result.presentationState ?? null;
    frameTimings = result.timings ? { ...result.timings, presentationMs: 0 } : undefined;
    backendDiagnostic = `WebGPU direct preview: ${result.adapterInfo ?? 'active'}`;
    status = `Playing frame ${result.summary.frame_index} at ${result.summary.time_seconds.toFixed(3)} s (direct WebGPU).`;
    if (effectPlayer && result.audioEvents) await effectPlayer.dispatch(result.audioEvents, audioTimeline, audioPlaybackRate);
    return true;
  }

  /** While idle, let the worker evaluate ahead so that later seeks are short. It also keeps the paused state. */
  function preloadPreview() {
    if (!client || playing || busy || exporting || stagesActive) return;
    void client.preload(chartFrameCount - 1, Number(width), Number(height)).catch(() => {});
  }

  async function renderFrame() {
    if (busy || playing || engineOptionsLoading) return;
    busy = true;
    error = '';
    try {
      await loading.run('render', 'Rendering frame…', () => drawFrame(validFrame(frameIndex), undefined, undefined, 1, true));
    } catch (reason) {
      // The status line carries the reason too, so a stop is never silent.
      const message = messageOf(reason);
      if (message === COMPILED_LOGIC_FAULT) {
        try {
          await replaceFaultedRenderer();
          await loading.run('render', 'Rendering frame…', () => drawFrame(validFrame(frameIndex), undefined, undefined, 1, true));
        } catch (retryReason) {
          error = messageOf(retryReason);
          status = `Rendering stopped: ${error}`;
        }
      } else {
        error = message;
        status = `Rendering stopped: ${message}`;
      }
    } finally {
      busy = false;
      preloadPreview();
    }
  }

  async function seekToFrame() {
    if (playing || busy) return;
    const check = checkFrameNumber(frameIndex);
    frameIndex = check.value;
    if (check.problem) {
      error = check.problem;
      status = check.problem;
      return;
    }
    await renderFrame();
  }

  async function stepFrame(direction: -1 | 1) {
    if (busy || playing || engineOptionsLoading) return;
    frameIndex = validFrame(Number(frameIndex) + direction);
    await renderFrame();
  }

  function clockText(frames: number): string {
    const seconds = Math.max(0, Math.floor(frames / Math.max(1, Number(fps) || 60)));
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, '0')}`;
  }

  /** Move the preview to a frame, also while playing: playback resumes from there on release. */
  function scrubTo(frame: number) {
    scrubHeld = true;
    summary = null;
    scrubFrame = scrubPending = validFrame(frame);
    if (playing) {
      scrubResume = true;
      pausePreview();
    }
    void drainScrub();
  }

  function scrubEnd() {
    scrubHeld = false;
    void drainScrub();
  }

  /** Render the newest scrub position only; positions passed over while a frame renders are skipped. */
  async function drainScrub() {
    if (scrubDraining) return;
    scrubDraining = true;
    try {
      while (scrubPending !== null) {
        while (busy) await nextAnimationFrame();
        const target: number = scrubPending;
        scrubPending = null;
        frameIndex = target;
        await renderFrame();
      }
    } finally {
      scrubDraining = false;
    }
    if (scrubHeld) return;
    const resume = scrubResume;
    scrubResume = false;
    scrubFrame = null;
    if (resume) void togglePlayback();
  }

  function seekBy(seconds: number) {
    scrubTo(Math.min(seekMax, Math.max(0, (scrubFrame ?? frameIndex) + Math.round(seconds * fps))));
    scrubEnd();
  }

  function applyPreviewVolume() {
    if (previewMaster) previewMaster.gain.value = previewMuted ? 0 : previewVolume;
  }

  function toggleMute() {
    previewMuted = !previewMuted;
    applyPreviewVolume();
  }

  /** Show the player controls, and hide them again once the pointer rests. */
  function wakeControls() {
    controlsActive = true;
    window.clearTimeout(controlsTimer);
    controlsTimer = window.setTimeout(() => (controlsActive = false), 2500);
  }

  function changePlaybackSpeed() {
    if (!playing) return;
    const newRate = Number(playbackSpeed);
    if (!Number.isFinite(newRate) || newRate < MIN_PLAYBACK_SPEED || newRate > MAX_PLAYBACK_SPEED) return;
    const nowPerf = performance.now();
    if (wallClockAnchor) {
      const currentChart = wallClockAnchor.chartTime + ((nowPerf - wallClockAnchor.perfTime) / 1000) * wallClockAnchor.rate;
      wallClockAnchor = { perfTime: nowPerf, chartTime: currentChart, rate: newRate };
    }
    if (liveAudioContext && liveClockAnchor) {
      const nowCtx = liveAudioContext.currentTime;
      const currentChart = liveClockAnchor.chartTime + (nowCtx - liveClockAnchor.contextTime) * liveClockAnchor.rate;
      liveClockAnchor = { contextTime: nowCtx, chartTime: currentChart, rate: newRate };
      const audible = newRate >= previewAudioRateRange.min && newRate <= previewAudioRateRange.max;
      if (activeBgmGain) activeBgmGain.gain.value = audible ? bgmVolume : 0;
      if (activeEffectPlayer) activeEffectPlayer.setVolume(audible ? sfxVolume : 0);
      if (activeBgmSource && audible) trySetPlaybackRate(activeBgmSource, newRate);
    }
  }

  function currentPlaybackRate(): number {
    const rate = Number(playbackSpeed);
    return Number.isFinite(rate) && rate >= MIN_PLAYBACK_SPEED && rate <= MAX_PLAYBACK_SPEED ? rate : 1;
  }

  function waitNextPreviewTick(lastPresentPerf: number): Promise<void> {
    if (previewFpsMode === 'uncapped') {
      return new Promise((resolve) => window.setTimeout(resolve, 0));
    }
    if (previewFpsMode === 'display') {
      return nextAnimationFrame();
    }
    const targetFps = Number(previewFpsMode);
    const periodMs = 1000 / Math.max(1, targetFps);
    const remaining = periodMs - (performance.now() - lastPresentPerf);
    if (remaining > 2) {
      return new Promise((resolve) => window.setTimeout(() => void nextAnimationFrame().then(resolve), remaining - 1));
    }
    return nextAnimationFrame();
  }

  async function togglePlayback() {
    // A seek is still rendering: remember the press and apply it when the frame is there.
    if (!playing && scrubFrame !== null) {
      scrubResume = !scrubResume;
      return;
    }
    if (!playing && stagesActive) {
      // BGM and effect audio are not shifted into the stage timeline in preview, so playback is held back.
      status = 'Playback is paused while an intro or results stage is enabled. Scrub the timeline instead.';
      return;
    }
    if (playing) {
      playing = false;
      client?.cancelPending();
      audioPlayer?.pause();
      return;
    }
    if (busy || engineOptionsLoading) return;
    try {
      validateRenderSettings();
    } catch (reason) {
      error = messageOf(reason);
      return;
    }

    const run = ++playbackRun;
    const initialRate = currentPlaybackRate();
    playing = true;
    busy = true;
    error = '';
    audioPlayer?.pause();
    let audioContext: AudioContext | undefined;
    let effectPlayer: WatchEffectPlayer | undefined;
    let bgmSource: AudioBufferSourceNode | undefined;
    let bgmGain: GainNode | undefined;
    let contextStart: Promise<void> | undefined;
    if (typeof AudioContext !== 'undefined' && (sfxVolume > 0 || audioFile)) {
      // Unlock audio in the click handler before asynchronous local file reads.
      audioContext = new AudioContext();
      liveAudioContext = audioContext;
      previewMaster = audioContext.createGain();
      previewMaster.connect(audioContext.destination);
      applyPreviewVolume();
      contextStart = audioContext.resume();
    }
    try {
      await ensureFilesLoaded();
      await ensureMvConfigured();
      let canDirectPresent = await ensurePreviewCanvasAttached();
      const effectBindings = client ? await client.effectClipBindings() : [];
      if (audioContext && contextStart) {
        await contextStart;
        audioContext.addEventListener('statechange', () => {
          if (audioContext?.state === 'suspended' && playing) {
            cancelWork();
            status = 'Playback paused because the audio device was suspended.';
          }
        });
      }
      if (audioContext && client && effectBindings.some((binding) => binding.available)) {
        effectPlayer = await WatchEffectPlayer.create(client, audioContext, previewMaster ?? audioContext.destination, (message) => {
          error = message;
        }, sfxVolume, effectClips);
        activeEffectPlayer = effectPlayer;
        if (effectPlayer && sfxVolume > 0 && !effectPlayer.warmed) {
          status = 'Warming up Watch SFX clips…';
          await effectPlayer.preload();
        }
      }
      if (audioDurationSeconds && frameIndex >= chartFrameCount - Math.max(1, Math.round(fps))) frameIndex = 0;
      const startFrame = validFrame(frameIndex);
      const startChartTime = startFrame / fps;
      let bgmBuffer: AudioBuffer | undefined;
      if (audioFile && audioContext) {
        if (bgmDecodeCache?.file !== audioFile) status = 'Decoding BGM for sample-accurate preview clock…';
        bgmBuffer = await decodeBgm(audioFile);
        if (bgmBuffer.duration > 0 && !Number.isFinite(audioDurationSeconds ?? NaN)) {
          audioDurationSeconds = bgmBuffer.duration;
        }
      }
      if (!playing || playbackRun !== run) return;

      const startRate = currentPlaybackRate();
      // Re-evaluate the starting frame so schedules emitted there are queued
      // even when the user rendered or sought to that frame before playback.
      if (canDirectPresent) {
        const presented = await presentDirectPreview(startFrame, effectPlayer, startChartTime, startRate);
        if (!presented) {
          canDirectPresent = false;
          await drawFrame(startFrame, effectPlayer, startChartTime, startRate);
        }
      } else {
        await drawFrame(startFrame, effectPlayer, startChartTime, startRate);
      }
      if (!playing || playbackRun !== run) return;

      if (audioContext && bgmBuffer) {
        const audible = startRate >= previewAudioRateRange.min && startRate <= previewAudioRateRange.max;
        bgmGain = audioContext.createGain();
        bgmGain.gain.value = audible ? bgmVolume : 0;
        bgmGain.connect(previewMaster ?? audioContext.destination);
        bgmSource = audioContext.createBufferSource();
        bgmSource.buffer = bgmBuffer;
        const rateApplied = audible && trySetPlaybackRate(bgmSource, startRate);
        if (!rateApplied) bgmGain.gain.value = 0;
        if (effectPlayer) effectPlayer.setVolume(audible ? sfxVolume : 0);
        bgmSource.connect(bgmGain);
        const startMediaTime = startChartTime + bgmOffset;
        const nowCtx = audioContext.currentTime;
        if (startMediaTime >= 0) {
          if (startMediaTime < bgmBuffer.duration) bgmSource.start(nowCtx, startMediaTime);
        } else {
          bgmSource.start(nowCtx + (-startMediaTime) / startRate, 0);
        }
        activeBgmGain = bgmGain;
        activeBgmSource = bgmSource;
        liveClockAnchor = { contextTime: nowCtx, chartTime: startChartTime, rate: startRate };
      } else if (audioContext) {
        liveClockAnchor = { contextTime: audioContext.currentTime, chartTime: startChartTime, rate: startRate };
      }
      wallClockAnchor = { perfTime: performance.now(), chartTime: startChartTime, rate: startRate };
      let lastPresentPerf = performance.now();

      while (playing && playbackRun === run && frameIndex < (audioDurationSeconds ? chartFrameCount : 1_000_000)) {
        await waitNextPreviewTick(lastPresentPerf);
        if (!playing || playbackRun !== run) break;

        const rate = currentPlaybackRate();
        const chartTime = audioContext && liveClockAnchor
          ? liveClockAnchor.chartTime + (audioContext.currentTime - liveClockAnchor.contextTime) * liveClockAnchor.rate
          : wallClockAnchor.chartTime + ((performance.now() - wallClockAnchor.perfTime) / 1000) * wallClockAnchor.rate;
        const target = Math.min(1_000_000, Math.floor(Math.max(startChartTime, chartTime) * fps));
        if (target > frameIndex) {
          lastPresentPerf = performance.now();
          if (canDirectPresent) {
            const presented = await presentDirectPreview(target, effectPlayer, chartTime, rate);
            if (!presented) {
              canDirectPresent = false;
              await drawFrame(target, effectPlayer, chartTime, rate);
            }
          } else {
            await drawFrame(target, effectPlayer, chartTime, rate);
          }
        }
      }
      if (playing && playbackRun === run) status = 'Playback finished.';
      void initialRate;
    } catch (reason) {
      if (!playing) status = 'Playback paused.';
      else if (messageOf(reason) === COMPILED_LOGIC_FAULT) {
        await replaceFaultedRenderer().catch((failed: unknown) => { error = messageOf(failed); });
        status = 'Playback stopped. Press play to continue on the interpreter.';
      } else { error = messageOf(reason); status = 'Playback stopped.'; }
    } finally {
      playing = false;
      busy = false;
      liveClockAnchor = null;
      wallClockAnchor = null;
      activeEffectPlayer = undefined;
      activeBgmGain = undefined;
      activeBgmSource = undefined;
      liveAudioContext = undefined;
      previewMaster = undefined;
      try { bgmSource?.stop(); } catch { /* already ended */ }
      effectPlayer?.stop();
      if (audioContext && audioContext.state !== 'closed') {
        await audioContext.close().catch(() => undefined);
      }
      if (restartPlayback) { restartPlayback = false; void togglePlayback(); }
      else preloadPreview();
    }
  }

  function pausePreview() {
    restartPlayback = false;
    frameGeneration++;
    playing = false;
    playbackRun++;
    audioPlayer?.pause();
    client?.cancelPending();
  }

  function cancelWork() { pausePreview(); cancelExport = true; if (exportManager.state.running) exportManager.cancel(); }

  async function exportVideo() {
    if (engineOptionsLoading) return;
    if (exportMode === 'recording') return recordVideo();
    const activeResources = effectiveResourcesFile();
    if (busy || !engineFile || !levelFile || !activeResources) return;
    await refreshResourceSelection();
    if (resourceChoiceProblems().length > 0) {
      error = resourceChoiceProblems().join(' ');
      return;
    }
    busy = true;
    exporting = true;
    error = '';
    warning = '';
    endExportStart = loading.begin('export', 'Starting export…');
    try {
      let fileHandle: FileSystemFileHandle | undefined;
      if (streamToFile && exportPipeline === 'direct') {
        const picker = (window as unknown as { showSaveFilePicker?: (options: unknown) => Promise<FileSystemFileHandle> }).showSaveFilePicker;
        if (!picker) throw new Error('Direct file saving is unavailable in this browser. Disable it to use a bounded download.');
        if (exportPipeline !== 'direct') throw new Error('Direct-to-file output requires a direct encoding path.');
        fileHandle = await picker({ suggestedName: deriveDownloadFilename(exportContainer), types: [{ description: `${exportContainer.toUpperCase()} video`, accept: { [`video/${exportContainer}`]: [`.${exportContainer}`] } }] });
      }
      validateRenderSettings();
      if (mvEnabled && !mvFile && !mvUrl.trim()) throw new Error('MV is enabled. Choose a local video file or enter a remote CORS-enabled video URL.');
      if (replayTouchOverlayActive && !replayTouchTrack) throw new Error(replayTouchFileError || 'The replay touch file is still being decoded. Wait for it to finish, or remove it to export without touches.');
      let activePresentation = presentationFile;
      if (!activePresentation && bundledEngineFile && engineFile === bundledEngineFile) {
        activePresentation = await loadBundledPresentation();
      }
      const exportFiles = { engine: engineFile, level: levelFile, resources: activeResources, skinName: '', resourceSelection: resourceSelectionSnapshot(), nextSekaiSkin: bundledSkinFile, nextSekaiDefaults: bundledDefaultsFile, nextSekaiEngine: bundledEngineFile, pjsekaiBackground: activePjsekaiJacket, pjsekaiBackgroundVersion, bgm: audioFile, presentation: activePresentation, mv: mvFile, mvUrl: mvFile ? undefined : mvUrl.trim() || undefined, replayTouches: replayTouchOverlayActive ? replayTouchFile : null };
      const exportSettings: ExportSettings & { watermarkConfig?: WatermarkRuntimeSettings } = {
        width, height, fps, container: exportContainer, videoCodec: exportCodec, pipeline: exportPipeline,
        start: Number(exportStart), end: Number(exportEnd), bitrate: Number(exportBitrate), audioBitrate: Number(exportAudioBitrate),
        hardwareAcceleration: exportHardware, audio: exportAudio, hud: hudEnabled, hudRenderMode, watermark: watermarkMasterOn, animateScore, presentationDuration,
        entireChart, leadIn: Number(leadIn), tail: Number(endingTail), bgmVolume, sfxVolume, crf: Number(exportCrf),
        playbackSpeed: currentPlaybackRate(),
        audioSpeedMode,
        mvEnabled, mvBrightness: Number(mvBrightness), mvFollowRuntimeBackground,
        replayTouchOverlay: replayTouchOverlayActive,
        ffmpegInputLimitMiB: Number(ffmpegInputLimitMiB),
        renderPrefetch: optInRenderPrefetch,
        compiledFastPath: optInCompiledFastPath,
        backend: backendMode, options: configuredEngineFile === engineFile ? optionValues.map((value, index) => [index, Number(value)]) : [],
        watermarkConfig: $state.snapshot(watermarkSettings),
        chartPresentationJson: stageSettingsJson
      };
      // The export runs on the preview's renderer, so what the preview has not loaded yet is loaded here.
      await ensureFilesLoaded();
      const result = await exportManager.start(exportFiles, exportSettings, base, fileHandle, client);
      if (!fileHandle) downloadBlob(result.blob, deriveDownloadFilename(result.extension));
      exportManager.markDelivered(fileHandle ? 'Selected file finalized' : 'Browser download requested', result.blob.size);
      status = `Saved offline ${result.extension === 'webm' ? 'WebM' : 'MP4'}: ${result.frames} frames, ${result.duration.toFixed(3)} seconds, ${result.codec}${result.audio ? ' + audio' : ''}.`;
      warning = result.warnings.join('\n');
    } catch (reason) {
      error = messageOf(reason);
      status = exportManager.state.telemetry?.diagnostics.watchdog?.kind === 'stall' ? 'Offline export stopped by the watchdog; no file was delivered.' : 'Offline export stopped or cancelled.';
    } finally {
      exporting = false;
      busy = false;
      endExportStart?.();
      endExportStart = null;
    }
  }

  async function recordVideo() {
    if (busy || playing || exporting) return;
    if (!canvas || typeof MediaRecorder === 'undefined' || !HTMLCanvasElement.prototype.captureStream) {
      error = 'This browser does not provide canvas capture and MediaRecorder support.';
      return;
    }

    busy = true;
    exporting = true;
    cancelExport = false;
    error = '';
    let stream: MediaStream | undefined;
    let recorder: MediaRecorder | undefined;
    let recording: Promise<Blob> | undefined;
    let audioContext: AudioContext | undefined;
    let audioDestination: MediaStreamAudioDestinationNode | undefined;
    let audioSource: AudioBufferSourceNode | undefined;
    let audioBuffer: AudioBuffer | undefined;
    let effectPlayer: WatchEffectPlayer | undefined;
    let initialFrame: RenderedPixels | undefined;
    try {
      const outputFps = Math.trunc(Number(fps));
      if (!Number.isInteger(outputFps) || outputFps < 1 || outputFps > 240) {
        throw new Error('Frame rate must be between 1 and 240.');
      }
      const startSeconds = entireChart ? 0 : Math.max(0, Number(exportStart) || 0);
      const seconds = entireChart
        ? Number(exportSeconds)
        : Number.isFinite(Number(exportEnd)) && Number(exportEnd) > startSeconds
          ? Number(exportEnd) - startSeconds
          : Number(exportSeconds);
      if (!Number.isFinite(seconds) || seconds <= 0) {
        throw new Error('Export length must be greater than zero.');
      }
      if (seconds > 600) {
        throw new Error('Browser export length is limited to 600 seconds.');
      }
      const startFrame = Math.floor(startSeconds * outputFps);
      const totalFrames = Math.ceil(seconds * outputFps);
      if (totalFrames > 120_000) {
        throw new Error('This browser export is limited to 120,000 frames. Reduce the duration or frame rate.');
      }

      await ensureFilesLoaded();
      await ensureMvConfigured();
      const effectBindings = client ? await client.effectClipBindings() : [];
      const hasEffectAudio = effectBindings.some((binding) => binding.available);
      if (audioFile || hasEffectAudio) {
        if (typeof AudioContext === 'undefined') {
          throw new Error('This browser cannot decode and mix selected audio.');
        }
        audioContext = new AudioContext();
        audioDestination = audioContext.createMediaStreamDestination();
        await audioContext.resume();
        if (audioFile) audioBuffer = await audioContext.decodeAudioData(await audioFile.arrayBuffer());
        if (hasEffectAudio && client) {
          effectPlayer = await WatchEffectPlayer.create(client, audioContext, audioDestination, (message) => {
            error = message;
          }, sfxVolume, effectClips);
        }
      }

      initialFrame = await drawFrame(startFrame);
      stream = canvas.captureStream(outputFps);
      const audioTrack = audioDestination?.stream.getAudioTracks()[0];
      if (audioTrack) stream.addTrack(audioTrack);
      const mimeTypes = audioTrack
        ? ['video/webm;codecs=vp9,opus', 'video/webm;codecs=vp8,opus', 'video/webm']
        : ['video/webm;codecs=vp9', 'video/webm;codecs=vp8', 'video/webm'];
      const mimeType = mimeTypes
        .find((candidate) => MediaRecorder.isTypeSupported(candidate));
      recorder = mimeType
        ? new MediaRecorder(stream, { mimeType })
        : new MediaRecorder(stream);

      const chunks: Blob[] = [];
      recording = new Promise<Blob>((resolve, reject) => {
        if (!recorder) return reject(new Error('MediaRecorder could not be created.'));
        recorder.ondataavailable = (event) => {
          if (event.data.size > 0) chunks.push(event.data);
        };
        recorder.onerror = () => reject(new Error('WebM recording failed.'));
        recorder.onstop = () => resolve(new Blob(chunks, { type: recorder?.mimeType || 'video/webm' }));
      });
      recorder.start(1000);
      if (effectPlayer && initialFrame) await effectPlayer.dispatch(initialFrame.audioEvents, startSeconds);
      if (audioBuffer && audioContext && audioDestination) {
        audioSource = audioContext.createBufferSource();
        audioSource.buffer = audioBuffer;
        const bgmGain = audioContext.createGain();
        bgmGain.gain.value = bgmVolume;
        audioSource.connect(bgmGain);
        bgmGain.connect(audioDestination);
        const startMediaTime = startSeconds + bgmOffset;
        if (startMediaTime >= 0) {
          if (startMediaTime < audioBuffer.duration) {
            audioSource.start(audioContext.currentTime, startMediaTime);
          }
        } else {
          audioSource.start(audioContext.currentTime - startMediaTime, 0);
        }
      }

      const start = performance.now();
      const framePeriod = 1000 / outputFps;
      for (let index = 1; index < totalFrames; index += 1) {
        await waitUntil(start + index * framePeriod);
        if (cancelExport) break;
        await drawFrame(startFrame + index, effectPlayer, (startFrame + index) / outputFps);
        status = `Recording browser WebM: frame ${index + 1} of ${totalFrames}...`;
      }
      if (!cancelExport) await waitUntil(start + totalFrames * framePeriod);
      if (recorder.state !== 'inactive') recorder.stop();
      const blob = await recording;
      if (blob.size === 0) throw new Error('The browser produced an empty WebM file.');
      downloadBlob(blob, deriveDownloadFilename('webm'));
      status = cancelExport
        ? 'Saved the partial WebM recording requested by Cancel export.'
        : `Saved a ${seconds.toFixed(1)} second browser WebM recording.`;
    } catch (reason) {
      error = messageOf(reason);
      status = 'Video export stopped.';
      if (recorder && recorder.state !== 'inactive') recorder.stop();
      if (recording) await recording.catch(() => undefined);
    } finally {
      try {
        audioSource?.stop();
      } catch {
        // The source may have ended naturally before the recording stopped.
      }
      effectPlayer?.stop();
      if (audioContext && audioContext.state !== 'closed') {
        await audioContext.close().catch(() => undefined);
      }
      stream?.getTracks().forEach((track) => track.stop());
      exporting = false;
      busy = false;
    }
  }

  function waitUntil(deadline: number): Promise<void> {
    return new Promise((resolve) => {
      window.setTimeout(resolve, Math.max(0, deadline - performance.now()));
    });
  }

  function downloadBlob(blob: Blob, name: string) {
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = name;
    document.body.appendChild(link);
    link.click();
    link.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 30_000);
  }

  function validFrame(value: number): number {
    const parsed = Math.trunc(Number(value));
    return Number.isFinite(parsed) ? Math.max(0, Math.min(1_000_000, parsed)) : 0;
  }

  function validateRenderSettings() {
    if (!Number.isInteger(Number(fps)) || Number(fps) < 1 || Number(fps) > 240) {
      throw new Error('Frame rate must be an integer between 1 and 240.');
    }
    if (!Number.isInteger(Number(width)) || !Number.isInteger(Number(height)) || Number(width) < 1 || Number(height) < 1 || Number(width) > 4096 || Number(height) > 4096) {
      throw new Error('Frame dimensions must be integers between 1 and 4096 pixels.');
    }
    if (Number(width) * Number(height) > 16_777_216) {
      throw new Error('The selected frame exceeds the browser pixel limit.');
    }
  }

  function parseEngineOptions(json: string): EngineOption[] {
    const configuration: unknown = JSON.parse(json);
    if (!configuration || typeof configuration !== 'object') return [];
    const options = (configuration as { options?: unknown }).options;
    if (!Array.isArray(options)) return [];
    return options.map((option, index) => {
      if (!option || typeof option !== 'object' || typeof option.def !== 'number' || !Number.isFinite(option.def)) {
        throw new Error(`EngineConfiguration option ${index} has no finite numeric default.`);
      }
      return option as EngineOption;
    });
  }

  async function saveOptionValues() {
    if (!client || !configuredEngineFile || configuredEngineFile !== engineFile) return;
    const overrides: Array<[number, number]> = optionValues.map((value, index) => [index, Number(value)]);
    if (overrides.some(([, value]) => !Number.isFinite(value))) {
      error = 'Engine option values must be finite numbers.';
      return;
    }
    try {
      await client.setEngineOptionOverrides(overrides);
      error = '';
    } catch (reason) {
      error = messageOf(reason);
    }
  }

  function localizeOptionText(value: unknown): string {
    if (typeof value !== 'string') return '';
    if (value.startsWith('##LOCALIZE:')) {
      try {
        const localized = JSON.parse(value.slice('##LOCALIZE:'.length)) as Record<string, unknown>;
        const english = localized.en ?? Object.values(localized)[0];
        return typeof english === 'string' ? english : value;
      } catch {
        return value;
      }
    }
    return value;
  }

  function engineOptionLabel(option: EngineOption, index: number): string {
    if (isNoteSpeedOption(option)) return 'Note speed (engine)';
    const label = localizeOptionText(option.title) || localizeOptionText(option.name);
    return label ? label.replace(/^#(?!#)/, '').replaceAll('_', ' ') : `Engine option ${index + 1}`;
  }

  function isNoteSpeedOption(option: EngineOption): boolean {
    return [option.title, option.name].some((value) => {
      const label = localizeOptionText(value).toLowerCase().replace(/[^a-z0-9]/g, '');
      return label === 'notespeed';
    });
  }

  function optionValueLabel(value: unknown): string {
    return localizeOptionText(value) || String(value);
  }

  function nextAnimationFrame(): Promise<void> {
    return new Promise((resolve) => requestAnimationFrame(() => resolve()));
  }

  function messageOf(value: unknown): string {
    return value instanceof Error ? value.message : String(value);
  }
  function handleWorkspaceKeydown(event: KeyboardEvent): void {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const target = event.target as HTMLElement | null;
    const tag = target?.tagName ?? '';
    const onScrubber = Boolean(target?.hasAttribute('data-player-scrubber'));
    if ((tag === 'INPUT' && !onScrubber) || tag === 'SELECT' || tag === 'TEXTAREA' || target?.isContentEditable) return;
    if (event.ctrlKey || event.altKey || event.metaKey) return;
    if (event.key === 'Escape' && error) {
      error = '';
      return;
    }
    const ready = !engineOptionsLoading && Boolean(engineFile && levelFile && effectiveResourcesFile());
    if (event.key === ' ' && tag !== 'BUTTON') {
      if (!ready || (busy && !playing)) return;
      event.preventDefault();
      void togglePlayback();
    } else if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
      if (!ready || exporting) return;
      event.preventDefault();
      seekBy(event.key === 'ArrowLeft' ? -5 : 5);
    } else if (event.key === ',' || event.key === '.') {
      if (!ready || busy) return;
      event.preventDefault();
      void stepFrame(event.key === ',' ? -1 : 1);
    } else if (event.key === 'Home') {
      if (!ready || (busy && !playing)) return;
      event.preventDefault();
      void restartFromBeginning();
    } else if (event.key === 'End') {
      if (!ready || exporting) return;
      event.preventDefault();
      scrubTo(seekMax);
      scrubEnd();
    } else if (event.key === 'm' || event.key === 'M') {
      event.preventDefault();
      toggleMute();
    } else if (event.key === 'f' || event.key === 'F') {
      event.preventDefault();
      void toggleFullscreen();
    }
  }
</script>

<svelte:window onkeydown={handleWorkspaceKeydown} />

<svelte:head>
  <title>Browser Renderer</title>
  <meta name="description" content="Render a local Sonolus chart with the browser Watch interpreter." />
</svelte:head>

{#if desktopShell}
  <DesktopRenderer />
{:else}
<main class="flex w-full justify-center px-3 py-4 text-slate-900 sm:px-5 sm:py-6 dark:text-slate-100">
  <section class="w-full max-w-[1600px] rounded-2xl border border-sky-900/15 bg-white/95 p-3 shadow-2xl backdrop-blur-md sm:rounded-3xl sm:p-5 lg:p-6 dark:border-sky-100/15 dark:bg-slate-950/90">
    <header class="mb-4 flex flex-wrap items-start justify-between gap-3 border-b border-slate-200/80 pb-3 dark:border-slate-800">
      <div class="min-w-0">
        <p class="m-0 text-[11px] font-bold uppercase tracking-widest text-cyan-800 dark:text-cyan-300">Sono-Renderer</p>
        <h1 class="m-0 text-2xl font-bold tracking-tight sm:text-3xl">Quick Render</h1>
        <p class="m-0 mt-1 max-w-2xl text-xs text-slate-600 sm:text-sm dark:text-slate-300">
          Files stay in your browser. Built-in engine, skin, resources, and HUD are ready.
          <a class="ml-1 underline" href="https://nexint.ca/charts">Renderer by Nexint</a>
        </p>
        <p class="m-0 mt-1 max-w-2xl text-xs text-slate-500 dark:text-slate-400">
          Crediting Sono-Renderer is appreciated, but not strictly required (the watermark suffices as credit).
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2 text-xs">
        <span class="rounded-full border border-slate-300 bg-slate-50 px-2.5 py-1 font-semibold text-slate-700 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-200">
          {usingDirectPreview ? 'WebGPU Direct' : backendMode === 'cpu' ? 'CPU' : backendMode === 'webgpu' ? 'WebGPU' : 'Auto GPU'}
        </span>
        <span class="rounded-full border border-slate-300 bg-slate-50 px-2.5 py-1 font-medium text-slate-600 dark:border-slate-700 dark:bg-slate-900 dark:text-slate-300">
          {width}×{height} · {fps} FPS
        </span>
      </div>
    </header>

    {#if isFirefox}
      <p
        class="mb-4 mt-0 rounded-lg border border-amber-300/80 bg-amber-50/90 px-3.5 py-2 text-xs text-amber-950 sm:text-sm dark:border-amber-700/70 dark:bg-amber-950/40 dark:text-amber-100"
        role="note"
      >
        <strong>Browser performance notice:</strong> Firefox may experience significantly slower rendering and export performance due to browser-specific WebGPU and video processing limitations. For the best performance, we recommend Google Chrome or Microsoft Edge.
      </p>
    {/if}
    <div class="grid min-w-0 grid-cols-1 gap-5 lg:grid-cols-[minmax(0,1fr)_24rem] xl:grid-cols-[minmax(0,1fr)_26rem]">
      <!-- Left: preview, transport, Quick Render check and export action -->
      <div class="flex min-w-0 flex-col gap-3">
        <section class="flex min-w-0 flex-col gap-3" aria-label="Preview" data-preview-section>
        <h2 class="m-0 text-xs font-bold uppercase tracking-wider text-cyan-800 dark:text-cyan-300">Preview</h2>
        <div bind:this={previewContainer} role="group" aria-label="Preview player" onpointermove={wakeControls} onpointerdown={wakeControls} class="relative flex aspect-video w-full items-center justify-center overflow-hidden rounded-xl border border-slate-800/80 bg-slate-950 shadow-inner" class:cursor-none={!showControls}>
          <canvas class="max-h-full max-w-full object-contain" class:block={usingDirectPreview} class:hidden={!usingDirectPreview} bind:this={previewCanvas} width="960" height="540" aria-label="Direct WebGPU preview frame"></canvas>
          <canvas class="max-h-full max-w-full object-contain" class:block={!usingDirectPreview} class:hidden={usingDirectPreview} bind:this={canvas} width="960" height="540" aria-label="Rendered chart frame"></canvas>
          <button type="button" class="absolute inset-0 cursor-[inherit]" tabindex="-1" aria-label="Play or pause preview" onclick={togglePlayback} ondblclick={toggleFullscreen} disabled={!playerReady || (busy && !playing && scrubFrame === null)}></button>
          <div class="absolute inset-x-0 bottom-0 flex flex-col gap-1 bg-gradient-to-t from-black/85 to-transparent px-3 pb-2 pt-6 text-white transition-opacity focus-within:opacity-100" class:opacity-0={!showControls} data-player-controls>
            <input type="range" class="h-4 w-full cursor-pointer accent-cyan-400 disabled:cursor-default" min="0" max={seekMax} step="1" value={scrubFrame ?? frameIndex} oninput={(event) => scrubTo(Number(event.currentTarget.value))} onchange={scrubEnd} aria-label="Seek to frame" aria-valuetext={clockText(scrubFrame ?? frameIndex)} disabled={!playerReady || exporting} data-player-scrubber />
            <div class="flex items-center gap-2 text-xs font-semibold">
              <button class="min-h-9 min-w-16 rounded-md bg-white/15 px-3 font-bold hover:bg-white/25 disabled:opacity-50" onclick={togglePlayback} disabled={engineOptionsLoading || (busy && !playing && scrubFrame === null) || !engineFile || !levelFile || !effectiveResourcesFile()}>
                {playing || scrubResume ? 'Pause' : 'Play'}
              </button>
              <span class="tabular-nums">{clockText(scrubFrame ?? frameIndex)} / {clockText(seekMax)}</span>
              <button type="button" class="ml-auto min-h-9 rounded-md bg-white/15 px-3 hover:bg-white/25" onclick={toggleMute} aria-pressed={previewMuted}>{previewMuted ? 'Unmute' : 'Mute'}</button>
              <input type="range" class="hidden w-24 accent-cyan-400 sm:block" min="0" max="1" step="0.01" bind:value={previewVolume} oninput={() => { previewMuted = false; applyPreviewVolume(); }} aria-label="Preview volume" data-player-volume />
              <button type="button" class="min-h-9 rounded-md bg-white/15 px-3 hover:bg-white/25" onclick={toggleFullscreen} aria-label="Toggle fullscreen preview">{isFullscreen ? 'Exit' : 'Fullscreen'}</button>
            </div>
          </div>
        </div>
        <div class="flex flex-wrap items-center gap-2 rounded-xl border border-slate-200 bg-slate-50/70 p-2.5 dark:border-slate-800 dark:bg-slate-900/50">
          <button class="min-h-11 rounded-lg border border-cyan-900 px-3 py-1.5 text-sm font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={restartFromBeginning} disabled={engineOptionsLoading || (busy && !playing) || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Restart from frame 0">Restart</button>
          <button class="min-h-11 rounded-lg border border-cyan-900 px-3 py-1.5 text-sm font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={() => stepFrame(-1)} disabled={engineOptionsLoading || busy || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Step backward one frame">−1</button>
          <button class="min-h-11 rounded-lg bg-cyan-900 px-4 py-1.5 text-sm font-bold text-white disabled:cursor-wait disabled:opacity-50" onclick={renderFrame} disabled={engineOptionsLoading || (busy && !playing) || playing || !engineFile || !levelFile || !effectiveResourcesFile()}>
            {busy && !playing ? 'Rendering…' : 'Render frame'}
          </button>
          <button class="min-h-11 rounded-lg border border-cyan-900 px-4 py-1.5 text-sm font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={downloadPreviewImage} disabled={!previewFrameShown || engineOptionsLoading || (busy && !playing) || imageSaving} data-download-image>
            {imageSaving ? 'Saving image…' : 'Download image'}
          </button>
          <button class="min-h-11 rounded-lg border border-cyan-900 px-3 py-1.5 text-sm font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={() => stepFrame(1)} disabled={engineOptionsLoading || busy || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Step forward one frame">+1</button>
          <button class="min-h-11 rounded-lg border border-cyan-900 px-3 py-1.5 text-sm font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={() => { frameIndex = seekMax; void seekToFrame(); }} disabled={engineOptionsLoading || busy || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Jump to end">End</button>
          <label class="ml-auto flex items-center gap-1.5 text-xs font-semibold">
            <span class="sr-only">Preview FPS</span>
            <select class="min-h-11 rounded-lg border border-slate-400 bg-white px-2 py-1 text-xs dark:border-slate-600 dark:bg-slate-950" bind:value={previewFpsMode} onchange={persistRenderSettings} aria-label="Preview presentation FPS mode">
              <option value="display">Display</option>
              <option value="30">30 FPS</option>
              <option value="60">60 FPS</option>
              <option value="120">120 FPS</option>
              <option value="uncapped">Uncapped</option>
            </select>
          </label>
        </div>
        <!-- Its own line with a fixed height: a status appearing moves neither the buttons nor what follows. -->
        <div class="-mt-2 min-h-5">
          <LoadingStatus task={$loading.preview ?? $loading.render} />
          <LoadingStatus task={$loading.image} />
        </div>

        <div class="grid gap-3 rounded-xl border border-slate-200 bg-white/70 p-3 sm:grid-cols-2 xl:grid-cols-2 dark:border-slate-800 dark:bg-slate-900/40">
          <label class="grid min-w-0 gap-1 text-xs font-semibold">
            <span>Frame</span>
            <input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2.5 py-1.5 text-sm dark:border-slate-600 dark:bg-slate-950" type="number" min="0" max="1000000" step="1" bind:value={frameIndex} onkeydown={(event) => event.key === 'Enter' && seekToFrame()} disabled={busy} />
          </label>
          <label class="grid min-w-0 gap-1 text-xs font-semibold">
            <span>Speed</span>
            <div class="flex min-w-0 gap-1.5">
              <select class="min-h-10 rounded-lg border border-slate-400 bg-white px-2 text-xs dark:border-slate-600 dark:bg-slate-950" value={PLAYBACK_SPEED_PRESETS.includes(Number(playbackSpeed) as (typeof PLAYBACK_SPEED_PRESETS)[number]) ? Number(playbackSpeed) : ''} onchange={(event) => { const v = Number((event.currentTarget as HTMLSelectElement).value); if (Number.isFinite(v) && v > 0) { playbackSpeed = v; changePlaybackSpeed(); persistRenderSettings(); } }} aria-label="Playback speed preset" disabled={busy && !playing}>
                <option value="">Custom</option>
                {#each PLAYBACK_SPEED_PRESETS as preset}<option value={preset}>{preset}×</option>{/each}
              </select>
              <input class="min-h-10 min-w-0 flex-1 rounded-lg border border-slate-400 px-2 text-xs dark:border-slate-600 dark:bg-slate-950" type="number" min={MIN_PLAYBACK_SPEED} max={MAX_PLAYBACK_SPEED} step="any" bind:value={playbackSpeed} onchange={() => { const check = checkPlaybackSpeed(playbackSpeed); playbackSpeed = check.value; if (check.problem) { error = check.problem; status = check.problem; } changePlaybackSpeed(); persistRenderSettings(); }} aria-label="Custom playback speed" disabled={busy && !playing} />
            </div>
            {#if previewAudioMuted}
              <span class="rounded bg-amber-100 px-2 py-0.5 text-[11px] font-medium text-amber-900 dark:bg-amber-900/40 dark:text-amber-200">Audio muted ({previewAudioRateRange.min}–{previewAudioRateRange.max}×)</span>
            {/if}
          </label>
          </div>
        </section>
        <section class="flex flex-wrap items-center gap-2.5 rounded-xl border border-emerald-800/30 bg-emerald-50/40 p-3 dark:border-emerald-300/20 dark:bg-emerald-950/20" aria-label="Export" data-export-section>
          <h2 class="m-0 w-full text-xs font-bold uppercase tracking-wider text-emerald-900 dark:text-emerald-200">Export</h2>
          {#if changedFromDefault.length > 0}
            <p class="m-0 w-full text-sm text-slate-700 dark:text-slate-200" data-changed-settings>Changed from default: {changedFromDefault.join(', ')}. Reset a control with its Reset button.</p>
          {/if}
          <button class="min-h-11 rounded-lg bg-emerald-800 px-5 py-2 text-sm font-bold text-white disabled:opacity-50" onclick={exportVideo} disabled={busy || !renderReady}>
            {exporting ? 'Exporting…' : exportMode === 'offline' ? `Export offline ${exportContainer === 'webm' ? 'WebM' : 'MP4'}` : 'Record real-time WebM'}
          </button>
          <LoadingStatus task={$loading.export} />
          {#if exporting}
            <button class="min-h-11 rounded-lg border border-red-700 px-4 py-2 text-sm font-bold text-red-800 dark:text-red-300" onclick={cancelWork}>
              Cancel export
            </button>
          {/if}
          {#if busy && !exporting && !playing}
            <button class="min-h-11 rounded-lg border border-red-700 px-4 py-2 text-sm font-bold text-red-800 dark:text-red-300" onclick={cancelWork}>Cancel rendering</button>
          {/if}
          {#if lastExport && lastExport.blob.size > 0 && !exporting}
            <button class="min-h-11 rounded-lg border border-slate-400 px-4 py-2 text-sm font-semibold dark:border-slate-600" onclick={() => lastExport && downloadBlob(lastExport.blob, deriveDownloadFilename(lastExport.extension))}>Download last export</button>
          {/if}
          <span class="ml-auto text-xs text-slate-600 dark:text-slate-300">{exportMode === 'offline' && entireChart ? 'Entire chart' : `${exportStart}–${exportEnd} s`} · offset {bgmOffset.toFixed(3)} s</span>
          {#if exporting && exportTelemetry}
            <div class="w-full pt-1 text-xs" aria-live="polite">
              <p class="m-0 font-semibold">Exporting: {exportTelemetry.phase} · step {exportTelemetry.workflowStep}/{exportTelemetry.workflowSteps} · frame {exportTelemetry.frames}/{exportTelemetry.totalFrames || 'preparing'}</p>
              <progress class="mt-1 w-full" value={exportTelemetry.frameProgress} max="1"></progress>
            </div>
          {/if}
        </section>
        <QuickRenderPanel checks={preflight} summary={renderSummary} ready={renderReady} onCheckInputs={checkInputs} />
        <div class="grid gap-1.5 text-xs text-slate-600 dark:text-slate-300">
          {#each Object.entries($loading) as [key, task] (key)}{#if task && statusAreaKeys.includes(key)}<LoadingStatus {task} />{/if}{/each}
          <p class="m-0 min-h-5 text-sm text-slate-700 dark:text-slate-200" aria-live="polite">{status}</p>
          {#if backendDiagnostic}<p class="m-0 break-words">{backendDiagnostic}</p>{/if}
          {#if frameTimings}<p class="m-0 text-slate-500">Watch eval: {frameTimings.evaluationMs.toFixed(1)} ms · Raster/readback: {frameTimings.rasterMs.toFixed(1)} ms · Present: {frameTimings.presentationMs?.toFixed(1)} ms</p>{/if}
          {#if presentationState?.scoring_status}<p class="m-0">{presentationState.scoring_status}</p>{/if}
          {#if presentationState?.diagnostics?.length}<p class="m-0 text-amber-800 dark:text-amber-300">{presentationState.diagnostics.join(' · ')}</p>{/if}
          {#if warning}
            <p class="m-0 whitespace-pre-line break-words rounded-lg border border-amber-300 bg-amber-50 p-3 text-amber-900 dark:border-amber-700 dark:bg-amber-950/40 dark:text-amber-200" role="status">{warning}</p>
          {/if}
          {#if error}
            <div class="flex flex-wrap items-center justify-between gap-2 rounded-lg bg-red-50 p-3 text-red-800 dark:bg-red-950/40 dark:text-red-200" role="alert">
              <p class="m-0 break-words">{error}</p>
              <button type="button" class="rounded-lg border border-red-700 px-3 py-1 text-xs font-semibold dark:border-red-400" onclick={() => { error = ''; }}>Dismiss</button>
            </div>
          {/if}
          {#if summary}
            <p class="m-0">
              {summary.entities} entities · {summary.active_entities} active · {summary.skin_draws} skin ·
              {summary.particle_draws} particle · {summary.audio_effect_events} audio · {summary.vm_evaluations} VM evals
            </p>
            <p class="m-0 text-[11px] text-slate-500">
              Inactive: {summary.unsupported.map((feature) => feature === 'web_gpu' ? 'GPU rasterization (CPU used)' : feature === 'runtime_ui_composition' ? 'Presentation HUD' : feature).join(' · ')}
            </p>
          {/if}
          <p class="m-0 text-[11px] text-slate-400 dark:text-slate-500">Shortcuts: Space play/pause · ←/→ 5 seconds · , . one frame · Home/End jump · M mute · F fullscreen · Esc dismiss error</p>
        </div>
      </div>
      <!-- Right: grouped settings. Everyday use needs sections 1 and 2; 3 and 4 hold looks and expert controls. -->
      <aside class="grid min-w-0 grid-cols-1 content-start gap-3" aria-label="Render settings">
        <p class="m-0 rounded-xl border border-cyan-800/30 bg-cyan-50/50 p-3 text-sm text-slate-800 dark:border-cyan-200/20 dark:bg-cyan-950/20 dark:text-slate-100" data-how-to><strong>How to make a video:</strong> choose a level, optionally add music and a background, check the preview, then export.</p>
        <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="inputs" bind:open={chartSectionOpen}>
          <summary class="cursor-pointer text-lg font-bold">1. Inputs <span class="ml-2 text-sm font-normal text-slate-500">Level, music, background and optional MV</span></summary>
          <div class="mt-4 grid gap-4">
      <label class="grid gap-2 font-semibold">
        <span>Level</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".json,.gz,.zip,.nsld,application/json,application/zip" onchange={(event) => chooseFile(event, 'level')} disabled={busy || Boolean($loading.level)} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{levelFile ? `Selected: ${levelFile.name}` : 'LevelData JSON, gzip JSON, or a level ZIP'}</small>
        <LoadingStatus task={$loading.level} />
      </label>
      <label class="grid gap-2 font-semibold">
        <span>Music / BGM</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept="audio/*" onchange={chooseAudio} disabled={busy} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{audioFile ? `Selected: ${audioFile.name}` : 'Optional'}</small>
        <LoadingStatus task={$loading.bgm} />
      </label>
          {#if audioUrl}
            <audio class="w-full" controls bind:this={audioPlayer} src={audioUrl} onloadedmetadata={() => { if (audioPlayer && Number.isFinite(audioPlayer.duration) && audioPlayer.duration > 0) audioDurationSeconds = audioPlayer.duration; }}>
              Audio playback is not supported by this browser.
            </audio>
          {/if}
      {#if pjsekaiSupported}
        <div class="grid min-w-0 gap-2 font-semibold" data-background-control>
          <label class="grid min-w-0 gap-2 font-semibold">
            <span>Background</span>
            <select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 font-normal dark:bg-slate-900" value={pjsekaiBackgroundEnabled ? 'generated' : 'default'} onchange={(event) => { pjsekaiBackgroundEnabled = event.currentTarget.value === 'generated'; onPjsekaiToggle(); summary = null; error = ''; }} disabled={busy || !bundledDefaultsFile} data-pjsekai-toggle>
              <option value="default">Default background</option>
              <option value="generated">Generated from a square image</option>
            </select>
          </label>
          <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Generated backgrounds work with the Next SEKAI default background only. Choosing None or another background in Advanced &gt; Custom resources uses the normal background instead.</small>
          {#if pjsekaiBackgroundEnabled}
            <label class="grid min-w-0 gap-2 font-semibold"><span>Square image for the background</span>
              <input class="w-full rounded-lg border border-slate-400 bg-white p-3 font-normal dark:bg-slate-900" type="file" accept={PJSEKAI_JACKET_ACCEPT} onchange={(event) => { pjsekaiJacketFile = event.currentTarget.files?.[0] ?? null; summary = null; error = ''; }} disabled={busy} data-pjsekai-jacket />
            </label>
            <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{pjsekaiJacketFile ? `Selected: ${pjsekaiJacketFile.name}` : 'No image chosen'}</small>
            <label class="grid min-w-0 gap-2 font-semibold"><span>Generated background look</span>
              <select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 font-normal dark:bg-slate-900" bind:value={pjsekaiBackgroundVersion} onchange={refreshWatermarkPreview} disabled={busy} data-pjsekai-version>
                <option value="v3">v3 (new UI, default)</option>
                <option value="v1">v1 (old UI)</option>
              </select>
            </label>
            <LoadingStatus task={$loading.resources} class="min-h-5" />
            <LoadingStatus task={$loading.jacket} />
          {/if}
        </div>
      {/if}
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="mv" bind:open={mvDetailsOpen}>
        <summary class="cursor-pointer font-semibold">Music video (optional)</summary>
      <section class="mt-3 grid grid-cols-1 gap-3" aria-label="Music video background">
        <label class="grid gap-2 font-semibold">
          <span>Local MV video (optional)</span>
          <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept="video/*,.mp4,.webm,.mov,.mkv" onchange={chooseMv} disabled={busy} />
          <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{mvFile ? `Selected: ${mvFile.name}` : 'Choose a local video; decoding stays in the renderer worker.'}</small>
          <LoadingStatus task={$loading.mv} />
        </label>
        <label class="grid gap-2 font-semibold">
          <span>Remote MV URL (optional)</span>
          <input class="w-full min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="url" placeholder="https://media.example/video.mp4" bind:value={mvUrl} oninput={() => { mvFile = null; }} onchange={refreshMvPreview} disabled={busy} />
          <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Remote servers must allow cross-origin media reads and byte-range requests.</small>
        </label>
        <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={mvEnabled} onchange={refreshMvPreview} disabled={busy} />Use MV as the background layer</label>
        <div class="max-w-xl">
          <RangeField label="MV brightness" min={0} max={200} step={1} defaultValue={100} unit="%" bind:value={mvBrightness} onchange={refreshMvPreview} aria-label="MV brightness" disabled={busy || !mvEnabled} />
        </div>
        <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={mvFollowRuntimeBackground} onchange={refreshMvPreview} disabled={busy || !mvEnabled} />Follow Watch Runtime Background rotation</label>
        <p class="m-0 text-sm text-slate-600 dark:text-slate-300">Follows chart time. The video’s audio is ignored.</p>
      </section>
      </details>
          </div>
        </details>

        <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="output" bind:open={exportOptionsOpen}>
          <summary class="cursor-pointer text-lg font-bold">2. Output <span class="ml-2 text-sm font-normal text-slate-500">{width}×{height}, {fps} FPS</span></summary>
          <div class="mt-4 grid gap-4">
            <div class="grid gap-2" data-output-presets>
              <div class="flex flex-wrap items-center gap-1.5" role="group" aria-label="Output preset">
                <span class="w-full text-xs font-semibold">Preset</span>
                {#each outputPresets as preset (preset.name)}
                  <button type="button" class={chipClass} aria-pressed={width === preset.width && height === preset.height && fps === preset.fps && exportBitrate === preset.bitrate} onclick={() => { customSize = false; customRate = false; width = preset.width; height = preset.height; fps = preset.fps; exportBitrate = preset.bitrate; summary = null; persistRenderSettings(); }} disabled={busy}>{preset.name} · {Math.min(preset.width, preset.height)}p{preset.fps}</button>
                {/each}
              </div>
            </div>
            <div class="grid min-w-0 gap-3 sm:grid-cols-2">
              <label class="grid min-w-0 gap-1 text-xs font-semibold">
                <span>Resolution</span>
                <select class="min-h-10 rounded-lg border border-slate-400 bg-white px-2 text-sm dark:border-slate-600 dark:bg-slate-950" value={sizeChoice} onchange={(event) => { const size = outputSizes.find((item) => item.name === event.currentTarget.value); customSize = !size; if (size) { width = size.width; height = size.height; summary = null; persistRenderSettings(); } }} disabled={busy}>
                  {#each outputSizes as size (size.name)}<option value={size.name}>{size.name} ({size.width}×{size.height})</option>{/each}
                  <option value="custom">Custom…</option>
                </select>
              </label>
              <label class="grid min-w-0 gap-1 text-xs font-semibold">
                <span>Frame rate</span>
                <select class="min-h-10 rounded-lg border border-slate-400 bg-white px-2 text-sm dark:border-slate-600 dark:bg-slate-950" value={rateChoice} onchange={(event) => { const rate = Number(event.currentTarget.value); customRate = !rate; if (rate) { fps = rate; summary = null; persistRenderSettings(); } }} disabled={busy}>
                  {#each outputFrameRates as rate (rate)}<option value={String(rate)}>{rate} FPS</option>{/each}
                  <option value="custom">Custom…</option>
                </select>
              </label>
              {#if sizeChoice === 'custom'}
                <div class="grid min-w-0 grid-cols-2 gap-1.5">
                  <label class="grid min-w-0 gap-1 text-xs font-semibold">
                    <span>Custom width</span>
                    <input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2 text-sm dark:border-slate-600 dark:bg-slate-950" type="number" min="1" max="4096" step="1" bind:value={width} onchange={() => { customSize = true; persistRenderSettings(); }} disabled={busy} />
                  </label>
                  <label class="grid min-w-0 gap-1 text-xs font-semibold">
                    <span>Custom height</span>
                    <input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2 text-sm dark:border-slate-600 dark:bg-slate-950" type="number" min="1" max="4096" step="1" bind:value={height} onchange={() => { customSize = true; persistRenderSettings(); }} disabled={busy} />
                  </label>
                </div>
              {/if}
              {#if rateChoice === 'custom'}
                <label class="grid min-w-0 gap-1 text-xs font-semibold">
                  <span>Custom frame rate</span>
                  <input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2.5 py-1.5 text-sm dark:border-slate-600 dark:bg-slate-950" type="number" min="1" max="240" step="1" bind:value={fps} onchange={() => { customRate = true; persistRenderSettings(); }} disabled={busy} />
                </label>
              {/if}
            </div>
            <div class="export-controls flex flex-wrap items-end gap-3">
              {#if exportMode === 'offline'}
        <label class="grid gap-2 font-semibold"><span>Container</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportContainer} onchange={() => { exportContainerChosen = true; exportCodec = exportContainer === 'mp4' ? 'avc' : 'vp9'; exportPipeline = 'direct'; persistRenderSettings(); }} disabled={busy}><option value="webm">WebM</option><option value="mp4">MP4</option></select></label>
        <label class="grid w-40 gap-2 font-semibold"><span>Video bitrate</span><select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={exportBitrate} onchange={persistRenderSettings} disabled={busy}><option value={2000000}>2 Mbps</option><option value={6000000}>6 Mbps</option><option value={12000000}>12 Mbps</option><option value={24000000}>24 Mbps</option></select></label>
        <label class="flex items-center gap-2"><input type="checkbox" bind:checked={entireChart} onchange={persistRenderSettings} disabled={busy} />Export Entire Chart</label>
        <label class="grid w-32 gap-2 font-semibold"><span>Start (seconds)</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900 disabled:opacity-50" type="number" min="0" step="0.001" bind:value={exportStart} disabled={busy || entireChart} /></label>
        <label class="grid w-32 gap-2 font-semibold"><span>End (seconds)</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900 disabled:opacity-50" type="number" min="0.001" step="0.001" bind:value={exportEnd} disabled={busy || entireChart} /></label>
        {#if entireChart}
          <label class="grid w-32 gap-2"><span>Lead-in (seconds)</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="30" step="0.1" bind:value={leadIn} disabled={busy} /></label>
          <label class="grid w-32 gap-2"><span>Ending tail (seconds)</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="30" step="0.1" bind:value={endingTail} disabled={busy} /></label>
          <p class="m-0 text-sm">Uses proven Watch schedules, decoded audio tails, then the ending tail. Indeterminate engines require a manual end. Lead-in holds the initial frame.</p>
        {/if}
        <label class="flex items-center gap-2"><input type="checkbox" bind:checked={exportAudio} onchange={persistRenderSettings} disabled={busy} />Include audio ({exportContainer === 'mp4' ? 'AAC' : 'Opus'})</label>
        <label class="grid gap-2 font-semibold">
          <span>Audio speed mode</span>
          <select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={audioSpeedMode} onchange={persistRenderSettings} disabled={busy}>
            <option value="preserve-pitch">Preserve pitch (default)</option>
            <option value="pitch-shift">Pitch shift (linear resample)</option>
            <option value="mute">Mute</option>
          </select>
        </label>
        <p class="m-0 w-full text-xs text-slate-600 dark:text-slate-300">
          Est. output: {speedEstimate.outputDuration.toFixed(2)} s · {speedEstimate.frames.toLocaleString()} frames · Δwatch {speedEstimate.deltaWatch.toFixed(6)} s · PCM {(speedEstimate.pcmBytes / 1048576).toFixed(1)} MiB
        </p>
        {#if speedEstimate.largePcm}
          <p class="m-0 w-full text-xs font-medium text-amber-800 dark:text-amber-300">Warning: projected uncompressed PCM exceeds 512 MiB. Consider Mute or a partial-range export.</p>
        {/if}
              {:else}
      <label class="grid w-44 gap-2 font-semibold">
        <span>WebM length (seconds)</span>
        <input class="rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0.1" max="600" step="0.1" bind:value={exportSeconds} disabled={busy} />
      </label>
              {/if}
      {#if width * height >= 8294400 && !streamToFile}<p class="text-sm text-amber-800 dark:text-amber-300">4K output can require substantial browser memory. Direct file saving avoids retaining the whole compressed download; reduce resolution or bitrate if resource limits are reached.</p>{/if}
            </div>
      {#if exportTelemetry}
        <div class="w-full text-sm" aria-live="polite" data-export-telemetry data-export-phase={exportTelemetry.phase}>
          <p class="font-semibold">Export phase: {exportTelemetry.phase} · workflow step {exportTelemetry.workflowStep}/{exportTelemetry.workflowSteps}</p>
          <label class="block">Rendered frames: {exportTelemetry.frames}/{exportTelemetry.totalFrames || 'preparing'}
            <progress class="w-full" value={exportTelemetry.frameProgress} max="1"></progress>
          </label>
          <p>Chart time {exportTelemetry.chartTime.toFixed(3)} s · render rate {exportTelemetry.throughput.toFixed(1)} FPS · elapsed {(exportTelemetry.elapsedMs / 1000).toFixed(1)} s · {exportTelemetry.etaSeconds === null ? (exportTelemetry.frames >= exportTelemetry.totalFrames && exportTelemetry.totalFrames > 0 ? 'Frame rendering complete; post-processing remains. No total-time estimate is available.' : 'Frame render estimate unavailable.') : `frame render remaining ${exportTelemetry.etaSeconds.toFixed(1)} s`} · phase elapsed {(exportTelemetry.phaseElapsedMs / 1000).toFixed(1)} s</p>
          {#if exportTelemetry.phaseProgress !== null}<p>Current phase progress: {(exportTelemetry.phaseProgress * 100).toFixed(1)}%</p>{/if}
          <p>Worker: {exportTelemetry.workerStatus} · encoded output { (exportTelemetry.outputBytes / 1048576).toFixed(1)} MiB</p>
          {#if exportTelemetry.message}<p>{exportTelemetry.message}</p>{/if}
          <p>Encoder queues: video {exportTelemetry.diagnostics.videoQueueSize ?? 0}, audio {exportTelemetry.diagnostics.audioQueueSize ?? 0}; pending mux writes {exportTelemetry.diagnostics.pendingMuxWrites ?? 0}.</p>
          {#if exportTelemetry.diagnostics.ffmpegStatus}<p>FFmpeg: {exportTelemetry.diagnostics.ffmpegStatus}{#if exportTelemetry.diagnostics.ffmpegProgressSeconds !== undefined} · processed {exportTelemetry.diagnostics.ffmpegProgressSeconds.toFixed(2)} s{/if}{#if exportTelemetry.diagnostics.ffmpegInputBytes !== undefined} · input {(exportTelemetry.diagnostics.ffmpegInputBytes / 1048576).toFixed(1)} MiB{/if}{#if exportTelemetry.diagnostics.ffmpegOutputBytes !== undefined} · output {(exportTelemetry.diagnostics.ffmpegOutputBytes / 1048576).toFixed(1)} MiB{/if}</p>{/if}
          {#if exportTelemetry.diagnostics.ffmpegInitializationStage}
            <p>FFmpeg initialization: {exportTelemetry.diagnostics.ffmpegInitializationStage} · {((exportTelemetry.diagnostics.ffmpegInitializationElapsedMs ?? 0) / 1000).toFixed(1)} s</p>
            {#if exportTelemetry.diagnostics.ffmpegWorkerUrl}<p class="break-all">FFmpeg worker: {exportTelemetry.diagnostics.ffmpegWorkerUrl}</p>{/if}
            {#if exportTelemetry.diagnostics.ffmpegInitializationError}<p class="break-all text-red-700 dark:text-red-300" role="status">{exportTelemetry.diagnostics.ffmpegInitializationError}</p>{/if}
            {#if exportTelemetry.diagnostics.ffmpegInitializationTrace?.length}<details><summary class="cursor-pointer">FFmpeg initialization trace ({exportTelemetry.diagnostics.ffmpegInitializationTrace.length} events)</summary><ol class="list-decimal pl-5">{#each exportTelemetry.diagnostics.ffmpegInitializationTrace as event}<li class="break-all">{(event.elapsedMs / 1000).toFixed(2)} s · {event.stage}{#if event.status !== undefined} · HTTP {event.status}{/if}{#if event.url} · {event.url}{/if}{#if event.error} · {event.error}{/if}{#if event.detail} · {event.detail}{/if}</li>{/each}</ol></details>{/if}
          {/if}
          {#if exportTelemetry.diagnostics.rendererWasmBytes}<p>Renderer WASM linear memory: {(exportTelemetry.diagnostics.rendererWasmBytes / 1048576).toFixed(1)} MiB.</p>{/if}
          {#if exportTelemetry.diagnostics.mvDecodeMs !== undefined}<p>MV decode: {(exportTelemetry.diagnostics.mvDecodeMs / 1000).toFixed(2)} s; MV frame conversion/compositing: {((exportTelemetry.diagnostics.mvCompositeMs ?? 0) / 1000).toFixed(2)} s; latest RGBA frame transfer: {((exportTelemetry.diagnostics.mvFrameBytes ?? 0) / 1048576).toFixed(2)} MiB; only the current video frame is retained.</p>{/if}
          {#if exportTelemetry.diagnostics.ffmpegWasmBytes}<p>FFmpeg WASM linear memory: {(exportTelemetry.diagnostics.ffmpegWasmBytes / 1048576).toFixed(1)} MiB. This is FFmpeg's allocated linear memory, not renderer memory.</p>{/if}
          {#if exportTelemetry.diagnostics.ffmpegEstimatedWorkingSetBytes}<p>FFmpeg projected staged working set: {(exportTelemetry.diagnostics.ffmpegEstimatedWorkingSetBytes / 1048576).toFixed(0)} MiB. This estimate covers multiple full-buffer copies and is separate from the FFmpeg WASM heap reading.</p>{/if}
          {#if exportTelemetry.diagnostics.jsHeapBytes}<p>Export worker JavaScript heap: {(exportTelemetry.diagnostics.jsHeapBytes / 1048576).toFixed(1)} MiB when this browser exposes the measurement.</p>{/if}
          {#if exportTelemetry.diagnostics.watchdogWarnings}<p role="status">Watchdog recorded {exportTelemetry.diagnostics.watchdogWarnings} observation(s). The job remains active unless a stall is reported below.</p>{/if}
          {#if exportTelemetry.diagnostics.watchdog}{@const watchdogRecord = exportTelemetry.diagnostics.watchdog}<p role="status" class="break-all {watchdogRecord.kind === 'stall' ? 'text-red-700 dark:text-red-300' : ''}">{watchdogRecord.kind === 'stall' ? 'Watchdog stopped this export' : 'Watchdog observation'}: {watchdogRecord.reason} in {watchdogRecord.phase} ({watchdogRecord.backend}) · elapsed {(watchdogRecord.elapsedMs / 1000).toFixed(1)} s · last progress {watchdogRecord.lastProgressMs < 0 ? 'none' : `${(watchdogRecord.lastProgressMs / 1000).toFixed(1)} s after phase entry`} · expected {(watchdogRecord.expectedMs / 1000).toFixed(1)} s · action {watchdogRecord.action}</p>{/if}
          {#if exportTelemetry.phaseTimingsMs}<p>Phase times (seconds): {Object.entries(exportTelemetry.phaseTimingsMs).map(([phase, ms]) => `${phase} ${((ms ?? 0) / 1000).toFixed(1)}`).join(' · ')}</p>{/if}
          {#if exportTelemetry.diagnostics.deliveryStatus}<p>File delivery: {exportTelemetry.diagnostics.deliveryStatus} · {(exportTelemetry.diagnostics.deliveredBytes ?? 0) / 1048576} MiB</p>{/if}
        </div>
      {/if}
            <details class="rounded-lg border border-slate-300 p-3 dark:border-slate-700" data-settings-section="export-advanced" bind:open={exportAdvancedOpen}>
              <summary class="cursor-pointer font-semibold">Advanced output options <span class="ml-2 text-sm font-normal text-slate-500">Export method, codec, encoder and file saving</span></summary>
            <fieldset class="mt-3 grid gap-2 rounded-lg border border-slate-300 p-3 dark:border-slate-700">
              <legend class="px-1 text-sm font-semibold">Chart stages (off by default)</legend>
              <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={stageIntroOn} disabled={busy} />Intro stage before the chart</label>
              <label class="grid max-w-xs gap-1 text-sm font-semibold"><span>Intro length (seconds)</span><input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2.5 py-1.5 text-sm dark:bg-slate-950" type="number" min="0" max="30" step="0.5" bind:value={stageIntroSeconds} disabled={busy || !stageIntroOn} /></label>
              <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={stageResultsOn} disabled={busy} />Results stage after the chart</label>
              <label class="grid max-w-xs gap-1 text-sm font-semibold"><span>Results length (seconds)</span><input class="min-h-10 min-w-0 rounded-lg border border-slate-400 px-2.5 py-1.5 text-sm dark:bg-slate-950" type="number" min="0" max="30" step="0.5" bind:value={stageResultsSeconds} disabled={busy || !stageResultsOn} /></label>
              <p class="m-0 text-sm text-slate-600 dark:text-slate-300">The preview timeline and export both include enabled stages. Preview playback is paused while a stage is enabled; scrub the timeline instead.</p>
            </fieldset>
              <div class="export-controls mt-3 flex flex-wrap items-end gap-3">
      <label class="grid gap-2 font-semibold">
        <span>Export mode</span>
        <select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={exportMode} disabled={busy}>
          <option value="offline" disabled={!webCodecsSupported}>Offline WebCodecs {exportContainer.toUpperCase()}{!webCodecsSupported ? ' (unavailable)' : ''}</option>
          <option value="recording">Real-time recording fallback</option>
        </select>
      </label>
      {#if !webCodecsSupported}
        <p class="m-0 w-full text-sm text-amber-800 dark:text-amber-300">WebCodecs VideoEncoder is unavailable in this browser. Real-time recording fallback is selected.</p>
      {/if}
                {#if exportMode === 'offline'}
        <label class="grid gap-2 font-semibold"><span>Video codec</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportCodec} onchange={() => { exportContainerChosen = true; persistRenderSettings(); }} disabled={busy}>{#if exportContainer === 'mp4'}<option value="avc">H.264 (capability checked)</option>{:else}<option value="vp9">VP9 with VP8 fallback</option><option value="vp8">VP8</option>{/if}</select></label>
        <label class="grid gap-2 font-semibold"><span>Encoding path</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportPipeline} onchange={persistRenderSettings} disabled={busy}><option value="direct">WebCodecs + direct mux</option><option value="ffmpeg-remux">WebCodecs + FFmpeg remux (no re-encode)</option>{#if exportContainer === 'mp4'}<option value="ffmpeg-audio">WebCodecs H.264 + FFmpeg AAC (video copy)</option><option value="ffmpeg-software">FFmpeg software H.264/AAC compatibility (slower)</option>{/if}</select></label>
        {#if exportPipeline !== 'direct'}
          <label class="grid gap-2 font-semibold"><span>FFmpeg input ceiling</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={ffmpegInputLimitMiB} onchange={persistMvSettings} disabled={busy}><option value={128}>128 MiB</option><option value={256}>256 MiB</option><option value={512}>512 MiB</option><option value={1024}>1 GiB</option></select></label>
          <p class="m-0 max-w-3xl text-sm text-amber-800 dark:text-amber-300">This encoding path loads the 32 MB FFmpeg WASM module. It is checked before rendering starts so unreachable assets fail fast. Input ceiling is configurable up to 1 GiB; FFmpeg/WASM stages input, output, and MP4 normalization in memory, and a projected working-set guard can reject unsafe allocations before rendering.</p>
        {/if}
        <label class="grid gap-2 font-semibold"><span>Encoder preference</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportHardware} onchange={persistRenderSettings} disabled={busy}><option value="no-preference">Automatic</option><option value="prefer-hardware">Prefer hardware</option><option value="prefer-software">Prefer software</option></select></label>
        <label class="grid w-36 gap-2"><span>Audio bitrate</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportAudioBitrate} onchange={persistRenderSettings} disabled={busy}><option value={128000}>128 kbps</option><option value={192000}>192 kbps</option><option value={256000}>256 kbps</option></select></label>
        {#if exportPipeline === 'ffmpeg-software'}<label class="grid w-28 gap-2"><span>H.264 CRF</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="51" bind:value={exportCrf} onchange={persistRenderSettings} disabled={busy} /></label>{/if}
        {#if exportPipeline === 'direct'}<label class="flex items-center gap-2"><input type="checkbox" bind:checked={streamToFile} disabled={busy || !savePickerSupported} />Stream to selected file{savePickerSupported ? '' : ' (unavailable in this browser)'}</label>{/if}
                {/if}
      <p class="m-0 text-sm text-slate-600 dark:text-slate-300">{exportMode === 'offline' ? 'Offline export keeps frame timing fixed. Reloading the page stops it.' : 'Real-time recording may drop or repeat frames under load.'}</p>
              </div>
            </details>
          </div>
        </details>

        <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="look" bind:open={previewSectionOpen}>
          <summary class="cursor-pointer text-lg font-bold">3. Look &amp; sound <span class="ml-2 text-sm font-normal text-slate-500">Note speed, watermark, HUD and volume</span></summary>
          <div class="mt-4 grid min-w-0 grid-cols-1 gap-4">
          {#if engineFile && configuredEngineFile === engineFile && engineOptions.length > 0 && noteSpeedIndex >= 0 && engineOptions[noteSpeedIndex].type === 'slider'}
            {@const noteSpeedOption = engineOptions[noteSpeedIndex]}
            <div class="mt-3 grid grid-cols-1 gap-2 rounded-lg border border-cyan-800/30 bg-white p-3 dark:border-cyan-200/20 dark:bg-slate-950">
              <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Controls chart note travel speed. Playback speed only changes preview timing and audio.</small>
              <RangeField label="Note Speed (engine)" min={noteSpeedOption.min ?? 0} max={noteSpeedOption.max ?? 1} step={noteSpeedOption.step ?? 0.01} defaultValue={noteSpeedOption.def} bind:value={optionValues[noteSpeedIndex]} onchange={saveOptionValues} disabled={busy} aria-label={localizeOptionText(noteSpeedOption.title ?? noteSpeedOption.name ?? 'Note speed')} />
              {#if noteSpeedOption.description}<small class="text-xs font-normal text-slate-600 dark:text-slate-300">{localizeOptionText(noteSpeedOption.description)}</small>{/if}
            </div>
          {/if}
          <label class="grid min-w-0 gap-2 font-semibold"><span>Watermark mode</span><select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" value={watermarkModeSelection} onchange={(event) => setWatermarkMode(event.currentTarget.value)} disabled={busy} data-watermark-mode><option value="default">Attribution (default)</option><option value="custom_with_default">Attribution and moving text</option><option value="custom_only">Moving text only (hide attribution)</option><option value="none">Off</option></select></label>
          <LoadingStatus task={$loading.watermark} class="min-h-5" />
          {#if watermarkRuntimeSupported === false}
            <p class="m-0 text-sm text-amber-800 dark:text-amber-300" role="status">Watermark text and size need a renderer update. Until the renderer WASM is rebuilt (npm --prefix web run renderer:wasm), the default attribution is used.</p>
          {:else if watermarkControlsError}
            <p class="m-0 text-sm text-red-700 dark:text-red-300" role="alert">{watermarkControlsError}</p>
          {/if}
          <label class="flex min-h-11 min-w-0 items-center gap-3"><input type="checkbox" bind:checked={hudEnabled} onchange={persistRenderSettings} disabled={busy || !effectivePresentationFile()} />Show presentation HUD</label>
          <div class="max-w-xl">
            <RangeField label="Music volume" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={defaultSettingValue<number>('bgmVolume')} bind:value={bgmVolume} oninput={updateLiveBgmVolume} onchange={persistRenderSettings} aria-label="Background music volume" disabled={busy && !playing} />
          </div>
          <div class="max-w-xl">
            <RangeField label="Watch SFX volume" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={defaultSettingValue<number>('sfxVolume')} bind:value={sfxVolume} oninput={updateLiveSfxVolume} onchange={persistRenderSettings} aria-label="Watch sound effects volume" disabled={busy && !playing} />
          </div>

          <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="more-look" bind:open={moreLookOpen}>
            <summary class="cursor-pointer font-semibold">More look options <span class="ml-2 text-sm font-normal text-slate-500">Rendering backend, HUD mode, attribution size and opacity, moving text, score animation</span></summary>
            <div class="mt-3 grid min-w-0 grid-cols-1 gap-4">
          <label class="grid min-w-0 gap-2 font-semibold"><span>Rendering backend</span><select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={backendMode} onchange={persistRenderSettings} disabled={busy}><option value="auto">Automatic (WebGPU with CPU fallback)</option><option value="cpu">CPU</option><option value="webgpu">WebGPU (reports fallback if unavailable)</option></select></label>
          <label class="grid min-w-0 gap-2 font-semibold"><span>HUD render mode</span><select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={hudRenderMode} onchange={persistRenderSettings} disabled={busy || !hudEnabled || !effectivePresentationFile()}><option value="faithful">Faithful HUD (Default)</option><option value="fast">Fast HUD (Experimental)</option></select></label>
          <fieldset class="grid grid-cols-1 gap-3 rounded-lg border border-slate-300 p-3 dark:border-slate-700" data-watermark-controls>
            <legend class="px-1 text-sm font-semibold">Attribution line</legend>
            <div class="max-w-xl">
              <RangeField label="Font size" unit="px" min={6} max={96} step={1} defaultValue={defaultSettingValue<number>('watermarkFontSize')} bind:value={watermarkFontSize} onchange={refreshWatermarkPreview} aria-label="Attribution font size" disabled={busy || watermarkRuntimeSupported === false} />
            </div>
            <div class="max-w-xl">
              <RangeField label="Opacity" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={defaultSettingValue<number>('watermarkOpacity')} bind:value={watermarkOpacity} onchange={refreshWatermarkPreview} aria-label="Attribution opacity" disabled={busy || watermarkRuntimeSupported === false} />
            </div>
            <p class="m-0 text-xs text-slate-600 dark:text-slate-300">The attribution is a fixed, embedded image badge; its wording cannot be changed.</p>
          </fieldset>
          <details class="rounded-lg border border-slate-300 p-3 dark:border-slate-700" data-settings-section="moving-watermark" open={watermarkMovingEnabled}>
            <summary class="cursor-pointer text-sm font-semibold">Experimental moving text watermark <small class="font-normal text-amber-800 dark:text-amber-300">{watermarkMovingEnabled ? 'On' : 'Off by default'}</small></summary>
            <div class="mt-3">
              <MovingWatermarkControls bind:settings={movingSettings} disabled={busy || watermarkRuntimeSupported === false} notice={watermarkNotice} onchange={refreshWatermarkPreview} onpickimage={pickMovingImage} onremoveimage={removeMovingImage} onexportprofile={exportWatermarkProfile} onimportprofile={importWatermarkProfile} />
            </div>
          </details>
          <label class="flex min-h-11 min-w-0 items-center gap-3"><input type="checkbox" bind:checked={animateScore} onchange={persistRenderSettings} disabled={busy || !effectivePresentationFile()} />Animate score transitions</label>
            </div>
          </details>
          </div>
        </details>

        <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="advanced" bind:open={advancedOpen}>
          <summary class="cursor-pointer text-lg font-bold">4. Advanced <span class="ml-2 text-sm font-normal text-slate-500">Engine and skin, other engine options, custom resources, presentation, performance and experiments</span></summary>
          <div class="mt-4 grid min-w-0 grid-cols-1 gap-4">
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="engine-skin" bind:open={engineDetailsOpen}>
        <summary class="cursor-pointer font-semibold">Engine and skin <span class="ml-2 text-sm font-normal text-slate-500">Built-in Next SEKAI ready</span></summary>
        <p class="mt-2 text-sm text-slate-600 dark:text-slate-300">Use the bundled setup or choose custom engine files. <a class="underline" href="https://files.nexint.ca/share/mei2S15D">Get Next SEKAI files</a>.</p>
      <label class="grid gap-2 font-semibold">
        <span>Engine package</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".zip,.engine,application/zip" onchange={(event) => chooseFile(event, 'engine')} disabled={busy || Boolean($loading.engine)} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{engineFile ? `Selected: ${engineFile.name}` : 'ZIP containing EngineWatchData and EngineConfiguration'}</small>
        <LoadingStatus task={$loading.engine ?? $loading.bundled} />
      </label>
      <div class="flex flex-wrap items-center gap-3">
        <button class="min-h-10 rounded-lg border border-cyan-900 px-4 py-2 font-semibold text-cyan-950 disabled:cursor-wait disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={useBundledNse} disabled={!bundledEngineFile || busy}>Use bundled Next SEKAI engine</button>
        <button class="min-h-10 rounded-lg border border-slate-400 px-4 py-2 font-semibold text-slate-800 disabled:cursor-wait disabled:opacity-50 dark:border-slate-600 dark:text-slate-200" onclick={handleCheckForUpdates} disabled={busy || updateChecking || skinUpdating}>
          {updateChecking ? 'Checking…' : 'Check for NSE / Skin updates'}
        </button>
        <LoadingStatus class="basis-full" task={$loading.update} />
        {#if updateCheck?.skin.ok && updateCheck.skin.updateAvailable}
          <button class="min-h-10 rounded-lg border border-emerald-700 bg-emerald-50 px-4 py-2 font-semibold text-emerald-950 disabled:cursor-wait disabled:opacity-50 dark:border-emerald-400 dark:bg-emerald-950/40 dark:text-emerald-100" onclick={handleUpdateSkin} disabled={busy || skinUpdating || updateChecking}>
            {skinUpdating ? 'Updating Skin…' : `Update Skin${updateCheck.skin.remoteVersion ? ` (v${updateCheck.skin.remoteVersion})` : ''}`}
          </button>
        {/if}
        {#if bundledSkinSource === 'updated-cache'}
          <button class="min-h-10 rounded-lg border border-amber-700 px-4 py-2 font-semibold text-amber-950 disabled:cursor-wait disabled:opacity-50 dark:border-amber-400 dark:text-amber-100" onclick={handleResetSkinToBundled} disabled={busy || skinUpdating || updateChecking}>
            Reset to bundled
          </button>
        {/if}
        {#if bundledEngineFile}
          <small class="text-sm text-slate-600 dark:text-slate-300">
            Active: {bundledEngineVersion ? `NSE ${bundledEngineVersion}` : bundledEngineFile.name}{bundledSkinVersion !== null ? ` · NxSk v${bundledSkinVersion} (${bundledSkinSource === 'updated-cache' ? 'cached update' : 'bundled'})` : ''}{bundledDefaultsVersions ? ` · Defaults (effects v${bundledDefaultsVersions.effects}, particles v${bundledDefaultsVersions.particles}, bg v${bundledDefaultsVersions.backgrounds})` : ''}
          </small>
        {/if}
      </div>
      {#if updateStatus}
        <p class="m-0 text-sm text-slate-700 dark:text-slate-300" aria-live="polite">{updateStatus}</p>
      {/if}
      </details>
      <details class="rounded-xl border border-cyan-800/40 bg-cyan-50/40 p-4 dark:border-cyan-200/30 dark:bg-cyan-950/20" data-settings-section="engine-settings" bind:open={engineSettingsOpen}>
        <summary class="cursor-pointer font-semibold">Engine settings <span class="ml-2 text-sm font-normal text-slate-500">Other options for the selected engine</span></summary>
        {#if engineFile && configuredEngineFile === engineFile && engineOptions.length > 0}
          <details class="mt-3 rounded-lg border border-slate-300 p-3 dark:border-slate-700">
            <summary class="cursor-pointer font-semibold">Other engine options ({engineOptions.length - (noteSpeedIndex >= 0 && engineOptions[noteSpeedIndex].type === 'slider' ? 1 : 0)})</summary>
            <!-- Cards are at least 14rem wide (fields keep 200px+ inside their padding), so they wrap to one column in narrow panels. -->
            <div class="mt-3 grid gap-4 grid-cols-[repeat(auto-fit,minmax(min(100%,14rem),1fr))]">
              {#each engineOptions as option, index (index)}
                {#if index !== noteSpeedIndex || option.type !== 'slider'}
                  <div class="grid grid-cols-1 gap-2 rounded-lg bg-slate-50 p-3 dark:bg-slate-900">
                    {#if option.type !== 'slider'}<span class="font-semibold">{engineOptionLabel(option, index)}</span>{/if}
                    {#if option.type === 'toggle'}
                      <span class="flex items-center gap-2">
                        <input type="checkbox" checked={optionValues[index] !== 0} onchange={(event) => { optionValues[index] = event.currentTarget.checked ? 1 : 0; saveOptionValues(); }} disabled={busy} />
                        <span>{optionValues[index] !== 0 ? 'On' : 'Off'}</span>
                      </span>
                    {:else if option.type === 'select' && option.values?.length}
                      <select class="rounded-lg border border-slate-400 p-2 dark:bg-slate-950" bind:value={optionValues[index]} onchange={saveOptionValues} disabled={busy}>
                        {#each option.values as value, valueIndex}<option value={valueIndex}>{optionValueLabel(value)}</option>{/each}
                      </select>
                    {:else if option.type === 'slider'}
                      <RangeField label={engineOptionLabel(option, index)} min={option.min ?? 0} max={option.max ?? 1} step={option.step ?? 0.01} defaultValue={option.def} bind:value={optionValues[index]} onchange={saveOptionValues} disabled={busy} aria-label={localizeOptionText(option.title ?? option.name ?? 'Option')} />
                    {:else}
                      <input class="rounded-lg border border-slate-400 p-2 dark:bg-slate-950" type="number" min={option.min} max={option.max} step={option.step ?? 1} bind:value={optionValues[index]} onchange={saveOptionValues} disabled={busy} />
                    {/if}
                    {#if option.description}<small class="text-xs font-normal text-slate-600 dark:text-slate-300">{localizeOptionText(option.description)}</small>{/if}
                  </div>
                {/if}
              {/each}
            </div>
          </details>
          <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
            <p class="m-0 text-xs text-slate-600 dark:text-slate-300">Changes apply to the next preview render and to export.</p>
            <button type="button" class="rounded-lg border border-slate-400 px-3 py-1.5 text-sm font-semibold disabled:opacity-50" onclick={resetEngineOptionsToDefaults} disabled={busy}>Reset to engine defaults</button>
          </div>
        {:else if engineOptionsLoading}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300" role="status">Loading selected engine settings. They will be ready before preview or export.</p>
        {:else if engineLoadError}
          <p class="mb-0 mt-2 break-words text-sm text-red-700 dark:text-red-300" role="alert">{engineLoadError}</p>
        {:else if engineFile && configuredEngineFile === engineFile}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300">This engine has no named options.</p>
        {:else}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300">The bundled engine is selected automatically; its settings load as soon as the engine is ready.</p>
        {/if}
      </details>
      {#if resourceNotices.length > 0}
        <div class="mb-3 rounded-xl border border-amber-700 bg-amber-50 p-3 text-sm text-amber-950 dark:border-amber-400 dark:bg-amber-950/40 dark:text-amber-100" role="status" data-resource-fallbacks>
          <p class="m-0 font-semibold">Automatic resource fallbacks (rendering is not blocked)</p>
          <ul class="m-0 mt-1 list-disc pl-5">{#each resourceNotices as notice (notice)}<li>{notice}</li>{/each}</ul>
        </div>
      {/if}
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" data-settings-section="custom-resources" bind:open={resourcesDetailsOpen}>
        <summary class="cursor-pointer font-semibold">Custom resources</summary>
      <label class="grid gap-2 font-semibold">
        <span>Resource archive (optional override)</span>
        <input bind:this={resourcesInput} class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".scp,.zip,application/zip" onchange={(event) => chooseFile(event, 'resources')} disabled={busy} />
        <LoadingStatus task={$loading.resources} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{resourcesFile ? `Selected: ${resourcesFile.name}` : (bundledDefaultsFile && engineFile === bundledEngineFile ? 'Using pre-bundled Next SEKAI SFX, particles, and background (choose an SCP to override)' : 'SCP archive with the selected engine skin and optional resources')}</small>
      </label>
      {#if resourcesFile}<button type="button" class="justify-self-start rounded-lg border border-slate-400 px-3 py-2 text-sm" onclick={clearResourceOverrides} disabled={busy}>Use bundled / engine defaults</button>{/if}
      <div class="grid gap-3" data-resource-choices>
          {#if resourceCatalogError}
            <p class="m-0 break-words text-sm text-red-700 dark:text-red-300" role="alert">{resourceCatalogError}</p>
          {:else if !resourceCatalog}
            <p class="m-0 text-sm text-slate-600 dark:text-slate-300" role="status">Reading the resource archive…</p>
          {:else}
            {#each RESOURCE_CATEGORIES as category (category)}
              {@const items = resourceCatalog[category]}
              <label class="grid gap-2 font-semibold">
                <span>{RESOURCE_LABELS[category]}{OPTIONAL_RESOURCE_CATEGORIES.includes(category) ? ' (optional)' : ''}</span>
                <select class="w-full rounded-lg border border-slate-400 bg-white p-3 font-normal dark:bg-slate-900" value={resourceSelection[category] ?? ''} onchange={(event) => chooseResourceItem(category, event.currentTarget.value)} disabled={busy} data-resource-select={category}>
                  {#if resourceSelection[category] === null}<option value="" disabled>Choose one</option>{/if}
                  {#if OPTIONAL_RESOURCE_CATEGORIES.includes(category)}<option value={RESOURCE_NONE}>None</option>{/if}
                  {#if category === 'skins' ? resourceCatalog.bundledSkin : resourceCatalog.bundledDefaults}<option value={RESOURCE_NEXT_SEKAI_DEFAULT}>Next SEKAI default</option>{/if}
                  {#each items as item (item)}<option value={item}>{item}</option>{/each}
                </select>
                {#if items.length === 0}
                  <small class="text-sm font-normal text-slate-600 dark:text-slate-300">{resourcesFile ? 'This archive' : 'The bundled Next SEKAI defaults'} has no {RESOURCE_LABELS[category].toLowerCase()} items.</small>
                {/if}
              </label>
            {/each}
          {/if}
      </div>
      </details>
          <label class="grid min-w-0 gap-2 font-semibold"><span>Presentation ZIP override</span><input bind:this={presentationInput} class="w-full min-w-0 max-w-full rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="file" accept=".zip" onchange={(event) => { presentationFile = event.currentTarget.files?.[0] ?? null; }} disabled={busy} /><small class="min-w-0 break-words text-sm font-normal">{presentationFile ? `Selected: ${presentationFile.name}. ` : ''}The pinned presentation pack is selected automatically with the bundled Next SEKAI Engine. Choose a ZIP to override it. Other engines keep their existing presentation selection.</small></label>
          {#if presentationFile}<button type="button" class="justify-self-start rounded-lg border border-slate-400 px-3 py-2" onclick={resetPresentationOverride} disabled={busy}>Use bundled/default presentation</button>{/if}
          <label class="grid min-w-0 gap-2 font-semibold"><span>Presentation timeline length (seconds)</span><input class="w-full min-w-0 max-w-full rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0.001" step="0.001" bind:value={presentationDuration} disabled={busy} /></label>
          <ExperimentsPanel
            bind:aspectMode
            aspectSupported={false}
            bind:experimentalHalfResolutionBlur
            halfResolutionBlurSupported={false}
            bind:replayTouchEnabled
            replayTouchFileName={replayTouchFile?.name ?? null}
            replayTouchError={replayTouchFileError}
            onReplayTouchFile={(file) => void chooseReplayTouchFile(file)}
            replayTask={$loading.replay}
            bind:fastHud={
              () => hudRenderMode === 'fast',
              (enabled) => {
                hudRenderMode = enabled ? 'fast' : 'faithful';
                persistRenderSettings();
              }
            }
            onResetDefaults={resetExperimentDefaults}
          />
    <details class="mt-4 rounded-xl border border-emerald-800/40 bg-emerald-50/30 p-4 dark:border-emerald-300/30 dark:bg-emerald-950/20" data-settings-section="performance" bind:open={perfSectionOpen}>
      <summary class="cursor-pointer text-lg font-bold">Performance (optimizations) <span class="ml-2 text-sm font-normal text-slate-500">On by default (opt out)</span></summary>
      <div class="mt-4 grid gap-3">
        <label class="flex items-start gap-3 rounded-lg border border-slate-300 bg-white/80 p-3 dark:border-slate-700 dark:bg-slate-900/60">
          <input class="mt-1" type="checkbox" bind:checked={optInCompiledFastPath} onchange={persistRenderSettings} disabled={busy && !playing} />
          <span class="grid gap-1">
            <strong class="font-semibold">Watch compiled fast path</strong>
            <small class="text-sm text-slate-600 dark:text-slate-300">Disables per-node VM accounting so <code>CompiledWatchGraph::eval_compiled</code> executes every frame (~6.5× faster on dense charts like DisplayHolic). Uncheck only for per-node diagnostics.</small>
          </span>
        </label>
        <label class="flex items-start gap-3 rounded-lg border border-slate-300 bg-white/80 p-3 dark:border-slate-700 dark:bg-slate-900/60">
          <input class="mt-1" type="checkbox" bind:checked={optInCompiledLogic} onchange={() => { persistRenderSettings(); void client?.setCompiledLogic(optInCompiledLogic).catch(() => {}); }} disabled={busy && !playing} data-compiled-logic />
          <span class="grid gap-1">
            <strong class="font-semibold">Compiled chart logic (experimental, off by default)</strong>
            <small class="text-sm text-slate-600 dark:text-slate-300">Compiles the engine to WebAssembly in the background and uses it for the preview once ready. Typical frames on dense charts are faster; the slowest frames can be slower. Needs the compiled fast path.</small>
            {#if optInCompiledLogic}<small class="text-sm font-semibold" data-compiled-logic-state>{compiledCallbacks ? `In use (${compiledCallbacks} callbacks compiled)` : 'Waiting for the compiled engine…'}</small>{/if}
          </span>
        </label>
        <label class="flex items-start gap-3 rounded-lg border border-slate-300 bg-white/80 p-3 dark:border-slate-700 dark:bg-slate-900/60">
          <input class="mt-1" type="checkbox" bind:checked={optInRenderPrefetch} onchange={persistRenderSettings} disabled={busy && !playing} />
          <span class="grid gap-1">
            <strong class="font-semibold">1-frame render prefetch</strong>
            <small class="text-sm text-slate-600 dark:text-slate-300">Starts rendering the next Watch frame concurrently while WebCodecs encodes the current frame during offline export.</small>
          </span>
        </label>
        <label class="flex items-start gap-3 rounded-lg border border-slate-300 bg-white/80 p-3 dark:border-slate-700 dark:bg-slate-900/60">
          <input class="mt-1" type="checkbox" bind:checked={optInDirectPreview} onchange={persistRenderSettings} disabled={busy && !playing} />
          <span class="grid gap-1">
            <strong class="font-semibold">Direct WebGPU preview</strong>
            <small class="text-sm text-slate-600 dark:text-slate-300">Presents live WebGPU playback straight to a transferred <code>OffscreenCanvas</code> swapchain with zero <code>ImageBitmap</code>/CPU readback. Uncheck to force the 2D canvas path.</small>
          </span>
        </label>
      </div>
      </details>
          <div class="grid gap-2 rounded-lg border border-red-300 p-3 dark:border-red-800" data-reset-settings>
            <p class="m-0 text-sm font-semibold">Reset settings</p>
            <p class="m-0 text-xs text-slate-600 dark:text-slate-300">Restores every setting on this page to its default. Loaded files and URLs stay as they are.</p>
            {#if resetConfirmOpen}
              <div class="flex flex-wrap gap-2">
                <button type="button" class="min-h-10 rounded-lg bg-red-800 px-4 py-2 text-sm font-bold text-white" onclick={resetAllSettings}>Yes, reset all settings</button>
                <button type="button" class="min-h-10 rounded-lg border border-slate-400 px-4 py-2 text-sm font-semibold" onclick={() => { resetConfirmOpen = false; }}>Cancel</button>
              </div>
            {:else}
              <button type="button" class="min-h-10 justify-self-start rounded-lg border border-red-700 px-4 py-2 text-sm font-semibold text-red-800 dark:text-red-300 disabled:opacity-50" onclick={() => { resetConfirmOpen = true; }} disabled={busy}>Reset all settings</button>
            {/if}
          </div>
          </div>
        </details>
      </aside>
    </div>
    <!-- Inside the card, not beside it: <main> is a row flex container, so a sibling footer squeezed the card. -->
    <BuildInfoFooter surface="web" />
  </section>
</main>
{/if}

<style>
  .export-controls label { min-width: 0; max-width: 100%; }
  .export-controls select { min-width: 0; max-width: 100%; }
</style>
