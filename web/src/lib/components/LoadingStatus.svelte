<script lang="ts">
  import type { LoadingEntry } from './loading-tasks';

  type Props = {
    /** The task owned by this control, or undefined when nothing is loading. */
    task?: LoadingEntry;
    /** Non-blocking work shows its spinner after this many milliseconds, so quick actions do not flicker. */
    delay?: number;
    class?: string;
  };

  let { task, delay = 150, class: className = '' }: Props = $props();

  let visible = $state(false);

  $effect(() => {
    if (!task) {
      visible = false;
      return;
    }
    // Blocking work is painted before it starts, so its spinner shows at once.
    const wait = task.blocking ? 0 : delay;
    if (wait <= 0) {
      visible = true;
      return;
    }
    const timer = setTimeout(() => (visible = true), wait);
    return () => clearTimeout(timer);
  });
</script>

<!-- The live region stays in the DOM so screen readers announce each message as it appears. -->
<div role="status" aria-live="polite" class="min-w-0 {className}">
  {#if task && visible}
    <span class="inline-flex min-w-0 items-center gap-2 text-sm font-medium text-cyan-900 dark:text-cyan-200">
      <span class="sono-spinner" aria-hidden="true"></span>
      <span class="min-w-0 break-words">{task.message}</span>
    </span>
  {/if}
</div>
