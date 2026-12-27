<script lang="ts">
  import { base } from '$app/paths';
  import { onMount } from 'svelte';
  import {
    currentFrontendBuildInfo,
    fetchServedWasmStatus,
    rendererWasmManifestUrl,
    shortDigest,
    UNAVAILABLE_BUILD_VALUE,
    type WasmRuntimeStatus
  } from '$lib/build-info';

  let {
    surface,
    nativeRendererVersion = null
  }: { surface: 'web' | 'desktop'; nativeRendererVersion?: string | null } = $props();

  const build = currentFrontendBuildInfo();
  let wasm = $state<WasmRuntimeStatus>({ state: 'checking', servedSha256: UNAVAILABLE_BUILD_VALUE });

  const wasmLabel = $derived.by(() => {
    if (build.wasmBinarySha256 === UNAVAILABLE_BUILD_VALUE) return 'WASM unavailable';
    const id = shortDigest(build.wasmBinarySha256);
    if (wasm.state === 'matches') return `WASM ${id} (matches this build)`;
    if (wasm.state === 'stale') return `WASM ${id} (stale: server publishes ${shortDigest(wasm.servedSha256)}; hard-refresh)`;
    if (wasm.state === 'unavailable') return `WASM ${id} (served WASM check unavailable)`;
    return `WASM ${id} (checking)`;
  });

  onMount(() => {
    if (surface !== 'web') return;
    void fetchServedWasmStatus(
      build.wasmBinarySha256,
      rendererWasmManifestUrl(base, window.location.origin)
    ).then((status) => {
      wasm = status;
    });
  });
</script>

<footer class="mt-2 border-t border-slate-200/80 pt-2 text-[11px] text-slate-500 dark:border-slate-800 dark:text-slate-400" aria-label="Build information" data-build-info={surface}>
  {#if surface === 'web'}
    <p class="m-0 break-words">
      Sono-Renderer {build.rendererVersion} · git {build.gitShortSha} · frontend build · {wasmLabel}
    </p>
  {:else}
    <p class="m-0 break-words">
      Sono-Renderer {build.rendererVersion} · native renderer {nativeRendererVersion ?? UNAVAILABLE_BUILD_VALUE} · git {build.gitShortSha} · frontend build
    </p>
  {/if}
</footer>
