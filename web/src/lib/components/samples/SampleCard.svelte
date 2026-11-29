<script lang="ts">
  type Props = {
    title: string;
    description: string;
    number: number;
  };

  let { title, description, number }: Props = $props();
</script>

<article class="rounded-lg border border-slate-300 bg-white p-5">
  <p class="text-xs font-semibold uppercase tracking-wide text-slate-500">Sample {number}</p>
  <h2 class="mt-2 text-xl font-semibold text-slate-900">{title}</h2>
  <p class="mt-2 text-slate-700">{description}</p>
</article>
