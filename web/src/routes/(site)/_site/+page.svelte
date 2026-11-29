<script lang="ts">
  import { base } from "$app/paths";
  import { onMount } from "svelte";
  let darkMode = $state(false);
  onMount(() => {
    const savedTheme = localStorage.getItem("theme");

    if (savedTheme) {
      darkMode = savedTheme === "dark";
    } else {
      darkMode = window.matchMedia("(prefers-color-scheme: dark)").matches;
    }

    document.documentElement.classList.toggle("dark", darkMode);
  });

  const currentYear = new Date().getFullYear();

  function toggleDarkMode() {
    darkMode = !darkMode;

    document.documentElement.classList.toggle("dark", darkMode);
    localStorage.setItem("theme", darkMode ? "dark" : "light");
  }

  // Adjust some text on the website!
  const CONFIG = {
    personal: {
      name: "Nexint",
      blurb: "Hi, I'm Nexint!",
      initials: "Nex.",
      title: "Content Creator / Content Creator",
      profileImage: "/pfp.png",
      paragraph: [
        "Working to make the best videos, code and projects for you!",
        "Check out the rest of this website!",
      ],
      bioParagraph: "Working to make the best videos and projects for you!",
      bioParagraph2: "I suck at a lot of things :P",
    },
    backgrounds: {
      light:
        "https://images.unsplash.com/photo-1618005182384-a83a8bd57fbe?q=80&w=2564&auto=format&fit=crop",
      dark: "/background.png",
    },
  };

  // Examples
  const examples = [
    {
      href: `${base}/examples/basics`,
      title: "Basics",
      description: "Markup, interpolation, conditionals, and lists.",
    },
    {
      href: `${base}/examples/state`,
      title: "State",
      description: "$state and $derived with small values.",
    },
    {
      href: `${base}/examples/components`,
      title: "Components",
      description: "Typed props and a reusable sample component.",
    },
    {
      href: `${base}/examples/forms`,
      title: "Forms",
      description: "Local form state with bind:value.",
    },
    {
      href: `${base}/examples/layout`,
      title: "Layouts",
      description: "How this route group and its child layout render.",
    },
    {
      href: `${base}/examples/sonolus`,
      title: "Mock levels",
      description: "Fake Sonolus-style data rendered as cards.",
    },
  ];
</script>

<svelte:head>
  <title>Nexint's Website!</title>
  <meta
    name="Website that hosts Nexint services"
    content="small website lol"
  />
</svelte:head>

<!--
    The main content!
    This section defines the main... yeah.
    -->
<main class="flex flex-1 items-center justify-center pb-[clamp(2rem,6vh,5rem)]">
  <section class="w-full animate-fade-in-up">
    <div class="mx-auto max-w-screen-xl px-4 sm:px-6 lg:px-10">
      <div
        class="flex flex-col items-center justify-center gap-6 md:flex-row md:gap-12"
      >
        <div
          class={`w-64 h-64 rounded-full p-1 bg-gradient-to-br from-blue-500 via-purple-500 to-pink-500 shadow-2xl relative group ${darkMode ? "customDarkCSS" : ""} transition duration-500`}
        >
          <div
            class="w-full h-full bg-cyan-200 rounded-full overflow-hidden flex items-center justify-center relative transition-colors duration-500"
          >
            <img
              src={CONFIG.personal.profileImage}
              alt="PFP"
              class="w-full h-full object-cover group-hover:scale-110 filter group-hover:brightness-90 transition duration-500"
            />
          </div>
        </div>

        <div
          class="md:w-2/3 text-center md:text-left z-10 animate-fade-in-up delay-100 hover:animate-fade-in-up"
        >
          <div
            class={`bg-white dark:bg-black/50 dark:hover:backdrop-blur-md ${darkMode ? "customDarkCSS" : ""} rounded-4xl px-6 py-8 ring shadow-xl ring-gray-900/5 transition duration-500 hover:scale-105`}
          >
            <p class="text-black dark:text-cyan-100 text-center mt-2 text-5xl">
              {CONFIG.personal.blurb}
            </p>
            <p
              class="text-center text-gray-700 dark:text-cyan-200 mt-2 text-2xl"
            >
              {CONFIG.personal.title}
            </p>
            {#each CONFIG.personal.paragraph as text, idx}
              <p
                class="mt-2 text-center text-xl text-gray-500 dark:text-cyan-300"
              >
                {text}
              </p>
            {/each}
            <a
              href="https://the-gospel.xyz"
              class="block text-center text-gray-500 dark:text-cyan-400 mt-2 text-sm"
            >
              Jesus Loves You
            </a>
          </div>
        </div>
      </div>
    </div>
  </section>
</main>
