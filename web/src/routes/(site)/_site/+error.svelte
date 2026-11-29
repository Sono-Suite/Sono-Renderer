<script lang="ts">
    import { page } from "$app/state";
    import { base } from "$app/paths";

    const home = `${base}/`;

    import { getContext } from "svelte";

    const theme = getContext<{
        isDarkMode: boolean;
    }>("theme");

    const ERROR_TITLES: Record<number, string> = {
        400: "Bad request!",
        401: "Authentication required!",
        403: "Access denied!",
        404: "This page doesn't exist!",
        429: "Too many requests!",
        500: "Internal server error!",
        502: "Bad gateway!",
        503: "Service unavailable!",
    };

    const CONFIG = {
        name: "Oops! Error code: ",
        unknown: "An unknown server error has occured.",
        lastUpdated: "10/12/2026",

        error: {
            content: [
                {
                    name: "Something went wrong!",
                    content: [
                        `An error occurred while accessing this page.
                        This website is currently in development, and some bugs may emerge.`,
                    ],
                },
                {
                    name: "Contact",
                    content: [
                        `Contact us at business@nexint.ca (E-mail), or @Nexint on Discord.
                        I do not provide any guarantees on my responsiveness by E-mail.`,
                    ],
                },
            ],
            disclaimer: [
                {
                    name: "How did I get here?",
                    content: [
                        `Common ways you may have gotten here:`,
                        `- Invalid URL`,
                        `- No Authentication`,
                        `- Intentionally triggering a 404 / 500 error`,
                        `- Server-side bugs`,
                        `Hope this helps!`,
                    ],
                },
            ],
        },
    };
</script>

<section
    class="animate-fade-in-up mx-auto w-full max-w-7xl px-6 py-10 md:px-10 lg:px-12"
>
    <div class="mx-auto max-w-screen-xl px-5 md:px-20">
        <!-- Navigation -->
        <a
            href={home}
            class="inline-flex items-center gap-2 text-sm font-medium text-blue-600 transition-colors hover:text-blue-700 hover:underline dark:text-cyan-300 dark:hover:text-cyan-200"
        >
            <span aria-hidden="true">←</span>
            Back to home
        </a>
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mt-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-100 mt-2 text-4xl">
                    {CONFIG.name}{page.status}
                </p>
            </div>
        </div>

        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-2xl">
                    Last Updated {CONFIG.lastUpdated}
                </p>
            </div>
        </div>

        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
            {#each CONFIG.error.content as term, idx (idx)}
                <div
                    class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} hover:animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                >
                    <p
                        class="text-black text-center dark:text-cyan-200 text-xl"
                    >
                        {idx === 0
                            ? (ERROR_TITLES[page.status] ?? CONFIG.unknown)
                            : term.name}
                    </p>

                    {#each idx === 0 && page.status === 404 ? ["The URL you requested could not be found. Check the address or return to the homepage."] : term.content as text, textIdx (textIdx)}
                        <p
                            class="text-center text-gray-500 dark:text-cyan-300 mt-2 text-sm"
                        >
                            {text}
                        </p>
                    {/each}
                </div>
            {/each}
        </div>

        <div class="grid grid-cols-1 gap-8 mt-10">
            {#each CONFIG.error.disclaimer as term, idx (idx)}
                <div
                    class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} hover:animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                >
                    <p
                        class="text-black text-center dark:text-cyan-200 text-xl"
                    >
                        {term.name}
                    </p>

                    {#each term.content as text, textIdx (textIdx)}
                        <p
                            class="text-center text-gray-500 dark:text-cyan-300 mt-2 text-sm"
                        >
                            {text}
                        </p>
                    {/each}
                </div>
            {/each}
        </div>
    </div>
</section>
