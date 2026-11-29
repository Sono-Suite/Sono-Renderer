<script lang="ts">
  type Props = {
    title: string;
    artist: string;
    rating: number;
    author: string;
  };

  let { title, artist, rating, author }: Props = $props();
</script>

<article class="rounded-lg border border-dashed border-violet-400 bg-white p-4">
  <p class="text-xs font-semibold uppercase tracking-wide text-violet-800">Fake sample data</p>
  <h2 class="mt-2 text-lg font-semibold text-slate-900">{title}</h2>
  <dl class="mt-3 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-sm">
    <dt class="text-slate-500">Artist</dt><dd>{artist}</dd>
    <dt class="text-slate-500">Rating</dt><dd>{rating}</dd>
    <dt class="text-slate-500">Author</dt><dd>{author}</dd>
  </dl>
</article>
