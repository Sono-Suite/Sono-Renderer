# Renderer UI Feature Parity Matrix (egui vs browser `/renderer` vs experimental Svelte desktop)

> **Status:** Re-audited 2026-12-27 on branch `dev` after commits `a05c1f15`, `5da3be84` and `1482f882` and the Svelte shell follow-up work. Each Svelte cell was compared with `src/svelte_ui.rs`, `web/src/lib/renderer/desktop-adapter.ts` and `web/src/lib/components/DesktopRenderer.svelte`. **Section 23 is the authoritative Svelte shell inventory;** where a Svelte cell in sections 1–21 disagrees with it, §23 wins.
> **Verification in this pass:** headless only. Run: `cargo test --features svelte-ui --lib svelte_ui::` and `svelte_preview_audio::` (counts in §23), `npm --prefix web test` (264/264) and `npm --prefix web run check` (0 errors). **No WebView was launched and no shell control was exercised in a running window.** Cells marked `UNIT` cite tests that were run in this pass; every other "Verification" cell is unexecuted. No row is marked as verified in a real application run.
> **Frontends and baselines**
> - **egui (native stable):** `src/gui.rs` (21,400 lines) + `src/gui/{experiments_settings,presentation_settings,watermark_settings}.rs`. Default host UI.
> - **Browser:** `web/src/routes/(site)/_site/renderer/+page.svelte` (1,939 lines) + `web/src/lib/renderer/{browser-adapter,client,renderer.worker,worker-export,settings-schema,api-contract}.ts` and `web/crates/renderer-core`.
> - **Svelte desktop (experimental):** `src/svelte_ui.rs` (1,803 lines, IPC host) + `web/src/lib/components/DesktopRenderer.svelte` (423 lines, the shell UI) + `web/src/lib/renderer/desktop-{adapter,transport}.ts`. When the bundled route detects the Wry host (`isDesktopShellScope`), `+page.svelte:1463-1464` renders **only** `DesktopRenderer` instead of the browser UI.
> - **Shared contracts:** `src/app_service.rs` (339 lines), `web/src/lib/renderer/settings-schema.ts`, `web/src/lib/renderer/api-contract.ts`.
> - **CLI/headless:** `src/cli/` (`args.rs`, `cache.rs`); not exhaustively audited in this pass (see §Gaps).

## Access to the Svelte desktop shell (current v1.2.0 gate)
- egui's "Experimental Desktop Interface" checkbox is **disabled** with the label "Svelte — disabled in v1.2.0" (`src/gui.rs:16175-16190`). Saved `experimental_svelte_ui = true` preferences are ignored for launch.
- The Svelte shell launches only with an explicit override: `--ui-mode svelte` or `SONO_UI_MODE=svelte` (`src/main.rs:1324-1345`), and only in builds with `--features svelte-ui`; otherwise it falls back to egui with a warning.
- Svelte's `fallback_to_native_on_failure` clears `experimental_svelte_ui` (`src/svelte_ui.rs:1091`).

## Classification Legend
- **Parity:** `Full` (same capability and runtime path in both frontends) · `Partial` · `Missing` (not in this frontend, implementable) · `Native-only` (depends on native GPU/FFmpeg/process capability) · `Browser-blocked` · `Dead control` (visible or schema-defined but its value never reaches the runtime) · `Planned`.
- **Verification:** `RUN` = exercised in a real application run (none in this pass) · `UNIT` = existing test file(s) cover it (not executed here) · `NONE` = no evidence found.
- **Defaults** are given as `egui / browser / svelte-shell`. `—` = not exposed.

> **Correction note (2026-12-28, dated; the 2026-12-27 cells below are kept as the record):** these browser statements no longer hold in `web/src`: (a) `watermarkText` has a UI control ("Moving watermark text", `+page.svelte`) and feeds the moving-watermark config, so §11 "dead control" and §19 item 3 are superseded for that field; (b) the worker calls `set_watermark_config_json` (`renderer.worker.ts`, `client.ts`, `components/watermark-runtime.ts`), so "browser worker never calls it" is superseded; (c) `interfaceLanguage` no longer appears in `web/src`; (d) the `hwMvDecode` browser default is deliberate (`browserDefaultValue: false`, `browserStatus: native-only` in `settings-schema.ts`), so the "schema/adapter mismatch" in §7, §19 item 6 and P0 is superseded; (e) `web/src/lib/renderer/components/` now exists (`QuickRenderPanel.svelte`, `quick-render-preflight.ts`, `watermark-runtime.ts`, `playback-input-checks.ts`), so the "directory not found" note in the route revamp plan is superseded (preflight UI state not re-verified). Line counts in this header are from 2026-12-27; now `DesktopRenderer.svelte` 773, `svelte_ui.rs` 2,957, `+page.svelte` 2,271. Still true: `aspectMode` is a dead control (`computeAspectLayout` has no caller outside its module and tests); the browser presentation call forwards only enabled, animate, duration and fastHud (`browser-adapter.ts`); `experimentalVmEnabled: true` is rejected (`browser-adapter.ts`); `watermarkFontWeight` is still schema-only.

## Corrections to the previous version of this document
- **Fast HUD is no longer "Planned for v1.1.2".** egui has `HUD Render Mode` with `Faithful HUD (Default)` / `Fast HUD (Experimental)` (`src/gui.rs:4716-4730`); the browser has the same two options (`+page.svelte:1773`, `fastHud` in `settings-schema.ts`). The Svelte shell has no HUD control.
- **Browser "Jump to End" is present** (`aria-label="Jump to end"`), not missing.
- **Browser watermark:** only the master enable switch exists in the UI. The `WatermarkConfig` runtime (`set_watermark_config_json`, `web/crates/renderer-core/src/renderer.rs:417-429`) is not called by the browser worker, which only calls `set_watermark_enabled` (`renderer.worker.ts`, `set_watermark_enabled`).
- **Experimental VM** (previously "GUI toggle pending") is more precise now: egui has a checkbox "Enable experimental Watch VM extensions" (`src/gui/experiments_settings.rs:14-17`, `src/gui.rs:13444`); the browser has no control and rejects the setting at runtime (see row 12.2).

---

## 1. Chart Acquisition & Resource Management

| Feature | egui | Browser | Svelte desktop | Defaults (egui / browser / svelte) | Persistence | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Acquire chart by prefixed ID or Sonolus level URL | Supported: `chart_acquisition_ui` (`src/gui.rs:12882`), Quick Render card "Sonolus Chart Acquisition" (`src/gui.rs:17117`), `Cancel acquisition` (`:6821`) | **Missing**: no chart-ID/URL input; level is a file picker (`+page.svelte` "Choose level"-style `<input type=file>`) | Partial: chart ID / URL input and `Acquire chart` button (`DesktopRenderer.svelte` `acquireChartById`) → `desktop-adapter.ts` `acquireChart` → `acquireChart` IPC, which returns path-token handles (acquired files never cross IPC as paths). No cancel control. | — / — / — | Session | UNIT: `web/tests/desktop-adapter.test.ts` (`acquireChart` token mapping, non-fetch and malformed cases; 263/263 web tests); `src/svelte_ui.rs` `dispatch_ipc_handles_preview_settings_and_acquire_chart` (non-fetch assertion). Real download not run. | Browser cannot acquire charts. Svelte: the IPC holds the state mutex while downloading, so other shell IPC waits for the download; no cancel. Real network acquisition not verified in the shell. |
| Level (`.scp`/ZIP/level) selection | Path field + picker (`src/gui.rs:12994`, `inputs`) | `<input type=file>` (Level) | `Choose level…` → token-based `loadChartResources` (`DesktopRenderer.svelte`, `src/svelte_ui.rs:470`) | — | Project file (egui); session (browser); session (svelte) | UNIT: `src/svelte_ui.rs` `dispatch_ipc_handles_preview_settings_and_acquire_chart` | None for the basic path. |
| Engine package (Next SEKAI / custom ZIP) | File pickers + `Clear overrides (use built-in NSE & Skin)` (`src/gui.rs`, Quick Render "Custom engine / skin overrides") | `Use bundled Next SEKAI engine` + `Custom` file input (`+page.svelte`, "Engine and skin") | `Engine (optional)…` (`DesktopRenderer.svelte`) | Built-in / Built-in / Built-in | Session (egui: config) | UNIT: `web/tests/bundled-assets.test.ts`, `renderer-wasm-compat.test.ts` | Svelte shell has no "reset to built-in" control. |
| Skin resource (Next SEKAI skin / `.scp` skin name) | Custom resources + skin name (`src/gui.rs` Quick Render, `Custom resources`) | `Resource archive (optional override)` with skin, background, effects and particles lists (`+page.svelte`) | `Resources (optional)…` | Built-in / Built-in / Built-in | Session | UNIT: `web/tests/bundled-assets.test.ts` | Individual resource files (`resource_overrides.{particles,effects,background}`) exist in egui only; the browser takes a whole SCP/ZIP and picks items from it. |
| Engine & skin update check (NSE/Skin) | `Check / Update NSE & Skin` (`src/gui.rs` Quick Render, `nse_updater.rs`) | Pre-bundled + SHA-1 verified IndexedDB update (`bundled-assets.ts`) | — | Automatic-check / bundled / — | Local store | UNIT: `web/tests/bundled-assets.test.ts` | Svelte shell has no update control. |
| Presentation ZIP override | `presentation_studio_ui` (`src/gui.rs:9321`) | File input + `resetPresentationOverride()` (`+page.svelte:608`) | — | Bundled / bundled / — | Session | UNIT: `web/tests/presentation-parity.test.ts`, `presentation-pack-browser.ts` (script, not run) | Svelte has none. |
| Persistent disk paths / cache manager | `cache_manager_ui` (`src/gui.rs:13536`) | **Browser-blocked** (sandbox); IndexedDB internal only | — | — | Disk | NONE | Native-only. |
| `.sonoproject` new / open / save / recent projects | `project_workflow_ui` (`src/gui.rs:3698`), `New/Open/Save/Save As` (`:3562-3571`), recent list (`:3580`) | **Missing** | **Missing** | — | Project file | NONE | Browser could implement via File System Access (Chromium) or download/upload JSON. |
| Drag-and-drop input classification | Supported (`src/gui.rs`, hovered-files prompt, Quick Render) | Missing (file input only) | Missing | — | — | NONE | Browser-implementable (`dragover`/`drop` on the stage). |

## 2. Sonolus Collection Package (`.scp`) Support
| Feature | egui | Browser | Svelte desktop | Verification | Gaps |
| --- | --- | --- | --- | --- | --- |
| Load `.scp` resource archive | Supported (`src/resource_resolver.rs`) | Supported (`+page.svelte`, Custom resources) | Supported (`load_chart_resources`, `src/svelte_ui.rs:470`) | UNIT: `web/tests/bundled-assets.test.ts` | — |
| Skin name inside `.scp` | Supported | Supported (picked from the archive's list) | Supported via `loadChartResources` | UNIT (as above) | — |
| `.scp` referenced from `.sonoproject` | Supported | Missing (no project files) | Missing | NONE | Depends on §1 project row. |
| Per-resource overrides from `.scp` | Supported | Whole archive only | Whole archive only | NONE | Browser-implementable. |

## 3. Engine Configuration & Gameplay / HUD Settings
| Feature | egui | Browser | Svelte desktop | Defaults (egui / browser / svelte) | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Dynamic engine options (typed) + reset + `##LOCALIZE:` | Supported: `Engine settings — Note Speed and more` (`src/gui.rs:17183`), `Other engine options` (`src/gui.rs:15606`), `Set override` (`:15620`), `Set override` (`:5xxx` area, `:17183-…`) | Supported: `Engine settings`, `Other engine options (N)`, `Reset to engine defaults` (`+page.svelte:1662-1690`, `resetEngineOptionsToDefaults` `:601`) | **Missing** (no engine options UI) | Engine defaults / engine defaults / — | UNIT: `web/tests/settings-schema.test.ts` (schema only) | Svelte shell cannot change Note Speed. |
| Note Speed (engine) | Engine option, `Controls chart note travel speed` | Engine option (`Note Speed (engine)`) | Missing | Engine default / Engine default / — | NONE beyond schema | Distinct from preview speed (egui says so explicitly). |
| Arbitrary numeric engine override (unconstrained) | `Arbitrary numeric override` (`Index`/`Value`/`Set override`) | Missing | Missing | — | NONE | Browser-implementable. |
| HUD enable (`Enable gameplay UI`) | `src/gui.rs:4692` | `Show presentation HUD` / `hudEnabled` (`+page.svelte:1772-1773`) | Default only (`hudMode: 'faithful'` in `playbackConfig`) | On / on / — | UNIT: `web/tests/settings-schema.test.ts` | Svelte shell cannot toggle HUD. |
| Rendering mode: `Custom profile` / `Built-in legacy HUD` / `Off` | `src/gui.rs:4693-4716` (`Rendering mode`) | **Missing**: no legacy-HUD mode; browser exposes only on/off + faithful/fast | — | Custom profile / n/a / — | NONE | Browser-implementable only if the legacy HUD path is exposed in `renderer-core`. |
| HUD render mode: Faithful (default) / Fast (Experimental) | `src/gui.rs:4716-4730` | `HUD render mode` select (`+page.svelte:1773`) | HUD render mode select (`hudMode`: Faithful default / Fast experimental), `DesktopRenderer.svelte` 'Output and playback' → `setSettings` | Faithful / Faithful / Faithful | UNIT: `web/src/lib/renderer/chart-presentation.test.ts` (chart-presentation only) | HUD on/off is not exposed (see row above); render mode is selectable. |
| Primary metric / combo / judgment / progress-bar elements | HUD element editor (`src/gui.rs:5235-5600`) | Missing | Missing | Egui HUD defaults | NONE | Custom HUD profile editor is egui-only. |
| Gameplay scoring editor (`Sono-Overlay`, `EventTrack`, team power, rating, skills, life, forecast) | `gameplay_ui_scoring_editor` (`src/gui.rs:4333-4580`) | Missing (`animateScore`, `presentationDuration` only) | Missing | Sono-Overlay / — / — | NONE | Browser-implementable as settings (runtime exists via `UiScoringSource`). |
| Watch compatibility policy (`Permissive`/`Strict`) | ComboBox (`src/gui.rs:13463-13475`) | **Missing** (no reference in `+page.svelte`) | Missing | Permissive / n/a / n/a | NONE | Browser-implementable (`set_watch_compatibility` exists in renderer-core session). |
| Full determinism preflight (`validate_determinism`) | `src/gui.rs:13493` `Full determinism preflight (additional Watch playback)` | **Missing** | Missing | Off / n/a / n/a | NONE | Browser-implementable. |
| Layers: particles / SFX / BGM | Checkboxes (`src/gui.rs` Quick Render `Include music`, Export settings `Particles`/`SFX`/`BGM`) | Volume sliders (0% = off) and BGM toggle | Not exposed (`bgmVolume`/`sfxVolume` defaults only) | On / on (volumes 100%) / 100% | NONE | Browser has no particles on/off. |
| Watch execution: Optimized Interpreter (default) / Sono-GCC (Experimental) | ComboBox `Watch execution` (`src/gui.rs:13418`) | `Watch compiled fast path` checkbox only (`+page.svelte:1910`); Sono-GCC rejected (`browser-adapter.ts`, `sono-gcc execution mode is not supported`) | Hard-coded `executionMode` default (`interpreter`) | Interpreter / compiled-on / interpreter | UNIT: `web/tests/browser-adapter.test.ts` | Browser has no `executionMode` selector (only compiled path toggle). |

## 4. Quick Render (egui default workflow; browser and Svelte equivalents)
| Feature | egui | Browser | Svelte desktop | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- |
| Single-screen flow: Check inputs → Queue render | `quick_render_ui` (`src/gui.rs:17104`); `Check inputs` (`:17259`), `Queue render` (`:17268`), compatibility findings (`:17284`), render summary (`:17219`) | **No preflight**. Four `<details>` sections (`+page.svelte:1621/1767/1816/1905`) and a single Export button; errors surface only at export time | Single `Export` button; settings come from the shell controls (no `Check inputs` preflight). Output is a fresh save choice each time (single-use `pickPath('output')` token) | UNIT: `web/tests/routing.test.ts` (route only) | Browser lacks a "Check inputs" equivalent (required files / compatibility). Implementable from `client.ts` / `renderer-core` read-only checks. |
| Render summary (engine, level, resources, music, output, resolution/FPS) | `src/gui.rs:17219-17260` | Partial: inputs visible in sections, no summary | Not present | NONE | Browser-implementable. |
| Renderer settings shortcut / Help | `Renderer settings…`, `Help` (`src/gui.rs:17106-17110`) | Not present | Not present | NONE | Low priority. |
| Open existing project from Quick Render | `Open an existing project...` (`:17167`) | Missing | Missing | NONE | Depends on §1 project row. |
| Usability: the stable "Quick Render" label appears only in the browser `h1` (`+page.svelte:1471`); no first-run guidance equivalent to egui `getting_started_ui` (`src/gui.rs:17014`) | Supported | Partial | Missing | NONE | — |

## 5. Preview Playback, Seeking, FPS, Speed & Audio
| Feature | egui | Browser | Svelte desktop | Defaults (egui / browser / svelte) | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Play / Pause / Resume | `program_preview_ui` (`src/gui.rs:19999`, `Play`/`Pause` `:20053-20055`) | `Play`/`Pause` (`+page.svelte` ~`playing` state) | `Preview` / `Step back` / `Step forward` only (`DesktopRenderer.svelte` `previewPlay`, `previewPause`) | Paused / paused / paused | NONE (no RUN) | — |
| Restart (`|< Restart`) | `src/gui.rs:20064`-area (`|< Restart` button) | `Restart from frame 0` (aria-label) | Missing | — | NONE | — |
| ±1 frame step | `< Frame` / `Frame >` (`src/gui.rs:20064`, `:20068` (also `:20292`, `:20296`)) | `Step backward one frame` / `Step forward one frame` | `Step back` / `Step forward` (`DesktopRenderer.svelte`) | — | NONE | — |
| Jump to end | `End >\|` (`src/gui.rs` program preview) | `Jump to end` (aria-label) | Missing | — | NONE | — |
| Seek / timeline scrub | `Slider::new(&mut self.preview_time, start..=end)` `Watch time` (`src/gui.rs` program preview) | `Seek to frame` / `Rendered chart frame` (aria-label) | `Seek` range input (`DesktopRenderer.svelte`) → `previewSeek` | 0 / 0 / 0 | UNIT: `web/tests/headless-preview-harness.test.ts` | Svelte seek exists. |
| Preview resolution scaler (`MatchExport`, 1080p…360p) | `PreviewResolution` combobox (`src/gui.rs:20124-20133`) | **Missing** (uses export width/height) | Fixed `PREVIEW_WIDTH` 1920 × 1080 (`+page.svelte:38`, `DesktopRenderer.svelte` `playbackConfig`) | 720p / match / 1920×1080 | NONE | Browser-implementable. |
| Preview FPS mode (`display`, 30, 60, 120, uncapped) | `PreviewFpsMode` (`src/gui.rs:224-232`) | `previewFpsMode` select (`+page.svelte:57`) | Missing | Display / display / — | NONE | Svelte shell cannot change. |
| Fullscreen preview | `Fullscreen` / `Exit Fullscreen` (`src/gui.rs:20005-20012`) | `Toggle fullscreen preview` (aria-label) | Missing | — | NONE | — |
| Direct GPU preview (zero readback) | `Direct GPU (zero readback)` (`src/gui.rs:20017`) | `Direct WebGPU preview` (`optInDirectPreview`) | Missing | Off / off / — | NONE | Browser WebGPU canvas path. |
| Preview speed (`1/128×`–`128×`) | `DragValue preview_speed` (`src/gui.rs:2425`, `:20105`) | Presets `0.25…2×` + custom (`PLAYBACK_SPEED_PRESETS`, `export-types.ts:4`, `+page.svelte:1544`) | Preset select 0.25×–2× (`playbackSpeed`, `DesktopRenderer.svelte` 'Output and playback'); `1/128×`–`0.2×` not offered | 1× / 1× / 1× | UNIT: `web/tests/variable-speed.test.ts` | Browser presets do not offer `1/128`–`0.2` below 0.25; egui does. |
| Preview audio: BGM / SFX volume | Sliders (`src/gui.rs` program preview `BGM`/`SFX`) | `Music volume`, `Watch SFX volume` (`+page.svelte`) | BGM only: `Preview audio (background music)` checkbox → `setPreviewAudio`; `previewPlay` starts native playback (cpal + FFmpeg, `src/svelte_preview_audio.rs`). Sound effects and volume sliders are not previewed. Audio starts at the preview position and is not sample-locked to frames (§23) | 100% / 100% / n/a | UNIT: `web/tests/audio-effects.test.ts` | Svelte has no preview audio. |
| Low-latency preview audio device | `cpal` (`src/timeline_playback.rs`, `src/audio.rs`) | Web Audio API (`audio-effects.ts`) | Not available | — | NONE | Browser has a platform-level latency difference (not a blocker). |
| Real-time playback | Supported (`src/timeline_playback.rs`) | Supported (rAF/worker loop) | Frame-paced only: `togglePlayback` renders each frame over IPC and paces to the wall clock (skips frames when rendering is slow) | — | NONE | Not the egui sample-clocked `TimelinePlayback` path; still listed as a limitation (§23). |
| Keyboard shortcuts | `command_palette_ui` (`:7973`), shortcut editor (`:8025`) | `Enter` on frame input only (**not verified**) | Missing | — | NONE | Planned scoped shortcuts (see revamp plan §5). |

## 6. Audio Controls: Speed, Pitch, Export Audio Mode
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Export playback speed (`1/128×`–`128×`) | `Speed` `selectable_value` + `DragValue` (`src/gui.rs:13183`); bounds `src/export_timeline.rs:7-8` | Preset select (`+page.svelte:1544`) + custom (`playbackSpeed`) | Fixed `playbackSpeed: 1` (`DesktopRenderer.svelte`) | 1× everywhere | UNIT: `web/tests/variable-speed.test.ts` (browser), `src/export_timeline` tests (egui) | Svelte export ignores speed. |
| Audio speed mode: Preserve pitch (default) / Pitch shift / Mute | `export_audio_speed_mode_combo` (`src/gui.rs:13214`) | `Audio speed mode` select: `Preserve pitch (default)`, `Pitch shift (linear resample)`, `Mute` (`+page.svelte:1848-1849`) | `Audio speed mode` select (`audioSpeedMode`: preserve pitch / pitch shift / mute) | Preserve pitch / preserve pitch / preserve pitch | UNIT: `web/tests/variable-speed.test.ts`, `web/tests/audio-effects.test.ts` | Mode is selectable in the shell; the preview audio follows it (§23). Browser export only; preview pitch behaviour not verified. |
| Export audio on/off | `Include music` (`src/gui.rs:17190`, `layers.bgm`) | `Audio` / `exportAudio` (`+page.svelte:171`) | Hard-coded via `layers`? (not exposed) | On / on / on | NONE | — |
| Audio bitrate | Encoder panel (`src/gui.rs` export) | `Audio bitrate` (`exportAudioBitrate` = 128000) | Not exposed | 128 kbps / 128 kbps / n/a | NONE | — |
| Chart audio tempo / BPM tooling (tap tempo, reference grid, ±10 ms offset) | `chart_audio_tempo_ui` (`src/gui.rs:18282`: `Choose chart audio...`, `Tap Tempo`, `±10 ms`, `Apply reference grid`) | Missing | Missing | — | NONE | Egui-only; `tempo_analysis.rs` is shared. |
| Preview audio mute/solo (program) | Presentation-studio track mute/solo (`src/gui.rs:10455-10458`) | Missing | Missing | — | NONE | Presentation studio only. |

## 7. MV (Music Video) Configuration
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Local MV file | Supported (`config.mv`, `src/gui.rs:16128`; `Music video` picker) | `Local MV video (optional)` (`+page.svelte:1741+`) | **Missing** (`mvEnabled: false` hard-coded in `playbackConfig`) | none / none / off | UNIT: `web/tests/mv-frame-source.test.ts`, `mv-black-bg-wasm.test.ts` | Svelte cannot use MV. |
| MV enable toggle | Supported | Supported (`mvEnabled`, `+page.svelte:87`) | Hard-coded `false` | Off / off / off | — | — |
| Brightness | Supported (`mv_brightness`) | `MV brightness` (`mvBrightness` = 100, `+page.svelte:88`) | — | 100 / 100 / — | — | — |
| Follow runtime background rotation | Supported | `Follow Watch Runtime Background rotation` (`mvFollowRuntimeBackground`) | — | Off | — | — |
| Speed sync (media offset) | Supported (`hw_mv_decode`/`export_mv`) | Supported (`bgmOffset`, `setMvOptions`, `+page.svelte:734-736`) | — | — | UNIT: `web/tests/mv-frame-source.test.ts` | — |
| Remote MV URL (CORS / byte-range) | `media_acquisition_ui` (`src/gui.rs:6765`) | `Remote MV URL (optional)` (`placeholder="https://media.example/video.mp4"`) | Missing | empty | NONE | Browser-blocked by CORS; egui fetches natively. |
| Hardware MV decoding (CUDA/NVDEC) | `hw_mv_decode` checkbox (`src/gui.rs:13376`), default `true` (`src/render.rs:1109`) | `Hardware MV decoding (CUDA/NVDEC)` in schema (`settings-schema.ts:143`, default `true`); **adapter default `false`** (`browser-adapter.ts:99`) | Hard-coded `hwMvDecode: false` (`DesktopRenderer.svelte` `playbackConfig`) | true / **true vs false** / false | UNIT: `web/tests/browser-export-hardware-default.test.ts` | **Schema/adapter default mismatch** in browser; Native-only capability (NVDEC). |
| MV background (`Use MV as the background layer`, `mv_background` 0–100%) | `Background %` slider (`src/gui.rs` Export) | `Use MV as the background layer` (`+page.svelte`) | Hard-coded `mvBackground: 100`, `mvEnabled: false` | 100% / 100% / 100% | NONE | — |
| MV aspect / crop | Not exposed | Not exposed | Not exposed | — | — | Missing in all three (implementable in browser via `mv-frame-source.ts`). |

## 8. Background Configuration
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Engine background (Watch background) | Supported (`apply_engine_background_rotation`, `src/render.rs`) | Supported (renderer-core) | Supported (engine default; not configurable) | Engine default | UNIT: `web/tests/desktop-adapter.test.ts` (partial) | — |
| Background rotation follow (`apply_engine_background_rotation`) | Supported | Supported via MV follow option | Not exposed | Engine default | NONE | — |
| Background color / image override | Not found in this pass | Not found | Not found | — | NONE | Not verified as present in any frontend; do not treat as parity. |

## 9. HUD & Presentation Profiles, Intro and AP Ending
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Presentation HUD on/off + animated score | Supported (`src/gui.rs` gameplay UI, `animate_score_count`) | `Show presentation HUD` (`hudEnabled`), `Animate score transitions` (`animateScore`), `Presentation timeline length (seconds)` (`presentationDuration`, `+page.svelte:1776`) | Hard-coded `hudMode`; no HUD toggle | On / on / on | UNIT: `web/tests/presentation-parity.test.ts` | Svelte shell cannot change. |
| Unified chart presentation (master toggle for intro + AP/ending screens) | `Enable intro` / `Enable results` (`src/gui/presentation_settings.rs:156,186`), full `ChartPresentationConfig` (`src/chart_presentation.rs`) | **Dead control in browser UI**: setting exists (`settings-schema.ts:232-239`) but `setPresentation` forwards only `enabled`, `animationPreset`, `intro.durationSeconds` and `fastHud` (`browser-adapter.ts:268-276`; `client.setPresentationOptions`, `renderer.worker.ts:193-198`). `intro`/results/AP stages, metadata, styling, and aspect layout are not sent to wasm. | Missing | Off / off / off | UNIT: `web/src/lib/renderer/chart-presentation.test.ts`, `web/tests/presentation-parity.test.ts` (no RUN) | **Browser: dead.** |
| Intro screen (pre-chart) | `Enable intro` + timing + styling (`src/gui/presentation_settings.rs:155-183`) | Not exposed (`intro` schema only) | Missing (listed "Chart presentation (4:3, interactive, endings)" as unavailable) | Off / off / n/a | NONE | Browser-implementable via `renderer-core` if the full config is passed through. |
| AP / results ending screen | `Enable results`, data source (autoplay forecast / manual), max combo, All Perfect/Full Combo (`src/gui/presentation_settings.rs:183-285`) | Not exposed | Listed unavailable | Off | NONE | Browser-implementable. |
| Presentation aspect mode (`16:9` / `4:3` experimental / `auto` ultra-experimental) | `Presentation Aspect Mode` radio (`src/gui/experiments_settings.rs:64-92`); `config.presentation.aspect_mode` | **Dead control**: `aspectMode` bound in `ExperimentsPanel.svelte:6,17,58` (`+page.svelte:1797`) but `computeAspectLayout` (`web/src/lib/renderer/aspect-mode.ts`) has no caller outside its module and nothing forwards `aspectMode` to the adapter. Not persisted (`PREFS` omits it). | Not exposed | 16:9 / 16:9 / n/a | UNIT: `web/tests/aspect-mode.test.ts` (unit only) | **Browser: dead.** |
| Presentation custom metadata (title, artist, author, jacket) | `presentation_settings.rs:37-70` | Missing | Missing | — | NONE | — |
| Presentation Studio (timeline, clips, subtitles, voiceover, recording, export) | `presentation_studio_ui` (`src/gui.rs:9321`), `Import Video…`, `Generate subtitles`, `Record Voiceover` (`:10094`) | Missing | Missing | — | NONE | Egui-only large subsystem; keep egui-only unless owner scopes it. |
| Presentation export | `start_presentation_export` (`src/gui.rs:8808`) | Missing | Missing | — | NONE | — |

## 10. Replay Touch Visualization
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Replay touch overlay enable | `Show replay touch overlay` (`src/gui/experiments_settings.rs:34-36`), `replay_touch.enabled` (`src/render.rs`) | `Replay touch visualization` (`replayTouchEnabled`, `+page.svelte:99`, experiments panel) | Supported in the shell: enable checkbox, `Replay file…` picker (`pickPath('replay')` token), `Clear replay`, and opacity / radius / thickness number inputs → `setReplayTouch` (native range checks: opacity 0–1, radius (0, 1024], thickness (0, 256]). | Off / off / off (no file) | UNIT: `web/tests/replay-touch.test.ts`, `replay-touch-export.test.ts`, `replay-touch-browser-export.test.ts`; `src/svelte_ui.rs` `replay_touch_ipc_resolves_tokens_only`. Shell wiring NOT run in a WebView. | Svelte: controls exist; the overlay in shell preview and export is not verified in a WebView (the export uses the native `replay_touch` config cloned by `submitExport`). |
| Replay file load | Supported (`replay_touch.rs` loader) | `chooseReplayTouchFile` → `client.loadReplayTouchFile` (`+page.svelte:107-122`) | Supported: `Replay file…` picker (`pickPath('replay')`) → `setReplayTouch` IPC (`DesktopRenderer.svelte` `chooseReplay`) | — | UNIT: `web/tests/replay-touch.test.ts`; `src/svelte_ui.rs` `replay_touch_ipc_resolves_tokens_only` | Shell picker not run in a WebView. |
| Compositing / export | Runtime in `renderer-core` (`set_replay_touch`, `src/render.rs`) | **Client-side overlay on main thread** (`worker-export.ts:100-105`; `replay-touch.ts`). Requires RGB readback; bitmap path errors (`worker-export.ts:306`). Preview overlay in `client.ts:209-212`. | Missing | — | UNIT: `replay-touch-export.test.ts` (no RUN) | Browser overlay is TypeScript, not the Rust runtime path: **parity must be verified on real charts** (not verified). |
| Replay data from a real recording | Supported when a compatible file is supplied | Supported when supplied | — | — | NONE | No genuine compatible replay data was located in this pass; acceptance needs owner-provided data. |

## 11. Watermark & Attribution
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Master switch (fixed bottom-left attribution) | `src/gui/watermark_settings.rs` (one switch controls attribution + moving watermark) | `Show attribution watermark` (`watermarkEnabled`, `+page.svelte:1774`); `setWatermark` → `client.setWatermarkEnabled` (`browser-adapter.ts:264-266`) | Partial: three-mode select (`default` / `custom_with_default` / `none`) calls the `setWatermark` IPC (`DesktopRenderer.svelte` `setWatermark`) | On / on / default (Rust default) | UNIT: `web/tests/watermark-typography.test.ts`; `src/svelte_ui.rs` `set_watermark_ipc_applies_mode_and_custom_text` | Shell select not run in a WebView; no text, font or moving-mark controls. |
| Attribution font size (6–96) and opacity (0–1) | `watermark_settings.rs` sliders | **Missing** | Missing | egui default in `src/watermark.rs` | NONE | Runtime exists in renderer-core (`set_watermark_config`, `renderer.rs:417`) but the browser worker never calls it. |
| Watermark text and font weight (`watermarkText`, `watermarkFontWeight`) | Not editable (attribution text fixed) | **Dead control**: schema entries `settings-schema.ts:268-290` have **no UI and no consumer** in `+page.svelte`, `browser-adapter.ts`, or `worker-export.ts` (grep: only `watermarkEnabled` is read). | Not exposed | `ATTRIBUTION_TEXT` / 800 | UNIT: `web/tests/settings-schema.test.ts` | **Browser: dead** (schema-only). Attribution text is fixed by design in egui ("cannot be changed", `watermark_settings.rs`), so the schema entries conflict with that. |
| Moving watermark (text/image, anchor, motion, boundary Bounce/Wrap/Clamp, scale, rotation, animation) | `watermark_settings.rs` (`Moving text`, `Movement`, `Boundary`, `Animate scale/rotation/opacity`) | **Missing** | Missing | Off | NONE | Browser-implementable via `set_watermark_config_json`. |
| Watermark profile file load | `Load watermark profile...` (`watermark_settings.rs:12`) | Missing | Missing | — | NONE | — |

## 12. Experimental VM & Watch Execution Modes
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| 12.1 Experimental Watch VM extensions (`experimentalVmEnabled`) | Checkbox `Enable experimental Watch VM extensions` (`src/gui/experiments_settings.rs:14-20`; `src/gui.rs:13444`); applied via `set_experimental_mode_enabled` (`src/render.rs:711`) | **Dead control / rejected**: no UI control (`ExperimentsPanel.svelte` has none); schema entry exists (`settings-schema.ts:342-344`); `browser-adapter.ts:238-245` throws `unsupported_capability` if `true` | Hard-coded `experimentalVmEnabled: false` (`DesktopRenderer.svelte:111`) | Off / off / off | UNIT: `web/tests/experiments-panel.test.ts`, `browser-adapter.test.ts` | Browser cannot enable. Implementable in renderer-core (`set_experimental_mode_enabled` exists). |
| 12.2 Sono VM / Sono-GCC backends (Performance Lab, `Compare Sono VM and Sono-GCC`) | `performance_lab_ui` (`src/gui.rs:15091`), `gcc_status_ui` (`:15635`), `regression_lab_ui` (`:15269`) | Not present; Sono-GCC rejected (`browser-adapter.ts`) | Not present | Interpreter | NONE | `Native-only` for Sono-GCC; Performance Lab is diagnostic. |
| 12.3 Browser Watch-to-WASM JIT (`watch_wasm_jit.rs`) | N/A | Present in `renderer-core`, no UI toggle | N/A | — | NONE | Planned. |
| 12.4 Experimental Sono-VM (91/91 Priority A ops) GUI toggle | Not found as a separate toggle in this pass; `experimental_vm_enabled` is the only experimental VM switch | Not present | Not present | — | NONE | Previous "GUI toggle pending" claim could not be re-verified; treat as **unverified**. |
| 12.5 Compiled fast path (`CompiledWatchGraph::eval_compiled`) | Performance section `Watch execution` (`src/gui.rs:13418`) | `Watch compiled fast path` (`+page.svelte:1910`), default on | Not exposed | On / on / on | UNIT: `web/tests/browser-adapter.test.ts`, `src/runtime.rs` parity tests (not run) | — |

## 13. Encoder, Decoder, Rendering Backend & Output Format
| Feature | egui | Browser | Svelte desktop | Defaults (egui / browser / svelte) | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Rendering backend | `WGPU` / `CPU` (`selectable_value`, `src/gui.rs` Export settings); CPU slow-path warning (`src/gui.rs:17104+`) | `Rendering backend`: Automatic (WebGPU with CPU fallback) / CPU / WebGPU (`+page.svelte:1769`) | CPU / GPU (wgpu) select (`backend`, `DesktopRenderer.svelte` 'Output and playback') | WGPU / auto / CPU | UNIT: `web/tests/browser-renderer` (script), `renderer-wasm-compat.test.ts` | The export button label is built from the selected backend (`exportButtonLabel`). |
| Hardware video encode (Direct NVENC / DX12) | `hw_video_encode` checkbox (`src/gui.rs:13381`), default `true` (`src/render.rs:1110`) | `Hardware video encoding` (schema `settings-schema.ts:154`, default `true`) and `exportHardware` select (`+page.svelte:173`); browser has no NVENC | Hard-coded `hwVideoEncode: false` | On / n/a (WebCodecs; HW preference) / off | UNIT: `web/tests/browser-export-hardware-default.test.ts` | Native-only (NVENC). Svelte export cannot use HW encode. |
| Encoder preference (Prefer hardware / Prefer software) | Encoder speed/compression ComboBox (`src/gui.rs:13297`) | `Encoder preference` (`exportHardware`, `Prefer hardware` / `Prefer software`) | Not exposed | Browser: schema default | UNIT: `web/tests/video-codec-probe.test.ts` | — |
| Container / codec | `Container`/`Codec` in export settings | `Container` (`webm`/`mp4`) and `Video codec` (`vp9`/`vp8`/`avc`) (`+page.svelte:167-168`) | Hard-coded default (`DesktopRenderer.svelte` → Rust default) | egui default / webm, vp9 / — | UNIT: `web/tests/offline-export.test.ts` | — |
| Encoder pipeline: direct / ffmpeg-remux / ffmpeg-audio / ffmpeg-software; Offline WebCodecs vs real-time | Supported via FFmpeg (`src/ffmpeg.rs`) | `Encoding path` (`exportPipeline`) + `Export mode` (offline / real-time fallback) (`+page.svelte:1821-1826`) | Not exposed | direct / direct / — | UNIT: `web/tests/offline-export.test.ts` | Offline WebCodecs availability is browser-dependent; FFmpeg paths WASM-only. |
| Decoder: MV hardware decode | see §7 | see §7 | — | — | — | — |
| Video quality (CRF 0–51, default 18) and bitrate | `Slider::new(&mut self.config.video_crf, 0..=51)` (`src/gui.rs:13294`) | `Video quality (CRF)` (`settings-schema.ts:216`, 18); `Video bitrate` (`exportBitrate` 6 Mbps) | Hard-coded CRF default | 18 / 18 (CRF) / 18 | UNIT: `web/tests/settings-schema.test.ts` | Browser default bitrate and CRF both shown. Confirm which applies per codec (not verified). |
| Output width / height / FPS | `DragValue` `2..=8192` / `1..=240` (`src/gui.rs:13281-13285`) | `Output width` / `Output height` / `Frame rate` (`settings-schema.ts:99-137`, 960×540 @60); browser caps `1..=4096` and 16.7 MP | Width / height number inputs (`setSettings`, native range check); FPS not exposed (schema default 60) | 1920×1080 (egui default not re-checked) / 960×540 / 1920×1080 | UNIT: `web/tests/settings-schema.test.ts` | **Defaults disagree** across frontends; Svelte export size is user-set; FPS is not. |
| Aspect ratio (output) | Presentation aspect mode (see §9) | `aspectMode` dead control (see §9) | Not exposed | 16:9 | — | Output-aspect parity **not implemented** in browser (see §9). |
| Direct GPU-resident encode, packed GPU RGB readback, FFmpeg filter threads | `packed_gpu_readback` (`src/render.rs:1111`), `ffmpeg_filter_threads` (`:1112`), default on | N/A | N/A | On / n/a / n/a | — | Native-only. |
| Stream directly to file (no full in-memory output) | Native path | `showSaveFilePicker` (Chromium only; `+page.svelte` `streamToFile`) | Not exposed | Off | NONE | Browser-blocked on Firefox/Safari (acceptable; document). |

## 14. Quality & Performance Settings
| Feature | egui | Browser | Svelte desktop | Defaults | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- | --- |
| Performance (Optimizations) group, opt-out | `CollapsingHeader::new("Performance (Optimizations)")` (`src/gui.rs:13370`); `Optimizations default to ON` | `4. Performance (Optimizations) — On by default (opt out)` (`+page.svelte:1905`) | Not exposed | On / on / on | NONE | — |
| Frame pipeline overlap | `frame_pipeline` (`src/gui.rs:13398`) | Not found in browser | Not exposed | On | NONE | Browser-implementable or native-only (verify). |
| Limit Watch workers | `Limit Watch workers` `DragValue 1..=256` (`src/gui.rs:13405-13408`) | Not found | Not exposed | Unlimited | NONE | Browser-blocked by Worker count (partial). |
| Prefetch / render prefetch | Not found | `optInRenderPrefetch` (`+page.svelte`, Performance) | Not exposed | Off | NONE | — |
| Half-resolution blur (experimental) | Experiments (`experimentalHalfResolutionBlur`) | `experimentalHalfResolutionBlur` in experiments panel | Not exposed | Off / off / off | UNIT: `web/tests/experiments-panel.test.ts` | — |
| Additive particle blending (experimental) | Experiments | Not exposed | Not exposed | Off | NONE | Browser-implementable (renderer-core option). |
| Off-thread background prep (`Off keeps export responsive…`) | background warmup in `src/gui.rs` (exact line not located) | Not exposed | Not exposed | verify | NONE | — |
| Validation / profiling (`Log each profiled frame`) | `profile_frames` (`src/gui.rs`) | Per-frame telemetry (`+page.svelte:1879-1889`) | Not exposed | Off | NONE | Browser exposes telemetry read-only; egui allows per-frame log toggle. |
| Telemetry / FFmpeg trace | `render_diagnostics_ui` (`src/gui.rs:13845`) | `FFmpeg initialization trace` (`+page.svelte:1889`) | Not exposed | — | NONE | — |

## 15. Render History, Queue & Overwrite
| Feature | egui | Browser | Svelte desktop | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- |
| Durable render history (`render_history_ui`, `src/gui.rs:14439`) and `Render Again` (`:14642`) | Supported (`src/render_history.rs`) | **Missing** (`lastExport` session only; `Download last export`, `+page.svelte:1578`) | Missing | NONE (egui unit tests in `src/render_history.rs` not run here) | Browser-implementable with IndexedDB. |
| Render manifest export | `render_manifest_ui` (`src/gui.rs:14240`) | Missing | Missing | NONE | — |
| Persistent job queue (`job_manager_ui`, `src/gui.rs:5854`; Pause/Resume/Cancel queued/Clear completed) | Supported (`src/job_manager.rs`) | **Missing**: single active export | Missing | NONE | Browser-implementable as sequential queue. |
| Overwrite confirmation | `confirm_output_overwrite` | Browser/OS picker | Partial: the native save dialog prompts before overwrite; each `pickPath('output')` token authorises one export only (consumed on submit, `output_tokens` in `src/svelte_ui.rs`), the choice is cleared in the shell after submit, and an output that names the chart, engine, resources or replay file is refused. The shell has no in-app confirmation beyond the OS dialog. | UNIT: `src/svelte_ui.rs` `export_output_choice_is_single_use_and_never_an_input` (see the status note in the records) | Native dialog behaviour not run here (no foreground dialogs). |

## 16. Progress Reporting & Cancellation
| Feature | egui | Browser | Svelte desktop | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- |
| Progress (percent, phase, ETA, frames) | `export_progress.rs`, `ProgressBar` (`src/gui.rs` queue, `:6841`) | `exportTelemetry` (frames, chart time, FPS, ETA; `+page.svelte:1879`) | `progress` bar + `state · phase · message`, plus frames/s and `ETA n s` from the native progress event (`framesPerSecond`, `etaSeconds`) | UNIT: `web/tests/export-progress.test.ts`; `src/svelte_ui.rs` tests | Svelte has no chart-time line. |
| Cancel export | `Cancel` / job cancel (`src/gui.rs` queue) | `Cancel rendering` (`cancelWork`, `+page.svelte:1118`) | `Cancel` → `cancelExport` (`src/svelte_ui.rs` IPC) | UNIT: `web/tests/offline-export.test.ts` (cancel path), `src/svelte_ui.rs` `dispatch_ipc_validates_profile_mutations_and_cancel_export` | — |
| Cancellation during frame render | Supported | Supported (`client?.cancelPending()`) | Supported via IPC | NONE (no RUN) | — |

## 17. Settings Persistence, Profiles & Reset
| Feature | egui | Browser | Svelte desktop | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- |
| Persistence store | `workspace.rs` / `config_profiles.rs` / `.sonoproject`; `store_paths.rs` | `localStorage` keys `sono-renderer-browser-prefs-v1` (`+page.svelte:241`, `:271-280`) and `sono-renderer-browser-mv-v1` (`:318`, `:694`) | `app_service.rs` `save_preferences`/`load_preferences` (`:170-180`) | UNIT: `src/app_service.rs` `preferences_round_trip_on_tempfile` | Browser persists only the keys listed in `PREFS`; `aspectMode`, `watermarkText`, `audioSpeedMode` partially. Svelte shell `setSettings` persistence **not verified**. |
| Named profiles | `ConfigProfileManager`, Save/Duplicate/Rename/Reset/Delete/Import/Export (`src/gui.rs:4091-4248`) | 4 static presets (`exportPresets`, `+page.svelte:1122`) | `listProfiles` / `saveProfile` / `deleteProfile` IPC (`src/svelte_ui.rs`), no UI | UNIT: `src/svelte_ui.rs` `dispatch_ipc_handles_watermark_presentation_and_profiles` | Browser has no user-defined profiles. Svelte has IPC without UI. |
| Reset to defaults | `Reset to renderer defaults` (`src/gui.rs:4166`), `Reset experimental settings to defaults` (`src/gui/experiments_settings.rs:103`) | Partial: `resetExperimentDefaults()` (`+page.svelte:139`), `resetEngineOptionsToDefaults` (`:601`), `resetPresentationOverride` (`:608`). **No global reset** | `resetSettings` IPC (`src/svelte_ui.rs:713`) — no UI | UNIT: `src/svelte_ui.rs` `dispatch_ipc_handles_core_methods_and_error_cases` | Browser: no one-click reset-all. |
| Interface language | `language_selector_ui` (`src/gui.rs:16142`) | Not found (`interfaceLanguage` schema entry only) | Not found | NONE | Browser: schema entry is unused (dead). |
| Switch interface (native ↔ Svelte) | Disabled checkbox (`src/gui.rs:16175-16190`) | N/A | `requestInterfaceSwitch` IPC (`src/svelte_ui.rs`) | UNIT: `src/svelte_ui.rs` `request_interface_switch_and_fallback_avoid_crash_loop` | Disabled by owner decision for v1.2.0. |

## 18. Error Reporting & Recovery
| Feature | egui | Browser | Svelte desktop | Verification | Gaps / flags |
| --- | --- | --- | --- | --- | --- |
| Inline errors / friendly messages | `friendly_beginner_error` (`src/gui.rs:17104+`), `Technical details` | Inline alerts (`+page.svelte`) | `error` message line (`DesktopRenderer.svelte`) | UNIT: `web/tests/desktop-adapter.test.ts` | — |
| Firefox WebGPU / WebCodecs / FS API / audio notices | N/A | Present (`+page.svelte:1826`, `:1140`) | N/A | UNIT: `web/tests/video-codec-probe.test.ts` | — |
| "Reload worker" recovery | N/A | Not found (`renderer.worker.ts`, `browser-session-cleanup.mjs` exist) | Not present | NONE | Browser-implementable (terminate & recreate worker). |
| Svelte shell: fallback to egui on failure | N/A | N/A | `fallback_to_native_on_failure` (`src/svelte_ui.rs:1090-1091`); `--ui-mode svelte` falls back on init error (`src/main.rs:1334-1345`) | UNIT: `src/svelte_ui.rs` `request_interface_switch_and_fallback_avoid_crash_loop` | Verified only by unit tests. |
| Diagnostics export | `render_diagnostics_ui` | Telemetry only | Not present | NONE | — |

---

## 19. Duplicate or Confusing Browser Controls & Quick Render Usability Gaps
- **Duplicate controls:** `Rendering backend` lives in §2 Preview & Audio while `Encoder preference` lives in §3 Export; `Hardware MV decoding` and `Hardware video encoding` exist in the schema but the UI shows only `exportHardware`. `Music volume` appears in both Preview and Export sections.
- **Dead or misleading browser controls (verified by grep and reading callers):**
  1. `aspectMode` / Presentation aspect mode (`ExperimentsPanel.svelte`, `+page.svelte:97,140,1797`) — no runtime consumer.
  2. Unified chart presentation intro/results/AP ending — UI absent; `setPresentation` drops all but enabled/animate/duration/fastHud (`browser-adapter.ts:268-276`).
  3. Watermark text and font weight (`settings-schema.ts:268-290`) — schema only.
  4. `experimentalVmEnabled` — schema entry with no UI; the adapter branch is now at `browser-adapter.ts:318` (the old line 238 reference is stale, and what the branch does was not re-read).
  5. `interfaceLanguage` (`settings-schema.ts:74-81`) — no consumer found.
  6. ~~`hwMvDecode` default mismatch~~ **Not a defect (2026-12-28):** schema `defaultValue` is `true` and `browserDefaultValue` is `false` by design (`web/src/lib/renderer/settings-schema.ts`, about lines 165-176; the browser note says CUDA/NVDEC is desktop-only). The adapter reads `browserDefaultSettingValue` (`browser-adapter.ts:177`).
- **Svelte-shell pins (no control; values fixed in `DesktopRenderer.svelte` `playbackConfig`, §23):** `mvEnabled: false`, `mvBackground: 100`, `hwMvDecode: false`, `hwVideoEncode: false`, `executionMode` (schema default), `fps` (60), `videoCrf` (schema default), `experimentalVmEnabled` (default off), `bgmVolume` / `sfxVolume` (1), `startTime: 0`, `wholeChart: false`. Backend, output size, HUD mode, playback speed and audio speed mode are now shell controls. The export button label is derived from the live config, so it no longer goes stale.
- **Quick Render usability gaps (browser):** no preflight ("Check inputs"); no render summary; no queue; export errors surface late; settings split across four collapsible sections; no global reset; no chart acquisition; no history beyond the last export; no keyboard shortcuts. The planned revamp (below) is partly done: section structure exists (`+page.svelte:1621-1905`) but the preflight and summary are not.
- **Quick Render usability gaps (egui):** none material from this pass; egui's Quick Render is the reference workflow.

---

## 20. Gaps Not Audited in This Pass
- CLI/headless (`src/cli/args.rs`, `src/cli/cache.rs`, `src/main.rs` headless paths) — not traced line by line; treat CLI parity as **unverified**.
- `src/watch_runtime/`, `src/sono_gcc/`, `src/experimental_vm/` — backend internals only referenced, not audited.
- Keyboard shortcut coverage in browser (`Enter` on frame input only was in the previous version; **not re-verified**).
- No application was launched; all "Full/Partial" classifications are source-level.

## 21. Verification Summary
| Area | Status |
| --- | --- |
| Real application run (any frontend) | **None in this pass** |
| Existing test files (not executed here) | Browser: `web/tests/{settings-schema,variable-speed,replay-touch-export,aspect-mode,experiments-panel,browser-adapter,desktop-adapter,browser-export-hardware-default,presentation-parity,chart-presentation,offline-export,export-progress,bundled-assets,mv-frame-source,video-codec-probe,watermark-typography,headless-preview-harness}.test.ts`. Rust: `src/svelte_ui.rs` IPC tests (`dispatch_ipc_*`, `request_interface_switch_*`, `path_tokens_*`, `event_envelope_*`), `src/app_service.rs` tests. |
| Cross-frontend equivalent-config comparison on real charts | **None** |
| Owner-approved waivers | Svelte desktop activation deferred for v1.2.0 (`src/gui.rs:16182`, `src/main.rs:1324`); Experimental VM not in browser (`browser-adapter.ts:238`) — treat as deferred, not waived, until owner records. |

---

## Prioritized Work List (independent packages with exact file ownership)

Each package is independent of the others except where a shared contract is noted. Only one worker may own a file.

### Package P0 — Shared contracts (prerequisite; owner must approve before others start)
- Files: `web/src/lib/renderer/settings-schema.ts`, `web/src/lib/renderer/api-contract.ts`, `src/app_service.rs`.
- Work: resolve schema/adapter defaults (`hwMvDecode`); remove or wire `interfaceLanguage`, `watermarkText`, `watermarkFontWeight`; add config fields the browser must forward (presentation full config, watermark config, aspect mode); decide 1920×1080 vs 960×540 default.

### Package B — Browser (owns the browser route and browser adapter)
- Files: `web/src/routes/(site)/_site/renderer/+page.svelte`, `web/src/lib/components/ExperimentsPanel.svelte`, new `web/src/lib/renderer/components/*.svelte`, `web/src/lib/renderer/browser-adapter.ts`, `web/src/lib/renderer/client.ts`, `web/src/lib/renderer/renderer.worker.ts`, `web/src/lib/renderer/worker-export.ts`, `web/src/lib/renderer/aspect-mode.ts`, `web/src/lib/renderer/replay-touch.ts` (and their tests under `web/tests/`).
- Work items (priority order):
  1. Quick Render preflight: "Check inputs" (required files, engine/level compatibility) and render summary.
  2. Forward full `ChartPresentationConfig` (intro, results/AP ending, aspect) through `setPresentation` → worker → wasm; add intro/ending UI. Fix aspect-mode dead control (wire `computeAspectLayout` into preview/export or remove the control).
  3. Watermark: call `set_watermark_config_json` from the worker; add attribution font size/opacity and moving watermark UI; remove or wire `watermarkText`/`watermarkFontWeight`.
  4. Expose Watch compatibility policy, determinism preflight, Sono-GCC/executionMode selector (where supported), additive particle blending, and Frame-pipeline/worker-limit options; keep Sono-GCC/VM rejections as typed `unsupported_capability` with a visible reason.
  5. Persistent render history (IndexedDB) with Render Again; sequential job queue.
  6. Chart acquisition by ID/URL (CORS-checked) or a documented CORS-blocked limitation.
  7. Preview resolution scaler, Fast/faithful HUD parity check, legacy HUD mode (if renderer-core exposes it), keyboard shortcuts, global reset-all, Reload-worker recovery.
  8. Verify replay touch TS overlay against the Rust runtime path on real charts (no owner data = documented gap).

### Package E — egui (native desktop; owns `src/gui.rs` and `src/gui/*.rs`)
- Files: `src/gui.rs`, `src/gui/experiments_settings.rs`, `src/gui/presentation_settings.rs`, `src/gui/watermark_settings.rs`, `src/gui/*` new files.
- Work items:
  1. Decide the disabled Svelte checkbox (`src/gui.rs:16175-16190`) only with owner approval; keep as-is for v1.2.0.
  2. Quick Render: show export speed and audio mode in the summary (`src/gui.rs:17219-17260`) so the reference workflow is self-describing.
  3. Clarify the two "experimental VM" concepts (`experimental_vm_enabled` vs Sono VM backend) in UI copy.
  4. Verification evidence only: run the existing `src/gui` tests and capture a real-app Quick Render run (no code change).
- Do not change `src/render.rs` hot paths in this package (performance invariants).

### Package S — Svelte desktop (owns `web/src/lib/components/DesktopRenderer.svelte`, `web/src/lib/renderer/desktop-adapter.ts`, `web/src/lib/renderer/desktop-transport.ts`, `src/svelte_ui.rs`)
- Work items (priority order):
  1. (Partly done.) `backend`, output size, `playbackSpeed`, `audioSpeedMode`, `hudMode` and the export label are live controls. Still fixed in `playbackConfig()`: `mvEnabled`/`mvBackground`, `hwMvDecode`/`hwVideoEncode`, `experimentalVmEnabled`, `fps`, `videoCrf`, `executionMode`, `bgmVolume`/`sfxVolume`.
  2. Add UI for: engine options (Note Speed), preview resolution/FPS mode, reset (`resetSettings` IPC), `acquireChart` (IPC exists; add UI and adapter method). Watermark mode (`setWatermark`), replay file (`setReplayTouch`), presentation (`setPresentation`) and profiles (`listProfiles`/`saveProfile`/`applyProfile`/`deleteProfile`) already have shell controls (`DesktopRenderer.svelte`); their runtime behaviour in the WebView is not yet verified.
  3. (Partly done.) BGM-only preview audio is implemented (§23) and unit/IPC-tested. Still open: SFX preview, sample-clocked real-time playback, and a listening check of audio sync.
  4. (Partly done.) ETA and frames/s are shown. Overwrite confirmation is left to the native save dialog and is not verified.
  5. (Partly done.) Replay opacity, radius and thickness controls are added (§23). Chart presentation controls exist; their rendered output in the WebView is not verified.

### Package X — Acceptance (no production files; read-only evidence)
- Owner: one worker after packages B/E/S land. Execute the 13 acceptance flows (cold start, chart acquisition, preview/seek, settings persistence, standard/MV/variable-speed/presentation exports, replay, cancel/error recovery, experiments, frontend switching) on real charts; record evidence per row. Until then, every "Full/Partial" above remains **unverified** for real-app behaviour.

---

## Route-Scoped UI Revamp Plan (`/renderer` ONLY) — status

**Hard scope constraint:** Modify **only** `web/src/routes/(site)/_site/renderer/` (and route-local or `web/src/lib/renderer/components/`). Zero changes to homepage, Sonolus browsing routes, `Navbar.svelte`, `+layout.svelte`, or global `app.css`.

1. **Larger preview stage** — *not verified in this pass*.
2. **Cleaner visual hierarchy** — *partly done*: four `<details>` sections exist (`+page.svelte:1621, 1767, 1816, 1905`). A sticky Render/Export/Cancel action bar was not found.
3. **Collapsible Advanced & Experimental panels** — *partly done* (engine options, custom resources, MV, performance, experiments panel).
4. **Responsive down to 360 px** — *not verified*.
5. **Scoped keyboard shortcuts** — *missing*.
6. **Component split** (`PreviewStage.svelte`, `ChartEnginePanel.svelte`, `AudioMvPanel.svelte`, `ExportPanel.svelte`, `PerformancePanel.svelte`, `StatusBanners.svelte`) — *not present* under `web/src/lib/renderer/components/` (directory not found in this pass).

---

## 22. egui Frontend Rows Evidence (FP-2 / FP-3 egui-side, 2026-12-27)

Scope: `src/gui.rs` and `src/gui/**` only. Source-level check of the Package E items in §Prioritized Work List against the working tree, plus unit evidence. No GUI window was launched and no keyboard or mouse input was sent.

| Item | Status | Evidence |
| --- | --- | --- |
| E-2: Quick Render summary shows export speed and audio mode | **Fixed.** The summary previously showed Engine, Level, Resources, Music, Output and Resolution/FPS only. A `Speed / audio` row (for example `2.00× · Pitch shift`) now shows `playback_speed` and `audio_speed_mode`. The speed label and audio-mode label are now shared helpers (`export_playback_speed_label`, `audio_speed_mode_label`) used by both the Render range selector and the summary, so they cannot drift. | `src/gui.rs` (`quick_render_ui` render summary; helpers above the test module); unit tests `export_playback_speed_label_uses_four_decimals_below_tenth`, `audio_speed_mode_labels_are_distinct_and_match_selector_text`, `quick_render_summary_reports_speed_and_audio_mode` |
| E-3: Experimental VM wording | **Fixed (copy only).** Two checkboxes bind the same `experimental_vm_enabled` field under different labels ("Enable experimental Watch VM extensions" in Experiments; "Enable experimental VM functionality (interpreter-only)" in Performance). Both now carry the same hover hint saying they are one setting. Labels and behaviour are unchanged. | `src/gui/experiments_settings.rs`; `src/gui.rs` (`EXPERIMENTAL_VM_SHARED_SETTING_HINT`, Performance section) |
| E-1: Disabled "Experimental Desktop Interface (Svelte — disabled in v1.2.0)" checkbox | **Left as is (owner decision).** The parity doc says to keep it unless the owner approves. The §17 row and the FP-4-20 gate need the owner to decide whether activation is restored after end-to-end validation. | `src/gui.rs` `experimental_interface_settings_ui` |
| §12.4: "Experimental Sono-VM GUI toggle" | **Stale as a gap.** There is no separate Sono-VM toggle in egui. The Sono VM is the default interpreter, and Sono-GCC is selected via `Watch execution`. The row's "unverified" note still applies. | `src/gui.rs` Performance section (`Watch execution`) |
| Other egui cells in §1–§18 (Preview FPS, fullscreen, restart, jump to end, keyboard command palette, render history, job queue, watermark controls, engine options, presentation studio) | **Confirmed present in egui** by source inspection. No code change needed for parity. Runtime behaviour is **unverified** (no visual run). | Source-level only |

**Test evidence:** `cargo test --lib gui::` → 40 passed, 0 failed (includes the three new tests). Run in an isolated scratch target directory (see Build note below).

**Clippy:** `cargo clippy --lib --tests -- -A clippy::eq_op` finishes. Diagnostics on `src/gui.rs` and `src/gui/experiments_settings.rs` are pre-existing (45 locations in `gui.rs`). None fall on the lines added here. The `-A clippy::eq_op` override is needed because `src/chart_presentation/render.rs:746` (another worker's file, not touched) has a denied `eq_op`, which stops clippy before it reaches `gui`. That file was not modified.

**Formatting:** `rustfmt --check` reports pre-existing diffs across `src/gui.rs` (about 460 diff lines), not caused by this change. The new lines in this change are rustfmt-clean. The file was not reformatted so that unrelated hunks owned by other workers stay untouched.

**Build note:** A Cargo `LNK1104` lock on `target\debug\deps\renderer-1e3ca317dbdd4f0a.exe` came from another worker's test binary (PID 14296, `watch_runtime::checkpoint_tests::restored_checkpoints`, parent cargo PID 46276), which had run for over 14 minutes. That process was not started by this worker, so it was left alone. The gui tests were run with `CARGO_TARGET_DIR` set to an isolated scratch directory (`scratchpad\target-gui`). That directory can be deleted when the owner no longer needs the build cache.

**Still needs a visual owner check (no window was launched):**
1. Quick Render → Render summary: the `Speed / audio` row renders and fits the grid.
2. Performance section and Experiments tab: both VM checkboxes show the shared-setting hover hint.
3. Disabled Svelte checkbox remains disabled and labelled as in v1.2.0 (owner decision E-1).

---

## 23. Svelte desktop shell re-audit (2026-12-27; authoritative for the Svelte column)

Scope: `web/src/lib/components/DesktopRenderer.svelte` (shell UI), `web/src/lib/renderer/desktop-adapter.ts` (IPC adapter), `src/svelte_ui.rs` (IPC host), `src/svelte_preview_audio.rs` (new BGM preview). Still experimental: activation stays disabled in v1.2.0 (see the access section above). Nothing here has been seen in a WebView.

| Area | Shell control | Native / IPC path | Verification in this pass | Status |
| --- | --- | --- | --- | --- |
| Chart load | `Choose level…`, `Engine (optional)…`, `Resources (optional)…`, `Load chart` | `pickPath` tokens → `loadChartResources` (`resolve_chart`; records the chart's BGM file) | `svelte_ui::` dispatch tests | Implemented; not run in a WebView |
| Chart acquisition | Chart ID / Sonolus URL input, `Acquire chart` | `acquireChart` runs off the IPC state lock (`acquisitionId` + `acquireChart` event; path tokens only) | `acquire_chart_download_does_not_hold_the_state_lock`; adapter test | Implemented; no cancel control; not run |
| Preview | `Step back`, `Play`/`Pause`, `Step forward`, seek slider, `Duration (s)` | `previewInit`, `previewPlay`, `previewPause`, `previewSeek`, `captureFrame`; frames are rendered over IPC and paced to the wall clock | `svelte_ui::` preview tests | Frame-paced; not sample-clocked real-time playback. Preview size fixed at 1920×1080 |
| Preview audio (BGM only) | `Preview audio (background music)` checkbox; status note when audio is unavailable | `setPreviewAudio`; `previewPlay` returns `audio: {state, message}`. Native: FFmpeg decodes the BGM from the preview position with export speed and audio-speed mode; cpal plays it on a dedicated thread. Pause, seek-with-pause, dispose, settings and chart changes stop it | `svelte_preview_audio::` 6 unit tests (gate reasons, FFmpeg arguments per speed mode, feed mixing / gain / odd sample); `preview_audio_is_best_effort_and_reports_why_it_is_not_playing` (IPC: off, no BGM, missing file, mute, playback continues); adapter test | Implemented; **no audio has been heard and sync is not verified**. Sound effects and volume are not previewed |
| Export | `Output file…` (single-use save token), `Export`, `Cancel`; progress line with frames/s and `ETA` | `submitExport` (consumes the output token on success; refuses an input path; runner injectable for tests), `cancelExport`, export events | `export_output_choice_is_single_use_and_never_an_input`; `successful_submit_consumes_the_output_choice` (stub runner, no encode) | Implemented; a real encode from the shell is not run |
| Output and playback | Backend (CPU / GPU wgpu), width, height, HUD (Faithful / Fast), playback speed presets 0.25–2×, audio speed mode | `setSettings` (`apply_settings_payload`, native range checks) | `settings_payload_merges_camel_case_fields_and_keeps_native_state` | Implemented; not run |
| Watermark | Mode: default / custom with default / none | `setWatermark` | `set_watermark_ipc_applies_mode_and_custom_text` | Mode only; custom text, font and moving watermark are not editable |
| Presentation | Enable, intro on/off and duration, results on/off and duration, full-chart only | `setPresentation` | `presentation_and_watermark_ipc_keep_paths_and_validate_ranges` | 16:9 only; rendered output not verified in the shell |
| Replay touch | Enable checkbox, `Replay file…`, `Clear replay`, opacity (0–1), radius (px), thickness (px) | `setReplayTouch`; native validation: opacity in [0, 1], radius in (0, 1024], thickness in (0, 256] | `replay_touch_ipc_resolves_tokens_only`; `replay_overlay_style_controls_persist_and_reject_out_of_range`; adapter test | Controls implemented. Overlay in shell preview and export not verified in a WebView |
| Profiles | Name, `Save current settings`, select, `Apply`, `Delete` | `listProfiles`, `saveProfile`, `applyProfile`, `deleteProfile` | `dispatch_ipc_validates_profile_mutations_and_cancel_export` | Applying a profile does not re-read the panel controls (listed as a limitation) |

**Still not in the Svelte shell** (each is also a row above): SFX and volume preview; sample-clocked real-time playback; MV file, remote MV, MV background and hardware MV decode; background settings; engine options (Note Speed and others); HUD on/off; HUD element and gameplay-scoring editors; preview resolution and preview FPS mode; direct GPU preview; fullscreen; keyboard shortcuts; 4:3 and auto presentation aspect; attribution font and opacity; moving watermark; reset to defaults and `resetSettings`; hardware video encode and encoder/container/codec selection; CRF and bitrate; output FPS; Watch execution selector; experimental VM toggle; `Check inputs` preflight and render summary; render history, queue and manifest; overwrite confirmation (left to the native save dialog, unverified).

**Pinned in `playbackConfig()` (no control):** `mvEnabled: false`, `mvBackground: 100`, `hwMvDecode: false`, `hwVideoEncode: false`, `executionMode` (schema default), `fps` (60), `videoCrf` (schema default), `experimentalVmEnabled` (off), `bgmVolume` / `sfxVolume` (1), `startTime: 0`, `wholeChart: false`, `duration` from the duration input.

**Headless verification run in this pass:**
- `cargo test --features svelte-ui --lib svelte_` → 31 passed (`svelte_ui::` 25, `svelte_preview_audio::` 6), 0 failed.
- `npm --prefix web test` → 264 pass, 0 fail.
- `npm --prefix web run check` → 0 errors, 0 warnings.
- Not run: any WebView or window, real audio output, a real export from the shell, and any cross-frontend comparison on real charts.

## Verification note (2026-12-28, Owner G)

- Section 19 line references are stale after commit `4221c9f9`. Treat them as pointers, not as current evidence. Item 6 is corrected above.
- FP-1-07 to FP-1-14 (per-field completeness): not reconciled in this pass. Section 21's statement that no real application run was made still stands.
- Section 20 (CLI parity) remains unverified.
