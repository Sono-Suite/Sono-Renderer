<script lang="ts">
	import SonolusLevelCard from "$lib/SonolusLevelCard.svelte";

	let { data } = $props();
</script>

<section
	class="animate-fade-in-u mx-auto w-full max-w-5xl px-5 py-10 md:px-8 lg:px-12"
>
	<!-- Navigation -->
	<a
		href="/levels"
		class="inline-flex items-center gap-2 text-sm font-medium text-blue-600 transition-colors hover:text-blue-700 hover:underline dark:text-cyan-300 dark:hover:text-cyan-200"
	>
		<span aria-hidden="true">←</span>
		Back to charts
	</a>

	<!-- Main content -->
	<div class="mt-6 flex flex-col gap-6">
		<!-- Chart details -->
		<div class="w-full min-w-0">
			<SonolusLevelCard level={data.level} variant="detail" />
		</div>

		<!-- Description -->
		<section
			class="
        group relative overflow-hidden
        w-full min-w-0 rounded-3xl
        bg-white/75 p-6 ring-1 ring-gray-900/5
        md:p-8 dark:bg-black/25 dark:ring-white/10
        transition duration-500
        hover:bg-white hover:shadow-xl
        dark:hover:bg-black/50
        dark:hover:backdrop-blur-md
    "
		>
			<!-- Blue-purple hover accent -->
			<div
				class="
            pointer-events-none absolute
            left-0 top-0 z-20 h-1 w-full
            bg-gradient-to-r from-blue-500 to-purple-500
            opacity-0 transition-opacity duration-500
            group-hover:opacity-100
        "
			></div>

			<h2 class="text-2xl font-semibold text-gray-900 dark:text-cyan-100">
				Description
			</h2>

			<div
				class="mt-4 whitespace-pre-wrap break-words
               leading-relaxed text-gray-600 dark:text-gray-300"
			>
				{data.description || "No description available."}
			</div>
		</section>

		<!-- Community -->
		<section
			class="
        group relative overflow-hidden
        w-full min-w-0 rounded-3xl
        bg-white/75 p-6 ring-1 ring-gray-900/5
        md:p-8 dark:bg-black/25 dark:ring-white/10
        transition duration-500
        hover:bg-white hover:shadow-xl
        dark:hover:bg-black/50
        dark:hover:backdrop-blur-md
    "
		>
			<!-- Blue-purple hover accent -->
			<div
				class="
            pointer-events-none absolute
            left-0 top-0 z-20 h-1 w-full
            bg-gradient-to-r from-blue-500 to-purple-500
            opacity-0 transition-opacity duration-500
            group-hover:opacity-100
        "
		></div>
			<!-- Community header -->
			<div class="flex flex-wrap items-center justify-between gap-4">
				<h2
					class="text-2xl font-semibold text-gray-900 dark:text-cyan-100"
				>
					Community
				</h2>

				{#if data.communityStats}
					<div
						class="flex flex-wrap items-center gap-4 text-sm text-gray-600 dark:text-gray-300"
					>
						<span class="inline-flex items-center gap-1.5">
							<span class="text-rose-400" aria-hidden="true"
								>♥</span
							>
							{data.communityStats.likes}
							{data.communityStats.likes === 1 ? "like" : "likes"}
						</span>

						<span class="inline-flex items-center gap-1.5">
							<span aria-hidden="true">💬</span>
							{data.communityStats.commentCount}
							{data.communityStats.commentCount === 1
								? "comment"
								: "comments"}
						</span>
					</div>
				{/if}
			</div>

			{#if !data.communityStats}
				<p class="mt-4 text-sm text-gray-500 dark:text-gray-400">
					Community statistics are currently unavailable.
				</p>
			{/if}

			<!-- Divider -->
			<div
				class="my-6 border-t border-gray-200/70 dark:border-white/10"
			></div>

			<!-- Comments -->
			<div class="flex flex-wrap items-center justify-between gap-3">
				<h3
					class="text-xl font-medium text-gray-900 dark:text-cyan-100"
				>
					Recent comments
				</h3>

				{#if data.communityComments?.comments?.length}
					<span class="text-xs text-gray-500 dark:text-gray-400">
						Newest first
					</span>
				{/if}
			</div>

			{#if data.communityComments?.comments?.length}
				<div class="mt-5 flex flex-col gap-4">
					{#each data.communityComments.comments as comment (comment.id)}
						<article
							class="min-w-0 rounded-2xl border border-gray-200/50 bg-gray-100/70 p-5 dark:border-white/5 dark:bg-gray-900/50"
						>
							<div
								class="flex flex-wrap items-start justify-between gap-x-4 gap-y-1"
							>
								<strong
									class="break-words font-semibold text-gray-900 dark:text-cyan-100"
								>
									{comment.author}
								</strong>

								<time
									class="shrink-0 text-xs text-gray-500 dark:text-gray-400"
									datetime={comment.createdAt}
								>
									{new Date(
										comment.createdAt,
									).toLocaleString()}
								</time>
							</div>

							<p
								class="mt-3 whitespace-pre-wrap break-words leading-relaxed text-gray-700 dark:text-gray-300"
							>
								{comment.content}
							</p>
						</article>
					{/each}
				</div>

				{#if data.communityComments.pageCount > 1}
					<p class="mt-5 text-sm text-gray-500 dark:text-gray-400">
						Showing the latest 20 comments.
					</p>
				{/if}
			{:else}
				<div
					class="mt-5 rounded-2xl border border-dashed border-gray-300/60 px-5 py-10 text-center dark:border-white/10"
				>
					<p class="text-gray-500 dark:text-gray-400">
						No comments yet. Be the first to comment in Sonolus!
					</p>
				</div>
			{/if}

			<!-- Sign-in notice -->
			<div
				class="mt-6 rounded-xl bg-gray-100/60 px-4 py-3 text-sm text-gray-500 dark:bg-white/5 dark:text-gray-400"
			>
				To like or comment, open this chart in Sonolus. Website sign-in
				is coming later.
			</div>
		</section>
	</div>
</section>
