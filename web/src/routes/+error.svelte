
<script lang="ts">
    import { page } from '$app/state';
    import { base } from '$app/paths';

    const home = `${base}/`;
</script>

<svelte:head>
    <title>big error happened tm</title>
</svelte:head>

<div class="flex min-h-screen flex-col items-center justify-center px-6 text-center">
    <h1 class="text-7xl font-bold">
        {page.status}
    </h1>

    <h2 class="mt-5 text-2xl font-semibold">
        {page.status === 404
            ? 'Page not found'
            : 'Something went wrong'}
    </h2>

    <p class="mt-3 max-w-md text-gray-500 dark:text-gray-400">
        {page.status === 404
            ? "This page doesn't exist or may have moved."
            : "We couldn't load this page. Please try again."}
    </p>

    <a
        href={home}
        class="mt-8 rounded-xl bg-blue-600 px-6 py-3 font-semibold text-white transition hover:bg-blue-700"
    >
        ← Back to Home
    </a>
</div>
