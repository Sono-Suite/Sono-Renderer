<script lang="ts">
  import RangeField from '$lib/components/RangeField.svelte';
  import {
    MOVING_ANCHORS, MOVING_BOUNDARIES, MOVING_INTERPOLATIONS, MOVING_LAYERS, MOVING_LIMITS, MOVING_IMAGE_MAX_BYTES, MOVING_MOVEMENTS,
    movingFieldsFor, type MovingWatermarkSettings
  } from '$lib/renderer/components/moving-watermark';

  type Props = {
    settings: MovingWatermarkSettings;
    disabled?: boolean;
    /** Feedback from the last profile import or image pick. */
    notice?: string;
    onchange?: () => void;
    onpickimage?: (file: File) => void;
    onremoveimage?: () => void;
    onexportprofile?: () => void;
    onimportprofile?: (file: File) => void;
  };

  let { settings = $bindable(), disabled = false, notice = '', onchange, onpickimage, onremoveimage, onexportprofile, onimportprofile }: Props = $props();

  const fields = $derived(movingFieldsFor(settings.movement));
  const movementLabels: Record<string, string> = { static: 'Static', linear: 'Linear', waypoints: 'Waypoints', 'random-waypoints': 'Random waypoints' };
  const anchorLabels: Record<string, string> = {
    'top-left': 'Top left', 'top-center': 'Top center', 'top-right': 'Top right', 'center-left': 'Center left', center: 'Center',
    'center-right': 'Center right', 'bottom-left': 'Bottom left', 'bottom-center': 'Bottom center', 'bottom-right': 'Bottom right'
  };
  const layerLabels: Record<string, string> = {
    'after-background': 'After background', 'before-gameplay-ui': 'Before gameplay UI', 'after-gameplay-ui': 'After gameplay UI', topmost: 'Topmost'
  };

  function changed() {
    onchange?.();
  }

  function pickImage(event: Event) {
    const file = (event.currentTarget as HTMLInputElement).files?.[0];
    if (file) onpickimage?.(file);
  }

  function importProfile(event: Event) {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) onimportprofile?.(file);
    input.value = '';
  }
</script>

<details class="rounded-lg border border-slate-300 p-3 dark:border-slate-700" data-moving-options>
  <summary class="cursor-pointer text-sm font-semibold">Moving watermark options</summary>
  <div class="mt-3 grid min-w-0 gap-4" data-moving-watermark-controls>
    <label class="grid min-w-0 gap-2 font-semibold"><span>Content</span>
      <select class="min-h-11 w-full min-w-0 max-w-full rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.contentKind} onchange={changed} disabled={disabled} data-moving-content>
        <option value="text">Text (Noto Sans JP)</option>
        <option value="image">Image (PNG)</option>
      </select>
    </label>

    {#if settings.contentKind === 'text'}
      <label class="grid min-w-0 gap-2 font-semibold"><span>Moving watermark text</span>
        <input class="min-w-0 rounded-lg border border-slate-400 p-3 dark:bg-slate-900" type="text" maxlength="1024" bind:value={settings.text} onchange={changed} disabled={disabled} data-moving-text />
      </label>
      <div class="max-w-xl">
        <RangeField label="Text size" unit="px" min={MOVING_LIMITS.fontSize.min} max={MOVING_LIMITS.fontSize.max} step={1} defaultValue={42} bind:value={settings.fontSize} onchange={changed} aria-label="Moving text size" disabled={disabled} />
      </div>
    {:else}
      <div class="grid min-w-0 gap-2 rounded-lg border border-slate-300 p-3 dark:border-slate-700">
        <label class="grid min-w-0 gap-2 font-semibold"><span>Image file (PNG, up to 4096 px and {Math.round(MOVING_IMAGE_MAX_BYTES / 1048576)} MB)</span>
          <input class="w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" type="file" accept="image/png" onchange={pickImage} disabled={disabled} data-moving-image-input />
        </label>
        <small class="break-all text-sm font-normal text-slate-600 dark:text-slate-300" data-moving-image-status>
          {settings.imageLoaded && settings.imageAssetId ? `Loaded: ${settings.imageAssetId}` : settings.imageAssetId ? `Choose ${settings.imageAssetId} to draw it.` : 'No image chosen.'}
        </small>
        {#if settings.imageAssetId}
          <button type="button" class="justify-self-start rounded-lg border border-slate-400 px-3 py-2 text-sm" onclick={() => onremoveimage?.()} disabled={disabled}>Remove image</button>
        {/if}
      </div>
    {/if}

    <div class="max-w-xl">
      <RangeField label="Opacity" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={0.16} bind:value={settings.opacity} onchange={changed} aria-label="Moving watermark opacity" disabled={disabled} />
    </div>
    <div class="max-w-xl">
      <RangeField label="Scale" unit="×" min={MOVING_LIMITS.scale.min} max={MOVING_LIMITS.scale.max} step={0.05} defaultValue={1} bind:value={settings.scale} onchange={changed} aria-label="Moving watermark scale" disabled={disabled} />
    </div>
    <div class="max-w-xl">
      <RangeField label="Rotation" unit="°" min={MOVING_LIMITS.rotationDegrees.min} max={MOVING_LIMITS.rotationDegrees.max} step={1} defaultValue={-18} bind:value={settings.rotationDegrees} onchange={changed} aria-label="Moving watermark rotation" disabled={disabled} />
    </div>

    <div class="grid min-w-0 gap-3 sm:grid-cols-3">
      <label class="grid min-w-0 gap-2 font-semibold"><span>Colour</span>
        <input class="h-11 w-full rounded-lg border border-slate-400 bg-white p-1 dark:bg-slate-900" type="color" bind:value={settings.color} onchange={changed} disabled={disabled} data-moving-color />
      </label>
      <label class="grid min-w-0 gap-2 font-semibold"><span>Anchor</span>
        <select class="min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.anchor} onchange={changed} disabled={disabled} data-moving-anchor>
          {#each MOVING_ANCHORS as anchor (anchor)}<option value={anchor}>{anchorLabels[anchor]}</option>{/each}
        </select>
      </label>
      <label class="grid min-w-0 gap-2 font-semibold"><span>Layer</span>
        <select class="min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.layer} onchange={changed} disabled={disabled} data-moving-layer>
          {#each MOVING_LAYERS as layer (layer)}<option value={layer}>{layerLabels[layer]}</option>{/each}
        </select>
      </label>
    </div>

    {#if settings.movement !== 'waypoints' && settings.movement !== 'random-waypoints'}
      <div class="grid min-w-0 gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,14rem),1fr))]">
        <RangeField label="Position across" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={0.5} bind:value={settings.startX} onchange={changed} aria-label="Horizontal position" disabled={disabled} />
        <RangeField label="Position down" unit="%" displayScale={100} min={0} max={1} step={0.01} defaultValue={0.5} bind:value={settings.startY} onchange={changed} aria-label="Vertical position" disabled={disabled} />
      </div>
      <small class="text-sm text-slate-600 dark:text-slate-300">The anchor is the point of the mark placed at this position.</small>
    {/if}

    <label class="grid min-w-0 gap-2 font-semibold"><span>Movement</span>
      <select class="min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.movement} onchange={changed} disabled={disabled} data-moving-movement>
        {#each MOVING_MOVEMENTS as movement (movement)}<option value={movement}>{movementLabels[movement]}</option>{/each}
      </select>
    </label>

    {#if fields.velocity}
      <div class="grid min-w-0 gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,14rem),1fr))]">
        <RangeField label="X speed" unit="" min={MOVING_LIMITS.velocity.min} max={MOVING_LIMITS.velocity.max} step={0.01} defaultValue={0.08} bind:value={settings.velocityX} onchange={changed} aria-label="Horizontal speed" disabled={disabled} />
        <RangeField label="Y speed" unit="" min={MOVING_LIMITS.velocity.min} max={MOVING_LIMITS.velocity.max} step={0.01} defaultValue={0.06} bind:value={settings.velocityY} onchange={changed} aria-label="Vertical speed" disabled={disabled} />
      </div>
      <label class="grid min-w-0 gap-2 font-semibold"><span>Edge behaviour</span>
        <select class="min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.boundary} onchange={changed} disabled={disabled} data-moving-boundary>
          {#each MOVING_BOUNDARIES as boundary (boundary)}<option value={boundary}>{boundary === 'bounce' ? 'Bounce' : boundary === 'wrap' ? 'Wrap' : 'Clamp'}</option>{/each}
        </select>
      </label>
    {/if}

    {#if fields.points}
      <div class="grid min-w-0 gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,14rem),1fr))]">
        <RangeField label="Waypoint 1 X" min={0} max={1} step={0.01} bind:value={settings.points[0][0]} onchange={changed} aria-label="Waypoint 1 horizontal position" disabled={disabled} />
        <RangeField label="Waypoint 1 Y" min={0} max={1} step={0.01} bind:value={settings.points[0][1]} onchange={changed} aria-label="Waypoint 1 vertical position" disabled={disabled} />
        <RangeField label="Waypoint 2 X" min={0} max={1} step={0.01} bind:value={settings.points[1][0]} onchange={changed} aria-label="Waypoint 2 horizontal position" disabled={disabled} />
        <RangeField label="Waypoint 2 Y" min={0} max={1} step={0.01} bind:value={settings.points[1][1]} onchange={changed} aria-label="Waypoint 2 vertical position" disabled={disabled} />
      </div>
    {/if}

    {#if fields.interval}
      <div class="max-w-xl">
        <RangeField label="Movement interval" unit="s" min={MOVING_LIMITS.segmentSeconds.min} max={MOVING_LIMITS.segmentSeconds.max} step={0.1} defaultValue={2} bind:value={settings.segmentSeconds} onchange={changed} aria-label="Movement interval in seconds" disabled={disabled} />
      </div>
    {/if}
    {#if fields.interpolation}
      <label class="grid min-w-0 gap-2 font-semibold"><span>Interpolation</span>
        <select class="min-h-11 w-full min-w-0 rounded-lg border border-slate-400 bg-white p-3 dark:bg-slate-900" bind:value={settings.interpolation} onchange={changed} disabled={disabled} data-moving-interpolation>
          {#each MOVING_INTERPOLATIONS as mode (mode)}<option value={mode}>{mode === 'linear' ? 'Linear' : 'Smooth step'}</option>{/each}
        </select>
      </label>
    {/if}
    {#if settings.movement === 'waypoints'}
      <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={settings.repeat} onchange={changed} disabled={disabled} />Repeat the waypoint loop</label>
    {/if}

    <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={settings.animated} onchange={changed} disabled={disabled} data-moving-animate />Animate scale, rotation and opacity</label>
    {#if settings.animated}
      <div class="grid min-w-0 gap-3 [grid-template-columns:repeat(auto-fit,minmax(min(100%,14rem),1fr))]">
        <RangeField label="Animation period" unit="s" min={MOVING_LIMITS.animationPeriodSeconds.min} max={MOVING_LIMITS.animationPeriodSeconds.max} step={0.1} defaultValue={4} bind:value={settings.animationPeriodSeconds} onchange={changed} aria-label="Animation period in seconds" disabled={disabled} />
        <RangeField label="Scale amplitude" min={0} max={1} step={0.01} bind:value={settings.animationScaleAmplitude} onchange={changed} aria-label="Scale amplitude" disabled={disabled} />
        <RangeField label="Rotation amplitude" unit="°" min={0} max={180} step={1} bind:value={settings.animationRotationAmplitudeDegrees} onchange={changed} aria-label="Rotation amplitude in degrees" disabled={disabled} />
        <RangeField label="Opacity amplitude" min={0} max={1} step={0.01} bind:value={settings.animationOpacityAmplitude} onchange={changed} aria-label="Opacity amplitude" disabled={disabled} />
      </div>
    {/if}

    <div class="grid min-w-0 gap-3 sm:grid-cols-3">
      <label class="grid min-w-0 gap-2 font-semibold"><span>Start (s)</span>
        <input class="min-h-11 rounded-lg border border-slate-400 p-2 dark:bg-slate-900" type="number" min={MOVING_LIMITS.startTime.min} max={MOVING_LIMITS.startTime.max} step="0.1" bind:value={settings.startTime} onchange={changed} disabled={disabled} data-moving-start />
      </label>
      <label class="flex min-h-11 items-center gap-3 self-end"><input type="checkbox" bind:checked={settings.untilEnd} onchange={changed} disabled={disabled} />Until end</label>
      {#if !settings.untilEnd}
        <label class="grid min-w-0 gap-2 font-semibold"><span>Duration (s)</span>
          <input class="min-h-11 rounded-lg border border-slate-400 p-2 dark:bg-slate-900" type="number" min={MOVING_LIMITS.durationSeconds.min} max={MOVING_LIMITS.durationSeconds.max} step="0.1" bind:value={settings.durationSeconds} onchange={changed} disabled={disabled} data-moving-duration />
        </label>
      {/if}
    </div>
    <label class="flex min-h-11 items-center gap-3"><input type="checkbox" bind:checked={settings.timingRepeat} onchange={changed} disabled={disabled} />Repeat the timing window</label>

    <div class="flex flex-wrap gap-3 border-t border-slate-200 pt-3 dark:border-slate-700">
      <button type="button" class="rounded-lg border border-slate-400 px-3 py-2 text-sm" onclick={() => onexportprofile?.()} disabled={disabled} data-watermark-export>Export watermark profile (JSON)</button>
      <label class="rounded-lg border border-slate-400 px-3 py-2 text-sm">
        Import watermark profile (JSON)
        <input class="sr-only" type="file" accept=".json,application/json" onchange={importProfile} disabled={disabled} data-watermark-import />
      </label>
    </div>
    {#if notice}<p class="m-0 text-sm text-slate-700 dark:text-slate-200" role="status" data-watermark-notice>{notice}</p>{/if}
  </div>
</details>
