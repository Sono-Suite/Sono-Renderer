<script lang="ts">
  import type { PreflightCheck, RenderSummaryRow } from './quick-render-preflight';

  interface Props {
    checks: PreflightCheck[];
    summary: RenderSummaryRow[];
    ready: boolean;
    onCheckInputs?: () => void;
  }

  let { checks, summary, ready, onCheckInputs }: Props = $props();

  const attention = $derived(checks.filter((check) => check.blocking && check.status !== 'ok').length);
  const statusLabel: Record<PreflightCheck['status'], string> = { ok: 'OK', warn: 'Check', error: 'Fix' };
</script>

<section class="quick-render" aria-labelledby="quick-render-heading" data-quick-render-ready={ready ? 'true' : 'false'}>
  <header class="quick-render-header">
    <h2 id="quick-render-heading">Before you render</h2>
    <span class="quick-render-state" class:ready class:blocked={!ready} role="status" aria-live="polite">
      {ready ? 'Ready to render' : attention > 0 ? `${attention} item${attention === 1 ? '' : 's'} to fix` : 'Checking inputs…'}
    </span>
  </header>

  <ul class="quick-render-checks">
    {#each checks as check (check.id)}
      <li class="check" data-check={check.id} data-status={check.status}>
        <span class="check-badge check-{check.status}">{statusLabel[check.status]}</span>
        <span class="check-body">
          <span class="check-label">{check.label}</span>
          <span class="check-message">{check.message}</span>
          {#if check.action && check.status !== 'ok'}
            <span class="check-action">{check.action}</span>
          {/if}
        </span>
      </li>
    {/each}
  </ul>

  {#if onCheckInputs}
    <div class="quick-render-actions">
      <button type="button" class="check-button" onclick={onCheckInputs}>Check inputs</button>
    </div>
  {/if}

  <dl class="quick-render-summary" aria-label="Render summary">
    {#each summary as row (row.label)}
      <div class="summary-row">
        <dt>{row.label}</dt>
        <dd>{row.value}</dd>
      </div>
    {/each}
  </dl>
</section>

<style>
  .quick-render {
    display: grid;
    gap: 0.6rem;
    min-width: 0;
    padding: 0.85rem;
    border: 1px solid rgba(15, 118, 110, 0.3);
    border-radius: 0.75rem;
    background: rgba(240, 253, 250, 0.5);
  }

  :global(.dark) .quick-render {
    border-color: rgba(94, 234, 212, 0.22);
    background: rgba(6, 40, 40, 0.3);
  }

  .quick-render-header {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }

  h2 {
    margin: 0;
    font-size: 0.95rem;
    font-weight: 700;
  }

  .quick-render-state {
    padding: 0.2rem 0.6rem;
    border-radius: 999px;
    font-size: 0.78rem;
    font-weight: 700;
    background: rgba(245, 158, 11, 0.18);
    color: #92400e;
  }

  .quick-render-state.ready {
    background: rgba(34, 197, 94, 0.18);
    color: #166534;
  }

  .quick-render-state.blocked {
    background: rgba(220, 38, 38, 0.14);
    color: #991b1b;
  }

  :global(.dark) .quick-render-state {
    color: #fde68a;
  }

  :global(.dark) .quick-render-state.ready {
    color: #86efac;
  }

  :global(.dark) .quick-render-state.blocked {
    color: #fca5a5;
  }

  .quick-render-checks {
    display: grid;
    gap: 0.4rem;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .check {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 0.5rem;
    align-items: start;
    font-size: 0.82rem;
  }

  .check-badge {
    min-width: 3.2rem;
    padding: 0.1rem 0.4rem;
    border-radius: 0.35rem;
    font-size: 0.7rem;
    font-weight: 700;
    text-align: center;
    text-transform: uppercase;
  }

  .check-ok {
    background: rgba(34, 197, 94, 0.18);
    color: #166534;
  }

  .check-warn {
    background: rgba(245, 158, 11, 0.2);
    color: #92400e;
  }

  .check-error {
    background: rgba(220, 38, 38, 0.15);
    color: #991b1b;
  }

  .check-body {
    display: grid;
    gap: 0.1rem;
    min-width: 0;
    overflow-wrap: anywhere;
  }

  .check-label {
    font-weight: 700;
  }

  .check-message {
    color: #334155;
  }

  :global(.dark) .check-message {
    color: #cbd5e1;
  }

  .check-action {
    color: #0f766e;
    font-weight: 600;
  }

  :global(.dark) .check-action {
    color: #5eead4;
  }

  .quick-render-actions {
    display: flex;
    justify-content: flex-start;
  }

  .check-button {
    min-height: 2.5rem;
    padding: 0.4rem 0.8rem;
    border: 1px solid #0f766e;
    border-radius: 0.5rem;
    background: transparent;
    font-size: 0.85rem;
    font-weight: 700;
    color: #0f766e;
    cursor: pointer;
  }

  :global(.dark) .check-button {
    color: #5eead4;
    border-color: #5eead4;
  }

  .quick-render-summary {
    display: grid;
    gap: 0.25rem;
    margin: 0;
    padding-top: 0.5rem;
    border-top: 1px solid rgba(148, 163, 184, 0.35);
    font-size: 0.8rem;
  }

  .summary-row {
    display: grid;
    grid-template-columns: minmax(6.5rem, 8rem) minmax(0, 1fr);
    gap: 0.5rem;
  }

  dt {
    color: #475569;
    font-weight: 600;
  }

  dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  :global(.dark) dt {
    color: #94a3b8;
  }
</style>
