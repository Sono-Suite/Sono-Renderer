
    <h1 class="mx-auto w-fit text-4xl font-bold tracking-tight text-slate-900">
      {CONFIG.personal.name}
    </h1>
    <p class="mt-4 max-w-2xl text-lg text-slate-700">
      {CONFIG.personal.blurb} <code>sono.nexint.ca</code>.
    </p>

    <button
      class="rounded-lg px-4 py-2 transition duration-200 hover:scale-105 hover:shadow-lg active:scale-95"
      onclick={toggleDarkMode}
    >
      {darkMode ? "Light mode" : "Dark mode"}
    </button>

    <h2 class="mt-10 text-xl font-semibold text-slate-900">Learning pages</h2>
    <ul class="mt-4 grid gap-4 sm:grid-cols-2">
      {#each examples as example (example.href)}
        <li>
          <a
            class="block h-full rounded-lg border border-slate-300 bg-white p-5 hover:border-slate-500"
            href={example.href}
          >
            <span class="font-semibold text-slate-900">{example.title}</span>
            <span class="mt-2 block text-sm text-slate-600"
              >{example.description}</span
            >
          </a>
        </li>
      {/each}
    </ul>