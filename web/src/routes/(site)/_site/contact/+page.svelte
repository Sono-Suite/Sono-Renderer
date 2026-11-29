<script lang="ts">
    import { getContext } from "svelte";

    const theme = getContext<{
        isDarkMode: boolean;
    }>("theme");
    import { Gamepad2, Play, Mail, Earth, Headphones } from "lucide-svelte";

    const CONFIG = {
        contact: {
            name: "Contact",
            desc: "Contact me!",
            content: [
                {
                    name: "main contact",
                    id: "3main",
                    content: [
                        {
                            name: "Odysee",
                            content: "My odysee account!",
                            keywords: ["Personal"],
                            type: "Social Media",
                            url: "https://odysee.com/@Nexint:4",
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Gamepad2,
                            iconHex: "#ffffff",
                        },
                        {
                            name: "YouTube",
                            content: "My YouTube Platform!",
                            keywords: ["Business"],
                            type: "Social Media",
                            url: "https://www.youtube.com/@Nexint",
                            color: "hover:bg-red-200 dark:hover:bg-red-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Play,
                            iconHex: "#ffd0d0",
                        },
                        {
                            name: "E-mail",
                            content: "Business E-mail.",
                            keywords: ["Business"],
                            type: "Direct Message",
                            url: "mailto:business@nexint.ca",
                            color: "hover:bg-red-200 dark:hover:bg-red-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Mail,
                            iconHex: "#ffd0d0",
                        },
                    ],
                },
                {
                    name: "Servers",
                    content: "Stoat / Discord servers",
                },
                {
                    name: "discord servers lol",
                    id: "2",
                    content: [
                        {
                            name: "Stoat",
                            content: "My personal stoat server!",
                            keywords: ["Personal"],
                            type: "personal",
                            url: "https://stoat.nexint.ca/",
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Earth,
                            iconHex: "#ffd0d0",
                        },
                        {
                            name: "Discord",
                            content: "My personal discord server!",
                            keywords: ["Personal", "Business"],
                            type: "business",
                            url: "https://discord.nexint.ca/",
                            color: "hover:bg-red-200 dark:hover:bg-red-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Headphones,
                            iconHex: "#ffd0d0",
                        },
                    ],
                },
            ],
        },
    };
</script>

<section class="animate-fade-in-up mx-auto w-full max-w-7xl px-6 py-10 md:px-10 lg:px-12">
	<div class="mx-auto max-w-screen-xl px-5 md:px-20">
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mt-10"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-100 mt-2 text-4xl">
                    {CONFIG.contact.name}
                </p>
            </div>
        </div>

        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-2xl">
                    {CONFIG.contact.desc}
                </p>
            </div>
        </div>

        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>

        {#each CONFIG.contact.content as term, idx (idx)}
            {#if term.id === "3main"}
                <div class="grid grid-cols-1 lg:grid-cols-3 gap-8 mt-10">
                    {#each term.content as text, idx (idx)}
                        <a
                            href={text.url}
                            class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                        >
                            <div
                                class="absolute top-0 left-0 w-full h-1 bg-gradient-to-r from-blue-500 to-purple-500 opacity-0 group-hover:opacity-100 transition-opacity duration-500"
                            ></div>

                            <div class="flex items-center mb-4">
                                <div
                                    class={`p-2 ${text.iconColor} rounded-lg text-blue-700 dark:text-blue-400 mr-4`}
                                >
                                    <text.icon size={20} color={text.iconHex} />
                                </div>
                                <div
                                    class="text-xs font-bold tracking-wider text-purple-400 uppercase transition-colors"
                                >
                                    {text.type}
                                </div>
                            </div>

                            <p class="text-black dark:text-cyan-200 text-xl">
                                {text.name}
                            </p>
                            <p
                                class="text-gray-400 dark:text-cyan-300 mt-2 mb-4 text-sm flex-grow"
                            >
                                {text.content}
                            </p>

                            <div class="mt-auto pt-4 border-t border-gray-300">
                                <div class="flex flex-wrap gap-2">
                                    {#each text.keywords as text2, keywordIdx (keywordIdx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-100 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors duration-300 text-center text-gray-400 `}
                                        >
                                            {text2}
                                        </span>
                                    {/each}
                                </div>
                            </div>
                        </a>
                    {/each}
                </div>
            {:else if term.id === "3row"}
                <div class="grid grid-cols-1 lg:grid-cols-3 gap-8 mt-10">
                    {#each term.content as text, idx (idx)}
                        <div
                            class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                        >
                            <div
                                class="absolute top-0 left-0 w-full h-1 bg-gradient-to-r from-blue-500 to-purple-500 opacity-0 group-hover:opacity-100 transition-opacity duration-500"
                            ></div>

                            <div class="flex items-center mb-4">
                                <div
                                    class={`p-2 ${text.iconColor} rounded-lg text-blue-700 dark:text-blue-400 mr-4`}
                                >
                                    <text.icon size={20} color={text.iconHex} />
                                </div>
                                <div
                                    class="text-xs font-bold tracking-wider text-purple-400 uppercase transition-colors"
                                >
                                    {text.name}
                                </div>
                            </div>

                            <div class="mb-auto">
                                <div class="flex flex-wrap gap-2">
                                    {#each text.keywords as text2, keywordIdx (keywordIdx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-50 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors text-center text-gray-400 `}
                                        >
                                            {text2}
                                        </span>
                                    {/each}
                                </div>
                            </div>
                        </div>
                    {/each}
                </div>
            {:else if term.id === "2"}
                <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
                    {#each term.content as text, idx (idx)}
                        <a
                            href={text.url}
                            class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                        >
                            <div
                                class="absolute top-0 left-0 w-full h-1 bg-gradient-to-r from-blue-500 to-purple-500 opacity-0 group-hover:opacity-100 transition-opacity duration-500"
                            ></div>

                            <div class="flex items-center mb-4">
                                <div
                                    class={`p-2 ${text.iconColor} rounded-lg text-blue-700 dark:text-blue-400 mr-4`}
                                >
                                    <text.icon size={20} color={text.iconHex} />
                                </div>
                                <div
                                    class="text-xs font-bold tracking-wider text-purple-400 uppercase transition-colors"
                                >
                                    {text.type}
                                </div>
                            </div>

                            <p class="text-black dark:text-cyan-200 text-xl">
                                {text.name}
                            </p>
                            <p
                                class="text-gray-400 dark:text-cyan-300 mt-2 mb-4 text-sm flex-grow"
                            >
                                {text.content}
                            </p>

                            <div class="mt-auto pt-4 border-t border-gray-300">
                                <div class="flex flex-wrap gap-2">
                                    {#each text.keywords as text2, keywordIdx (keywordIdx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-50 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors text-center text-gray-400 `}
                                        >
                                            {text2}
                                        </span>
                                    {/each}
                                </div>
                            </div>
                        </a>
                    {/each}
                </div>
            {:else}
                <div>
                    <div
                        class="flex flex-row md:flex-row items-center gap-12 relative mt-10"
                    >
                        <div
                            class="w-full md:text-left text-center z-10 delay-100"
                        >
                            <p
                                class="text-black dark:text-cyan-100 mt-2 text-4xl"
                            >
                                {term.name}
                            </p>
                        </div>
                    </div>

                    <div
                        class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
                    >
                        <div
                            class="w-full md:text-left text-center z-10 delay-100"
                        >
                            <p
                                class="text-black dark:text-cyan-200 mt-2 text-2xl"
                            >
                                {term.content}
                            </p>
                        </div>
                    </div>

                    <div
                        class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
                    ></div>
                </div>
            {/if}
        {/each}
    </div>
</section>
