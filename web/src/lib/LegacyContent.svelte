<script lang="ts">
  type Item = { name?: string; content?: unknown; link?: string; url?: string; type?: string; keywords?: string[] };
  let { sections = [] }: { sections: Item[] } = $props();
  function strings(value: unknown): string[] { return Array.isArray(value) ? value.filter((x): x is string => typeof x === 'string') : typeof value === 'string' ? [value] : []; }
  function entries(value: unknown): Item[] { return Array.isArray(value) ? value.filter((x): x is Item => !!x && typeof x === 'object') : []; }
  function safeLink(url: string | undefined): string | undefined { return url && (/^https?:\/\//i.test(url) || (url.startsWith('/') && !url.startsWith('//'))) ? url : undefined; }
</script>
<div class="space-y-7">
  {#each sections as section, i (i)}
    <section class="rounded-3xl bg-white/75 p-6 ring-1 ring-gray-900/5 md:p-8 dark:bg-black/25 dark:ring-white/10">
      {#if section.name}<h2 class="text-2xl font-semibold text-gray-900 dark:text-cyan-100">{section.name}</h2>{/if}
      {#each strings(section.content) as line, j (j)}<p class="mt-3 whitespace-pre-wrap break-words leading-relaxed text-gray-700 dark:text-gray-300">{line}</p>{/each}
      {#if entries(section.content).length}
        <div class="mt-5 grid gap-4 sm:grid-cols-2">
          {#each entries(section.content) as item, j (j)}
            <article class="min-w-0 rounded-2xl bg-gray-100/70 p-5 dark:bg-gray-900/50">
              {#if item.name}<h3 class="text-lg font-semibold text-gray-900 dark:text-cyan-100">{item.name}</h3>{/if}
              {#each strings(item.content) as line, k (k)}<p class="mt-2 whitespace-pre-wrap break-words text-gray-700 dark:text-gray-300">{line}</p>{/each}
              {#each entries(item.content) as sub, k (k)}
                <div class="mt-3 border-t border-gray-300/30 pt-3 dark:border-white/10">
                  {#if sub.name}<h4 class="font-medium text-gray-900 dark:text-cyan-100">{sub.name}</h4>{/if}
                  {#each strings(sub.content) as line, l (l)}<p class="mt-1 whitespace-pre-wrap break-words text-gray-700 dark:text-gray-300">{line}</p>{/each}
                  {#if safeLink(sub.url ?? sub.link)}<a class="mt-2 inline-block text-blue-600 hover:underline dark:text-cyan-300" href={safeLink(sub.url ?? sub.link)} target="_blank" rel="noopener noreferrer">Visit ↗</a>{/if}
                  {#if sub.keywords?.length}<div class="mt-2 flex flex-wrap gap-2">{#each sub.keywords as tag}<span class="rounded-full bg-blue-100 px-2 py-1 text-xs text-blue-800 dark:bg-blue-900/40 dark:text-cyan-200">{tag}</span>{/each}</div>{/if}
                </div>
              {/each}
              {#if safeLink(item.url ?? item.link)}<a class="mt-3 inline-block text-blue-600 hover:underline dark:text-cyan-300" href={safeLink(item.url ?? item.link)} target="_blank" rel="noopener noreferrer">Visit ↗</a>{/if}
              {#if item.keywords?.length}<div class="mt-3 flex flex-wrap gap-2">{#each item.keywords as tag}<span class="rounded-full bg-blue-100 px-2 py-1 text-xs text-blue-800 dark:bg-blue-900/40 dark:text-cyan-200">{tag}</span>{/each}</div>{/if}
            </article>
          {/each}
        </div>
      {/if}
    </section>
  {/each}
</div>
