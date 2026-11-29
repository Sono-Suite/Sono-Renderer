<script lang="ts">
    import { page } from "$app/state";
    import { Menu, X, Moon, Sun } from "lucide-svelte";
    import { fade, fly, scale } from "svelte/transition";

    let {
        darkMode,
        toggleDarkMode,
    }: {
        darkMode: boolean;
        toggleDarkMode: () => void;
    } = $props();

    let mobileMenuOpen = $state(false);

    const navItems = [
        { href: "/", label: "Home" },
        { href: "/levels", label: "Charts" },
        { href: "/about", label: "About" },
        { href: "/portfolio", label: "Portfolio" },
        { href: "/tos", label: "Terms" },
        { href: "/copyright", label: "Copyright" },
        { href: "/contact", label: "Contact" },
    ];

    function isActive(href: string) {
        return page.url.pathname === href;
    }
</script>

<div class="relative">
    <nav
    class={`mx-auto my-2 w-[calc(100%-1.5rem)] max-w-6xl rounded-full
    bg-blue-200/75 p-2 backdrop-blur-md
    transition-all duration-300 ease-in-out
    dark:bg-blue-900/50
    ${darkMode ? "customDarkCSS" : "customCSS"}`}
>
        <div class="grid grid-cols-[1fr_auto_1fr] items-center px-1">
            <!-- Profile -->
            <a href="/" class="justify-self-start">
                <img
                    src="/pfp.png"
                    alt="Nexint Profile Picture"
                    class="h-8 w-8 rounded-full"
                />
            </a>

            <!-- Desktop navigation -->
            <div
                class="hidden items-center justify-self-center gap-4 text-black lg:flex"
            >
                {#each navItems as item}
                    <a
                        href={item.href}
                        class={`group relative inline-flex items-center justify-center
                        overflow-hidden rounded-full bg-gradient-to-br
                        from-purple-600 to-blue-500 p-0.5 text-sm font-medium
                        transition duration-150 hover:text-white
                        ${
                            isActive(item.href)
                                ? "scale-110"
                                : "scale-100 hover:scale-105 group-hover:from-blue-600 group-hover:to-purple-500"
                        }`}
                    >
                        <span
                            class={`relative rounded-full px-2 py-1
                            transition-all duration-150 ease-in
                            ${
                                isActive(item.href)
                                    ? "bg-transparent leading-5 text-white"
                                    : "bg-blue-100 text-black group-hover:bg-transparent group-hover:text-white dark:bg-blue-900/75 dark:text-white"
                            }`}
                        >
                            {item.label}
                        </span>
                    </a>
                {/each}
            </div>

            <!-- Mobile menu button -->
            <button
                type="button"
                aria-label="Toggle navigation"
                aria-expanded={mobileMenuOpen}
                onclick={() => (mobileMenuOpen = !mobileMenuOpen)}
                class="group relative inline-flex justify-self-center items-center justify-center
                overflow-hidden rounded-full bg-gradient-to-br
                from-purple-600 to-blue-500 p-0.5
                transition duration-150 hover:scale-105 lg:hidden"
            >
                <span
                    class="relative rounded-full bg-blue-100 px-2 py-1
                    text-black transition-all duration-150
                    group-hover:bg-transparent group-hover:text-white
                    dark:bg-blue-900/75 dark:text-white"
                >
                    {#if mobileMenuOpen}
                        <X size={20} />
                    {:else}
                        <Menu size={20} />
                    {/if}
                </span>
            </button>

            <!-- Theme button -->
            <button
                type="button"
                aria-label="Toggle theme"
                onclick={toggleDarkMode}
                class="group relative inline-flex justify-self-end items-center justify-center
                overflow-hidden rounded-full bg-gradient-to-br
                from-purple-600 to-blue-500 p-0.5 text-sm font-medium
                transition duration-150
                scale-100 hover:scale-105 hover:text-white"
            >
                <span
                    class="relative rounded-full bg-blue-100 px-2 py-1
                    text-black transition-all duration-150 ease-in
                    group-hover:bg-transparent group-hover:text-white
                    dark:bg-blue-900/75 dark:text-white"
                >
                    {#if darkMode}
                        <Sun size={20} />
                    {:else}
                        <Moon size={20} />
                    {/if}
                </span>
            </button>
        </div>
    </nav>

    <!-- Mobile menu OUTSIDE the nav shell -->
    {#if mobileMenuOpen}
        <!-- click-off backdrop -->
        <button
            class="fixed inset-0 z-40 bg-black/20 backdrop-blur-[1px]"
            aria-label="Close navigation menu"
            onclick={() => (mobileMenuOpen = false)}
            transition:fade={{ duration: 200 }}
        ></button>

        <!-- menu -->
        <div
            class={`absolute left-1/2 top-16 z-50
		flex w-[min(90vw,28rem)] -translate-x-1/2 flex-col gap-3
		rounded-2xl bg-blue-100/80 p-4
		backdrop-blur-md
		dark:bg-blue-700/50
		${darkMode ? "customDarkCSS" : "customCSS"}
		lg:hidden
        transition-all duration-150`}
            in:fly={{ y: -12, duration: 220 }}
            out:fly={{ y: -12, duration: 160 }}
        >
            {#each navItems as item}
                <a
                    href={item.href}
                    onclick={() => (mobileMenuOpen = false)}
                    class="group relative inline-flex w-full items-center justify-center
                    overflow-hidden rounded-full bg-gradient-to-br
                    from-purple-600 to-blue-500 p-0.5
                    transition duration-150 hover:scale-105"
                >
                    <span
                        class={`relative w-full rounded-full px-4 py-2 text-center
                        transition-all duration-150
                        ${
                            isActive(item.href)
                                ? "bg-transparent text-white"
                                : "bg-blue-100 text-black group-hover:bg-transparent group-hover:text-white dark:bg-blue-900/75 dark:text-white"
                        }`}
                    >
                        {item.label}
                    </span>
                </a>
            {/each}
        </div>
    {/if}
</div>
