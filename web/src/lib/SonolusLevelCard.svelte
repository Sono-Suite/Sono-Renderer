
<script lang="ts">
	import QRCode from 'qrcode';
	import { onMount } from 'svelte';
	import type { SonolusLevel } from '../routes/(site)/_site/levels/types';
	import { backendUrl, backendResourceUrl } from '$lib/config';

	let {
		level,
		variant = 'card'
	}: {
		level: SonolusLevel;
		variant?: 'card' | 'detail';
	} = $props();

	const isDetail = $derived(variant === 'detail');

	const detailUrl = $derived(
		`/levels/${encodeURIComponent(level.name)}`
	);

	let sonolusUrl = $state('');
	let qrCode = $state('');
	let showQr = $state(false);
	let launchUnconfirmed = $state(false);

	let launchTimer: ReturnType<typeof setTimeout> | undefined;
	let cleanupLaunch: (() => void) | undefined;

	onMount(() => {
		const backend = new URL(backendUrl(`levels/${encodeURIComponent(level.name)}`), window.location.origin);
		sonolusUrl = `sonolus://${backend.host}${backend.pathname}`;

		if (isDetail) {
			showQr = true;
		}

		return () => {
			cleanupLaunch?.();

			if (launchTimer) {
				clearTimeout(launchTimer);
			}
		};
	});

	$effect(() => {
		if (!sonolusUrl) return;

		let cancelled = false;

		QRCode.toDataURL(sonolusUrl, {
			width: 320,
			margin: 1
		}).then((result) => {
			if (!cancelled) qrCode = result;
		}).catch((error) => {
			console.error('QR generation failed:', error);
		});

		return () => {
			cancelled = true;
		};
	});

	function openInSonolus() {
		if (!sonolusUrl) return;

		cleanupLaunch?.();
		if (launchTimer) clearTimeout(launchTimer);

		launchUnconfirmed = false;

		let leftPage = false;

		function cleanup() {
			window.removeEventListener('pagehide', markLeft);
			document.removeEventListener(
				'visibilitychange',
				checkVisibility
			);
		}

		function markLeft() {
			leftPage = true;
			cleanup();

			if (launchTimer) {
				clearTimeout(launchTimer);
				launchTimer = undefined;
			}
		}

		function checkVisibility() {
			if (document.visibilityState === 'hidden') {
				markLeft();
			}
		}

		cleanupLaunch = cleanup;

		window.addEventListener('pagehide', markLeft);
		document.addEventListener(
			'visibilitychange',
			checkVisibility
		);

		launchTimer = setTimeout(() => {
			cleanup();

			if (!leftPage && document.visibilityState === 'visible') {
				launchUnconfirmed = true;
				showQr = true;
			}

			launchTimer = undefined;
		}, 1800);

		window.location.href = sonolusUrl;
	}

	function toggleQr() {
		showQr = !showQr;
		launchUnconfirmed = false;
	}
</script>

<div
	class="
		group relative flex flex-col overflow-hidden rounded-3xl
		bg-white/75 ring ring-gray-900/5
		transition duration-500
		hover:bg-white hover:shadow-xl
		dark:bg-black/25 dark:hover:bg-black/50
		dark:hover:backdrop-blur-md
		{isDetail
			? 'p-6 md:p-10'
			: 'cursor-pointer p-6'}
	"
>
	<!-- Full-card navigation in list mode -->
	{#if !isDetail}
		<a
			href={detailUrl}
			aria-label={`View details for ${level.title}`}
			class="absolute inset-0 z-0 rounded-3xl focus-visible:outline-2 focus-visible:outline-blue-500"
		></a>
	{/if}

	<!-- Original blue-purple hover accent -->
	<div
		class="pointer-events-none absolute left-0 top-0 z-20 h-1 w-full
		       bg-gradient-to-r from-blue-500 to-purple-500
		       opacity-0 transition-opacity duration-500
		       group-hover:opacity-100"
	></div>

	{#if isDetail}
		<!-- DETAIL VIEW -->

		<!-- Header -->
		<div class="pointer-events-none relative z-10">
			<h1
				class="break-words text-3xl font-semibold
				       text-black md:text-4xl
				       dark:text-cyan-100"
			>
				{level.title}
			</h1>

			<p class="mt-2 text-lg text-gray-600 dark:text-cyan-300">
				{level.artists}
			</p>

			<p class="mt-2 text-sm text-gray-500 dark:text-gray-400">
				Chart by {level.author}
			</p>
		</div>

		<!-- Cover and Sonolus launcher -->
		<div
			class="relative z-10 mt-8 grid grid-cols-1
			       items-center gap-8 lg:grid-cols-2"
		>
			<div class="flex justify-center">
				{#if level.cover?.url}
					<img
						src={backendResourceUrl(level.cover.url)}
						alt={`${level.title} cover`}
						class="aspect-square w-full max-w-sm rounded-2xl
						       object-cover shadow-lg"
					/>
				{:else}
					<div
						class="flex aspect-square w-full max-w-sm
						       items-center justify-center rounded-2xl
						       bg-blue-100 text-blue-500
						       dark:bg-blue-950 dark:text-cyan-300"
					>
						No cover available
					</div>
				{/if}
			</div>

			<div class="flex flex-col items-center gap-5">
				<h2
					class="text-center text-xl font-medium
					       text-black dark:text-cyan-100"
				>
					Open in Sonolus
				</h2>

				<p
					class="max-w-sm text-center text-sm
					       text-gray-500 dark:text-gray-400"
				>
					Open this chart directly in Sonolus,
					or scan the QR code on your device.
				</p>

				<button
					type="button"
					disabled={!sonolusUrl}
					onclick={openInSonolus}
					class="rounded-full bg-gradient-to-r
					       from-blue-500 to-purple-500
					       px-7 py-3 font-medium text-white
					       shadow-md transition duration-300
					       hover:scale-105 hover:shadow-lg
					       disabled:cursor-not-allowed disabled:opacity-50"
				>
					Open in Sonolus
				</button>

				{#if launchUnconfirmed}
					<p
						role="status"
						class="max-w-sm rounded-xl bg-yellow-100
						       px-4 py-3 text-center text-sm
						       text-yellow-900
						       dark:bg-yellow-950/60
						       dark:text-yellow-200"
					>
						Sonolus may not have opened automatically.
						You can use the QR code below instead.
					</p>
				{/if}

				{#if showQr && qrCode}
					<div class="rounded-2xl bg-white p-3 shadow-md">
						<img
							src={qrCode}
							alt={`QR code for ${level.title}`}
							class="h-48 w-48"
						/>
					</div>
				{/if}

				<p class="text-center text-xs text-gray-400">
					Scan with a device that has Sonolus installed.
				</p>
			</div>
		</div>

		<!-- Level information -->
		<div
			class="relative z-10 mt-10 border-t
			       border-gray-900/10 pt-8
			       dark:border-white/10"
		>
			<h2
				class="text-xl font-semibold
				       text-black dark:text-cyan-100"
			>
				Chart Information
			</h2>

			<div class="mt-5 flex flex-wrap gap-3">
				<span
					class="rounded-xl bg-blue-100 px-4 py-2
					       text-sm font-medium text-blue-900
					       dark:bg-blue-950 dark:text-cyan-200"
				>
					Level {level.rating}
				</span>

				<span
					class="rounded-xl bg-purple-100 px-4 py-2
					       text-sm font-medium text-purple-900
					       dark:bg-purple-950 dark:text-purple-200"
				>
					{level.engine?.title ?? 'Unknown Engine'}
				</span>
			</div>
		</div>

	{:else}
		<!-- COMPACT CARD VIEW -->

		<div class="pointer-events-none relative z-10 flex gap-4">
			{#if level.cover?.url}
				<img
					src={backendResourceUrl(level.cover.url)}
					alt={`${level.title} cover`}
					class="h-24 w-24 shrink-0 rounded-xl object-cover"
				/>
			{:else}
				<div
					class="flex h-24 w-24 shrink-0 items-center
					       justify-center rounded-xl bg-blue-100
					       text-xs text-blue-500
					       dark:bg-blue-950 dark:text-cyan-300"
				>
					No cover
				</div>
			{/if}

			<div class="min-w-0">
				<h2
					class="break-words text-xl text-black
					       transition-colors group-hover:text-blue-600
					       dark:text-cyan-200
					       dark:group-hover:text-cyan-100"
				>
					{level.title}
				</h2>

				<p class="mt-1 text-sm text-gray-500 dark:text-cyan-300">
					{level.artists}
				</p>

				<p class="mt-2 text-sm text-gray-400">
					Chart by {level.author}
				</p>
			</div>
		</div>

		<div class="pointer-events-none relative z-10 mt-4 flex flex-wrap gap-2">
			<span
				class="rounded-lg bg-blue-100 px-2.5 py-1
				       text-sm text-blue-900
				       dark:bg-blue-950 dark:text-cyan-200"
			>
				Level {level.rating}
			</span>

			<span
				class="rounded-lg bg-purple-100 px-2.5 py-1
				       text-sm text-purple-900
				       dark:bg-purple-950 dark:text-purple-200"
			>
				{level.engine?.title ?? 'Unknown Engine'}
			</span>
		</div>

		<!-- Independent controls -->
		<div class="pointer-events-auto relative z-20 mt-auto flex flex-wrap gap-2 pt-6">
			<button
				type="button"
				disabled={!sonolusUrl}
				onclick={openInSonolus}
				class="rounded-full bg-gradient-to-r
				       from-blue-500 to-purple-500
				       px-4 py-2 text-sm text-white
				       transition hover:scale-105
				       disabled:cursor-not-allowed disabled:opacity-50"
			>
				Open in Sonolus
			</button>

			<button
				type="button"
				onclick={toggleQr}
				aria-expanded={showQr}
				class="rounded-full bg-blue-100 px-4 py-2
				       text-sm text-black transition hover:scale-105
				       dark:bg-blue-900 dark:text-white"
			>
				{showQr ? 'Hide QR' : 'QR Code'}
			</button>
		</div>

		{#if showQr}
			<div class="pointer-events-auto relative z-20 mt-5 flex flex-col items-center gap-3">
				{#if launchUnconfirmed}
					<p
						role="status"
						class="rounded-xl bg-yellow-100 px-4 py-3
						       text-center text-sm text-yellow-900
						       dark:bg-yellow-950/60 dark:text-yellow-200"
					>
						Sonolus may not have opened automatically.
						Try scanning this QR code instead.
					</p>
				{/if}

				{#if qrCode}
					<div class="rounded-2xl bg-white p-3 shadow-md">
						<img
							src={qrCode}
							alt={`QR code for ${level.title}`}
							class="h-40 w-40"
						/>
					</div>
				{:else}
					<p class="text-sm text-gray-500">
						Preparing QR code...
					</p>
				{/if}
			</div>
		{/if}
	{/if}
</div>
