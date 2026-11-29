<script lang="ts">
    import { getContext } from "svelte";

    const theme = getContext<{
        isDarkMode: boolean;
    }>("theme");

    const CONFIG = {
        personal: {
            name: "Nexint",
            blurb: "Hi, I'm Nexint!",
            initials: "Nex.",
            title: "Composer / Content Creator",
            profileImage: "/pfp.png",
            paragraph: [
                "Working to make the best videos, code and projects for you!",
                "Check out the rest of this website!",
            ],
            bioParagraph:
                "Working to make the best videos and projects for you!",
            bioParagraph2: "I kind of suck at content.",
        },
        copyright: {
            name: "Copyright Notice",
            version: "Version 1.1.0",
            lastUpdated: "2/22/2026",
            content: [
                {
                    name: "Note:",
                    content: [
                        "My Terms and Conditions are a simplified document for sake of berevity that is not legally binding.",
                        "You must not indicate, whether implied or otherwise, that you are affiliated with me, unless given explicit permission.",
                        "Unless otherwise specified, I still maintain all rights to all of my content.",
                        "Any of my terms can be updated at any time, for any reason, and all use cases must fall under my new terms effective immediately.",
                        "I hold the right to revoke or allow any access to my content, for any reason, regardless of T&C.",
                        "I do not guararantee ANY liability, nor availability, of any piece of content I make on the internet.",
                        "Anything I own under the Nexint branding is protected by copyright law, and is not allowed to be used. This includes banners and other assets.",
                    ],
                },
                {
                    name: "Legal Disclaimer:",
                    content: [
                        `Notwithstanding any other term or condition of the Nexint T&C + the Nexint Copyright Notice, everything produced under "Nexint" and / or sub-brands is provided "AS IS" and there are no
                                warranties, representations, or conditions of any kind, oral or written, express of implied, in fact or in law, including the implied warranties or conditions of merchantable quality, fitness
                                for a particular purpose, enforceability, validity and non-infringement and those arising by statue or otherwise in law or from a course of dealing or usage of trade. In no event shall I be
                                liable, whether in contract (including fundamental breach and breach of a fundamental term), tort (including negligince) or otherwise, for damages (including direct, indirect, incidental,
                                consequential, special, puntiive, exemplary and aggrivated damages and damages for loss of use, profits or revenue or failure to realize expected outcomes) or any other remedy relating to
                                this agreement, including the termination of this agreement by Nexint. This condition also applies to every single product or service licensed under Nexint's sub brands, inclduing but not
                                limited to: CloudRay, OpenBot, MikuBot.`,
                    ],
                },
            ],
        },
        backgrounds: {
            light: "https://images.unsplash.com/photo-1618005182384-a83a8bd57fbe?q=80&w=2564&auto=format&fit=crop",
            dark: "/background.png",
        },
    };
</script>


<section class="animate-fade-in-up mx-auto w-full max-w-7xl px-6 py-10 md:px-10 lg:px-12">
	<div class="mx-auto max-w-screen-xl px-5 md:px-20">
        <div class="flex flex-row md:flex-row items-center gap-12 relative mt-5">
            <div class="w-full md:text-left text-center z-10 delay-100 ">
                <p class="text-black dark:text-cyan-100 mt-2 text-4xl ">
                    {CONFIG.copyright.name}
                </p>
            </div>
        </div>

        <div class="flex flex-row md:flex-row items-center gap-12 relative mb-5">
            <div class="w-full md:text-left text-center z-10 delay-100 ">
                <p class="text-black dark:text-cyan-200 mt-2 text-2xl ">
                    {CONFIG.copyright.version} - Last Updated {CONFIG.copyright.lastUpdated}
                </p>
            </div>
        </div>

        <div class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"></div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
            {#each CONFIG.copyright.content as term, idx (idx)}
                <div
                    class={`flex flex-col md:text-left z-10 animate-fade-in-up delay-${idx} hover:animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden`}
                >
                    <p class="text-black text-center dark:text-cyan-200 text-xl ">
                        {term.name}
                    </p>

                    {#each term.content as text, textIdx (textIdx)}
                        <p class="text-center text-gray-500 dark:text-cyan-300 mt-2 text-sm ">
                            {text}
                        </p>
                    {/each}
                </div>
            {/each}
        </div>
    </div>
</section>
