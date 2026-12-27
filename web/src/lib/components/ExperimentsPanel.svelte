<script lang="ts">
  import {
    AUTO_SCALING_WARNING,
    DEFAULT_ASPECT_MODE,
    type AspectMode
  } from '$lib/renderer/aspect-mode';

  interface Props {
    aspectMode?: AspectMode;
    experimentalHalfResolutionBlur?: boolean;
    fastHud?: boolean;
    replayTouchEnabled?: boolean;
    onResetDefaults?: () => void;
  }

  let {
    aspectMode = $bindable<AspectMode>(DEFAULT_ASPECT_MODE),
    experimentalHalfResolutionBlur = $bindable(false),
    fastHud = $bindable(false),
    replayTouchEnabled = $bindable(false),
    onResetDefaults
  }: Props = $props();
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
        <input type="radio" name="aspect-mode" value="16:9" bind:group={aspectMode} />
        <span>16:9 (Default)</span>
      </label>
      <label class="radio-option">
        <input type="radio" name="aspect-mode" value="4:3" bind:group={aspectMode} />
        <span>4:3 <small class="inline-tag">EXPERIMENTAL</small></span>
      </label>
      <label class="radio-option">
        <input type="radio" name="aspect-mode" value="auto" bind:group={aspectMode} />
        <span>Auto <small class="inline-tag ultra">ULTRA EXPERIMENTAL</small></span>
      </label>
    </div>
    {#if aspectMode === 'auto'}
      <p class="warning-banner" role="alert">{AUTO_SCALING_WARNING}</p>
    {/if}
  </fieldset>

  <div class="experiment-row">
    <label class="toggle-row">
      <input type="checkbox" bind:checked={experimentalHalfResolutionBlur} />
      <span class="toggle-body">
        <span class="experiment-title">
          <span>Half-resolution blur</span>
          <span class="badge badge-exp">EXPERIMENTAL</span>
          <span class="badge badge-apply">Rebuild</span>
        </span>
        <span class="experiment-desc">
          Runs UI glow/backlight blur passes at half resolution for faster preview/export throughput.
        </span>
      </span>
    </label>
  </div>

  <div class="experiment-row">
    <label class="toggle-row">
      <input type="checkbox" bind:checked={fastHud} />
      <span class="toggle-body">
        <span class="experiment-title">
          <span>Fast HUD mode</span>
          <span class="badge badge-stable">Stable</span>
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
          Draws authentic Sonolus replay touch rings when touch data is present. Never fabricates touches from notes.
        </span>
      </span>
    </label>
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

  .badge-legend {
    display: flex;
    flex-wrap: wrap;
    gap: 0.9rem;
    padding-top: 0.2rem;
    font-size: 0.76rem;
    color: rgba(203, 213, 225, 0.75);
  }
</style>
