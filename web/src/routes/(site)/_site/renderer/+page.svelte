<script lang="ts">
  import { base } from '$app/paths';
  import { onMount } from 'svelte';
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
  import { WatchEffectPlayer } from '$lib/renderer/audio-effects';
  import { exportManager } from '$lib/renderer/export-manager';
  import { exportPresets, type ExportSettings, type ExportTelemetry, type ExportResult } from '$lib/renderer/export-types';

  type LoadedFiles = { engine: File; level: File; resources: File; skinName: string };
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
  let audioPlayer = $state<HTMLAudioElement | undefined>(undefined);
  let client: RendererWorkerClient | undefined;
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
  let skinName = $state('');
  let presentationFile = $state<File | null>(null);
  let mvFile = $state<File | null>(null);
  let mvUrl = $state('');
  let mvEnabled = $state(false);
  let mvBrightness = $state(100);
  let mvFollowRuntimeBackground = $state(false);
  let configuredMvFile: File | null = null;
  let configuredMvUrl = '';
  let configuredMv = false;
  let configuredMvOptions = '';
  let loadedPresentation: File | null = null;
  let hudEnabled = $state(true);
  let animateScore = $state(true);
  let presentationDuration = $state(180);
  let backendMode = $state<'auto' | 'cpu' | 'webgpu'>('auto');
  let backendDiagnostic = $state('');
  let presentationState = $state<RenderedPixels['presentationState']>(null);
  let frameTimings = $state<RenderedPixels['timings']>();
  let audioFile = $state<File | null>(null);
  let audioUrl = $state<string | null>(null);
  let status = $state('Choose a Level to begin.');
  let error = $state('');
  let busy = $state(false);
  let playing = $state(false);
  let exporting = $state(false);
  let exportSeconds = $state(10);
  let exportMode = $state<'offline' | 'recording'>('offline');
  let exportStart = $state(0);
  let exportEnd = $state(10);
  let exportBitrate = $state(6000000);
  let exportContainer = $state<'webm' | 'mp4'>('webm');
  let exportCodec = $state<'vp9' | 'vp8' | 'avc'>('vp9');
  let exportPipeline = $state<ExportSettings['pipeline']>('direct');
  let ffmpegInputLimitMiB = $state(128);
  let exportAudio = $state(true);
  let exportAudioBitrate = $state(128000);
  let exportHardware = $state<ExportSettings['hardwareAcceleration']>('no-preference');
  let exportCrf = $state(18);
  let entireChart = $state(false);
  let leadIn = $state(0);
  let endingTail = $state(2);
  let exportTelemetry = $state<ExportTelemetry>();
  let exportOptionsOpen = $state(false);
  let lastExport = $state<ExportResult>();
  let streamToFile = $state(false);
  let frameGeneration = 0;
  let frameIndex = $state(0);
  let fps = $state(60);
  let playbackSpeed = $state(1);
  let bgmVolume = $state(1);
  let sfxVolume = $state(1);
  let width = $state(960);
  let height = $state(540);
  let bgmOffset = $state(0);
  let engineOptions = $state<EngineOption[]>([]);
  let optionValues = $state<number[]>([]);
  let engineOptionsLoading = $state(false);
  let configuredEngineFile = $state<File | null>(null);
  let resourcesInput: HTMLInputElement | null = null;
  let summary = $state<RendererSummary | null>(null);
  let loadedFiles: LoadedFiles | null = null;
  let playbackRun = 0;
  let restartPlayback = false;
  let cancelExport = false;

  onMount(() => {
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
    client = new RendererWorkerClient(base);
    void loadBundledNse(engineSelectionGeneration);
    client.onProgress = ({ frameIndex, target }) => { status = `Replaying Watch: frame ${frameIndex} of ${target}…`; };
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
      if (job.running) { busy = true; exportTelemetry = job.telemetry; if (job.telemetry) status = `${job.telemetry.phase}: workflow step ${job.telemetry.workflowStep}/${job.telemetry.workflowSteps}; rendered ${job.telemetry.frames}/${job.telemetry.totalFrames} frames`; }
      else if (wasExporting) { busy = false; if (job.error) error = job.error; }
      if (job.result) { exportTelemetry = job.result.telemetry; status = `Saved offline ${job.result.extension === 'webm' ? 'WebM' : 'MP4'}: ${job.result.frames} frames, ${job.result.duration.toFixed(3)} seconds.`; }
    });
    const suspended = () => { if (document.hidden) { pausePreview(); if (exportMode === 'recording') cancelExport = true; } };
    document.addEventListener('visibilitychange', suspended);
    return () => {
      document.removeEventListener('visibilitychange', suspended);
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
      if (file) void loadSelectedEngineOptions(file, engineSelectionGeneration);
    }
    if (kind === 'level') levelFile = file;
    if (kind === 'resources') resourcesFile = file;
    loadedFiles = null;
    error = '';
    summary = null;
  }

  function effectivePresentationFile(): File | null {
    if (presentationFile) return presentationFile;
    return engineFile && engineFile === bundledEngineFile ? bundledPresentationFile : null;
  }

  function effectiveResourcesFile(): File | null {
    if (resourcesFile) return resourcesFile;
    return engineFile && engineFile === bundledEngineFile ? bundledDefaultsFile : null;
  }

  async function loadBundledNse(selectionGeneration: number) {
    try {
      if (!client) throw new Error('renderer worker is not available');
      const assets = await loadBundledNseAssets(base);
      await client.loadNextSekaiSkin(assets.skinFile);
      bundledSkinFile = assets.skinFile;
      bundledDefaultsFile = assets.defaultsFile;
      bundledEngineFile = assets.engineFile;
      bundledEngineVersion = assets.engineVersion;
      bundledSkinVersion = assets.skinVersion;
      bundledDefaultsVersions = assets.defaultsVersions;
      bundledSkinSource = assets.skinSource;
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
        error = `The bundled Next SEKAI engine and skin could not be loaded or verified (${messageOf(reason)}). Choose an external engine ZIP to continue.`;
      }
    }
  }

  async function loadSelectedEngineOptions(file: File, selectionGeneration: number) {
    if (!client) return;
    engineOptionsLoading = true;
    try {
      await client.ready;
      await client.loadEngine(file);
      const options = parseEngineOptions(await client.engineConfiguration());
      if (selectionGeneration !== engineSelectionGeneration || engineFile !== file) return;
      engineOptions = options;
      optionValues = options.map((option) => option.def);
      configuredEngineFile = file;
      await saveOptionValues();
    } catch (reason) {
      if (selectionGeneration === engineSelectionGeneration && engineFile === file) {
        engineOptions = [];
        configuredEngineFile = null;
        error = `Could not load engine settings (${messageOf(reason)}).`;
      }
    } finally {
      if (selectionGeneration === engineSelectionGeneration && engineFile === file) engineOptionsLoading = false;
    }
  }

  async function handleCheckForUpdates() {
    if (updateChecking || skinUpdating) return;
    updateChecking = true;
    updateStatus = 'Checking npm registry and Sonolus server for updates…';
    try {
      const result = await checkForNseUpdates(base);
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
      const updated = await updateNextSekaiSkin(base);
      if (client) await client.loadNextSekaiSkin(updated.skinFile);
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
      loadedFiles = null;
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
      await resetBundledSkinOverride(base);
      await loadBundledNse(engineSelectionGeneration);
      updateCheck = null;
      loadedFiles = null;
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
    const promise = loadBundledPresentationAsset(base).then((asset) => asset.presentationFile);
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
    void loadSelectedEngineOptions(bundledEngineFile, engineSelectionGeneration);
    loadedFiles = null;
    error = '';
    summary = null;
  }

  function chooseAudio(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    audioFile = input.files?.[0] ?? null;
    if (audioUrl) URL.revokeObjectURL(audioUrl);
    audioUrl = audioFile ? URL.createObjectURL(audioFile) : null;
    error = '';
  }

  function clearResourceOverrides() {
    resourcesFile = null;
    if (resourcesInput) resourcesInput.value = '';
    skinName = '';
    loadedFiles = null;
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

  function refreshMvPreview() {
    persistMvSettings();
    if (engineFile && levelFile && effectiveResourcesFile() && !busy && !playing) void renderFrame();
  }

  async function ensureMvConfigured() {
    if (!client) throw new Error('Renderer worker is not ready.');
    const remote = mvUrl.trim();
    if (mvEnabled && mvFile) {
      if (!configuredMv || configuredMvFile !== mvFile) {
        await client.loadMv(mvFile);
        configuredMvFile = mvFile;
        configuredMvUrl = '';
        configuredMv = true;
      }
    } else if (mvEnabled && remote) {
      if (!configuredMv || configuredMvUrl !== remote) {
        await client.loadMv(remote);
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

  async function ensureFilesLoaded() {
    const activeResources = effectiveResourcesFile();
    if (!client || !engineFile || !levelFile || !activeResources) {
      throw new Error('Choose an engine package, LevelData file, and SCP resource archive first.');
    }
    const normalizedSkinName = skinName.trim();
    const engineChanged = loadedFiles?.engine !== engineFile;
    const levelChanged = engineChanged || loadedFiles?.level !== levelFile;
    const resourcesChanged = engineChanged || loadedFiles?.resources !== activeResources || loadedFiles?.skinName !== normalizedSkinName;

    if (engineChanged || levelChanged || resourcesChanged) {
      status = 'Loading selected files into the local renderer...';
      if (engineChanged && configuredEngineFile !== engineFile) {
        await client.loadEngine(engineFile);
        if (configuredEngineFile !== engineFile) {
          engineOptions = parseEngineOptions(await client.engineConfiguration());
          optionValues = engineOptions.map((option) => option.def);
          configuredEngineFile = engineFile;
        }
      }
      if (levelChanged) {
        await client.loadLevel(levelFile);
      }
      if (resourcesChanged) {
        await client.loadResources(activeResources, normalizedSkinName);
      }
      if (engineChanged) {
        await saveOptionValues();
      }
      if (levelChanged) {
        bgmOffset = await client.bgmOffsetSeconds();
      }
      loadedFiles = { engine: engineFile, level: levelFile, resources: activeResources, skinName: normalizedSkinName };
    }
    let activePresentation = presentationFile;
    if (!activePresentation && bundledEngineFile && engineFile === bundledEngineFile) {
      activePresentation = await loadBundledPresentation();
    }
    if (activePresentation && loadedPresentation !== activePresentation) {
      status = activePresentation === bundledPresentationFile ? 'Loading bundled Next SEKAI presentation assets…' : 'Loading local presentation assets…';
      await client.loadPresentation(activePresentation);
      loadedPresentation = activePresentation;
    }
    if (loadedPresentation) await client.setPresentationOptions(!!activePresentation && hudEnabled, animateScore, Number(presentationDuration));
  }

  async function drawFrame(
    target: number,
    effectPlayer?: WatchEffectPlayer,
    audioTimeline = target / fps,
    audioPlaybackRate = 1
  ): Promise<RenderedPixels> {
    validateRenderSettings();
    if (!client) throw new Error('Renderer worker is not ready.');
    if (!canvas) throw new Error('The renderer canvas is not available.');
    await ensureFilesLoaded();
    await ensureMvConfigured();
    const generation = frameGeneration;
    client.backend = backendMode;
    const frame = await client.renderFrame(target, fps, width, height);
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
    frameIndex = frame.summary.frame_index;
    summary = frame.summary;
    presentationState = frame.presentationState;
    frameTimings = frame.timings ? { ...frame.timings, presentationMs: performance.now() - presentationStarted } : undefined;
    backendDiagnostic = frame.backendReason ?? (frame.backend === 'webgpu' ? `WebGPU adapter: ${frame.adapterInfo}` : 'CPU renderer selected.');
    status = `Rendered frame ${frame.summary.frame_index} at ${frame.summary.time_seconds.toFixed(3)} seconds using the Watch interpreter and ${frame.backend === 'webgpu' ? 'WebGPU' : 'CPU'} rasterizer.`;
    if (effectPlayer) await effectPlayer.dispatch(frame.audioEvents, audioTimeline, audioPlaybackRate);
    return frame;
  }

  async function renderFrame() {
    if (busy || playing || engineOptionsLoading) return;
    busy = true;
    error = '';
    try {
      await drawFrame(validFrame(frameIndex));
    } catch (reason) {
      error = messageOf(reason);
      status = 'Rendering stopped.';
    } finally {
      busy = false;
    }
  }

  async function seekToFrame() {
    if (playing || busy) return;
    await renderFrame();
  }

  async function stepFrame(direction: -1 | 1) {
    if (busy || playing) return;
    frameIndex = validFrame(Number(frameIndex) + direction);
    await renderFrame();
  }

  function changePlaybackSpeed() {
    if (!playing) return;
    restartPlayback = true;
    playing = false;
    playbackRun++;
    client?.cancelPending();
    audioPlayer?.pause();
  }

  async function togglePlayback() {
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
    const playbackRate = Number(playbackSpeed);
    if (!Number.isFinite(playbackRate) || playbackRate < 0.25 || playbackRate > 2) {
      error = 'Playback speed must be between 0.25× and 2×.';
      return;
    }
    playing = true;
    busy = true;
    error = '';
    let audioClockActive = false;
    let audioStart: Promise<void> | undefined;
    let effectContext: AudioContext | undefined;
    let effectPlayer: WatchEffectPlayer | undefined;
    let effectStart: Promise<void> | undefined;
    if (sfxVolume > 0 && typeof AudioContext !== 'undefined') {
      // Unlock audio in the click handler before asynchronous local file reads.
      effectContext = new AudioContext();
      effectStart = effectContext.resume();
    }
    if (audioFile && audioPlayer) {
      audioPlayer.pause();
      audioPlayer.currentTime = 0;
      audioPlayer.playbackRate = playbackRate;
      audioPlayer.muted = true;
      audioStart = audioPlayer.play().then(() => undefined).catch((reason: unknown) => {
        error = `Browser audio playback failed: ${messageOf(reason)}`;
      });
    }
    try {
      await ensureFilesLoaded();
      const effectBindings = client ? await client.effectClipBindings() : [];
      if (sfxVolume > 0 && typeof AudioContext !== 'undefined' && client && effectBindings.some((binding) => binding.available)) {
        if (!effectContext) throw new Error('The audio device could not be initialized.');
        await effectStart;
        effectContext.addEventListener('statechange', () => {
          if (effectContext?.state === 'suspended' && playing) { cancelWork(); status = 'Playback paused because the audio device was suspended.'; }
        });
        effectPlayer = await WatchEffectPlayer.create(client, effectContext, effectContext.destination, (message) => {
          error = message;
        }, sfxVolume);
      }
      if (audioStart) await audioStart;
      const startFrame = validFrame(frameIndex);
      const startMediaTime = startFrame / fps + bgmOffset;
      if (audioFile && audioPlayer && startMediaTime >= 0) {
        audioPlayer.currentTime = startMediaTime;
        audioPlayer.volume = bgmVolume;
        audioPlayer.muted = false;
        audioClockActive = !audioPlayer.paused;
      }
      // Re-evaluate the starting frame so schedules emitted there are queued
      // even when the user rendered or sought to that frame before playback.
      await drawFrame(startFrame, effectPlayer, startFrame / fps, playbackRate);

      const startTime = performance.now();
      while (playing && playbackRun === run && frameIndex < 1_000_000) {
        await nextAnimationFrame();
        if (!playing || playbackRun !== run) break;

        const wallTime = startFrame / fps + ((performance.now() - startTime) / 1000) * playbackRate;
        if (audioFile && audioPlayer && !audioClockActive && wallTime + bgmOffset >= 0) {
          try {
            audioPlayer.currentTime = wallTime + bgmOffset;
            audioPlayer.volume = bgmVolume;
            audioPlayer.muted = false;
            if (audioPlayer.paused) await audioPlayer.play();
            audioClockActive = !audioPlayer.paused;
          } catch (reason) {
            error = `Browser audio playback failed: ${messageOf(reason)}`;
          }
        }

        const chartTime = audioClockActive && audioPlayer && !audioPlayer.paused && !audioPlayer.ended
          ? audioPlayer.currentTime - bgmOffset
          : wallTime;
        const target = Math.min(1_000_000, Math.floor(Math.max(startFrame / fps, chartTime) * fps));
        if (target > frameIndex) await drawFrame(target, effectPlayer, chartTime, playbackRate);
      }
    } catch (reason) {
      if (!playing) status = 'Playback paused.';
      else { error = messageOf(reason); status = 'Playback stopped.'; }
    } finally {
      playing = false;
      busy = false;
      effectPlayer?.stop();
      if (effectContext && effectContext.state !== 'closed') {
        await effectContext.close().catch(() => undefined);
      }
      audioPlayer?.pause();
      if (audioPlayer) audioPlayer.muted = false;
      if (restartPlayback) { restartPlayback = false; void togglePlayback(); }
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

  function applyExportPreset(event: Event) {
    const name = (event.currentTarget as HTMLSelectElement).value as keyof typeof exportPresets;
    const preset = exportPresets[name]; if (!preset) return;
    exportContainer = preset.container; exportCodec = preset.videoCodec; exportBitrate = preset.bitrate; exportAudioBitrate = preset.audioBitrate;
    exportPipeline = 'direct';
  }

  async function exportVideo() {
    if (engineOptionsLoading) return;
    if (exportMode === 'recording') return recordVideo();
    const activeResources = effectiveResourcesFile();
    if (busy || !engineFile || !levelFile || !activeResources) return;
    busy = true;
    exporting = true;
    error = '';
    try {
      let fileHandle: FileSystemFileHandle | undefined;
      if (streamToFile && exportPipeline === 'direct') {
        const picker = (window as unknown as { showSaveFilePicker?: (options: unknown) => Promise<FileSystemFileHandle> }).showSaveFilePicker;
        if (!picker) throw new Error('Direct file saving is unavailable in this browser. Disable it to use a bounded download.');
        if (exportPipeline !== 'direct') throw new Error('Direct-to-file output requires a direct encoding path.');
        fileHandle = await picker({ suggestedName: `sono-renderer.${exportContainer}`, types: [{ description: `${exportContainer.toUpperCase()} video`, accept: { [`video/${exportContainer}`]: [`.${exportContainer}`] } }] });
      }
      validateRenderSettings();
      if (mvEnabled && !mvFile && !mvUrl.trim()) throw new Error('MV is enabled. Choose a local video file or enter a remote CORS-enabled video URL.');
      let activePresentation = presentationFile;
      if (!activePresentation && bundledEngineFile && engineFile === bundledEngineFile) {
        activePresentation = await loadBundledPresentation();
      }
      const usingBundledNse = Boolean(bundledEngineFile && engineFile === bundledEngineFile);
      const result = await exportManager.start({ engine: engineFile, level: levelFile, resources: activeResources, skinName: skinName.trim(), nextSekaiSkin: usingBundledNse ? bundledSkinFile : null, nextSekaiDefaults: usingBundledNse ? bundledDefaultsFile : null, bgm: audioFile, presentation: activePresentation, mv: mvFile, mvUrl: mvFile ? undefined : mvUrl.trim() || undefined }, {
        width, height, fps, container: exportContainer, videoCodec: exportCodec, pipeline: exportPipeline,
        start: Number(exportStart), end: Number(exportEnd), bitrate: Number(exportBitrate), audioBitrate: Number(exportAudioBitrate),
        hardwareAcceleration: exportHardware, audio: exportAudio, hud: hudEnabled, animateScore, presentationDuration,
        entireChart, leadIn: Number(leadIn), tail: Number(endingTail), bgmVolume, sfxVolume, crf: Number(exportCrf),
        mvEnabled, mvBrightness: Number(mvBrightness), mvFollowRuntimeBackground,
        ffmpegInputLimitMiB: Number(ffmpegInputLimitMiB),
        backend: backendMode, options: configuredEngineFile === engineFile ? optionValues.map((value, index) => [index, Number(value)]) : []
      }, base, fileHandle);
      if (!fileHandle) downloadBlob(result.blob, `sono-renderer-offline.${result.extension}`);
      exportManager.markDelivered(fileHandle ? 'Selected file finalized' : 'Browser download requested', result.blob.size);
      status = `Saved offline ${result.extension === 'webm' ? 'WebM' : 'MP4'}: ${result.frames} frames, ${result.duration.toFixed(3)} seconds, ${result.codec}${result.audio ? ' + audio' : ''}.`;
      error = result.warnings.join('\n');
    } catch (reason) {
      error = messageOf(reason); status = 'Offline export stopped or cancelled.';
    } finally {
      exporting = false;
      busy = false;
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
      const seconds = Number(exportSeconds);
      if (!Number.isInteger(outputFps) || outputFps < 1 || outputFps > 240) {
        throw new Error('Frame rate must be between 1 and 240.');
      }
      if (!Number.isFinite(seconds) || seconds <= 0) {
        throw new Error('Export length must be greater than zero.');
      }
      if (seconds > 600) {
        throw new Error('Browser export length is limited to 600 seconds.');
      }
      const totalFrames = Math.ceil(seconds * outputFps);
      if (totalFrames > 120_000) {
        throw new Error('This browser export is limited to 120,000 frames. Reduce the duration or frame rate.');
      }

      await ensureFilesLoaded();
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
          }, sfxVolume);
        }
      }

      initialFrame = await drawFrame(0);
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
      if (effectPlayer && initialFrame) await effectPlayer.dispatch(initialFrame.audioEvents, 0);
      if (audioBuffer && audioContext && audioDestination) {
        audioSource = audioContext.createBufferSource();
        audioSource.buffer = audioBuffer;
        const bgmGain = audioContext.createGain();
        bgmGain.gain.value = bgmVolume;
        audioSource.connect(bgmGain);
        bgmGain.connect(audioDestination);
        if (bgmOffset >= 0) {
          if (bgmOffset < audioBuffer.duration) {
            audioSource.start(audioContext.currentTime, bgmOffset);
          }
        } else {
          audioSource.start(audioContext.currentTime - bgmOffset, 0);
        }
      }

      const start = performance.now();
      const framePeriod = 1000 / outputFps;
      for (let index = 1; index < totalFrames; index += 1) {
        await waitUntil(start + index * framePeriod);
        if (cancelExport) break;
        await drawFrame(index, effectPlayer, index / outputFps);
        status = `Recording browser WebM: frame ${index + 1} of ${totalFrames}...`;
      }
      if (!cancelExport) await waitUntil(start + totalFrames * framePeriod);
      if (recorder.state !== 'inactive') recorder.stop();
      const blob = await recording;
      if (blob.size === 0) throw new Error('The browser produced an empty WebM file.');
      downloadBlob(blob, 'sono-renderer.webm');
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
</script>

<svelte:head>
  <title>Browser Renderer</title>
  <meta name="description" content="Render a local Sonolus chart with the browser Watch interpreter." />
</svelte:head>

<main class="flex w-full justify-center p-[clamp(1rem,4vw,3rem)] text-slate-900 dark:text-slate-100">
  <section class="w-full max-w-6xl rounded-3xl border border-sky-900/15 bg-white/90 p-[clamp(1.25rem,3vw,2.5rem)] shadow-2xl backdrop-blur-md dark:border-sky-100/20 dark:bg-slate-950/90">
    <p class="mb-2 text-xs font-bold uppercase tracking-widest text-cyan-800 dark:text-cyan-300">Sono-Renderer</p>
    <h1 class="m-0 text-4xl font-bold sm:text-5xl">Quick Render</h1>
    <p class="max-w-3xl text-slate-600 dark:text-slate-300">
      Choose a level to preview or export. The built-in engine, skin, resources, and HUD are ready; files stay in your browser.
    </p>
    <p class="m-0 text-sm text-slate-600 dark:text-slate-300"><a class="underline" href="https://nexint.ca/charts">renderer by nexint, credit is appreciated</a></p>

    <div class="my-8 grid gap-4">
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" open={Boolean((engineFile && engineFile !== bundledEngineFile) || updateStatus)}>
        <summary class="cursor-pointer font-semibold">Engine and skin <span class="ml-2 text-sm font-normal text-slate-500">Built-in Next SEKAI ready</span></summary>
        <p class="mt-2 text-sm text-slate-600 dark:text-slate-300">Use the bundled setup or choose custom engine files. <a class="underline" href="https://files.nexint.ca/share/mei2S15D">Get Next SEKAI files</a>.</p>
      <label class="grid gap-2 font-semibold">
        <span>Engine package</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".zip,.engine,application/zip" onchange={(event) => chooseFile(event, 'engine')} disabled={busy} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{engineFile?.name ?? 'ZIP containing EngineWatchData and EngineConfiguration'}</small>
      </label>
      <div class="flex flex-wrap items-center gap-3">
        <button class="min-h-10 rounded-lg border border-cyan-900 px-4 py-2 font-semibold text-cyan-950 disabled:cursor-wait disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={useBundledNse} disabled={!bundledEngineFile || busy}>Use bundled Next SEKAI engine</button>
        <button class="min-h-10 rounded-lg border border-slate-400 px-4 py-2 font-semibold text-slate-800 disabled:cursor-wait disabled:opacity-50 dark:border-slate-600 dark:text-slate-200" onclick={handleCheckForUpdates} disabled={busy || updateChecking || skinUpdating}>
          {updateChecking ? 'Checking…' : 'Check for NSE / Skin updates'}
        </button>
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
      <label class="grid gap-2 font-semibold">
        <span>Level</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".json,.gz,.zip,application/json,application/zip" onchange={(event) => chooseFile(event, 'level')} disabled={busy} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{levelFile?.name ?? 'LevelData JSON, gzip JSON, or a level ZIP'}</small>
      </label>
      <details class="rounded-xl border border-cyan-800/40 bg-cyan-50/40 p-4 dark:border-cyan-200/30 dark:bg-cyan-950/20" open={engineOptionsLoading || engineOptions.length > 0}>
        <summary class="cursor-pointer font-semibold">Engine settings <span class="ml-2 text-sm font-normal text-slate-500">Note Speed and more</span></summary>
        {#if engineFile && configuredEngineFile === engineFile && engineOptions.length > 0}
          {@const noteSpeedIndex = engineOptions.findIndex(isNoteSpeedOption)}
          {#if noteSpeedIndex >= 0 && engineOptions[noteSpeedIndex].type === 'slider'}
            {@const noteSpeedOption = engineOptions[noteSpeedIndex]}
            <label class="mt-3 grid gap-2 rounded-lg border border-cyan-800/30 bg-white p-3 dark:border-cyan-200/20 dark:bg-slate-950">
              <span class="font-semibold">Note Speed (engine)</span>
              <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Controls chart note travel speed. Playback speed only changes preview timing and audio.</small>
              <span class="flex items-center gap-3">
                <input class="min-w-0 flex-1 accent-cyan-800" type="range" min={noteSpeedOption.min ?? 0} max={noteSpeedOption.max ?? 1} step={noteSpeedOption.step ?? 0.01} bind:value={optionValues[noteSpeedIndex]} onchange={saveOptionValues} disabled={busy} />
                <output>{optionValues[noteSpeedIndex]}</output>
              </span>
              {#if noteSpeedOption.description}<small class="text-xs font-normal text-slate-600 dark:text-slate-300">{localizeOptionText(noteSpeedOption.description)}</small>{/if}
            </label>
          {/if}
          <details class="mt-3 rounded-lg border border-slate-300 p-3 dark:border-slate-700">
            <summary class="cursor-pointer font-semibold">Other engine options ({engineOptions.length - (noteSpeedIndex >= 0 && engineOptions[noteSpeedIndex].type === 'slider' ? 1 : 0)})</summary>
            <div class="mt-3 grid gap-4 sm:grid-cols-2">
              {#each engineOptions as option, index (index)}
                {#if index !== noteSpeedIndex || option.type !== 'slider'}
                  <label class="grid gap-2 rounded-lg bg-slate-50 p-3 dark:bg-slate-900">
                    <span class="font-semibold">{engineOptionLabel(option, index)}</span>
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
                      <span class="flex items-center gap-3">
                        <input class="min-w-0 flex-1 accent-cyan-800" type="range" min={option.min ?? 0} max={option.max ?? 1} step={option.step ?? 0.01} bind:value={optionValues[index]} onchange={saveOptionValues} disabled={busy} />
                        <output>{optionValues[index]}</output>
                      </span>
                    {:else}
                      <input class="rounded-lg border border-slate-400 p-2 dark:bg-slate-950" type="number" min={option.min} max={option.max} step={option.step ?? 1} bind:value={optionValues[index]} onchange={saveOptionValues} disabled={busy} />
                    {/if}
                    {#if option.description}<small class="text-xs font-normal text-slate-600 dark:text-slate-300">{localizeOptionText(option.description)}</small>{/if}
                  </label>
                {/if}
              {/each}
            </div>
          </details>
          <p class="mb-0 mt-3 text-xs text-slate-600 dark:text-slate-300">Changes apply to the next preview render and to export.</p>
        {:else if engineOptionsLoading}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300" role="status">Loading selected engine settings. They will be ready before preview or export.</p>
        {:else if engineFile && configuredEngineFile === engineFile}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300">This engine has no named options.</p>
        {:else}
          <p class="mb-0 mt-2 text-sm text-slate-600 dark:text-slate-300">The bundled engine is selected automatically; its settings load as soon as the engine is ready.</p>
        {/if}
      </details>
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" open={Boolean(resourcesFile || skinName.trim())}>
        <summary class="cursor-pointer font-semibold">Custom resources and engine options</summary>
      <label class="grid gap-2 font-semibold">
        <span>Resource archive (optional override)</span>
        <input bind:this={resourcesInput} class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept=".scp,.zip,application/zip" onchange={(event) => chooseFile(event, 'resources')} disabled={busy} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{resourcesFile?.name ?? (bundledDefaultsFile && engineFile === bundledEngineFile ? 'Using pre-bundled Next SEKAI SFX, particles, and background (choose an SCP to override)' : 'SCP archive with the selected engine skin and optional resources')}</small>
      </label>
      {#if resourcesFile || skinName.trim()}<button type="button" class="justify-self-start rounded-lg border border-slate-400 px-3 py-2 text-sm" onclick={clearResourceOverrides} disabled={busy}>Use bundled / engine defaults</button>{/if}
      <label class="grid gap-2 font-semibold">
        <span>Skin resource name (optional)</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 font-normal dark:bg-slate-900" type="text" bind:value={skinName} placeholder="Use the engine metadata default" disabled={busy} />
        <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Enter a skin name when it differs from the engine default.</small>
      </label>
      </details>
      <label class="grid gap-2 font-semibold">
        <span>Music / BGM</span>
        <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept="audio/*" onchange={chooseAudio} disabled={busy} />
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{audioFile?.name ?? 'Optional'}</small>
      </label>
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" open={Boolean(mvFile || mvUrl.trim() || mvEnabled)}>
        <summary class="cursor-pointer font-semibold">Music video (optional)</summary>
      <section class="mt-3 grid gap-3" aria-label="Music video background">
        <label class="grid gap-2 font-semibold">
          <span>Local MV video (optional)</span>
          <input class="w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept="video/*,.mp4,.webm,.mov,.mkv" onchange={chooseMv} disabled={busy} />
          <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300">{mvFile?.name ?? 'Choose a local video; decoding stays in the renderer worker.'}</small>
        </label>
        <label class="grid gap-2 font-semibold">
          <span>Remote MV URL (optional)</span>
          <input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="url" placeholder="https://media.example/video.mp4" bind:value={mvUrl} oninput={() => { mvFile = null; }} onchange={refreshMvPreview} disabled={busy} />
          <small class="text-sm font-normal text-slate-600 dark:text-slate-300">Remote servers must allow cross-origin media reads and byte-range requests.</small>
        </label>
        <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={mvEnabled} onchange={refreshMvPreview} disabled={busy} />Use MV as the background layer</label>
        <label class="grid max-w-xl gap-2 text-sm font-semibold sm:grid-cols-[10rem_1fr_4rem] sm:items-center">
          <span>MV brightness</span>
          <input class="min-h-8 w-full accent-cyan-800" type="range" min="0" max="200" step="1" bind:value={mvBrightness} onchange={refreshMvPreview} aria-label="MV brightness" disabled={busy || !mvEnabled} />
          <output>{Number(mvBrightness)}%</output>
        </label>
        <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={mvFollowRuntimeBackground} onchange={refreshMvPreview} disabled={busy || !mvEnabled} />Follow Watch Runtime Background rotation</label>
        <p class="m-0 text-sm text-slate-600 dark:text-slate-300">Follows chart time. The video’s audio is ignored.</p>
      </section>
      </details>
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700">
        <summary class="cursor-pointer font-semibold">Presentation pack and rendering</summary>
        <div class="mt-4 grid gap-4 sm:grid-cols-2">
          <label class="grid gap-2 font-semibold"><span>Rendering backend</span><select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={backendMode} disabled={busy}><option value="auto">Automatic (WebGPU with CPU fallback)</option><option value="cpu">CPU</option><option value="webgpu">WebGPU (reports fallback if unavailable)</option></select></label>
          <label class="grid gap-2 font-semibold"><span>Presentation ZIP override</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="file" accept=".zip" onchange={(event) => { presentationFile = event.currentTarget.files?.[0] ?? null; }} disabled={busy} /><small class="text-sm font-normal">The pinned presentation pack is selected automatically with the bundled Next SEKAI Engine. Choose a ZIP to override it. Other engines keep their existing presentation selection.</small></label>
          {#if presentationFile}<button type="button" class="justify-self-start rounded-lg border border-slate-400 px-3 py-2" onclick={() => { presentationFile = null; }} disabled={busy}>Use bundled/default presentation</button>{/if}
          <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={hudEnabled} disabled={busy || !effectivePresentationFile()} />Show presentation HUD</label>
          <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={animateScore} disabled={busy || !effectivePresentationFile()} />Animate score transitions</label>
          <label class="grid gap-2 font-semibold"><span>Presentation timeline length (seconds)</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0.001" step="0.001" bind:value={presentationDuration} disabled={busy} /></label>
        </div>
      </details>
      <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700">
        <summary class="cursor-pointer font-semibold">Playback audio</summary>
      {#if audioUrl}
        <audio class="w-full" controls bind:this={audioPlayer} src={audioUrl}>
          Audio playback is not supported by this browser.
        </audio>
        <label class="grid max-w-xl gap-2 text-sm font-semibold sm:grid-cols-[8rem_1fr_3rem] sm:items-center">
          <span>Music volume</span>
          <input class="min-h-8 w-full accent-cyan-800" type="range" min="0" max="1" step="0.01" bind:value={bgmVolume} oninput={() => { if (audioPlayer) audioPlayer.volume = bgmVolume; }} aria-label="Background music volume" disabled={busy} />
          <output>{Math.round(bgmVolume * 100)}%</output>
        </label>
      {/if}
      <label class="grid max-w-xl gap-2 text-sm font-semibold sm:grid-cols-[8rem_1fr_3rem] sm:items-center">
        <span>Watch SFX volume</span>
        <input class="min-h-8 w-full accent-cyan-800" type="range" min="0" max="1" step="0.01" bind:value={sfxVolume} aria-label="Watch sound effects volume" disabled={busy} />
        <output>{Math.round(sfxVolume * 100)}%</output>
      </label>
      </details>
    </div>

    <div class="my-5 grid gap-4 sm:grid-cols-4">
      <label class="grid gap-2 font-semibold">
        <span>Frame</span>
        <input class="rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0" max="1000000" step="1" bind:value={frameIndex} onkeydown={(event) => event.key === 'Enter' && seekToFrame()} disabled={busy} />
      </label>
      <label class="grid gap-2 font-semibold">
        <span>Frame rate</span>
        <input class="rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="1" max="240" step="1" bind:value={fps} disabled={busy} />
      </label>
      <label class="grid gap-2 font-semibold">
        <span>Playback speed</span>
        <select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={playbackSpeed} onchange={changePlaybackSpeed} disabled={busy && !playing}>
          <option value={0.25}>0.25×</option>
          <option value={0.5}>0.5×</option>
          <option value={0.75}>0.75×</option>
          <option value={1}>1×</option>
          <option value={1.25}>1.25×</option>
          <option value={1.5}>1.5×</option>
          <option value={2}>2×</option>
        </select>
      </label>
      <div class="grid grid-cols-2 gap-2">
        <label class="grid gap-2 font-semibold">
          <span>Width</span>
          <input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="1" max="4096" step="1" bind:value={width} disabled={busy} />
        </label>
        <label class="grid gap-2 font-semibold">
          <span>Height</span>
          <input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="1" max="4096" step="1" bind:value={height} disabled={busy} />
        </label>
      </div>
    </div>
    <input class="mb-4 w-full accent-cyan-800" type="range" min="0" max="1000000" step="1" bind:value={frameIndex} oninput={() => (summary = null)} onchange={seekToFrame} aria-label="Seek to frame" disabled={busy} />

    <div class="flex flex-wrap items-end gap-3">
      <button class="min-h-11 rounded-lg border border-cyan-900 px-4 py-2 font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={() => stepFrame(-1)} disabled={busy || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Step backward one frame">−1 frame</button>
      <button class="min-h-11 rounded-lg bg-cyan-900 px-5 py-2 font-bold text-white disabled:cursor-wait disabled:opacity-50" onclick={renderFrame} disabled={engineOptionsLoading || (busy && !playing) || playing || !engineFile || !levelFile || !effectiveResourcesFile()}>
        {busy && !playing ? 'Rendering...' : 'Render frame'}
      </button>
      <button class="min-h-11 rounded-lg border border-cyan-900 px-5 py-2 font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={togglePlayback} disabled={engineOptionsLoading || busy && !playing || !engineFile || !levelFile || !effectiveResourcesFile()}>
        {playing ? 'Pause' : 'Play'}
      </button>
      <button class="min-h-11 rounded-lg border border-cyan-900 px-4 py-2 font-bold text-cyan-950 disabled:opacity-50 dark:border-cyan-200 dark:text-cyan-100" onclick={() => stepFrame(1)} disabled={busy || !engineFile || !levelFile || !effectiveResourcesFile()} aria-label="Step forward one frame">+1 frame</button>
      <p class="m-0 text-sm text-slate-600 dark:text-slate-300">Level music offset: {bgmOffset.toFixed(3)} s</p>
    </div>

    <div class="my-5 flex flex-wrap items-center gap-3 rounded-xl border border-slate-300 p-4 dark:border-slate-700">
      <button class="min-h-11 rounded-lg bg-emerald-800 px-5 py-2 font-bold text-white disabled:opacity-50" onclick={exportVideo} disabled={busy || engineOptionsLoading || !engineFile || !levelFile || !effectiveResourcesFile()}>
        {exporting ? 'Exporting…' : exportMode === 'offline' ? `Export offline ${exportContainer === 'webm' ? 'WebM' : 'MP4'}` : 'Record real-time WebM'}
      </button>
      <span class="text-sm text-slate-600 dark:text-slate-300">{width}×{height} · {fps} FPS · {exportStart}–{exportEnd} s</span>
    </div>
    <details class="rounded-xl border border-slate-300 p-4 dark:border-slate-700" bind:open={exportOptionsOpen}>
      <summary class="cursor-pointer font-semibold">Export options</summary>
    <div class="export-controls mt-4 flex flex-wrap items-end gap-3">
      <label class="grid gap-2 font-semibold">
        <span>Export mode</span>
        <select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={exportMode} disabled={busy}>
          <option value="offline">Offline WebCodecs WebM</option>
          <option value="recording">Real-time recording fallback</option>
        </select>
      </label>
      {#if exportMode === 'offline'}
        <label class="grid gap-2 font-semibold"><span>Preset</span><select class="rounded-lg border p-3 dark:bg-slate-900" onchange={applyExportPreset} disabled={busy}><option value="custom">Custom</option><option value="compatibility">MP4 – compatibility</option><option value="browser">WebM – browser-native</option><option value="archive">High-quality archive</option><option value="youtube">YouTube upload</option></select></label>
        <label class="grid gap-2 font-semibold"><span>Container</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportContainer} onchange={() => { exportCodec = exportContainer === 'mp4' ? 'avc' : 'vp9'; exportPipeline = 'direct'; }} disabled={busy}><option value="webm">WebM</option><option value="mp4">MP4</option></select></label>
        <label class="grid gap-2 font-semibold"><span>Video codec</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportCodec} disabled={busy}>{#if exportContainer === 'mp4'}<option value="avc">H.264 (capability checked)</option>{:else}<option value="vp9">VP9 with VP8 fallback</option><option value="vp8">VP8</option>{/if}</select></label>
        <label class="grid gap-2 font-semibold"><span>Encoding path</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportPipeline} disabled={busy}><option value="direct">WebCodecs + direct mux</option><option value="ffmpeg-remux">WebCodecs + FFmpeg remux (no re-encode)</option>{#if exportContainer === 'mp4'}<option value="ffmpeg-audio">WebCodecs H.264 + FFmpeg AAC (video copy)</option><option value="ffmpeg-software">FFmpeg software H.264/AAC compatibility (slower)</option>{/if}</select></label>
        {#if exportPipeline !== 'direct'}
          <label class="grid gap-2 font-semibold"><span>FFmpeg input ceiling</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={ffmpegInputLimitMiB} onchange={persistMvSettings} disabled={busy}><option value={128}>128 MiB</option><option value={256}>256 MiB</option><option value={512}>512 MiB</option><option value={1024}>1 GiB</option></select></label>
          <p class="m-0 max-w-3xl text-sm text-amber-800 dark:text-amber-300">This is a configurable input ceiling, up to 1 GiB. FFmpeg/WASM still stages input, output, and MP4 normalization in memory; a separate projected working-set guard can reject a job before rendering to prevent unsafe multi-gigabyte allocations.</p>
        {/if}
        <label class="grid gap-2 font-semibold"><span>Encoder preference</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportHardware} disabled={busy}><option value="no-preference">Automatic</option><option value="prefer-hardware">Prefer hardware</option><option value="prefer-software">Prefer software</option></select></label>
        <label class="flex items-center gap-2"><input type="checkbox" bind:checked={entireChart} disabled={busy} />Export Entire Chart</label>
        {#if entireChart}
          <label class="grid w-32 gap-2"><span>Lead-in (seconds)</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="30" step="0.1" bind:value={leadIn} disabled={busy} /></label>
          <label class="grid w-32 gap-2"><span>Ending tail (seconds)</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="30" step="0.1" bind:value={endingTail} disabled={busy} /></label>
          <p class="m-0 text-sm">Uses proven Watch schedules, decoded audio tails, then the ending tail. Indeterminate engines require a manual end. Lead-in holds the initial frame.</p>
        {/if}
        <label class="flex items-center gap-2"><input type="checkbox" bind:checked={exportAudio} disabled={busy} />Include audio ({exportContainer === 'mp4' ? 'AAC' : 'Opus'})</label>
        <label class="grid w-36 gap-2"><span>Audio bitrate</span><select class="rounded-lg border p-3 dark:bg-slate-900" bind:value={exportAudioBitrate} disabled={busy}><option value={128000}>128 kbps</option><option value={192000}>192 kbps</option><option value={256000}>256 kbps</option></select></label>
        {#if exportPipeline === 'ffmpeg-software'}<label class="grid w-28 gap-2"><span>H.264 CRF</span><input class="min-w-0 rounded-lg border p-3 dark:bg-slate-900" type="number" min="0" max="51" bind:value={exportCrf} disabled={busy} /></label>{/if}
        {#if exportPipeline === 'direct'}<label class="flex items-center gap-2"><input type="checkbox" bind:checked={streamToFile} disabled={busy} />Stream to selected file (if supported)</label>{/if}
        <label class="grid w-32 gap-2 font-semibold"><span>Start (seconds)</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0" step="0.001" bind:value={exportStart} disabled={busy} /></label>
        <label class="grid w-32 gap-2 font-semibold"><span>End (seconds)</span><input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0.001" step="0.001" bind:value={exportEnd} disabled={busy} /></label>
        <label class="grid w-40 gap-2 font-semibold"><span>Video bitrate</span><select class="min-h-11 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={exportBitrate} disabled={busy}><option value={2000000}>2 Mbps</option><option value={6000000}>6 Mbps</option><option value={12000000}>12 Mbps</option><option value={24000000}>24 Mbps</option></select></label>
      {:else}
      <label class="grid w-44 gap-2 font-semibold">
        <span>WebM length (seconds)</span>
        <input class="rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="number" min="0.1" max="600" step="0.1" bind:value={exportSeconds} disabled={busy} />
      </label>
      {/if}
      {#if exporting}
        <button class="min-h-11 rounded-lg border border-red-700 px-5 py-2 font-bold text-red-800 dark:text-red-300" onclick={cancelWork}>
          Cancel export
        </button>
      {/if}
      {#if lastExport && lastExport.blob.size > 0 && !exporting}<button class="min-h-11 rounded-lg border px-4 py-2" onclick={() => lastExport && downloadBlob(lastExport.blob, `sono-renderer-offline.${lastExport.extension}`)}>Download last export</button>{/if}
      {#if width * height >= 8294400 && !streamToFile}<p class="text-sm text-amber-800 dark:text-amber-300">4K output can require substantial browser memory. Direct file saving avoids retaining the whole compressed download; reduce resolution or bitrate if resource limits are reached.</p>{/if}
      <p class="m-0 text-sm text-slate-600 dark:text-slate-300">{exportMode === 'offline' ? 'Offline export keeps frame timing fixed. Reloading the page stops it.' : 'Real-time recording may drop or repeat frames under load.'}</p>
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
          {#if exportTelemetry.diagnostics.watchdogWarnings}<p role="status">Watchdog recorded {exportTelemetry.diagnostics.watchdogWarnings} quiet-phase warning(s). The job remains active; no automatic cancellation occurred.</p>{/if}
          {#if exportTelemetry.phaseTimingsMs}<p>Phase times (seconds): {Object.entries(exportTelemetry.phaseTimingsMs).map(([phase, ms]) => `${phase} ${((ms ?? 0) / 1000).toFixed(1)}`).join(' · ')}</p>{/if}
          {#if exportTelemetry.diagnostics.deliveryStatus}<p>File delivery: {exportTelemetry.diagnostics.deliveryStatus} · {(exportTelemetry.diagnostics.deliveredBytes ?? 0) / 1048576} MiB</p>{/if}
        </div>
      {/if}
    </div>
    </details>

    {#if busy && !exporting && !playing}
      <button class="min-h-11 rounded-lg border border-red-700 px-5 py-2 text-red-800 dark:text-red-300" onclick={cancelWork}>Cancel rendering</button>
    {/if}

    <p class="my-5 min-h-6 text-slate-700 dark:text-slate-200" aria-live="polite">{status}</p>
    {#if backendDiagnostic}<p class="break-words text-sm text-slate-600 dark:text-slate-300">{backendDiagnostic}</p>{/if}
    {#if frameTimings}<p class="text-xs text-slate-500">Watch evaluation: {frameTimings.evaluationMs.toFixed(1)} ms · Rasterization and readback: {frameTimings.rasterMs.toFixed(1)} ms · Canvas presentation: {frameTimings.presentationMs?.toFixed(1)} ms</p>{/if}
    {#if presentationState?.scoring_status}<p class="text-sm text-slate-600 dark:text-slate-300">{presentationState.scoring_status}</p>{/if}
    {#if presentationState?.diagnostics?.length}<p class="text-sm text-amber-800 dark:text-amber-300">{presentationState.diagnostics.join(' · ')}</p>{/if}
    {#if error}
      <p class="break-all rounded-lg bg-red-50 p-4 text-red-800" role="alert">{error}</p>
    {/if}

    <div class="overflow-auto rounded-xl bg-slate-950">
      <canvas class="block h-auto w-full" bind:this={canvas} width="960" height="540" aria-label="Rendered chart frame"></canvas>
    </div>

    {#if summary}
      <p class="text-sm text-slate-600 dark:text-slate-300">
        {summary.entities} entities · {summary.active_entities} active · {summary.skin_draws} skin draws ·
        {summary.particle_draws} particle draws · {summary.audio_effect_events} Watch audio events · {summary.vm_evaluations} VM evaluations
      </p>
      <div class="grid gap-1 pt-2 text-xs text-slate-600 dark:text-slate-300">
        <strong>Inactive optional rendering paths</strong>
        <span>{summary.unsupported.map((feature) => feature === 'web_gpu' ? 'GPU rasterization (this frame used CPU)' : feature === 'runtime_ui_composition' ? 'Presentation HUD (select a local presentation ZIP)' : feature).join(' · ')}</span>
      </div>
    {/if}
  </section>
</main>

<style>
  .export-controls label { min-width: 0; max-width: 100%; }
  .export-controls select { min-width: 0; max-width: 100%; }
</style>
