<script lang="ts">
  import { snapRangeValue, type RangeBounds } from '$lib/renderer/range-field';
  import { displayText, parseDisplayText } from './range-scale';

  type Props = {
    value: number;
    min: number;
    max: number;
    step: number;
    disabled?: boolean;
    'aria-label': string;
    /** Visible label on the left of the top row. */
    label?: string;
    /** Shown with the reset button; the reset button appears only when the value differs. */
    defaultValue?: number;
    /** Unit printed directly after the number box, such as "%" or "px". */
    unit?: string;
    /** Multiplies the stored value for display and typing: 100 shows 0.72 as 72. */
    displayScale?: number;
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
    label = '',
    defaultValue,
    unit = '',
    displayScale = 1,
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
    const text = displayText(Number(value), bounds, displayScale);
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
    draft = displayText(next, bounds, displayScale);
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
    const parsed = parseDisplayText(draft, bounds, displayScale);
    if (parsed === null || disabled) {
      draft = displayText(Number(value), bounds, displayScale);
      return;
    }
    if (parsed !== Number(value)) apply(parsed);
    else draft = displayText(parsed, bounds, displayScale);
  }

  function onNumberKey(event: KeyboardEvent) {
    if (event.key === 'Enter') {
      event.preventDefault();
      commit();
    } else if (event.key === 'Escape') {
      draft = displayText(Number(value), bounds, displayScale);
      (event.currentTarget as HTMLInputElement).blur();
    }
  }

  const isDefault = $derived(defaultValue === undefined || Number(value) === snapRangeValue(defaultValue, bounds));
</script>

<div class="grid min-w-0 gap-1.5 {className}">
  <!-- Wraps: the name keeps its full width and the controls drop to their own line in narrow cards, so nothing overlaps. -->
  <div class="flex min-w-0 flex-wrap items-center justify-between gap-x-2 gap-y-1">
    <span class="min-w-0 flex-auto break-words text-sm font-semibold leading-tight">{label}</span>
    <span class="ml-auto flex flex-none items-center gap-1.5">
      <input
        class="w-20 rounded border border-slate-400 bg-white px-2 py-1 text-right text-sm font-normal tabular-nums dark:bg-slate-900"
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
      {#if unit}<span class="text-sm font-normal" aria-hidden="true">{unit}</span>{/if}
      <!-- Keeps its space while hidden, so the row never shifts when the value changes. -->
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
  </div>
  <input
    bind:this={rangeInput}
    bind:value
    class="min-h-8 w-full accent-cyan-800"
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
</div>
