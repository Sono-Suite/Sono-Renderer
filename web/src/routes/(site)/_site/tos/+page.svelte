<script lang="ts">
    import { getContext } from 'svelte';

    const theme = getContext<{
        isDarkMode: boolean;
    }>('theme');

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
        terms: {
            name: "Nexint Terms and Conditions",
            version: "Version 4.4.0",
            lastUpdated: "9/12/2026 - Updated very frequently.",
            content: [
                {
                    name: "Allowed Use Cases",
                    content: [
                        "You may use and monetize your content that incorporates Nexint Products / Services, subject to all restrictions on this page.",
                        "Credit is required for all of Nexint Products / Services, unless otherwise stated.",
                        "Unlimited personal, non-commercial usage (downloading, local playback, etc.) of my content is explicitly allowed, unless you break my Terms and Conditions.",
                        "Mandatory attribution is required for all uses unless an explicit open-source or closed-source license states otherwise.",
                        "Have fun! I made the Nexint Terms and Conditions as lenient as possible (within reason), so that you can have as much creative freedom as possible.",
                    ],
                },
                {
                    name: "Forbidden Use Cases:",
                    content: [
                        "Non-transformative reposts of Nexint content is not allowed.",
                        "You must not use Nexint Products / Services within any material that promotes hate speech, discrimination, harassment, or breaks the law in Canada and in your country of origin.",
                        "Nexint Products / Services are not allowed to be used in any Generative AI model without express permission from Nexint.",
                        "All of Nexint Products / Services remain the sole property of Nexint. You may not claim any ownership or exclusive rights, unless this has been specified in private.",
                        "You may not claim to own Nexint Products / Services or claim to be affiliated with Nexint without prior authorization.",
                        "If said content that you want to use is a collaboration between me and other parties, do not use it without contacting either me or the other party.",
                    ],
                },
            ],
            legal: [
                {
                    name: "Definitions:",
                    content: [
                        "These definitions are to be used when using the Nexint Terms and Conditions.",
                        '"Non-transformative reposts": Usage of my content without adding original content. The original content must be placed in good faith, and must consist of the majority of a video, or the main point of a video.',
                        "To note: Playing my charts and uploading your own gameplay is explicitly allowed.",
                        '*"Gen AI": A subfield of artificial intelligence that uses generative models to generate text, images, videos, audio, software code or other forms of data. (Copied from Wikipedia)',
                        '**"Mandatory Attribution": The requirement to give proper attribution to Nexint.',
                        "To comply, please provide a direct link to the asset source in your video description or title.",
                        'Providing a link to "https://nexint.ca/charts" suffices as providing credit.',
                        '"Product": Any digital or physical item, including charts, videos, music, audio, software, and more.',
                        '"Service": An act or use for which stems from Nexint or Nexint Servers over to you, the end consumer.',
                        '"Nexint Terms and Conditions": This document, which outlines guidelines on how to correctly use Nexint Products and Services.',
                        "These definitions may be expanded upon in the future.",
                    ],
                },
                {
                    name: "Brand Guidelines:",
                    content: [
                        "Commercial usage and monetization are restricted to individuals and companies who make an annual revenue under $1,000,000 USD.",
                        "For all other corporations, you must obtain written permission from Nexint before using my services.",
                        "Suggestion: If you wish to use one of my charts, please upload your video after the official chart video or preview has been released. Does not apply if the chart is over 1 month old. This is not mandatory, but a sign of good faith.",
                        "Impersonation and false endorsement are not allowed. You may not use Nexint Products and Services in a way that implies official partnership.",
                        'Fan channels / accounts of Nexint must display a disclaimer stating so. ("Unofficial Fan Account")',
                        "When using my tools, please make your own identity! Don't rely on Nexint tools only.",
                        "All Nexint Products / Services that revolve around coding are proprietary and closed source unless explicitly designated under an open source license. Unauthorized use or modification is prohibited.",
                    ],
                },
                {
                    name: "Disclaimers:",
                    content: [
                        "I reserve the right to terminate your access to Nexint Products / Services after a 7 day grace period if and only if your content breaches the Nexint Terms and Conditions or Social Media platform guidelines and remains uncorrected.",
                        "The Nexint Terms and Conditions can be amended at any time, and any / all updates apply 14 days after publication.",
                        "Any continual harassment of Nexint or any parties affiliated with Nexint constitutes an immediate breach of Nexint Terms and Services, and your access and usage of Nexint Products / Services will be terminated after 7 days.",
                        "If you believe your access has been restricted in error, or if you require extended commercial licensing permissions, please contact: business@nexint.ca",
                        "You may get a claim on your videos if you use my music. Dispute this claim unless your usage goes against Nexint Terms and Conditions.",
                        "Notice of a breach of the Nexint Terms and Conditions will be delivered via email or direct message. The 7 day grace period begins immediately upon sending said message, and resolving the breach within this window automatically halts termination without further action.",
                        "Legal disputes will be handled in Canada.",
                    ],
                },
                {
                    name: "Privacy:",
                    content: [
                        "Using any of my services or products implies an agreement to my privacy policy. See at: https://www.nexint.ca/privacy/",
                        "If you do not agree with my privacy policy, please immediately stop using any Nexint services or products.",
                        "You may request for your data to be opted out in select projects, where I am actively tracking analytics (Mikubot, etc).",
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
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mt-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-100 mt-2 text-4xl">
                    {CONFIG.terms.name}
                </p>
            </div>
        </div>
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-2xl">
                    {CONFIG.terms.version} - Last Updated {CONFIG.terms
                        .lastUpdated}
                </p>
            </div>
        </div>
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-xl">
                    Community Guidelines:
                </p>
            </div>
        </div>
        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>
        <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
            {#each CONFIG.terms.content as term, idx (idx)}
                <div
                    class="flex flex-col md:text-left z-10 animate-fade-in-up hover:animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden"
                    class:customDarkCSS={theme.isDarkMode}
                    class:delay-0={idx === 0}
                    class:delay-1={idx === 1}
                    class:delay-2={idx === 2}
                    class:delay-3={idx === 3}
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
        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-xl">
                    Legal TOS:
                </p>
            </div>
        </div>
        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>
        <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
            {#each CONFIG.terms.legal as term, idx (idx)}
                <div
                    class="flex flex-col md:text-left z-10 animate-fade-in-up hover:animate-fade-in-up bg-white/75 hover:bg-white dark:bg-black/25 dark:hover:bg-black/50 dark:hover:backdrop-blur-md group rounded-3xl px-6 py-6 ring ring-gray-900/5 transition duration-500 hover:shadow-xl relative overflow-hidden"
                    class:customDarkCSS={theme.isDarkMode}
                    style:animation-delay={`${idx * 100}ms`}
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
