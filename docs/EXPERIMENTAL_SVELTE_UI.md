# Experimental Svelte Desktop UI — Architecture & Feasibility Audit

> **Note (2026-12-28, superseded in part):** The activation policy below is not in effect for v1.2.2. The egui checkbox is disabled ("Svelte — disabled in v1.2.0", `src/gui.rs`), saved `experimental_svelte_ui` preferences are ignored at launch, and the shell starts only with `--ui-mode svelte` or `SONO_UI_MODE=svelte` in a `--features svelte-ui` build (`src/main.rs`). `createDesktopAdapter` is still not referenced anywhere in `web/src`. The line counts in §2 (for example `+page.svelte` at 1,781 lines) are from the original audit; the current `+page.svelte` is 2,271 lines. See `docs/RENDERER_UI_FEATURE_PARITY.md` §23 for the current shell inventory.

> **Status:** Design / Feasibility Audit (read-only). **Dated note (2026-12-26):** this status line is stale. `src/svelte_ui.rs` (`wry`/`tao` IPC bridge, behind `--features svelte-ui`) and `web/src/lib/renderer/desktop-adapter.ts` exist. The desktop frontend does not yet call `createDesktopAdapter`, so it would run the browser WASM renderer; native `captureFrame` IPC returns unsupported; the `/_site/renderer` route returns 404; and user-facing activation remains disabled in `v1.2.0`. Optional experimental desktop UI reusing the existing **SvelteKit 2 / Svelte 5** frontend in `web/` alongside the existing native `eframe`/`egui` UI (`src/gui.rs`). **No React and no new frontend framework** are introduced. The native `egui` UI remains the default, supported, and recommended desktop interface.

## 1. Executive Summary

Sono-Renderer already maintains two proven, production-grade codebases:
1. **Native desktop binary** (`target/release/renderer.exe`, **99,388,416 bytes / ~99.4 MB** on Windows) built with `eframe 0.36.2`, `winit 0.30.13`, `wgpu 30.0.1`, `rfd 0.17.2`, `axum 0.8.9`, and `tokio 1.53.1`.
2. **Existing SvelteKit 2 / Svelte 5 web application** in `web/` (`@sveltejs/kit ~2.70.3`, `svelte ^5.57.2`, `@sveltejs/adapter-static ^3.0.10`, `tailwindcss ^4.3.3`, `bits-ui ^2.19.5`, `lucide-svelte ^1.0.1`, `zod ^4.6.6`, `vite ^7.3.7`).

By introducing a thin **environment adapter interface** inside `web/src/lib/renderer/` and a shared **`AppService` facade** in Rust, we can host the **existing Svelte 5 renderer UI** inside an optional desktop WebView shell while keeping:
- **100% native Rust rendering and export** on desktop (`wgpu`, Direct NVENC / D3D12, `Sono-GCC`, native Watch VM — **never** wrapping browser WASM on desktop).
- **Zero duplicated Svelte components** between the browser (`Sono-Server` / static web) and the experimental desktop shell.
- **Zero-readback GPU preview** via a native child `wgpu::Surface` synced to the Svelte preview slot rect (never base64/RGBA IPC or video encoding).
- **Safe default and fallback:** `Native UI (Recommended)` remains the default, with restart-required switching to `Svelte UI (Experimental)` and automatic fallback to `egui` if WebView initialization fails.

### Activation & Distribution Policy

- **Persistent user-facing setting:** **Experimental Desktop Interface (Svelte)** toggle in stable desktop Settings (default **disabled** / `UiMode::Native`), persisted across restarts. No environment variable, CLI flag, or manual rebuild is required for end users.
- **Switching UX:** Changing the toggle displays a clear restart-required notification with a **Restart Application** button. The experimental interface provides the equivalent toggle to switch back to the stable `egui` interface.
- **Single-interface startup & safe recovery:** On startup, launch only the selected interface (never both simultaneously). If the experimental interface fails to initialize, automatically fall back to the stable `egui` interface and allow returning to stable without manually editing configuration files.
- **Packaging:** `--features svelte-ui` may be retained internally as a build-time gate, while standard supported desktop distributions include the experimental shell so users can switch interfaces directly.
- **Shared state:** Both interfaces share the exact same `RenderConfig`, `ChartPresentationConfig`, saved profiles, native rendering backend, and persistent data via a shared Rust `AppService` facade over a custom `app://` protocol (`wry` + `tao`).

---

## 2. Existing Reusable Frontend Inventory (`web/src/`)

- **Toolchain & styling:** `web/package.json` (SvelteKit 2, Svelte 5 runes, Tailwind CSS v4, TypeScript, Vite 7), `web/src/app.css`, `web/src/lib/config.ts`, `web/src/lib/routing/site.ts`.
- **UI component libraries already installed:** `bits-ui ^2.19.5`, `lucide-svelte ^1.0.1`, `zod ^4.6.6`.
- **Shared types & pure helpers:** `export-types.ts`, `export-progress.ts`, `concurrency.ts`, `video-codec-probe.ts`, `wasm-compat.ts` (browser adapter only), `RendererSummary` / `FrameAudioEvents` / `EffectClipBinding` / `EngineOption`.
- **Layout & chrome:** `Navbar.svelte`, `ChartCard.svelte`, `SonolusLevelCard.svelte`, `LegacyContent.svelte`, `+layout.svelte`, `+error.svelte`.
- **Core renderer workspace:** `web/src/routes/(site)/_site/renderer/+page.svelte` (1,781 lines) — render controls, transport bar, FPS/speed/backend selectors, fullscreen, watermark/HUD toggles, MV controls, export presets, NSE update UI, status banners, and telemetry.
- **Note on `web/src/main.tsx`:** Orphaned React-style admin dashboard source (`react`/`react-dom` are not in `web/package.json`). Do not extend or depend on it; use only as a layout/field reference if building Svelte 5 admin/jobs views.

---

## 3. Browser-Specific Dependencies Requiring Abstraction

| Browser-Specific Dependency | Location | Browser Adapter (Unchanged) | Desktop Adapter (Native Rust `AppService` IPC) |
| --- | --- | --- | --- |
| `RendererWorkerClient` (Worker + WASM) | `lib/renderer/client.ts`, `renderer.worker.ts` | Spawns WASM worker, WebGPU/CPU | Calls Rust `AppService` (native `wgpu`, `Sono-GCC`, Watch VM) |
| `HTMLCanvasElement` / `OffscreenCanvas` | `renderer/+page.svelte` | Transfers canvas to worker | Reports `#preview-slot` rect via `ResizeObserver` for native child `wgpu::Surface` |
| `File` / `<input type="file">` | `renderer/+page.svelte` | Browser `File` handles | Native `rfd::FileDialog` returning opaque token/path |
| `bundled-assets.ts` | `lib/renderer/bundled-assets.ts` | Fetch + IndexedDB cache | Delegates to native `src/nse_updater.rs` & local asset store |
| `export-manager.ts` / `worker-export.ts` | `lib/renderer/` | WebCodecs / FFmpeg WASM / MediaBunny | Enqueues native job in `RenderJobManager` (FFmpeg / Direct NVENC) |
| `audio-effects.ts` / `AudioContext` | `lib/renderer/` | Web Audio API | Native `cpal 0.18.2` preview audio handle |
| `$app/paths` & `Sono-Server` routes | `svelte.config.js`, `src/lib/server/` | Hosted HTTP base path | Dedicated static desktop build (`app://localhost`, no SSR) |

---

## 4. Shared Frontend + Adapter Architecture

One Svelte 5 component tree consumes a typed `RendererBackendAdapter` injected via Svelte context (`setContext` / `getContext`):
- **Capabilities discovery:** `{ environment: 'browser' | 'desktop', nativePreviewSurface, nativeFileDialogs, supportsJobQueue, supportsDirectNvenc, supportsSonoGcc }`.
- **Operations:** `pickInput`, `getConfig`/`updateConfig`, `loadProject`/`saveProject`, `listProfiles`/`selectProfile`, `getWatermarkConfig`/`updateWatermark`, `attachPreviewSlot`, `setPreviewTime`, `play`/`pause`/`setSpeed`/`setFpsMode`, `startExport`/`cancelExport`, `listJobs`/`pauseQueue`/`resumeQueue`/`retryJob`.
- **Throttled event stream:** `preview_clock`, `export_progress`, `job_state`, `telemetry`, `log_entry`, `error`.
- **Desktop backend retained 100% native:** `src/runtime.rs`, `CompiledWatchGraph`, `src/sono_gcc.rs`, native `wgpu 30.0.1`, FFmpeg / Direct NVENC / D3D12, `cpal`. **WASM is never loaded on desktop.**

---

## 5. Rust `AppService` Extraction (`src/gui.rs`)

- **Already `Arc`-ready / decoupled:** `RenderJobManager` (`src/job_manager.rs`), `RenderProject` (`src/project.rs`), `RenderConfig` (`src/render.rs`), `WorkspacePreferences` (`src/workspace.rs`, schema v3).
- **Extract from `Desktop` (`src/gui.rs:2280–2442`):** `profile_manager`, `history_store`, `performance_store`, `diagnostic_store`, `manifest`, `cache_inventory`, `onboarding_preferences`, `compatibility_report`, watermark profile loader, in-flight job handles, and `rfd::FileDialog` handlers.

---

## 6. Zero-Readback GPU Preview Integration

- **Never** send 1080p RGBA/base64 frames over IPC (`8.29 MB/frame` raw ≈ `497 MB/s` @ 60 fps, ~`664 MB/s` base64) or realtime loopback video streams.
- **Recommended:** Borderless native child window (`HWND` / `NSView` / X11 child window) hosting a `wgpu::Surface` driven directly by `GpuRenderer`, positioned/resized from `#preview-slot` `ResizeObserver` events.
- **Overlay handling:** Hide/clip the child surface (`preview_set_visible(false)`) when `bits-ui` modals/popovers overlap it.
- **Fallback (Wayland / constrained compositors):** Detached native `winit`/`wgpu` preview window (still zero-readback) or Native UI.

---

## 7. Hosting & Packaging Comparison

| Criterion | **`wry` + `tao` (Recommended)** | **Tauri v2** | **Loopback `axum` + Browser App-Mode** |
| --- | --- | --- | --- |
| **Startup Latency** | +150–400 ms | +180–450 ms | +300–900 ms |
| **Extra RAM** | +80–180 MB | +90–200 MB | +150–400 MB |
| **Binary Delta** (~99.4 MB base) | +2–4 MB (`--features svelte-ui`); **0 MB** default | +5–12 MB | +0.5–1.5 MB |
| **Platform WebView** | Win: WebView2 · Linux: WebKitGTK 4.1 · macOS: WKWebView | Same system WebViews | External browser required |
| **Zero-Readback Preview** | Yes (native child window) | Harder (window layer) | **No** |
| **Security Surface** | Custom `app://` protocol, no TCP port | ACLs, no TCP port | TCP port + Bearer token + CSRF |

- Keep `Sono-Server` and default `web/` builds 100% untouched via a separate `build:desktop-ui` output directory (`web/build-desktop/`) omitting `renderer-wasm/`, `ffmpeg/`, and SSR routes.

---

## 8. Interface Selection, Fallback & Security Model

- Persist `UiMode::{Native, SvelteExperimental}` (`#[serde(default)]`) in `WorkspacePreferences`:
  - **`Native UI (Recommended)`** (default)
  - **`Svelte UI (Experimental)`** (restart required)
- If WebView initialization fails (missing WebView2/WebKitGTK, init error, or built without `--features svelte-ui`), log clearly, show a non-blocking warning, and **immediately fall back to `gui::launch_native()`**.
- Escape hatch: `--ui-mode native` / `SONO_UI_MODE=native`.
- **Security:** Offline embedded assets via `app://localhost/`, strict CSP (`default-src 'self' app:; ...`), closed typed `enum AppCommand` allowlist, zero arbitrary shell/fs IPC (`rfd` on Rust side with opaque path tokens), block navigation outside `app://localhost/`, completely separate from `src/admin.rs`.

---

## 9. Estimated Reuse & Phased Plan

| Area | Reuse | Notes |
| --- | --- | --- |
| Render controls, transport, presets, telemetry | ~75–85% | Single Svelte 5 source |
| Styling, Tailwind v4, `bits-ui`, `lucide-svelte` | ~95–100% | Zero new toolchain |
| Export types, progress helpers, `zod` | ~90–100% | Shared directly |
| Native-only views (Jobs, History, Diagnostics, Cache, Profiles) | 0–20% | New Svelte 5 views |

1. **Phase 0:** Extract `src/app_service.rs` + add `UiMode` to `WorkspacePreferences` (default `Native`).
2. **Phase 1:** Define `RendererBackendAdapter` + `BrowserAdapter`, refactor `renderer/+page.svelte` (zero behavior change).
3. **Phase 2:** Add `build:desktop-ui` + `--features svelte-ui` (`wry`/`tao`, `app://`, CSP, closed `AppCommand` IPC, `DesktopAdapter`, safe fallback).
4. **Phase 3:** Zero-readback native child `wgpu::Surface` preview + `cpal` audio preview + Wayland fallback.
5. **Phase 4:** Workflow parity panels (Jobs, History, Profiles, Watermark, Diagnostics, Cache) + go/no-go review.

## 10. Qualification Gates

1. Zero React/extra framework dependencies added.
2. Default `Native UI (Recommended)`, restart-required switching, safe fallback on missing/failed WebView, `--ui-mode native` escape hatch.
3. Native Rust backend exclusively on desktop (never WASM).
4. Zero-readback preview (no base64/RGBA IPC or realtime video stream).
5. No TCP port for desktop IPC; offline local bundle; closed typed command allowlist.
6. `Sono-Server` and default Rust builds (~99.4 MB) remain untouched.
