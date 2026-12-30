<script lang="ts">
  import { AUTO_SCALING_WARNING, type AspectMode } from '$lib/renderer/aspect-mode';
  import { defaultSettingValue } from '$lib/renderer/settings-schema';
  import LoadingStatus from './LoadingStatus.svelte';
  import type { LoadingEntry } from './loading-tasks';

  interface Props {
    aspectMode?: AspectMode;
    /** False until the renderer runtime applies the presentation aspect layout; the control stays visible but cannot be changed. */
    aspectSupported?: boolean;
    experimentalHalfResolutionBlur?: boolean;
    /** False until the browser runtime routes half-resolution blur; the control stays visible but cannot be changed. */
    halfResolutionBlurSupported?: boolean;
    fastHud?: boolean;
    replayTouchEnabled?: boolean;
    replayTouchFileName?: string | null;
    replayTouchError?: string;
    onReplayTouchFile?: (file: File | null) => void;
    /** Spinner state for reading the replay file. */
    replayTask?: LoadingEntry;
    onResetDefaults?: () => void;
  }

  let {
    aspectMode = $bindable<AspectMode>(defaultSettingValue<AspectMode>('aspectMode')),
    aspectSupported = false,
    experimentalHalfResolutionBlur = $bindable(defaultSettingValue<boolean>('experimentalHalfResolutionBlur')),
    halfResolutionBlurSupported = false,
    fastHud = $bindable(defaultSettingValue<boolean>('fastHud')),
    replayTouchEnabled = $bindable(defaultSettingValue<boolean>('replayTouchEnabled')),
    replayTouchFileName = null,
    replayTouchError = '',
    onReplayTouchFile,
    replayTask = undefined,
    onResetDefaults
  }: Props = $props();

  let replayFileInput: HTMLInputElement | undefined = $state();

  function chooseReplayFile(event: Event) {
    onReplayTouchFile?.((event.currentTarget as HTMLInputElement).files?.[0] ?? null);
  }

  function removeReplayFile() {
    if (replayFileInput) replayFileInput.value = '';
    onReplayTouchFile?.(null);
  }
</script>

<section class="experiments-panel" aria-labelledby="experiments-heading">
  <header class="experiments-header">
    <div>
      <h2 id="experiments-heading">Experiments</h2>
      <p class="experiments-subtitle">
        Optional rendering and layout toggles. All experimental features default to off.
      </p>
    </div>
    {#if onResetDefaults}
      <button type="button" class="reset-btn" onclick={onResetDefaults}>
        Reset defaults
      </button>
    {/if}
  </header>

  <fieldset class="experiment-row">
    <legend class="experiment-title">
      <span>Presentation Aspect Mode</span>
      <span class="badge badge-apply">Rebuild</span>
      {#if aspectMode === '4:3'}
        <span class="badge badge-exp">EXPERIMENTAL</span>
      {:else if aspectMode === 'auto'}
        <span class="badge badge-ultra">ULTRA EXPERIMENTAL</span>
      {:else}
        <span class="badge badge-stable">Stable</span>
      {/if}
    </legend>
    <p class="experiment-desc">
      Selects the <code>Sono-Overlay</code> reference layout for intro and ending presentation frames.
    </p>
    <div class="aspect-options" role="radiogroup" aria-label="Presentation aspect mode">
      <label class="radio-option">
        <input type="radio" name="aspect-mode" value="16:9" bind:group={aspectMode} disabled={!aspectSupported} />
        <span>16:9 (Default)</span>
      </label>
      <label class="radio-option">
        <input type="radio" name="aspect-mode" value="4:3" bind:group={aspectMode} disabled={!aspectSupported} />
        <span>4:3 <small class="inline-tag">EXPERIMENTAL</small></span>
      </label>
      <label class="radio-option">
        <input type="radio" name="aspect-mode" value="auto" bind:group={aspectMode} disabled={!aspectSupported} />
        <span>Auto <small class="inline-tag ultra">ULTRA EXPERIMENTAL</small></span>
      </label>
    </div>
    {#if !aspectSupported}
      <p class="unsupported-note" data-unsupported="aspect-mode">
        Not connected in the browser yet: the renderer has no presentation aspect-layout API, so exports always use 16:9.
      </p>
    {:else if aspectMode === 'auto'}
      <p class="warning-banner" role="alert">{AUTO_SCALING_WARNING}</p>
    {/if}
  </fieldset>

  <div class="experiment-row">
    <label class="toggle-row">
      <input type="checkbox" bind:checked={experimentalHalfResolutionBlur} disabled={!halfResolutionBlurSupported} />
      <span class="toggle-body">
        <span class="experiment-title">
          <span>Half-resolution blur</span>
          <span class="badge badge-exp">EXPERIMENTAL</span>
          <span class="badge badge-apply">Rebuild</span>
        </span>
        <span class="experiment-desc">
          Runs UI glow/backlight blur passes at half resolution for faster preview/export throughput.
        </span>
        {#if !halfResolutionBlurSupported}
          <span class="unsupported-note" data-unsupported="half-resolution-blur">
            Not connected in the browser yet: blur modes are only honoured by the WebGPU debug-validation path.
          </span>
        {/if}
      </span>
    </label>
  </div>

  <div class="experiment-row">
    <label class="toggle-row">
      <input type="checkbox" bind:checked={fastHud} />
      <span class="toggle-body">
        <span class="experiment-title">
          <span>Fast HUD mode</span>
          <span class="badge badge-exp">EXPERIMENTAL</span>
          <span class="badge badge-apply">Hot</span>
        </span>
        <span class="experiment-desc">
          Uses the streamlined gameplay HUD rendering path during preview and export.
        </span>
      </span>
    </label>
  </div>

  <div class="experiment-row">
    <label class="toggle-row">
      <input type="checkbox" bind:checked={replayTouchEnabled} />
      <span class="toggle-body">
        <span class="experiment-title">
          <span>Replay touch visualization</span>
          <span class="badge badge-exp">EXPERIMENTAL</span>
          <span class="badge badge-apply">Hot</span>
        </span>
        <span class="experiment-desc">
          Draws touch rings from the touch data in a selected replay file, in preview and exported frames. Never fabricates touches from notes. Compatibility with real Sonolus replay files is not verified.
        </span>
      </span>
    </label>
    {#if replayTouchEnabled}
      <div class="replay-file">
        <label class="replay-file-label">
          <span class="experiment-title">Replay data file (gzip JSON)</span>
          <input
            bind:this={replayFileInput}
            class="replay-file-input"
            type="file"
            accept=".gz,application/gzip,application/x-gzip"
            onchange={chooseReplayFile}
          />
        </label>
        <p class="experiment-desc">
          {replayTouchFileName ? `Selected: ${replayTouchFileName}` : 'No replay file selected; no touches are drawn.'}
        </p>
        <LoadingStatus task={replayTask} />
        {#if replayTouchFileName}
          <button type="button" class="reset-btn" onclick={removeReplayFile}>Remove replay file</button>
        {/if}
        {#if replayTouchError}
          <p class="warning-banner" role="alert">{replayTouchError}</p>
        {/if}
      </div>
    {/if}
  </div>

  <footer class="badge-legend" aria-label="Apply mode legend">
    <span><span class="badge badge-apply">Hot</span> Applies immediately</span>
    <span><span class="badge badge-apply">Rebuild</span> Rebuilds preview/export frames</span>
    <span><span class="badge badge-apply">Restart</span> Requires app restart</span>
  </footer>
</section>

<style>
  .experiments-panel {
    display: flex;
    flex-direction: column;
    gap: 0.75rem;
    padding: 1rem;
    border: 1px solid rgba(148, 163, 184, 0.28);
    border-radius: 0.75rem;
    background: rgba(15, 23, 42, 0.72);
    color: #f1f5f9;
  }

  .experiments-header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
  }

  .experiments-header h2 {
    margin: 0;
    font-size: 1.05rem;
    font-weight: 700;
  }

  .experiments-subtitle,
  .experiment-desc {
    margin: 0.2rem 0 0;
    font-size: 0.82rem;
    color: rgba(226, 232, 240, 0.78);
    line-height: 1.4;
  }

  .reset-btn {
    padding: 0.35rem 0.7rem;
    border-radius: 0.45rem;
    border: 1px solid rgba(148, 163, 184, 0.38);
    background: rgba(30, 41, 59, 0.85);
    color: #f8fafc;
    font-size: 0.8rem;
    cursor: pointer;
  }

  .reset-btn:hover {
    background: rgba(51, 65, 85, 0.95);
  }

  .experiment-row {
    margin: 0;
    padding: 0.7rem 0.8rem;
    border: 1px solid rgba(148, 163, 184, 0.2);
    border-radius: 0.55rem;
    background: rgba(30, 41, 59, 0.45);
  }

  .experiment-title {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    font-size: 0.9rem;
    font-weight: 600;
  }

  .toggle-row {
    display: flex;
    align-items: flex-start;
    gap: 0.65rem;
    cursor: pointer;
  }

  .toggle-body {
    display: flex;
    flex-direction: column;
  }

  .aspect-options {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9rem;
    margin-top: 0.55rem;
  }

  .radio-option {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    font-size: 0.85rem;
    cursor: pointer;
  }

  .inline-tag {
    font-size: 0.68rem;
    font-weight: 700;
    color: #fbbf24;
  }

  .inline-tag.ultra {
    color: #f87171;
  }

  .unsupported-note {
    margin: 0.4rem 0 0;
    font-size: 0.76rem;
    color: rgba(203, 213, 225, 0.85);
    font-style: italic;
  }

  .warning-banner {
    margin: 0.55rem 0 0;
    padding: 0.45rem 0.65rem;
    border-radius: 0.4rem;
    border: 1px solid rgba(248, 113, 113, 0.45);
    background: rgba(127, 29, 29, 0.35);
    color: #fecaca;
    font-size: 0.78rem;
    font-weight: 600;
  }

  .badge {
    display: inline-block;
    padding: 0.1rem 0.4rem;
    border-radius: 999px;
    font-size: 0.66rem;
    font-weight: 700;
    letter-spacing: 0.03em;
    text-transform: uppercase;
  }

  .badge-stable {
    background: rgba(34, 197, 94, 0.2);
    color: #86efac;
  }

  .badge-exp {
    background: rgba(245, 158, 11, 0.22);
    color: #fcd34d;
  }

  .badge-ultra {
    background: rgba(239, 68, 68, 0.25);
    color: #fca5a5;
  }

  .badge-apply {
    background: rgba(56, 189, 248, 0.18);
    color: #7dd3fc;
  }

  .replay-file {
    display: flex;
    flex-direction: column;
    gap: 0.45rem;
    margin-top: 0.6rem;
  }

  .replay-file-label {
    display: flex;
    flex-direction: column;
    gap: 0.3rem;
  }

  .replay-file-input {
    font-size: 0.8rem;
    color: #e2e8f0;
  }

  .badge-legend {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9rem;
    padding-top: 0.2rem;
    font-size: 0.76rem;
    color: rgba(203, 213, 225, 0.75);
  }
</style>
