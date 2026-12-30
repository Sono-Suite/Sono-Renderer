<script lang="ts">
  import { formatRangeValue, parseRangeDraft, snapRangeValue, type RangeBounds } from '$lib/renderer/range-field';

  type Props = {
    value: number;
    min: number;
    max: number;
    step: number;
    disabled?: boolean;
    'aria-label': string;
    /** Shown with the reset button; the reset button appears only when the value differs. */
    defaultValue?: number;
    unit?: string;
    class?: string;
    oninput?: (event: Event) => void;
    onchange?: (event: Event) => void;
  };

  let {
    value = $bindable(),
    min,
    max,
    step,
    disabled = false,
    'aria-label': ariaLabel,
    defaultValue,
    unit = '',
    class: className = '',
    oninput,
    onchange
  }: Props = $props();

  const bounds = $derived<RangeBounds>({ min, max, step });
  let rangeInput: HTMLInputElement | undefined = $state();
  let draft = $state('');
  let editing = $state(false);

  // Follow external changes (dragging, playback, reload) unless the user is typing.
  $effect.pre(() => {
    const text = formatRangeValue(value, bounds);
    if (!editing) draft = text;
  });

  /** Apply a value the same way a drag does: set the slider, then fire its input and change events. */
  function apply(next: number) {
    const slider = rangeInput;
    if (!slider) return;
    slider.value = String(next);
    value = next;
    slider.dispatchEvent(new Event('input', { bubbles: true }));
    slider.dispatchEvent(new Event('change', { bubbles: true }));
    draft = formatRangeValue(next, bounds);
  }

  // A swipe that scrolls the page still moves a range input to the touch point first.
  // Remember the value at touch start and restore it if the gesture was not a drag.
  let touch: { x: number; y: number; value: number } | null = null;

  function onTouchDown(event: PointerEvent) {
    touch = event.pointerType === 'touch' ? { x: event.clientX, y: event.clientY, value: Number(value) } : null;
  }

  function endTouch(scrolled: boolean) {
    const start = touch;
    touch = null;
    if (start && scrolled && Number(rangeInput?.value) !== start.value) apply(start.value);
  }

  function onTouchUp(event: PointerEvent) {
    if (!touch) return;
    const dx = Math.abs(event.clientX - touch.x);
    const dy = Math.abs(event.clientY - touch.y);
    endTouch(dy > 10 && dy > dx);
  }

  function commit() {
    const parsed = parseRangeDraft(draft, bounds);
    if (parsed === null || disabled) {
      draft = formatRangeValue(value, bounds);
      return;
    }
    if (parsed !== value) apply(parsed);
    else draft = formatRangeValue(parsed, bounds);
  }

  function onNumberKey(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      commit();
    } else if (event.key === 'Escape') {
      draft = formatRangeValue(value, bounds);
      (event.currentTarget as HTMLInputElement).blur();
    }
  }

  const isDefault = $derived(defaultValue === undefined || Number(value) === snapRangeValue(defaultValue, bounds));
</script>

<span class="flex min-w-0 flex-wrap items-center gap-2 {className}">
  <input
    bind:this={rangeInput}
    bind:value
    class="min-h-8 min-w-32 flex-1 accent-cyan-800"
    style="touch-action: pan-y;"
    type="range"
    {min}
    {max}
    {step}
    {disabled}
    aria-label={ariaLabel}
    oninput={oninput}
    onchange={onchange}
    onpointerdown={onTouchDown}
    onpointerup={onTouchUp}
    onpointercancel={() => endTouch(true)}
  />
  <input
    class="w-20 rounded border border-slate-400 bg-white px-2 py-1 text-right font-normal tabular-nums dark:bg-slate-900"
    type="text"
    inputmode="decimal"
    autocomplete="off"
    aria-label="{ariaLabel} value"
    {disabled}
    bind:value={draft}
    onfocus={() => (editing = true)}
    onblur={() => {
      editing = false;
      commit();
    }}
    onkeydown={onNumberKey}
  />
  {#if unit}<output class="w-8 text-sm font-normal" aria-hidden="true">{unit}</output>{/if}
  <!-- Keeps its space while hidden, so the slider never changes width during a drag. -->
  {#if defaultValue !== undefined}
    <button
      type="button"
      class="{isDefault ? 'invisible' : ''} min-h-8 rounded border border-slate-400 px-2 text-xs font-normal active:bg-slate-200 disabled:opacity-50 dark:active:bg-slate-700"
      {disabled}
      aria-label="Reset {ariaLabel} to default"
      onclick={() => apply(snapRangeValue(defaultValue, bounds))}
    >Reset</button>
  {/if}
</span>
