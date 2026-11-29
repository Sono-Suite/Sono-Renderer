<script lang="ts">
    import { getContext } from "svelte";

    const theme = getContext<{
        isDarkMode: boolean;
    }>("theme");

    const CONFIG = {
        privacy: {
            name: "Privacy Policy",
            desc: "Version 1.1.1 - Last updated 3/1/2026",
            lastUpdated: "2/22/2026",
            content: [
                {
                    name: "What personal information do we process?",
                    content: [
                        `When you visit, use, or navigate our Services, we may
                                process personal information depending on how you interact with us and the Services, the choices
                                you make, and the products and features you use. Learn more about personal information you
                                disclose to us.`,
                    ],
                },
                {
                    name: "Do we process any sensitive personal information?",
                    content: [
                        `Some of the information may be
                                considered "special" or "sensitive" in certain jurisdictions, for example your racial or ethnic
                                origins, sexual orientation, and religious beliefs. We do not process sensitive personal
                                information.`,
                    ],
                },
                {
                    name: "Do we collect any information from third parties?",
                    content: [
                        `We do not collect any information from
                                third parties.`,
                    ],
                },
                {
                    name: "How do we process your information?",
                    content: [
                        `We process your information to provide, improve, and
                                administer our Services, communicate with you, for security and fraud prevention, and to comply
                                with law. We may also process your information for other purposes with your consent. We process
                                your information only when we have a valid legal reason to do so.`,
                    ],
                },
                {
                    name: "In what situations and with which types of parties do we share personal information?",
                    content: [
                        `We
                                may share information in specific situations and with specific categories of third parties.`,
                    ],
                },
                {
                    name: "How do we keep your information safe?",
                    content: [
                        `We have adequate organizational and technical
                                processes and procedures in place to protect your personal information. However, no electronic
                                transmission over the internet or information storage technology can be guaranteed to be 100%
                                secure, so we cannot promise or guarantee that hackers, cybercriminals, or other unauthorized
                                third parties will not be able to defeat our security and improperly collect, access, steal, or
                                modify your information.`,
                    ],
                },
                {
                    name: "What are your rights?",
                    content: [
                        `Depending on where you are located geographically, the applicable
                                privacy law may mean you have certain rights regarding your personal information.`,
                    ],
                },
                {
                    name: "How do you exercise your rights?",
                    content: [
                        `The easiest way to exercise your rights is by
                                submitting a data subject access request, or by contacting us. We will consider and act upon any
                                request in accordance with applicable data protection laws.`,
                    ],
                },
            ],
            disclaimer: [
                {
                    name: "Want to learn more about what we do with any information we collect?",
                    content: [
                        `Review the Privacy
                                Notice in full. We will update this privacy notice as necessary to stay compliant with relevant laws.`,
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
                <p class="text-black dark:text-cyan-100 mt-2 text-4xl">
                    {CONFIG.privacy.name}
                </p>
            </div>
        </div>

        <div
            class="flex flex-row md:flex-row items-center gap-12 relative mb-5"
        >
            <div class="w-full md:text-left text-center z-10 delay-100">
                <p class="text-black dark:text-cyan-200 mt-2 text-2xl">
                    {CONFIG.privacy.desc}
                </p>
            </div>
        </div>

        <div
            class="mt-4 w-32 h-1 bg-gradient-to-r from-blue-600 to-purple-600 rounded-full md:mx-0 mx-auto"
        ></div>

        <div class="grid grid-cols-1 md:grid-cols-2 gap-8 mt-10">
            {#each CONFIG.privacy.content as term, idx (idx)}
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

        <div class="grid grid-cols-1 gap-8 mt-10">
            {#each CONFIG.privacy.disclaimer as term, idx (idx)}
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
