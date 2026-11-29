<script lang="ts">
	import { Music2 } from 'lucide-svelte';

	let {
		name,
		description,
		keywords,
		type,
		url,
		color
	}: {
		name: string;
		description: string;
		keywords: string[];
		type: string;
		url: string;
		color: string;
	} = $props();
</script>

<a
	href={url}
	class="group relative flex flex-col overflow-hidden rounded-3xl
	       bg-white/75 px-6 py-6 ring ring-gray-900/5
	       transition duration-500 hover:bg-white hover:shadow-xl
	       dark:bg-black/25 dark:hover:bg-black/50
	       dark:hover:backdrop-blur-md"
>
	<!-- top gradient -->
	<div
		class="absolute left-0 top-0 h-1 w-full
		       bg-gradient-to-r from-blue-500 to-purple-500
		       opacity-0 transition-opacity duration-500
		       group-hover:opacity-100"
	></div>

	<div class="mb-4 flex items-center">
		<div
			class="mr-4 rounded-lg bg-gradient-to-tr
			       from-blue-500 to-purple-500 p-2"
		>
			<Music2 size={20} color="#ffffff" />
		</div>

		<div
			class="text-xs font-bold uppercase tracking-wider
			       text-purple-400"
		>
			{type}
		</div>
	</div>

	<p class="text-xl text-black dark:text-cyan-200">
		{name}
	</p>

	<p class="mt-2 mb-4 flex-grow text-sm text-gray-400 dark:text-cyan-300">
		{description}
	</p>

	<div class="mt-auto border-t border-gray-300 pt-4">
		<div class="flex flex-wrap gap-2">
			{#each keywords as keyword}
				<span
					class={`rounded-lg border border-blue-100
						bg-blue-100 px-2.5 py-1 text-center
						text-sm font-semibold text-gray-400
						transition-colors duration-300
						dark:border-blue-900 dark:bg-blue-950
						${color}`}
				>
					{keyword}
				</span>
			{/each}
		</div>
	</div>
</a>