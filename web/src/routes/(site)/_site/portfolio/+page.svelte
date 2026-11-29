<script lang="ts">
    import { getContext } from "svelte";

    const theme = getContext<{
        isDarkMode: boolean;
    }>("theme");

    import {
        Monitor,
        Gamepad2,
        Play,
        Code2,
        Music2,
        Video,
        Layers,
        Palette,
    } from "lucide-svelte";

    const CONFIG = {
        portfolio: {
            name: "Portfolio",
            desc: "Stuff I've Done! Click the tiles to explore.",
            id: "3main",
            content: [
                {
                    name: "Important Projects:",
                    id: "3main",
                    content: [
                        {
                            name: "MikuBot",
                            content:
                                "A Discord bot used by thousands of people around the world. (@Miku#0100)",
                            keywords: ["NodeJS", "JS"],
                            type: "Software Backend",
                            url: "https://github.com/nexints/open-bot",
                            color: "hover:bg-green-200 dark:hover:bg-green-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Monitor,
                            iconHex: "#80ffff",
                        },
                        {
                            name: "Physical Rhythm Game",
                            content:
                                "A lightweight 2D rhythm game built from scratch using C++ and an arduino.",
                            keywords: ["C++", "Arduino"],
                            type: "Hardware + Software",
                            url: "https://www.youtube.com/shorts/9V0YgC2ooYY",
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Gamepad2,
                            iconHex: "#ffffff",
                        },
                        {
                            name: "Nexint",
                            content:
                                "My entire channel (@Nexint on YT), plus the website associated with it!",
                            keywords: ["HTML", "CSS", "NextJS"],
                            type: "Software Frontend",
                            url: "https://nexint.ca/",
                            color: "hover:bg-purple-200 dark:hover:bg-purple-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Play,
                            iconHex: "#ffd0d0",
                        },
                    ],
                },
                {
                    name: "Experience",
                    content: "Actual real world experience.",
                },
                {
                    name: "experience",
                    id: "2",
                    content: [
                        {
                            name: "Coding",
                            content:
                                "Coder for 9+ years, started sometime in 2017",
                            keywords: ["Personal", "Business", "VSCode"],
                            type: "2017-Present",
                            url: "https://github.com/nexints",
                            color: "hover:bg-red-200 dark:hover:bg-red-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Code2,
                            iconHex: "#ffffff",
                        },
                        {
                            name: "Producer",
                            content:
                                "Music producer for 4+ years, started Oct. 2021",
                            keywords: ["Personal", "FL Studio"],
                            type: "2021-Present",
                            url: "https://www.youtube.com/@Nex_Beats",
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Music2,
                            iconHex: "#ffd0d0",
                        },
                        {
                            name: "Video Editor",
                            content:
                                "Video editing for 5+ years, started sometime in 2021",
                            keywords: ["Personal", "Davinci Resolve"],
                            type: "2021-Present",
                            url: "https://www.youtube.com/@Nex_Beats",
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Video,
                            iconHex: "#ffd0d0",
                        },
                        {
                            name: "Content Creator",
                            content:
                                "Content creator for 8+ years, started Oct. 2018",
                            keywords: ["Business", "Everything"],
                            type: "2018-Present",
                            url: "https://www.youtube.com/@Nexint",
                            color: "hover:bg-red-200 dark:hover:bg-red-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Play,
                            iconHex: "#ffd0d0",
                        },
                    ],
                },
                {
                    name: "Technical Know-how",
                    content: "Stuff I've learned over the years.",
                },
                {
                    name: "stuff lol",
                    id: "3row",
                    content: [
                        {
                            name: "Languages",
                            keywords: [
                                "HTML",
                                "CSS",
                                "Javascript",
                                "Java",
                                "Python",
                                "C++",
                                "Batch",
                            ],
                            color: "hover:bg-cyan-200 dark:hover:bg-cyan-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Code2,
                            iconHex: "#ffd0d0",
                        },
                        {
                            name: "Frameworks",
                            keywords: [
                                "NextJS",
                                "ExpressJS",
                                "NodeJS",
                                "React",
                                "Tailwind CSS",
                                "JQuery",
                                "REST API",
                                "Discord.js",
                            ],
                            color: "hover:bg-green-200 dark:hover:bg-green-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Layers,
                            iconHex: "#80ff80",
                        },
                        {
                            name: "Programs",
                            keywords: [
                                "Davinci Resolve",
                                "Procreate",
                                "Befunky",
                                "Photopea",
                                "FL Studio",
                                "VSCode",
                            ],
                            color: "hover:bg-purple-200 dark:hover:bg-purple-800",
                            iconColor:
                                "bg-gradient-to-tr from-blue-500 to-purple-500",
                            icon: Palette,
                            iconHex: "#ffffff",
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
            class="flex flex-row md:flex-row items-center gap-12 relative mt-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p
                    class="text-black dark:text-cyan-100 mt-2 text-4xl transition-color duration-200"
                >
                    {CONFIG.portfolio.name}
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
                    {CONFIG.portfolio.desc}
                </p>
            </div>
        </div>
        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>

        {#each CONFIG.portfolio.content as term, idx (idx)}
            {#if term.id === "3main"}
                <div class="grid grid-cols-1 lg:grid-cols-3 gap-8 mt-10">
                    {#each term.content as text, idx (idx)}
                        <a
                            href={'url' in text ? text.url : undefined}
                            class="flex flex-col md:text-left z-10 animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden"
                            style:animation-delay={`${idx * 100}ms`}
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
                                    {'type' in text ? text.type : ''}
                                </div>
                            </div>
                            <p class="text-black dark:text-cyan-200 text-xl">
                                {text.name}
                            </p>
                            <p
                                class="text-gray-400 dark:text-cyan-300 mt-2 mb-4 text-sm flex-grow"
                            >
                                {'content' in text ? text.content : ''}
                            </p>
                            <div class="mt-auto pt-4 border-t border-gray-300">
                                <div class="flex flex-wrap gap-2">
                                    {#each text.keywords as text2, idx (idx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-100 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors duration-300 text-center text-gray-400`}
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
                            class="flex flex-col md:text-left z-10 animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden"
                            style:animation-delay={`${idx * 100}ms`}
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
                                    {#each text.keywords as text2, idx (idx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-50 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors text-center text-gray-400`}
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
                            href={'url' in text ? text.url : undefined}
                            class="flex flex-col md:text-left z-10 animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden"
                            style:animation-delay={`${idx * 100}ms`}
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
                                    {'type' in text ? text.type : ''}
                                </div>
                            </div>
                            <p class="text-black dark:text-cyan-200 text-xl">
                                {text.name}
                            </p>
                            <p
                                class="text-gray-400 dark:text-cyan-300 mt-2 mb-4 text-sm flex-grow"
                            >
                                {'content' in text ? text.content : ''}
                            </p>
                            <div class="mt-auto pt-4 border-t border-gray-300">
                                <div class="flex flex-wrap gap-2">
                                    {#each text.keywords as text2, idx (idx)}
                                        <span
                                            class={`px-2.5 py-1 bg-blue-50 border border-blue-100 dark:bg-blue-950 dark:border-blue-900 ${text.color} text-sm font-semibold rounded-lg transition-colors text-center text-gray-400`}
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
