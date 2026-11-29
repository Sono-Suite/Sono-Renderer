<script lang="ts">
	import { backendUrl } from "$lib/config";
	import { onMount } from "svelte";
	import ChartCard from "$lib/ChartCard.svelte";
	import SonolusLevelCard from "$lib/SonolusLevelCard.svelte";
	import { legacyCharts } from "$lib/data/legacyCharts";

	import type { SonolusLevel, LevelListResponse } from "./types.ts";

	let { data } = $props();

	let levels = $state<LevelListResponse>({
		items: [],
		pageCount: 0,
	});

	let loading = $state(true);
	let error = $state<string | null>(null);

	function pageUrl(page: number) {
		const params = new URLSearchParams();

		params.set("page", String(page));

		if (data.search) {
			params.set("search", data.search);
		}

		return `?${params.toString()}`;
	}

	async function fetchLevels(
		page: number,
		search: string,
		signal?: AbortSignal,
	) {
		const params = new URLSearchParams();

		params.set("page", String(page));
		params.set("type", "quick");

		if (search.trim()) {
			params.set("keywords", search.trim());
		}

		const response = await fetch(
			backendUrl(`sonolus/levels/list?${params.toString()}`),
			{ signal },
		);

		if (!response.ok) {
			throw new Error(`HTTP ${response.status}`);
		}

		return (await response.json()) as LevelListResponse;
	}

	onMount(() => {
		// React to search and pagination changes.
		const stop = $effect.root(() => {
			$effect(() => {
				const page = data.page;
				const search = data.search;

				const controller = new AbortController();

				loading = true;
				error = null;
				levels = { items: [], pageCount: 0 };

				fetchLevels(page, search, controller.signal)
					.then((result) => {
						if (!controller.signal.aborted) {
							levels = result;
						}
					})
					.catch((err) => {
						if (!controller.signal.aborted) {
							error =
								err instanceof Error
									? err.message
									: "Unknown error";
						}
					})
					.finally(() => {
						if (!controller.signal.aborted) {
							loading = false;
						}
					});

				return () => controller.abort();
			});
		});

		return stop;
	});
</script>

<section
	class="animate-fade-in-up mx-auto w-full max-w-7xl px-6 py-10 md:px-10 lg:px-12"
>
	<div class="mx-auto max-w-screen-xl px-5 md:px-20">
		<div
			class="flex flex-row md:flex-row items-center gap-12 relative mt-5"
		>
			<div class="w-full md:text-left text-center z-10 delay-100">
				<p
					class="text-black dark:text-cyan-100 mt-2 text-4xl transition-color duration-200"
				>
					Sonolus Charts
				</p>
			</div>
		</div>
		<div
			class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
		>
			<div class="w-full md:text-left text-center z-10 delay-100">
				<p
					class="text-black dark:text-cyan-200 mt-2 text-2xl transition-color duration-200"
				>
					The Sonolus Server I made!
				</p>
			</div>
		</div>
		<div
			class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
		></div>

		<!-- Current Sono-Server charts -->
		<h2 class="mt-10 text-2xl text-black dark:text-cyan-100">
			Current Charts
		</h2>

		<!-- Search -->
		<form method="GET" class="mt-6 flex max-w-xl gap-3">
			<input
				type="search"
				name="search"
				value={data.search}
				placeholder="Search charts..."
				class="min-w-0 flex-1 rounded-2xl
				       bg-white/75 px-4 py-3
				       text-black ring ring-gray-900/5
				       outline-none transition
				       focus:ring-2 focus:ring-blue-500
				       dark:bg-black/25 dark:text-cyan-100
				       dark:placeholder:text-gray-500"
			/>

			<button
				type="submit"
				class="rounded-2xl bg-gradient-to-r
				       from-blue-600 to-purple-600
				       px-5 py-3 text-white
				       transition hover:scale-105"
			>
				Search
			</button>
		</form>

		{#if data.search}
			<div class="mt-3 flex items-center gap-3">
				<p class="text-sm text-gray-500 dark:text-gray-400">
					Results for "{data.search}"
				</p>

				<a
					href="?"
					class="text-sm text-blue-600 hover:underline
					       dark:text-cyan-300"
				>
					Clear
				</a>
			</div>
		{/if}

		<!-- Charts -->
		{#if loading}
			<div
				class="mt-6 rounded-3xl bg-white/75 p-8
               text-center dark:bg-black/25"
				role="status"
				aria-live="polite"
			>
				<div
					class="mx-auto mb-4 h-8 w-8 animate-spin
                   rounded-full border-4 border-blue-500
                   border-t-transparent"
				></div>
				<p class="text-black dark:text-cyan-100">Loading charts...</p>
			</div>
		{:else if error}
			<div
				class="mt-6 rounded-3xl bg-white/75 p-8
               text-center dark:bg-black/25"
			>
				<p class="text-red-600 dark:text-red-400">
					Couldn't load charts: {error}
				</p>

				<button
					onclick={() => {
						loading = true;
						error = null;
						fetchLevels(data.page, data.search)
							.then((result) => (levels = result))
							.catch((err) => {
								error =
									err instanceof Error
										? err.message
										: "Unknown error";
							})
							.finally(() => (loading = false));
					}}
					class="mt-4 rounded-xl bg-blue-600
                   px-5 py-2 text-white"
				>
					Retry
				</button>
			</div>
		{:else if levels.items.length > 0}
			<div class="mt-6 grid grid-cols-1 gap-8 lg:grid-cols-3">
				{#each levels.items as level (level.name)}
					<SonolusLevelCard {level} />
				{/each}
			</div>

			<div class="mt-8 flex items-center justify-center gap-4">
				{#if data.page > 0}
					<a
						href={pageUrl(data.page - 1)}
						class="rounded-full bg-blue-100 px-4 py-2
                       dark:bg-blue-900 dark:text-white"
					>
						Previous
					</a>
				{/if}

				<span class="text-black dark:text-cyan-200">
					Page {data.page + 1} of {levels.pageCount}
				</span>

				{#if data.page + 1 < levels.pageCount}
					<a
						href={pageUrl(data.page + 1)}
						class="rounded-full bg-blue-100 px-4 py-2
                       dark:bg-blue-900 dark:text-white"
					>
						Next
					</a>
				{/if}
			</div>
		{:else}
			<div
				class="mt-6 rounded-3xl bg-white/75 p-8 text-center
               dark:bg-black/25"
			>
				<p class="text-xl text-black dark:text-cyan-100">
					No charts found.
				</p>

				{#if data.search}
					<p class="mt-2 text-gray-500 dark:text-gray-400">
						Nothing matched "{data.search}".
					</p>
				{/if}
			</div>
		{/if}

		<!-- Legacy charts -->
		<h2 class="mt-12 text-2xl text-black dark:text-cyan-100">
			Legacy Charts
		</h2>

		<div class="mt-6 grid grid-cols-1 gap-8 lg:grid-cols-3">
			{#each legacyCharts as chart}
				<ChartCard {...chart} />
			{/each}
		</div>
	</div>
</section>
