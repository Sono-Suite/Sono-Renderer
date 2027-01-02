# Post-v1.2.0 campaign tracker

**Campaign status:** v1.2.1 published 2026-12-28; v1.2.0 published 2026-12-27.
v1.2.2 (FIX-14, FIX-15, FIX-17) was published and verified on 2026-12-28. v1.3.0 was
published on 2026-12-29, and v1.3.x patch releases up to v1.3.9 (2027-01-02) have
followed; see [CONTINUATION.md](CONTINUATION.md). Canonical
requirements: [POST_V1_2_0_SPECIFICATION.md](POST_V1_2_0_SPECIFICATION.md).

**Release split (owner, 2026-12-27, amended the same day):** v1.2.1 (hardware
acceleration), v1.3.0 (VM verification and stabilisation), v1.4.0, v1.5.0, v1.6.0, v1.7.0
and v1.8.0, then maintenance. See the specification's amendment of the same date; it decides which
release each row belongs to.

**Scope (owner, 2026-12-28):** v1.3.0 contains fixes, verification and testing only.
Experimental feature work, including rows under CF-03 and CF-04 that add or complete
experimental features, moves to v1.4.0 or later and stays open. See [GOAL.md](GOAL.md).

| ID | Requirement | Release | Status |
| --- | --- | --- | --- |
| HW-01 | Restore hardware MV decoding (lost in v1.2.0) | v1.2.1 | Done |
| HW-02 | Hardware video encoding by default, including intro and AP ending exports | v1.2.1 | Done |
| HW-03 | Experimental AMD (AMF, D3D11VA) and Intel (QSV, VAAPI) encoding and decoding, on by default; not tested on AMD or Intel hardware. Ships labelled experimental; remove the label once tested, in v1.3.0 or a later release (owner, 2026-12-27) | v1.2.1 | Done |
| HW-04 | Faster rendering | v1.2.1 | Done |
| GPU-01 | GPU test policy (AGENTS.md): GPU output need not match CPU output pixel for pixel; GPU tests guard only against catastrophic faults; amend tests and docs to match | v1.2.1 | Done |
| GPU-02 | Draw the intro and ending screens on the GPU (owner: immediately if they delay exports a lot; measured, they did) | v1.2.1 | Done |
| CR-01 | State the credit policy: appreciated, not required; the watermark suffices | v1.2.1 | Done |
| FIX-01 | Packaging scripts must prefer `SONO_RENDERER_GIT_COMMIT` over `GITHUB_SHA` | v1.3.0 | Verified: a packaging run at `3f6332ea` recorded that commit although `GITHUB_SHA` differed (portable ZIP only; no installer tool on this host) |
| FIX-11 | Write `SHA256SUMS.txt` in the Windows release with LF line endings; with CRLF, `sha256sum -c` cannot read it (also in v1.2.0). The Linux `.sha256` file also names `target/distribution/...`, so checking it beside the download fails (seen in v1.2.2) | v1.3.0 | Verified on the published v1.3.0 assets: every checksum file passes beside its download |
| FIX-12 | Intro or results screens switch direct NVENC off for the whole export; let the direct path encode those frames too, so gameplay is unaffected (deferred by the owner, 2026-12-28: not critical) | v1.3.0 | Verified on NVIDIA: frames, duration and audio match the FFmpeg path; graceful cancel not tested |
| FIX-13 | Queued renders refuse an existing output path. Offer to overwrite it, with a confirmation prompt every time and no saved preference (owner, 2026-12-28; not critical). Keep the existing file until the new render has succeeded | v1.3.0 | Implemented — not verified (unit tests only; GUI prompt not exercised). Desktop: Add to queue and project queue ask each time; the answer is stored only on that job, never in profiles, and retries clear it. CLI still refuses |
| FIX-14 | Default watermark 42 px at 1080p on desktop and browser, still adjustable and scaling with the output (owner, 2026-12-28; cosmetic). The release that ships it also replaces any previously saved size with 42 once, on desktop and browser; sizes the user sets after that are kept | v1.2.2 | Done |
| FIX-15 | AMD: export appears to hang at zero frames (owner, AMD laptop, 2026-12-28; a catastrophic fault under the GPU policy). Audit on that laptop: the background video was AV1, which the GPU cannot decode, and the hardware decode check retried across the whole file (about 2 minutes) with no timeout or log line. Fixed in source: the check reads at most one second, stops at the first error, has a time limit, honours Cancel and falls back to software decoding; stalled decoders and encoders are now stopped and retried in software or libx264. Hardware decoding stays on by default. Not covered: GPU rendering and direct NVENC stalls. Still to verify on the AMD laptop: the AV1 export from the application window, a full export with intro and results screens, and Cancel | v1.2.2 | Fixed, awaiting AMD verification |
| FIX-17 | Web: Chromium browsers default to MP4, which exports faster there than WebM (owner, 2026-12-28). The browser check also allows a one-level difference in a few pixels against the native frames (owner, 2026-12-28; present in v1.2.1) | v1.2.2 | Done |
| FIX-16 | Sono-GCC compilation takes a very long time (experimental; owner, 2026-12-28) | v1.3.x | Open. The attempted change (`6e38fecb`, one module per generated function) was reverted on 2026-12-28: it was measured only on Horizon (5.56 s → 2.33 s), and on the bundled Next SEKAI engine it took 282 s instead of v1.2.2's 22 s, with compiler memory in the tens of gigabytes on a second Next SEKAI engine (about 33 GB when stopped; 0.6 GB peak for v1.2.2). Confirmed on a rebuilt `dev` binary (one cold compile each): bundled engine 22 s and 0.7 GB peak compiler memory, the second engine 19 s and 0.5 GB. Any new attempt must measure time and peak memory on both engines |
| FIX-18 | Intro screen is buggy (chart presentation, experimental). Owner, 2026-12-29: fix in whichever release suits; it does not look identical to Sonolus. The AP ending does not work either (owner, 2026-12-29, retested with a different UI pack): the video is not used. From reading the code, not reproduced: desktop export takes `assets/ap.mp4` or `ap_43.mp4`, and its audio, only from the built-in pack, never from the selected UI pack, and falls back to the static screen without a message if that fails; the browser never plays it (`browser_chart_stage.rs`). Intro, from the owner's end-to-end test of 2026-12-28: Differences from the Sono-Overlay reference: (a) ours draws over the dimmed gameplay screen with HUD, watermark and chart credit text, the reference is a full-screen tinted scene built around the jacket (relates to NF-04); (b) ours has a flat blue card with "LV.29" spilling past its left edge, the reference a gradient frame with "GOOD LUCK"; (c) our jacket is smaller and placed differently; (d) ours shows title, artist and "CHART: name#id", the reference a difficulty bar, title, Lyrics/Music/Arrangement, Vocal and Chart Design lines in a different type style | v1.3.x | Planned |
| NF-06 | Option to show the AUTO-PLAY badge. The presentation pack has `autolive` and `autolive-en` (330x74) but no layout element uses them, so it currently needs a custom UI profile. Sono-Overlay fades its badge in and out | v1.4.0 | Implemented — not verified. Option `auto_play_badge` (off by default; desktop and browser). Timing from the reference window (frames 300–4000 at 60 FPS); the 0.5 s fades are assumed, since the reference script is not in the tree |
| FIX-19 | Production allows Entity Input (4004) writes only during preprocess; allow every stage except `updateSpawn`, as the wiki and the Testing VM do (owner decision, 2026-12-28). Follow the downstream sync list in AGENTS.md | v1.3.0 | Done, then superseded on 2027-01-01: 4004 is writable at preprocess only, as in Sonolus 1.1.5 (see `docs/REFERENCE_VM.md`) |
| FIX-20 | Custom resource archive: export fails when the engine's default background (or other resource) is not in the `.scp`, and the checklist still says OK. List the skins, backgrounds, effects and particles the file holds and let the user choose (owner, 2026-12-28) | v1.3.0 | Implemented. Web: unit tests and the headless browser check pass; not run on Android or with the reporter's archive. Native egui: unit tests pass; not seen in a real window. CLI flags are unchanged. The experimental Svelte desktop has no picker (deferred with experimental work) |
| FIX-21 | Web: the Preserve pitch audio speed mode does not preserve pitch in browser exports; at speeds other than 1x it resamples (the pitch shifts) and shows a warning. Fixing it needs a time stretcher in the browser | Unassigned | Open defect; the owner accepted leaving it open (2026-12-28). Not a v1.3.0 release blocker |
| FIX-22 | A failed render's structured summary says it failed during an unknown phase, although the plain-text cause is correct (odd size, zero width, output path under a file) | v1.3.0 | Done: odd size and zero width report input validation, an output path under a file reports output setup (run on the built binary; tests); missing or unreadable engine, level, resource and music files report input validation (tests) |
| FIX-23 | Windows: an output path through a reserved device name (such as `CON\x.mp4`) exits 0 and creates a folder with that name | v1.3.0 | Done: rejected before rendering, no folder created (run on the built binary; tests). GUI and job queue use the same check, not run |
| FIX-24 | A resource archive loses custom art whose particle start values are below 0 or above 1; Sonolus accepts them (owner report, web) | v1.3.0 | Done: only non-finite values are rejected (desktop and browser-core tests; rebuilt WASM; preview with the owner's archive renders without warnings). Not compared against the official app |
| FIX-25 | Web: an export with any custom resource archive never finishes. The page posted its reactive choices object to the export worker, which cannot be copied, and the manager stayed running. On dev since the resource picker; not in a release | v1.3.0 | Done: a plain copy is posted and a failed post ends the job with an error (tests; headless browser export with the owner's archive completes) |
| FIX-26 | `BeatToBPM` and `BeatToStartingBeat` returned the first BPM change before it, or an error with none; Sonolus 1.1.5 returns 0 | v1.3.1 | Done: production and the Testing VM agree (tests); not observed in the running application |
| FIX-27 | `ASSET_LICENSES.md` and both copies of `PROSEKA_FAITHFUL_ASSET_TERMS.md` call the bundled default presentation pack ProSeka Faithful, which it is not (owner, 2026-12-29). ProSeka Faithful requires credit; that requirement does not apply to the default pack. The notice's website terms are a holdover. Correct the notices, confirm what permission covers the default pack, and update the archive and manifest hashes that include the notice | v1.3.x | Planned |
| FIX-28 | Web preview: resuming after a pause takes very long, because every Watch frame is evaluated again from frame 0 (owner report, 2026-12-29). From reading the code, not timed: `renderer.worker.ts` `advance` calls `reset()` when the target is not after the last frame (Play draws the current frame again), which also discards the seek checkpoints; a frame cancelled by Pause clears `lastFrame`, with the same result. The renderer core already saves seek checkpoints, but the browser never gets to use them on these paths: use them (owner, 2026-12-29). The fix must still queue the sound effects scheduled by earlier frames | v1.3.4 | Done: the engine keeps its checkpoints; unit tests and a headless browser check |
| FIX-29 | Web: the custom (moving) watermark offers less than desktop and does not use the same settings (owner report, 2026-12-29). The browser page has on/off and the text; desktop also has text size, image height, opacity, scale, rotation, anchor, movement and profile loading with images | v1.3.x | Done: delivered by NF-12 in v1.3.3 |
| FIX-30 | Native desktop: file selection treats `.zip` and `.nsld` files as invalid LevelData (owner report, 2026-12-29). `.zip` reproduced with the command-line loader: gzip-compressed LevelData named `.zip` fails with `package is not a valid ZIP archive`, because `formats::load_level` picks the format from the file name. Decide from the file's first bytes instead. `.nsld` (written by Next Sekai Editor): no sample tried. From reading the code, gzip or plain JSON under that name loads; the Egui level dialogs and the browser file picker did not list the extension. Added to all of them (compile and web checks pass; the dialogs were not opened and no `.nsld` file was tried). `.zip` fixed 2027-01-02: the desktop loader recognises a ZIP package by its first bytes, not its name (unit test). The browser loader already goes by content. The dialogs are still unopened and no `.nsld` file has been tried | v1.3.x | Implemented; release pending |
| FIX-31 | Resource fallbacks (desktop and browser): outside the bundled Next SEKAI engine, a missing background, effects or particles silently becomes None, and a missing skin cannot resolve. None must only be an explicit choice; a missing item falls back to the Next SEKAI default with a notice; the four resource lists are always shown, with or without a custom `.scp` (owner, 2026-12-29) | v1.3.2 | Done: tests on desktop and browser; headless browser checked; desktop window not seen |
| NF-08 | Browser: download the currently previewed frame as an image (owner, 2026-12-29) | v1.3.2 | Done: headless browser saved a 960x540 PNG; the WebGPU path was not separately exercised |
| NF-09 | Opt-in generated background from a custom square thumbnail, written for this renderer with the PJSekai background generator as inspiration, not copied (owner, 2026-12-29). Before starting: confirm the repository and its licence (published packages state GPL-3.0; do not copy it), and the source and terms of its template images. Its template images are used for now (owner, 2026-12-29), kept apart with their attribution and behind one switch; nothing else in the renderer may depend on them or on SEGA artwork | v1.3.2 | Done: tests, one command-line export viewed, headless browser preview; desktop picker and browser export with it not exercised |
| NF-10 | Browser: every slider also takes a typed number (owner, 2026-12-29) | v1.3.2 | Done: tests and headless browser; not tried on a real phone |
| FIX-32 | Browser: buttons feel unresponsive (owner report, 2026-12-29) | v1.3.2 | Partly: pressed, disabled and focus states added; no blocking cause found, reporter's case not reproduced |
| FIX-33 | Browser: sliders are changed by accident and it is only noticed after rendering (owner report, 2026-12-29) | v1.3.2 | Done: swipe and drag checked with emulated touch; not tried on a real phone |
| NF-11 | Generated background style v3 (new default) beside v1, desktop, command line and browser (owner, 2026-12-30) | v1.3.3 | Done: rendered v3 frame and browser v1/v3 frames viewed; v1 output pinned by hash |
| NF-12 | Browser watermark parity with desktop: moving watermark settings, image watermark, profiles, desktop text font (owner, 2026-12-30) | v1.3.3 | Done: headless browser frames viewed; desktop has no image picker |
| FIX-34 | No loading indicator while files load, so controls look unresponsive (owner, 2026-12-30) | v1.3.3 | Done: web spinners seen for resource loads; desktop loads moved off the UI thread, not seen in a live window |
| FIX-35 | Browser: sliders laid out badly, values repeated, settings clipped on narrow screens (owner, 2026-12-30) | v1.3.3 | Done: headless browser at 1280 and 390 px; not tried on a real phone |
| FIX-36 | Browser: real-time WebM recording did not finish in a headless browser (found 2026-12-30). The recording code did not change in v1.3.3 and the default export completes | v1.3.x | Open: unverified whether a normal browser is affected |
| FIX-37 | Browser: turning the MV on and off leaves the preview black (owner, 2026-12-30) | v1.3.4 | Done: a separate `disable_mv` call restores the background; Rust test and headless browser check |
| FIX-38 | Browser: in narrow cards such as "Other engine options", a slider's number box covers its name, so the setting cannot be identified (owner, 2026-12-30; regression in v1.3.3) | v1.3.4 | Done: headless browser; not tried on a real phone |
| FIX-39 | Browser: preview buttons are split over three rows on a wide screen (owner, 2026-12-30; regression in v1.3.3) | v1.3.4 | Done: headless browser |
| FIX-40 | Browser: after the MV ran out, every earlier time stayed black, because the finished decoder was kept (found 2026-12-30; also in v1.3.3). Past the end of the MV the layer is still black | v1.3.4 | Done: unit test and headless browser check on a patched build |
| NF-13 | Web settings ordered so common ones are easy to find, the generated background as a normal choice, and a desktop image watermark picker (owner, 2026-12-30) | v1.3.4 | Done: headless browser and tests; the desktop picker has not been used on screen |
| NF-14 | Web preview: every Play decoded all Watch sound effects again. Decode them once when the resources load and keep them until the engine or resources change (owner, 2026-12-30) | v1.3.5 | Done: unit test; see the release record for the browser check |
| NF-15 | Web and desktop preview: shorten the longest waits (owner, 2026-12-30): resume without re-running frames, denser checkpoints, forward restore, a separate pause state, background loading while idle. Benchmarks report the worst case | v1.3.5 | Done: the browser discarded every checkpoint before each frame (VM accounting setter; fixed with a unit test). Resume and seek timed in headless Edge; native benchmarks and differential tests for the web core, unit tests for desktop |
| NF-16 | Desktop: the preview was hard to find; add Preview buttons to the toolbar and Quick Render (owner, 2026-12-30) | v1.3.5 | Done in code; not used on screen |
| NF-17 | Web preview: load files as soon as they are chosen, so the first Play does not wait for them, without blocking a change of file (owner, 2026-12-31) | v1.3.6 | Done: headless Edge; first Play 55 to 64 ms once loaded |
| FIX-41 | Desktop: opening the preview or seeking it flashed console windows, one per FFmpeg start (owner, 2026-12-31) | v1.3.6 | Done in code: every console tool is started hidden; not seen on screen |
| FIX-42 | Desktop: Quick Render drew at about 7 FPS because each frame hashed the built-in archives; changing a setting with the preview open blocked the window (owner, 2026-12-31) | v1.3.6 | Done: 130 ms to 0.7 ms per frame in a headless release test, hash cache unit test; preview restart not seen on screen |
| FIX-43 | Web: with a video background, a jump forward decoded every frame in between (2.3 to 2.9 s); the loading status moved the Play button (owner, 2026-12-31) | v1.3.6 | Done: unit test and headless Edge |
| NF-18 | One-click output resolution, frame rate and presets on web and desktop; desktop prepares its preview in the background (owner, 2026-12-31) | v1.3.6 | Done: unit tests and a web screenshot; desktop controls not seen on screen |
| NF-19 | Web: choosing a file reloads only what changed; a new level no longer reloads resources and sound effects (owner, 2026-12-31) | v1.3.7 | Done: checked in headless Edge and by web tests; not checked on screen |
| NF-20 | Web preview works like a video player: on-video controls that hide during playback, click to play or pause, double-click for fullscreen, seek while playing, keyboard shortcuts (arrows, comma, period, M), stop at the end of the music (owner, 2026-12-31) | v1.3.7 | Done: checked in headless Edge and by web tests; not checked on screen |
| NF-21 | Web output settings simplified: one row of presets, a resolution list and a frame rate list, custom boxes only for "Custom"; the "Format preset" list removed (owner, 2026-12-31) | v1.3.7 | Done: checked in headless Edge and by web tests; not checked on screen |
| NF-22 | Web export uses the preview's already loaded renderer instead of loading everything again; also avoids a second copy of the resources in memory (owner, 2026-12-31) | v1.3.7 | Done: headless Edge, one 10-second 960x540 export: preparing 6.4 s to about 1.1 s (0.6 s on a second export) |
| NF-23 | Web: MP4 stays the default export, and a WebM selection saved earlier is moved to it once (owner, 2026-12-31) | v1.3.7 | Done in code; covered by web tests |
| FIX-44 | The full browser check (`web/scripts/browser-check.mjs`) stops early: it expects a `<label>` around the Note Speed slider, which the shared slider no longer renders; not part of CI or certification. Fixed 2027-01-02: its lookups follow the current controls, and the full check passes with browser chart and HUD frames identical to the desktop build. Its local inputs under `web/artifacts/` (native captures and the presentation pack fixture) go stale silently: regenerate them with `npm run renderer:reference` (plain, `SONO_REFERENCE_HUD=1`, `SONO_REFERENCE_END=1`) and `scripts/presentation-fixture.mjs` | unscheduled | Done (2027-01-02) |
| FIX-45 | Sono-GCC (experimental, off by default): Temporary Memory written by compiled code was not cleared, so the next callback could read it (found 2026-12-31) | v1.3.8 | Done: regression test fails without the fix |
| FIX-46 | Experimental compilers (off by default): `Break` inside `While`/`DoWhile` left the enclosing `Block` instead of the loop in Sono-GCC and the browser JIT (found 2026-12-31) | v1.3.8 | Done: tests fail without the fix; Testing VM case B6-BR added |
| FIX-47 | Sono-GCC (experimental, off by default): its direct Entity Memory view showed zeros over values held in lower layers (found 2026-12-31) | v1.3.8 | Done: regression test |
| FIX-48 | Web: the allocator grew WebAssembly memory 64 KiB at a time at about 2 ms per request, which stalled engine and chart loading and seek checkpoints for seconds on dense charts (found 2026-12-31) | v1.3.8 | Done: growth is reserved in 32 MiB blocks; measured in Node |
| FIX-49 | Compiled modes (experimental, off by default): `Max(0, -0)` returned `+0` and `LerpClamped` lost the sign of `-0` (found 2027-01-01) | v1.3.8 | Done: differential tests fail without the fix |
| FIX-50 | CI on `dev` failed the VM matrix check from `7dfd7047` to `757df978`: case B6-BR had no operation mapping in `generate_vm_test_report.py` (found 2027-01-01) | v1.3.8 | Done: check passes locally |
| FIX-51 | Sono-GCC: the profile report still carries region counters that are now always zero (found 2027-01-01) | unscheduled | Open |
| NF-24 | Sono-GCC needs no Rust toolchain: native code is generated in the application with Cranelift (owner, 2026-12-31; 2027-01-01) | v1.3.8 | Done: library, reference and differential tests; 720 of 720 frames identical to the interpreter on two charts |
| NF-25 | Faster compiled chart logic (Sono-GCC; shared emitter with the web setting) (owner, 2027-01-01) | v1.3.8 | Done: desktop measured; web speed not measured after the emitter change |
| JIT-01 | Web: optional compiled chart logic (WebAssembly JIT), off by default. Compiles in a second worker and applies to the preview when ready; the interpreter remains the default and fallback. Typical frames are faster on dense charts; first frame and some early frames are slower (found and measured 2026-12-31) | v1.3.8 | Added, experimental. Open: writes `+0.0` where the interpreter writes `-0.0` in some cases |
| FIX-02 | Chart acquisition: a new chart must not keep the previous chart's music, cover or song details | v1.3.0 | Verified from the command line against a local stand-in server, and by a unit test; the desktop window was not run |
| FIX-03 | Chart acquisition: accept level URLs on servers with a base path (such as `coconut.sonolus.com/next-sekai/levels/...`) | v1.3.0 | Verified: a level URL with a base path downloaded level data, music, cover and info.json (one `chart acquire` run against the public server on 2026-12-28 (binary built that day)) |
| FIX-04 | Chart acquisition: the chart's engine and background are not downloaded; fetch them, or report a possible mismatch | v1.3.0 | Verified for the engine: the same run reported that the engine is not downloaded and may differ (one `chart acquire` run against the public server on 2026-12-28 (binary built that day)). Background warning not observed |
| FIX-05 | Chart acquisition: warn when a chart has no full music and the preview clip is used | v1.3.0 | Verified from the command line against a local stand-in server (the warning appears only without a full track); the desktop status line was not seen |
| FIX-06 | Chart acquisition: keep downloads somewhere durable instead of the temporary folder | v1.3.0 | Verified by unit test that the desktop download folder is not temporary; a real desktop fetch was not run |
| FIX-07 | Chart acquisition: add cancel and progress | v1.3.0 | Verified in the library against a local stand-in server (cancel in under a second, progress lines). The command line prints no progress; Ctrl+C and the desktop Cancel button were not tried; no Cancel in the Svelte window |
| FIX-08 | Chart acquisition: start `curl` without a console window on Windows (use the system `curl` path) | v1.3.0 | Implemented; checked by reading the code only. The absence of a console window was not observed. `curl` is found on PATH |
| FIX-09 | Chart acquisition: add the command-line path the specification describes, or correct the specification | v1.3.0 | Verified: the command-line path works (one `chart acquire` run against the public server on 2026-12-28 (binary built that day)) |
| FIX-10 | Document chart acquisition in the README or user guide, and update the README's out-of-date maintenance line (disclosure and acknowledgements unchanged) | v1.3.0 | Done |
| NF-01 | Browser drag-and-drop file input | v1.5.0 | Planned |
| NF-02 | Optional loudness normalisation of exported audio, off by default | v1.7.0 | Planned |
| NF-04 | Optional PJSK stage background generated from the cover jacket (downloaded with the chart, or a manually chosen image); opt-in. See the specification | v1.7.0 (proposed) | Planned |
| NF-05 | One opt-in setting to disable the official Project SEKAI assets and use ProSeka Faithful ones instead. See the specification. When enabled, show the credit ProSeka Faithful requires (Nexint, Club_Q, Kyle); the default watermark does not cover it. The renderer itself requires no credit (owner, 2026-12-29) | v1.5.0 (proposed) | Planned |
| NF-07 | Offer "custom watermark only" in the graphical watermark menus (web, Egui, Svelte). The command line, profiles and headless API already support it. The default mode stays unchanged (owner, 2026-12-29: people can already turn the watermark off). Owner change, 2026-12-30: moved from v1.4.0 to v1.3.3 (release-table row updated) | v1.3.3 | Done: released in v1.3.3; the desktop controls were not checked on screen |
| NF-03 | Flash-risk report for renders | v1.8.0 | Planned |
| RM-01 | Remove the unused Intel/AMD D3D12 video encoder (checked 2026-12-28: only `pub mod` in `src/lib.rs` and its own tests refer to it. Note (2026-12-28): it never encoded a frame, so there are no benchmarks. D3D12 encoding itself is viable (Chrome uses it for Intel and NVIDIA, not AMD); if it is wanted later, try FFmpeg's D3D12 encoders first, and only after measuring where AMD or Intel exports spend time) | v1.3.0 | Done |
| RM-03 | Remove Chart Studio editing tools; keep reused parts | v1.4.0 | Approved |
| UI-01 | Svelte desktop interface to parity, then default. Bugs (SV-01 to SV-10) and feature gaps: [audit of 2026-12-29](SVELTE_DESKTOP_AUDIT.md) | v1.8.0 | Planned |

FIX-02 to FIX-09 come from reading the code on 2026-12-27 and have not been
reproduced. Reproduce each before fixing it.

## Rows moved out of v1.3.0: placement (owner, 2026-12-29)

The 105 rows marked M in [V1_3_0_CARRIED_WORK.md](V1_3_0_CARRIED_WORK.md). Rows stay
open; nothing is waived or removed.

| Group | Rows | Decision |
| --- | ---: | --- |
| Svelte desktop completion | 6 | v1.8.0 |
| Experimental VM modes and instructions | 40 | No work planned; the owner expects to drop this eventually. Removing modes or instructions still needs explicit approval |
| Browser usability overhaul | 15 | Deferred until the owner raises it; the current state is acceptable |
| Parity and settings adoption | 15 | Any release, as convenient |
| Optimisation | 23 | Ongoing, in whichever release suits |
| Replay (`FP-2-17`, `FP-6-11`, `CA-3-21`) | 3 | Replay stays experimental; the owner may test it, and problems are handled as bug reports |
| Presentation (`FP-2-16`, `CA-3-20`, `CA-3-35`) | 3 | The intro and AP ending are defects, fixed under FIX-18 in whichever release suits |

## Watchdogs: stale environments and phase stalls (owner, 2026-12-28, v1.3.0)

Goals: detect genuinely stalled or stale rendering environments, and phases that stop
progressing or exceed reasonable times; avoid false positives on long charts, exports and
slow hardware; do not interfere with normal rendering or cancellation.

| ID | Requirement and acceptance criterion | Status |
| --- | --- | --- |
| WD-01 | Phase watchdogs: track entry time, elapsed time, last progress and expected workload; monitor chart loading, initialization, Watch evaluation, rasterization, encoding, decoding, muxing and finalization independently; detect absolute timeouts and periods without meaningful progress. | Implemented for native export (a533fd0c); no-beat and pre-first-beat phases are observe-only; browser export watchdog added |
| WD-02 | Workload-adjusted thresholds from chart length, frame count, resolution, FPS, effects and hardware where available; separate CPU, GPU, WASM and hardware-accelerated characteristics; minimum and maximum bounds; conservative defaults without an estimate. No single global timeout. | Implemented for native export (01fddc2e, a533fd0c); CPU cost calibrated on one NVIDIA host; browser uses the same rules, uncalibrated |
| WD-03 | Environment watchdogs: stale renderer processes, workers, browser rendering contexts, GPU devices, decoder and encoder sessions and other execution environments; missing heartbeats, dead workers, lost GPU devices, unresponsive external processes; a stall is distinguished from a slow but progressing job. | Partial: native FFmpeg, direct NVENC fence waits and GPU device loss; browser worker heartbeats added; browser device loss still uses the CPU fallback without a watchdog record; physical device loss unverified. Remaining gaps moved to v1.3.x (owner, 2026-12-28) |
| WD-04 | Recovery: graceful cancellation and cleanup first; existing safe fallbacks (software decode or encode); retry only when known safe, with enforced limits; never report success after a watchdog failure; bounded cancellation and teardown. | Partial: native and browser graceful cancel then teardown; never reported as success or user cancel; no auto-retry. Remaining gaps moved to v1.3.x (owner, 2026-12-28) |
| WD-05 | Diagnostics: job, phase, elapsed time, last progress, expected duration, backend and recovery action; structured in the CLI JSON event protocol, kept separate from machine-readable stdout where applicable; watchdog failures distinguishable from user cancellation and ordinary errors. | Partial: CLI JSON events; warnings are emitted at the end, not live; GUI has no specific message. Remaining gaps moved to v1.3.x (owner, 2026-12-28) |
| WD-06 | Tests: simulated stalled workers, missing heartbeats, hung encoders and decoders, GPU device loss and stalled finalization; short and long charts for the thresholds; no false positives on slow but progressing jobs; cleanup, fallback, retry limits and cancellation safety. | Partial: unit tests and real NVIDIA smoke runs (direct, FFmpeg, Sono-GCC cold, CPU); browser tests are simulated only; no real-browser stall, hidden-tab or device-loss run |

Design constraint: watchdogs only observe until a failure threshold is reached, and add no
arbitrary interruption to healthy work.

## Carried forward from v1.2.0 (moved to v1.3.0 by the owner, 2026-12-27)

Unfinished VM and performance requirements from
[CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md) join this campaign at activation with
their priority and evidence. The stopping point is a verified, unpublished
release candidate ([GOAL.md](GOAL.md)). *Superseded 2026-12-28: v1.2.1 is published; this
stopping point no longer applies to it.*

Owner clarification 2026-12-27. No v1.2.1-specific implementation before
verified v1.2.0 publication; prepare and verify the candidate autonomously;
publishing needs separate approval.

| ID | Requirement | Status |
| --- | --- | --- |
| CF-01 | On verified v1.2.0 publication, reconcile and carry forward every unresolved in-scope implementation requirement, confirmed defect, incomplete verification item and open investigation, with evidence and priority. Publication does not pass a criterion or turn unfinished work into an accepted limitation. | Planned |
| CF-02 | Classify each item as exactly one of: permanent exclusion, explicitly accepted limitation, version-specific waiver, unavailable verification evidence, or unfinished implementation. | Planned |
| CF-03 | Continue VM verification, correctness, optimization and visual regression work in the established phase order. | Planned |
| CF-04 | Complete outstanding frontend parity, shared settings integration, presentation, replay and reliability work. | Planned |
| CF-05 | Accepted limitation: AP audio starts early at non-default ending length. Replacing the time stretcher still needs owner authorization. | Planned |
| CF-06 | v1.2.0 hardware and certification waivers do not extend to v1.2.1. | Planned |
| CF-07 | Integrate carried work with the 14 feature groups, the legacy subsystem audit and the external renderer API; fix foundational correctness and reliability before features that depend on them; run independent work concurrently. | Planned |

## VM open investigations (2026-12-28)

- `BeatToBPM` and `BeatToStartingBeat` before the first BPM change: resolved (2026-12-29). Compatibility research shows they return 0; production and the Testing VM do (FIX-26).
- `BeatToTime` and `BeatToStartingTime` before the first change, and the time-scale not-found defaults: not independently confirmed; same next step.
- Easing: interior values for In, Out and InOut (Sine to Circ) are now tested. OutIn, Back, Elastic, NaN, infinity and out-of-range inputs stay unconfirmed.

## Owner amendment 2026-12-27: designated v1.2.1

The campaign tracked here is the **v1.2.1 development campaign**. All fourteen feature
groups and acceptance criteria are unchanged.

- No implementation, prototyping or feature-specific benchmarking before v1.2.0
  is published and its assets verified. That verification activates this
  campaign automatically; released v1.2.0 is the baseline.
- Sonnet coordinates, reviews and integrates; Haiku workers implement; at most
  three concurrent workers (this replaces five). Existing correctness,
  optimization, testing, cleanup, process ownership, non-blocking verification,
  incremental commit, CI and continuation policies apply.
- Preparing a v1.2.1 release candidate is authorized. **Publishing v1.2.1 was
  authorized by the owner on 2026-12-27.** The earlier automatic authorization covered v1.2.0 only.
- Nothing is silently removed, deferred or weakened; exclusions and
  experimental safeguards stand.

## Owner decisions 2026-12-27 for v1.2.1 activation

- Approved sequence: (1) v1.2.0 baseline and per-requirement audit; (2) job
  configuration, resource identity, capability detection and media inspection,
  then 3.5, 3.4, 3.12; (3) 3.11, 3.14, 3.7; (4) 3.1, then 3.6 and 3.3;
  (5) 3.9, 3.2, 3.8, 3.10; (6) 3.13. Integration and acceptance run throughout.
- Approved shared infrastructure: one versioned job configuration with resource
  hashes, capability detection, media inspection, exact-time frame evaluation
  with a common frame output, separable audio mixing, one cache and temporary
  file register.
- Portable projects: hashes and references by default; asset inclusion only when
  the user explicitly selects it; no claim to determine or grant redistribution
  rights.
- FFmpeg profiles: safe validated arguments by default. Unrestricted arguments
  only as an explicitly enabled experimental capability that imported projects
  and profiles can never enable. Keep process isolation, argument validation,
  filesystem safeguards and clear warnings.
- HDR: no major pipeline rewrite solely for it. Investigate real capabilities,
  implement supported formats, never present SDR in an HDR container as HDR, and
  document what is unsupported.
- `src/video_export.rs`: exclusive single-worker ownership when changes would
  conflict; extract shared infrastructure into modules where justified.

## Activation gate

| Gate | Condition | State |
| --- | --- | --- |
| G1 | v1.2.0 reaches acceptance under the non-blocking verification policy (no further owner confirmation) | Not met |
| G2 | Current changes reviewed and integrated | Not met |
| G3 | Owner authorizes the v1.2.0 release | Met (2026-12-27: pre-authorized, conditional on acceptance) |
| G4 | Official release workflow completes successfully | Not met |
| G5 | Published release and official assets verified | Not met |

The existing `v1.2.0` tag alone satisfies none of these.

## To record at activation

Baseline commit, existing test results, known limitations, per-requirement audit
against existing functionality, and a dependency-aware implementation plan.

## Reading the tables

Each row's requirement text is its original acceptance criterion, quoted from
the specification (a leading phrase ending in a colon is the sentence that
introduced a list). Status values: Planned, In progress, Implemented — not
verified, Verified, Blocked, Owner excluded. Only the owner may change scope,
add exclusions or waive acceptance. "Planned" does not assert that the
repository lacks the capability; the audit has not happened.

Commits, verification evidence and limitations are empty for every row until
activation; add them per requirement as columns gain content.

## 1. Objective

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-1-01 | Complete the remaining substantive features required to establish Sono-Renderer as a mature, comprehensive, engine-agnostic rendering utility. | Planned | — | — | Activation gate |
| PV-1-02 | This campaign is intended to conclude major feature development. Following completion, Sono-Renderer should primarily enter maintenance mode, with continued upstream compatibility, bug fixes, reliability improvements and justified performance optimizations. | Planned | — | — | Activation gate |
| PV-1-03 | Do not manufacture additional requirements, introduce speculative infrastructure or expand the project into an engine development platform, chart editor or nonlinear video editor. | Planned | — | — | Activation gate |

## 2. Prerequisites

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-2-01 | Before beginning implementation: Verify that v1.2.0 has been successfully released and its official release assets are published. | Planned | — | — | Activation gate |
| PV-2-02 | Before beginning implementation: Read AGENTS.md and all relevant architecture, compatibility, testing and implementation documentation. | Planned | — | — | Activation gate |
| PV-2-03 | Before beginning implementation: Inspect the current repository, existing implementation, recent commits, release history and outstanding defects. | Planned | — | — | Activation gate |
| PV-2-04 | Before beginning implementation: Preserve all completed v1.2.0 work and acceptance evidence. | Planned | — | — | Activation gate |
| PV-2-05 | Before beginning implementation: Audit every requirement below against existing functionality. | Planned | — | — | Activation gate |
| PV-2-06 | Before beginning implementation: Do not reimplement functionality that already satisfies its requirements. | Planned | — | — | Activation gate |
| PV-2-07 | Before beginning implementation: Identify partially implemented functionality and complete only the missing portions. | Planned | — | — | Activation gate |
| PV-2-08 | Before beginning implementation: Establish a dedicated post-v1.2.0 campaign tracker containing every requirement in this specification. | Planned | — | — | Activation gate |
| PV-2-09 | Before beginning implementation: Record the baseline commit, existing test results and known limitations. | Planned | — | — | Activation gate |
| PV-2-10 | Before beginning implementation: Do not modify historical releases or tags. | Planned | — | — | Activation gate |
| PV-2-11 | If v1.2.0 has not been successfully published, do not begin this campaign. | Planned | — | — | Activation gate |

## 3.1. Batch rendering

Workstream A. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.1-01 | Implement or complete a persistent batch rendering workflow. | Planned | — | — | Activation gate |
| PV-3.1-02 | Multiple queued rendering jobs. | Planned | — | — | Activation gate |
| PV-3.1-03 | Independent chart, engine, resource and rendering configurations per job. | Planned | — | — | Activation gate |
| PV-3.1-04 | Queue persistence across application restarts. | Planned | — | — | Activation gate |
| PV-3.1-05 | Job ordering and prioritization. | Planned | — | — | Activation gate |
| PV-3.1-06 | Pause, resume and cancellation controls where technically supported. | Planned | — | — | Activation gate |
| PV-3.1-07 | Retry failed jobs without restarting successful jobs. | Planned | — | — | Activation gate |
| PV-3.1-08 | Scheduled and unattended rendering. | Planned | — | — | Activation gate |
| PV-3.1-09 | Completion and failure notifications. | Planned | — | — | Activation gate |
| PV-3.1-10 | Accurate per-job and overall progress. | Planned | — | — | Activation gate |
| PV-3.1-11 | Stage-specific progress reporting. | Planned | — | — | Activation gate |
| PV-3.1-12 | Estimated completion times and rendering throughput. | Planned | — | — | Activation gate |
| PV-3.1-13 | Clear failure reporting and recovery options. | Planned | — | — | Activation gate |
| PV-3.1-14 | Appropriate resource and concurrency limits. | Planned | — | — | Activation gate |
| PV-3.1-15 | Reuse the existing job management infrastructure wherever possible. Do not introduce distributed rendering or remote worker infrastructure. | Planned | — | — | Activation gate |

## 3.2. Compositing-ready export

Workstream C. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.2-01 | Provide outputs suitable for external professional video editing and compositing applications. | Planned | — | — | Activation gate |
| PV-3.2-02 | Transparent background rendering. | Planned | — | — | Activation gate |
| PV-3.2-03 | Correct alpha-channel preservation. | Planned | — | — | Activation gate |
| PV-3.2-04 | Alpha-capable video formats and codecs. | Planned | — | — | Activation gate |
| PV-3.2-05 | Numbered image sequence export. | Planned | — | — | Activation gate |
| PV-3.2-06 | PNG, TIFF, EXR and other justified image formats where supported. | Planned | — | — | Activation gate |
| PV-3.2-07 | Separate gameplay, background, HUD and other render layers where technically feasible. | Planned | — | — | Activation gate |
| PV-3.2-08 | Correct preservation of blending, ordering and compositing semantics. | Planned | — | — | Activation gate |
| PV-3.2-09 | Separate audio stems. | Planned | — | — | Activation gate |
| PV-3.2-10 | Consistent frame numbering, timing and synchronization across exported layers. | Planned | — | — | Activation gate |
| PV-3.2-11 | Explicit straight-alpha and premultiplied-alpha handling where relevant. | Planned | — | — | Activation gate |
| PV-3.2-12 | Do not claim that separately exported layers reproduce the original composition when engine-specific blending or draw ordering makes this impossible. | Planned | — | — | Activation gate |
| PV-3.2-13 | Do not implement an internal compositing editor or NLE. | Planned | — | — | Activation gate |

## 3.3. Portable projects

Workstream A. Dependencies (provisional): Resource identity and cache (3.11).

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.3-01 | Implement self-contained, transferable and reproducible rendering projects. | Planned | — | — | Activation gate |
| PV-3.3-02 | Preserve chart and engine information. | Planned | — | — | Activation gate |
| PV-3.3-03 | Preserve required resource identities and hashes. | Planned | — | — | Activation gate |
| PV-3.3-04 | Preserve rendering, audio, presentation and export configurations. | Planned | — | — | Activation gate |
| PV-3.3-05 | Include required resources where redistribution is permitted. | Planned | — | — | Activation gate |
| PV-3.3-06 | Support offline rendering when all required resources are available. | Planned | — | — | Activation gate |
| PV-3.3-07 | Support importing and exporting portable projects. | Planned | — | — | Activation gate |
| PV-3.3-08 | Validate project integrity. | Planned | — | — | Activation gate |
| PV-3.3-09 | Detect missing, corrupted or incompatible resources. | Planned | — | — | Activation gate |
| PV-3.3-10 | Preserve engine and renderer version information. | Planned | — | — | Activation gate |
| PV-3.3-11 | Support project format versioning and migration. | Planned | — | — | Activation gate |
| PV-3.3-12 | Reopen previous render history entries with their original configurations and resource identities. | Planned | — | — | Activation gate |
| PV-3.3-13 | Support reproducibility across machines and supported platforms where technically possible. | Planned | — | — | Activation gate |
| PV-3.3-14 | Clearly distinguish configuration reproducibility from guaranteed pixel-identical output. | Planned | — | — | Activation gate |
| PV-3.3-15 | Do not silently redistribute restricted assets, substitute incompatible engines or claim exact reproducibility when required historical resources are unavailable. | Planned | — | — | Activation gate |
| PV-3.3-16 | Reuse existing manifest, resource acquisition and hashing infrastructure. | Planned | — | — | Activation gate |

## 3.4. Render preflight

Workstream A. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.4-01 | Implement comprehensive validation before expensive rendering operations begin. | Planned | — | — | Activation gate |
| PV-3.4-02 | Missing chart, engine and resource detection. | Planned | — | — | Activation gate |
| PV-3.4-03 | Engine compatibility validation. | Planned | — | — | Activation gate |
| PV-3.4-04 | Rendering configuration validation. | Planned | — | — | Activation gate |
| PV-3.4-05 | Hardware capability detection. | Planned | — | — | Activation gate |
| PV-3.4-06 | Encoder and decoder availability detection. | Planned | — | — | Activation gate |
| PV-3.4-07 | Supported codec, container and pixel-format validation. | Planned | — | — | Activation gate |
| PV-3.4-08 | GPU and rendering backend compatibility checks. | Planned | — | — | Activation gate |
| PV-3.4-09 | Estimated output file size. | Planned | — | — | Activation gate |
| PV-3.4-10 | Estimated temporary storage requirements. | Planned | — | — | Activation gate |
| PV-3.4-11 | Available disk space validation. | Planned | — | — | Activation gate |
| PV-3.4-12 | Output directory and permission checks. | Planned | — | — | Activation gate |
| PV-3.4-13 | Detection of incompatible export settings. | Planned | — | — | Activation gate |
| PV-3.4-14 | Actionable errors and warnings. | Planned | — | — | Activation gate |
| PV-3.4-15 | Clear distinction between blocking errors and non-blocking warnings. | Planned | — | — | Activation gate |
| PV-3.4-16 | Preflight should prevent avoidable failures without unnecessarily preventing valid advanced configurations. | Planned | — | — | Activation gate |

## 3.5. Render presets

Workstream A. Dependencies (provisional): to be determined by the audit. Overlapping work to reuse: v1.2.0 shared settings schema (in progress).

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.5-01 | Implement reusable rendering configurations. | Planned | — | — | Activation gate |
| PV-3.5-02 | Save, edit, duplicate and delete presets. | Planned | — | — | Activation gate |
| PV-3.5-03 | Import and export presets. | Planned | — | — | Activation gate |
| PV-3.5-04 | Compare configurations and identify differences. | Planned | — | — | Activation gate |
| PV-3.5-05 | Version and validate preset schemas. | Planned | — | — | Activation gate |
| PV-3.5-06 | Preserve compatibility with existing configurations. | Planned | — | — | Activation gate |
| PV-3.5-07 | Support configurable automatic output naming. | Planned | — | — | Activation gate |
| PV-3.5-08 | Support naming variables such as chart title, difficulty, engine version, playback speed, resolution, frame rate and export format. | Planned | — | — | Activation gate |
| PV-3.5-09 | Sanitize filenames and handle naming collisions. | Planned | — | — | Activation gate |
| PV-3.5-10 | Provide useful default presets without restricting custom configurations. | Planned | — | — | Activation gate |
| PV-3.5-11 | Avoid duplicating existing profile or settings systems. Consolidate shared functionality where appropriate. | Planned | — | — | Activation gate |

## 3.6. Resumable exports and crash recovery

Workstream B. Dependencies (provisional): Runtime checkpoints; export verification (3.12). Overlapping work to reuse: v1.2.0 browser checkpoint seeking (in progress, unverified).

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.6-01 | Implement reliable recovery from interrupted rendering operations. | Planned | — | — | Activation gate |
| PV-3.6-02 | Persistent runtime checkpoints. | Planned | — | — | Activation gate |
| PV-3.6-03 | Segmented encoding where necessary. | Planned | — | — | Activation gate |
| PV-3.6-04 | Recovery after application termination, system restart or rendering failure. | Planned | — | — | Activation gate |
| PV-3.6-05 | Validation of checkpoint and segment integrity. | Planned | — | — | Activation gate |
| PV-3.6-06 | Preservation of engine state, simulation timing, audio timing and resource identity. | Planned | — | — | Activation gate |
| PV-3.6-07 | Correct handling of variable-speed rendering. | Planned | — | — | Activation gate |
| PV-3.6-08 | Correct handling of presentation sequences. | Planned | — | — | Activation gate |
| PV-3.6-09 | Correct handling of MV synchronization. | Planned | — | — | Activation gate |
| PV-3.6-10 | Correct handling of replay rendering. | Planned | — | — | Activation gate |
| PV-3.6-11 | Safe assembly of completed encoding segments. | Planned | — | — | Activation gate |
| PV-3.6-12 | Detection of incompatible configuration changes. | Planned | — | — | Activation gate |
| PV-3.6-13 | Restoration of unsaved application and project configurations where feasible. | Planned | — | — | Activation gate |
| PV-3.6-14 | Safe mode for recovery from invalid GPU or experimental settings. | Planned | — | — | Activation gate |
| PV-3.6-15 | Cleanup of abandoned temporary files without deleting recoverable jobs. | Planned | — | — | Activation gate |
| PV-3.6-16 | Recovered output must not contain duplicated frames, missing frames, audio discontinuities or invalid presentation timing. | Planned | — | — | Activation gate |
| PV-3.6-17 | If a codec or export configuration cannot support reliable recovery, clearly communicate that limitation instead of presenting unsupported functionality as complete. | Planned | — | — | Activation gate |
| PV-3.6-18 | Reuse existing runtime checkpoint infrastructure. | Planned | — | — | Activation gate |

## 3.7. Arbitrary frame and thumbnail export

Workstream C. Dependencies (provisional): Runtime checkpoints and seeking. Overlapping work to reuse: v1.2.0 browser checkpoint seeking (in progress, unverified).

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.7-01 | Implement direct export of any specific rendered frame. | Planned | — | — | Activation gate |
| PV-3.7-02 | Select a frame by frame index or timestamp. | Planned | — | — | Activation gate |
| PV-3.7-03 | Clearly distinguish chart time from output time where playback speed or presentation sequences affect timing. | Planned | — | — | Activation gate |
| PV-3.7-04 | Export at a user-selected resolution. | Planned | — | — | Activation gate |
| PV-3.7-05 | Correctly reconstruct engine state at the requested timestamp. | Planned | — | — | Activation gate |
| PV-3.7-06 | Preserve gameplay, HUD, particles, background, MV, presentation and watermark behavior. | Planned | — | — | Activation gate |
| PV-3.7-07 | Support transparent image output where applicable. | Planned | — | — | Activation gate |
| PV-3.7-08 | Support justified image formats. | Planned | — | — | Activation gate |
| PV-3.7-09 | Avoid encoding the entire video merely to obtain one frame. | Planned | — | — | Activation gate |
| PV-3.7-10 | Reuse existing seeking and checkpoint infrastructure. | Planned | — | — | Activation gate |
| PV-3.7-11 | Verify that exported frames match the corresponding full-render frames within applicable correctness requirements. | Planned | — | — | Activation gate |
| PV-3.7-12 | This is a rendering feature, not a thumbnail design editor. | Planned | — | — | Activation gate |

## 3.8. Expanded rendering and export options

Workstream C. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.8-01 | Expand output flexibility without sacrificing rendering correctness. | Planned | — | — | Activation gate |
| PV-3.8-02 | Additional justified video codecs. | Planned | — | — | Activation gate |
| PV-3.8-03 | Additional justified containers. | Planned | — | — | Activation gate |
| PV-3.8-04 | Additional pixel formats. | Planned | — | — | Activation gate |
| PV-3.8-05 | Higher bit-depth output where supported. | Planned | — | — | Activation gate |
| PV-3.8-06 | Lossless and visually lossless export options. | Planned | — | — | Activation gate |
| PV-3.8-07 | HDR output where the rendering and encoding pipeline genuinely supports it. | Planned | — | — | Activation gate |
| PV-3.8-08 | Explicit color space, transfer function, matrix and color-range handling. | Planned | — | — | Activation gate |
| PV-3.8-09 | Correct alpha handling. | Planned | — | — | Activation gate |
| PV-3.8-10 | Spatial supersampling. | Planned | — | — | Activation gate |
| PV-3.8-11 | Configurable downsampling. | Planned | — | — | Activation gate |
| PV-3.8-12 | Engine-aware temporal supersampling and anti-aliasing. | Planned | — | — | Activation gate |
| PV-3.8-13 | Engine-aware motion blur using actual subframe evaluation where feasible. | Planned | — | — | Activation gate |
| PV-3.8-14 | Appropriate hardware acceleration and software fallback. | Planned | — | — | Activation gate |
| PV-3.8-15 | Clear capability detection and unsupported-configuration reporting. | Planned | — | — | Activation gate |
| PV-3.8-16 | Do not label ordinary SDR content as HDR merely by changing metadata or encoding it at a higher bit depth. | Planned | — | — | Activation gate |
| PV-3.8-17 | Temporal sampling must not introduce additional unintended simulation side effects, duplicated audio events, altered scoring or nondeterministic engine behavior. | Planned | — | — | Activation gate |
| PV-3.8-18 | Maintain strict rendering behavior when these optional enhancements are disabled. | Planned | — | — | Activation gate |
| PV-3.8-19 | Do not implement native 3D rendering, programmable shaders or a custom graphics engine. | Planned | — | — | Activation gate |

## 3.9. Audio-only export

Workstream C. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.9-01 | Implement audio rendering independently of video encoding. | Planned | — | — | Activation gate |
| PV-3.9-02 | Export fully mixed audio. | Planned | — | — | Activation gate |
| PV-3.9-03 | Export isolated BGM. | Planned | — | — | Activation gate |
| PV-3.9-04 | Export engine-generated sound effects. | Planned | — | — | Activation gate |
| PV-3.9-05 | Export separate audio stems. | Planned | — | — | Activation gate |
| PV-3.9-06 | Support separate audio tracks or multichannel configurations where appropriate. | Planned | — | — | Activation gate |
| PV-3.9-07 | Support justified audio codecs and containers. | Planned | — | — | Activation gate |
| PV-3.9-08 | Preserve playback speed and pitch configuration. | Planned | — | — | Activation gate |
| PV-3.9-09 | Preserve presentation audio and timing. | Planned | — | — | Activation gate |
| PV-3.9-10 | Preserve engine-generated audio events. | Planned | — | — | Activation gate |
| PV-3.9-11 | Maintain rational sample timing and synchronization. | Planned | — | — | Activation gate |
| PV-3.9-12 | Avoid unnecessary GPU rendering and video encoding. | Planned | — | — | Activation gate |
| PV-3.9-13 | Verify output against the corresponding audiovisual render. | Planned | — | — | Activation gate |
| PV-3.9-14 | Do not assume that every engine exposes independently separable audio categories. | Planned | — | — | Activation gate |

## 3.10. Custom FFmpeg profiles

Workstream C. Dependencies (provisional): Render presets (3.5).

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.10-01 | Implement advanced user-defined encoding profiles. | Planned | — | — | Activation gate |
| PV-3.10-02 | Configurable FFmpeg encoding arguments. | Planned | — | — | Activation gate |
| PV-3.10-03 | Reusable custom profiles. | Planned | — | — | Activation gate |
| PV-3.10-04 | Import and export support. | Planned | — | — | Activation gate |
| PV-3.10-05 | Encoder and container compatibility validation. | Planned | — | — | Activation gate |
| PV-3.10-06 | Clear reporting of invalid or unsupported arguments. | Planned | — | — | Activation gate |
| PV-3.10-07 | Safe default configurations. | Planned | — | — | Activation gate |
| PV-3.10-08 | Preview of effective encoding configuration. | Planned | — | — | Activation gate |
| PV-3.10-09 | Compatibility with existing export presets and batch rendering. | Planned | — | — | Activation gate |
| PV-3.10-10 | Preserve cancellation, progress reporting and error handling. | Planned | — | — | Activation gate |
| PV-3.10-11 | Clearly identify configurations incompatible with direct hardware encoding or resumable exports. | Planned | — | — | Activation gate |
| PV-3.10-12 | Prevent shell injection and unintended command execution. | Planned | — | — | Activation gate |
| PV-3.10-13 | Treat this as an advanced feature. Do not make ordinary rendering workflows dependent on manual FFmpeg configuration. | Planned | — | — | Activation gate |

## 3.11. Resource cache management

Workstream A. Dependencies (provisional): to be determined by the audit.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.11-01 | Implement comprehensive resource cache controls. | Planned | — | — | Activation gate |
| PV-3.11-02 | Inspect cached resources. | Planned | — | — | Activation gate |
| PV-3.11-03 | Report cache size and storage usage. | Planned | — | — | Activation gate |
| PV-3.11-04 | Identify resource types and identities. | Planned | — | — | Activation gate |
| PV-3.11-05 | Validate cached resource integrity. | Planned | — | — | Activation gate |
| PV-3.11-06 | Detect missing and corrupted resources. | Planned | — | — | Activation gate |
| PV-3.11-07 | Selectively redownload damaged resources. | Planned | — | — | Activation gate |
| PV-3.11-08 | Clean unused resources. | Planned | — | — | Activation gate |
| PV-3.11-09 | Relocate the cache directory. | Planned | — | — | Activation gate |
| PV-3.11-10 | Safely migrate existing cache contents. | Planned | — | — | Activation gate |
| PV-3.11-11 | Support portable application storage where appropriate. | Planned | — | — | Activation gate |
| PV-3.11-12 | Manage abandoned temporary rendering files. | Planned | — | — | Activation gate |
| PV-3.11-13 | Prevent deletion of resources required by active or recoverable jobs. | Planned | — | — | Activation gate |
| PV-3.11-14 | Clearly distinguish cached resources from irreplaceable project data. | Planned | — | — | Activation gate |
| PV-3.11-15 | Reuse existing resource acquisition, hashing and manifest systems. | Planned | — | — | Activation gate |
| PV-3.11-16 | Do not introduce unnecessary databases or remote cache infrastructure. | Planned | — | — | Activation gate |

## 3.12. Export verification

Workstream B. Dependencies (provisional): none identified.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.12-01 | Implement automatic and user-requested verification of completed exports. | Planned | — | — | Activation gate |
| PV-3.12-02 | Verify output readability and container integrity. | Planned | — | — | Activation gate |
| PV-3.12-03 | Verify expected video frame count. | Planned | — | — | Activation gate |
| PV-3.12-04 | Verify output duration. | Planned | — | — | Activation gate |
| PV-3.12-05 | Verify frame timestamps and ordering. | Planned | — | — | Activation gate |
| PV-3.12-06 | Verify audio duration and synchronization. | Planned | — | — | Activation gate |
| PV-3.12-07 | Verify expected codec, resolution, frame rate and pixel format. | Planned | — | — | Activation gate |
| PV-3.12-08 | Verify alpha-channel and color metadata where applicable. | Planned | — | — | Activation gate |
| PV-3.12-09 | Detect incomplete or corrupted outputs. | Planned | — | — | Activation gate |
| PV-3.12-10 | Detect missing or duplicated frames where technically possible. | Planned | — | — | Activation gate |
| PV-3.12-11 | Validate assembled resumable exports. | Planned | — | — | Activation gate |
| PV-3.12-12 | Integrate verification results with batch rendering and render history. | Planned | — | — | Activation gate |
| PV-3.12-13 | Clearly report verification failures and limitations. | Planned | — | — | Activation gate |
| PV-3.12-14 | Distinguish structural media verification from full visual correctness verification. | Planned | — | — | Activation gate |
| PV-3.12-15 | A successful encoder exit code alone is not sufficient evidence of a valid export. | Planned | — | — | Activation gate |

## 3.13. Benchmark and render comparison mode

Workstream D. Dependencies (provisional): to be determined by the audit. Overlapping work to reuse: v1.2.0 performance campaign; `PERFORMANCE_LEDGER.md`.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.13-01 | Implement reproducible performance and rendering comparison tools. | Planned | — | — | Activation gate |
| PV-3.13-02 | Standardized benchmark configurations. | Planned | — | — | Activation gate |
| PV-3.13-03 | Exportable benchmark reports. | Planned | — | — | Activation gate |
| PV-3.13-04 | Separate simulation, rendering, decoding, encoding and total execution measurements. | Planned | — | — | Activation gate |
| PV-3.13-05 | Relevant CPU, GPU and memory utilization measurements where available. | Planned | — | — | Activation gate |
| PV-3.13-06 | Bottleneck identification based on measured evidence. | Planned | — | — | Activation gate |
| PV-3.13-07 | Comparison between rendering backends and configurations. | Planned | — | — | Activation gate |
| PV-3.13-08 | Frame-level visual comparison. | Planned | — | — | Activation gate |
| PV-3.13-09 | Pixel difference visualization and numerical error measurements. | Planned | — | — | Activation gate |
| PV-3.13-10 | Clearly recorded hardware, software, engine and resource versions. | Planned | — | — | Activation gate |
| PV-3.13-11 | Distinguish cold-cache and warm-cache measurements. | Planned | — | — | Activation gate |
| PV-3.13-12 | Distinguish startup overhead from steady-state throughput. | Planned | — | — | Activation gate |
| PV-3.13-13 | Reuse existing benchmark and differential testing infrastructure. | Planned | — | — | Activation gate |
| PV-3.13-14 | Do not manufacture performance improvements through reduced correctness, incompatible configurations or misleading measurement methodology. | Planned | — | — | Activation gate |
| PV-3.13-15 | Do not enable experimental execution backends by default merely because they exist. | Planned | — | — | Activation gate |

## 3.14. Diagnostic bundles

Workstream D. Dependencies (provisional): Verification (3.12) and benchmark (3.13) results, where available.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-3.14-01 | Implement exportable diagnostic information for troubleshooting. | Planned | — | — | Activation gate |
| PV-3.14-02 | Relevant application logs. | Planned | — | — | Activation gate |
| PV-3.14-03 | Renderer and engine version information. | Planned | — | — | Activation gate |
| PV-3.14-04 | Operating system and hardware information. | Planned | — | — | Activation gate |
| PV-3.14-05 | Rendering backend and encoder information. | Planned | — | — | Activation gate |
| PV-3.14-06 | Relevant configuration information. | Planned | — | — | Activation gate |
| PV-3.14-07 | Error and failure details. | Planned | — | — | Activation gate |
| PV-3.14-08 | Resource integrity information. | Planned | — | — | Activation gate |
| PV-3.14-09 | Relevant benchmark and verification results where available. | Planned | — | — | Activation gate |
| PV-3.14-10 | Crash diagnostics where available. | Planned | — | — | Activation gate |
| PV-3.14-11 | User-visible review of diagnostic contents. | Planned | — | — | Activation gate |
| PV-3.14-12 | Sanitization of credentials, authentication tokens, private URLs and sensitive filesystem information. | Planned | — | — | Activation gate |
| PV-3.14-13 | Explicit user-controlled export. | Planned | — | — | Activation gate |
| PV-3.14-14 | Do not automatically upload diagnostic bundles or introduce mandatory telemetry. | Planned | — | — | Activation gate |

## Legacy subsystem audit and consolidation

Added by the owner 2026-12-27. Runs before overlapping feature work.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-LA-01 | Audit: Admin Console and its HTTP REST API; Chart Studio; Presentation Studio and composition; subtitle editing and transcription; Compatibility Analyzer; desktop and Discord notifications; workspace layouts, shortcuts and commands; Program Preview; other dormant, disconnected, duplicated or obsolete functionality found. | Planned | — | — | Activation gate |
| PV-LA-02 | Classify each as implemented, partial, hidden, disabled, disconnected, stubbed, obsolete or unused, verifying callers, feature gates, CLI commands, GUI access, tests and runtime integration. Hidden from the default GUI alone is not unused. | Planned | — | — | Activation gate |
| PV-LA-03 | Retain and improve the Admin Console and reusable HTTP server infrastructure. | Planned | — | — | Activation gate |
| PV-LA-04 | External renderer backend API capabilities, with administrative permissions separated from ordinary rendering permissions. | Planned | — | — | Activation gate |
| PV-LA-05 | Retain: compatibility analysis and engine validation; render diagnostics, history, queue and notifications; preview and playback infrastructure; chart validation, metadata and timing analysis. | Planned | — | — | Activation gate |
| PV-LA-06 | Retain composition, effects, transitions, keyframes, subtitle rendering and workspace, configuration and shortcut infrastructure where useful to v1.2.1. | Planned | — | — | Activation gate |
| PV-LA-07 | Audit existing implementations before writing replacements; no parallel implementations of equivalent functionality. | Planned | — | — | Activation gate |
| PV-LA-08 | Extract reusable infrastructure from low-priority editor subsystems; do not reactivate the full legacy editors. | Planned | — | — | Activation gate |
| PV-LA-09 | Remove, with evidence, dead code, obsolete dependencies, disconnected UI, redundant configuration fields, stale commands, unused assets and superseded tests or documentation. | Planned | — | — | Activation gate |
| PV-LA-10 | Preserve public API and CLI compatibility where reasonably possible, and project and configuration readability with migration guidance. | Planned | — | — | Activation gate |
| PV-LA-11 | Preserve Git history references, releases, licensing notices, archival documentation, TestingSuite, unique verification evidence, owner files, experimental VM backends and anything any current or planned criterion needs. | Planned | — | — | Activation gate |
| PV-LA-12 | Regression tests for affected functionality; no speculative rewrites or unnecessary abstraction. | Planned | — | — | Activation gate |
| PV-LA-13 | Owner approval before destructive removal of substantial working subsystems or intentional breaking changes. | Planned | — | — | Activation gate |
| PV-LA-14 | docs/LEGACY_SUBSYSTEM_AUDIT.md: inventory and status; sources and dependencies; functionality and evidence; v1.2.1 relevance; disposition (retain, consolidate, extract, deprecate, archive, remove); compatibility risks; cleanup and regression evidence; before/after source size, dependency count and build impact where measurable. | Planned | — | — | Activation gate |

## External renderer backend API (expands PV-LA-04)

Patch releases (v1.2.2 and later) are allowed without limit, but only for fixes the owner asks for after their own regression testing of v1.2.0 and v1.2.1; none starts without a new owner instruction. Added by the owner 2026-12-27. Not before the activation gate; publishing v1.2.1 was authorized by the owner on 2026-12-27.

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-API-01 | Documented, versioned external interfaces. | Planned | — | — | Activation gate |
| PV-API-02 | Chart, engine and resource loading. | Planned | — | — | Activation gate |
| PV-API-03 | Session creation, configuration, lifecycle and disposal. | Planned | — | — | Activation gate |
| PV-API-04 | Single-frame rendering. | Planned | — | — | Activation gate |
| PV-API-05 | Preview playback, pause, seek and synchronized audio output. | Planned | — | — | Activation gate |
| PV-API-06 | Export submission, progress, cancellation, results and structured errors. | Planned | — | — | Activation gate |
| PV-API-07 | Capability discovery and hardware acceleration selection. | Planned | — | — | Activation gate |
| PV-API-08 | Configuration and all four watermark modes. | Planned | — | — | Activation gate |
| PV-API-09 | Reusable native Rust and browser WASM packaging. | Planned | — | — | Activation gate |
| PV-API-10 | HTTP integration where appropriate, reusing Admin Console infrastructure without exposing privileged administrative operations to ordinary rendering clients. | Planned | — | — | Activation gate |
| PV-API-11 | Independent example consumers demonstrating preview and export without the official frontend. | Planned | — | — | Activation gate |
| PV-API-12 | API compatibility, resource ownership, concurrency, security and lifecycle regression tests. | Planned | — | — | Activation gate |
| PV-API-13 | Preserve the existing headless CLI contract; reuse AppService, runtime interfaces and administration infrastructure instead of duplicate rendering implementations. | Planned | — | — | Activation gate |

## 4. Permanently deferred and excluded features

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-4-01 | The following are explicitly outside the scope of this campaign. | Owner excluded | — | — | — |
| PV-4-02 | They are not backlog items, future milestones, hidden stretch goals or requirements to implement when other work is complete. | Owner excluded | — | — | — |
| PV-4-03 | Native 3D rendering. | Owner excluded | — | — | — |
| PV-4-04 | Programmable custom shaders. | Owner excluded | — | — | — |
| PV-4-05 | NSE forks. | Owner excluded | — | — | — |
| PV-4-06 | Other engine forks. | Owner excluded | — | — | — |
| PV-4-07 | Sonolus.py forks. | Owner excluded | — | — | — |
| PV-4-08 | Custom engine formats. | Owner excluded | — | — | — |
| PV-4-09 | Custom engine compilers. | Owner excluded | — | — | — |
| PV-4-10 | Multi-target engine compilation infrastructure. | Owner excluded | — | — | — |
| PV-4-11 | Standalone Sono SDK development. | Owner excluded | — | — | — |
| PV-4-12 | Multi-segment playback speed control. | Owner excluded | — | — | — |
| PV-4-13 | Integrated nonlinear video editing. | Owner excluded | — | — | — |
| PV-4-14 | Integrated chart editing. | Owner excluded | — | — | — |
| PV-4-15 | Replay analysis and coaching. | Owner excluded | — | — | — |
| PV-4-16 | Remote rendering workers. | Owner excluded | — | — | — |
| PV-4-17 | Distributed rendering. | Owner excluded | — | — | — |
| PV-4-18 | Native Android APK development. | Owner excluded | — | — | — |
| PV-4-19 | Supernova Editor integration. | Owner excluded | — | — | — |
| PV-4-20 | Modified Sonolus clients. | Owner excluded | — | — | — |
| PV-4-21 | Do not implement these features directly or indirectly under alternative names. | Owner excluded | — | — | — |
| PV-4-22 | Do not assign workers to investigate their implementation unless the project owner explicitly reverses the exclusion. | Owner excluded | — | — | — |
| PV-4-23 | Preserve existing replay rendering, replay touch visualization, variable-speed rendering and supported experimental functionality. Excluding new features does not authorize removing existing functionality. | Owner excluded | — | — | — |

## 5. Experimental VM policy

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-5-01 | Retain the existing 91 experimental Sono-VM instructions and existing experimental runtime functionality. | Planned | — | — | Activation gate |
| PV-5-02 | Strict Sonolus compatibility remains the default. | Planned | — | — | Activation gate |
| PV-5-03 | Experimental functionality remains isolated from strict execution. | Planned | — | — | Activation gate |
| PV-5-04 | Existing experimental instructions do not constitute a permanent compatibility guarantee. | Planned | — | — | Activation gate |
| PV-5-05 | Preserve existing FP64 and Full Experimental functionality. | Planned | — | — | Activation gate |
| PV-5-06 | Preserve existing Additive functionality unless the owner explicitly approves a redesign. | Planned | — | — | Activation gate |
| PV-5-07 | Do not speculatively redesign runtime modes. | Planned | — | — | Activation gate |
| PV-5-08 | Do not introduce additional VM instructions merely to expand the instruction registry. | Planned | — | — | Activation gate |
| PV-5-09 | Do not develop a custom engine ecosystem around experimental instructions. | Planned | — | — | Activation gate |
| PV-5-10 | Preserve official Sonolus semantics and instruction precedence. | Planned | — | — | Activation gate |
| PV-5-11 | Additional instructions may only be considered when supported by a concrete engine use case, measurable performance benefit or relevant upstream specification change. | Planned | — | — | Activation gate |
| PV-5-12 | Do not add new instructions during this campaign without explicit owner authorization. | Planned | — | — | Activation gate |
| PV-5-13 | Sono-GCC and WASM JIT must remain experimental and disabled by default unless independently demonstrated correctness and performance improvements justify a separately authorized policy change. | Planned | — | — | Activation gate |

## 6. Architecture and implementation requirements

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-6-01 | Preserve the existing architecture and established repository invariants. | Planned | — | — | Activation gate |
| PV-6-02 | Maintain engine-agnostic rendering. | Planned | — | — | Activation gate |
| PV-6-03 | Maintain strict Sonolus compatibility. | Planned | — | — | Activation gate |
| PV-6-04 | Preserve deterministic execution. | Planned | — | — | Activation gate |
| PV-6-05 | Preserve existing floating-point correctness requirements. | Planned | — | — | Activation gate |
| PV-6-06 | Preserve the established libm version and numerical behavior. | Planned | — | — | Activation gate |
| PV-6-07 | Do not introduce unsafe fast-math optimizations. | Planned | — | — | Activation gate |
| PV-6-08 | Preserve exact rendering order and blending semantics. | Planned | — | — | Activation gate |
| PV-6-09 | Preserve CPU, WGPU and browser rendering parity where applicable. | Planned | — | — | Activation gate |
| PV-6-10 | Preserve existing native and browser resource resolution behavior. | Planned | — | — | Activation gate |
| PV-6-11 | Preserve existing presentation, watermark, MV, replay and audio behavior. | Planned | — | — | Activation gate |
| PV-6-12 | Maintain the standalone Node-only web build. | Planned | — | — | Activation gate |
| PV-6-13 | Preserve existing headless rendering interfaces and protocol compatibility. | Planned | — | — | Activation gate |
| PV-6-14 | Reuse shared application services and frontend contracts. | Planned | — | — | Activation gate |
| PV-6-15 | Maintain existing licensing and third-party notices. | Planned | — | — | Activation gate |
| PV-6-16 | Avoid unnecessary dependencies. | Planned | — | — | Activation gate |
| PV-6-17 | Avoid unnecessary architectural rewrites. | Planned | — | — | Activation gate |
| PV-6-18 | Avoid duplicate implementations of shared functionality. | Planned | — | — | Activation gate |
| PV-6-19 | Implement appropriate functionality across the supported CLI, native desktop GUI, experimental Svelte desktop GUI and browser interfaces. | Planned | — | — | Activation gate |
| PV-6-20 | Platform-specific limitations are acceptable only when technically justified, explicitly documented and correctly surfaced to users. | Planned | — | — | Activation gate |
| PV-6-21 | Do not claim cross-platform or cross-frontend support without corresponding evidence. | Planned | — | — | Activation gate |
| PV-6-22 | Advanced features must not unnecessarily complicate the default Quick Render workflow. | Planned | — | — | Activation gate |

## 7. Campaign organization

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-7-01 | Use a dependency-aware implementation strategy. | Planned | — | — | Activation gate |
| PV-7-02 | Workstream A — Workflow and resource management | Planned | — | — | Activation gate |
| PV-7-03 | Batch rendering. | Planned | — | — | Activation gate |
| PV-7-04 | Render presets. | Planned | — | — | Activation gate |
| PV-7-05 | Render preflight. | Planned | — | — | Activation gate |
| PV-7-06 | Resource cache management. | Planned | — | — | Activation gate |
| PV-7-07 | Portable projects. | Planned | — | — | Activation gate |
| PV-7-08 | Workstream B — Reliability and recovery | Planned | — | — | Activation gate |
| PV-7-09 | Persistent checkpoints. | Planned | — | — | Activation gate |
| PV-7-10 | Resumable exports. | Planned | — | — | Activation gate |
| PV-7-11 | Crash recovery. | Planned | — | — | Activation gate |
| PV-7-12 | Safe mode. | Planned | — | — | Activation gate |
| PV-7-13 | Export verification. | Planned | — | — | Activation gate |
| PV-7-14 | Workstream C — Rendering and output | Planned | — | — | Activation gate |
| PV-7-15 | Compositing export. | Planned | — | — | Activation gate |
| PV-7-16 | Arbitrary frame export. | Planned | — | — | Activation gate |
| PV-7-17 | Expanded rendering and export options. | Planned | — | — | Activation gate |
| PV-7-18 | Audio-only export. | Planned | — | — | Activation gate |
| PV-7-19 | Custom FFmpeg profiles. | Planned | — | — | Activation gate |
| PV-7-20 | Workstream D — Diagnostics and performance | Planned | — | — | Activation gate |
| PV-7-21 | Benchmark mode. | Planned | — | — | Activation gate |
| PV-7-22 | Render comparison. | Planned | — | — | Activation gate |
| PV-7-23 | Diagnostic bundles. | Planned | — | — | Activation gate |
| PV-7-24 | Workstream E — Integration and acceptance | Planned | — | — | Activation gate |
| PV-7-25 | Shared API integration. | Planned | — | — | Activation gate |
| PV-7-26 | Frontend parity. | Planned | — | — | Activation gate |
| PV-7-27 | CLI integration. | Planned | — | — | Activation gate |
| PV-7-28 | Platform compatibility. | Planned | — | — | Activation gate |
| PV-7-29 | Documentation. | Planned | — | — | Activation gate |
| PV-7-30 | Continuous regression testing. | Planned | — | — | Activation gate |
| PV-7-31 | Final acceptance. | Planned | — | — | Activation gate |
| PV-7-32 | These workstreams are organizational suggestions, not independent architectural subsystems. | Planned | — | — | Activation gate |
| PV-7-33 | Adjust execution order based on actual dependencies and repository findings. | Planned | — | — | Activation gate |
| PV-7-34 | Use no more than five concurrently active Helium implementation workers. Assign non-overlapping responsibilities and coordinate shared contracts before parallel implementation. *Superseded 2026-12-27 (later): at most three Haiku workers; five applies only during the four-phase VM campaign (AGENTS.md). Row kept as history.* | Planned | — | — | Activation gate |
| PV-7-35 | Reuse existing build artifacts, test fixtures and dependency caches wherever valid. | Planned | — | — | Activation gate |
| PV-7-36 | Do not repeatedly rebuild or rerun expensive tests without a concrete reason. | Planned | — | — | Activation gate |

## 8. Campaign tracker and specification integrity

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-8-01 | Maintain a canonical campaign tracker throughout development. | Planned | — | — | Activation gate |
| PV-8-02 | Every requirement must have: A unique identifier. | Planned | — | — | Activation gate |
| PV-8-03 | Every requirement must have: Its original acceptance criteria. | Planned | — | — | Activation gate |
| PV-8-04 | Every requirement must have: Current implementation status. | Planned | — | — | Activation gate |
| PV-8-05 | Every requirement must have: Relevant implementation commits. | Planned | — | — | Activation gate |
| PV-8-06 | Every requirement must have: Test and verification evidence. | Planned | — | — | Activation gate |
| PV-8-07 | Every requirement must have: Known limitations. | Planned | — | — | Activation gate |
| PV-8-08 | Every requirement must have: Outstanding dependencies or blockers. | Planned | — | — | Activation gate |
| PV-8-09 | Use meaningful statuses such as: Planned. | Planned | — | — | Activation gate |
| PV-8-10 | Use meaningful statuses such as: In progress. | Planned | — | — | Activation gate |
| PV-8-11 | Use meaningful statuses such as: Implemented — not verified. | Planned | — | — | Activation gate |
| PV-8-12 | Use meaningful statuses such as: Verified. | Planned | — | — | Activation gate |
| PV-8-13 | Use meaningful statuses such as: Blocked. | Planned | — | — | Activation gate |
| PV-8-14 | Use meaningful statuses such as: Owner excluded. | Planned | — | — | Activation gate |
| PV-8-15 | Existing functionality may be marked Verified only when sufficient evidence demonstrates that it satisfies the actual requirement. | Planned | — | — | Activation gate |
| PV-8-16 | Workers must not: Weaken acceptance criteria. | Planned | — | — | Activation gate |
| PV-8-17 | Workers must not: Remove requirements. | Planned | — | — | Activation gate |
| PV-8-18 | Workers must not: Silently redefine requirements. | Planned | — | — | Activation gate |
| PV-8-19 | Workers must not: Convert implementation evidence into verification evidence. | Planned | — | — | Activation gate |
| PV-8-20 | Workers must not: Mark mock-only tests as real application acceptance. | Planned | — | — | Activation gate |
| PV-8-21 | Workers must not: Introduce unauthorized exclusions. | Planned | — | — | Activation gate |
| PV-8-22 | Workers must not: Treat unavailable hardware as successful hardware verification. | Planned | — | — | Activation gate |
| PV-8-23 | Workers must not: Waive failed tests. | Planned | — | — | Activation gate |
| PV-8-24 | Workers must not: Change project scope. | Planned | — | — | Activation gate |
| PV-8-25 | Workers must not: Declare completion prematurely. | Planned | — | — | Activation gate |
| PV-8-26 | Only the project owner may authorize scope changes, exclusions or acceptance waivers. | Planned | — | — | Activation gate |
| PV-8-27 | Preserve the original specification alongside the evolving tracker. | Planned | — | — | Activation gate |

## 9. Testing and acceptance

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-9-01 | Use continuous acceptance testing rather than deferring all verification until the end. | Planned | — | — | Activation gate |
| PV-9-02 | Required testing includes, where applicable: Unit tests. | Planned | — | — | Activation gate |
| PV-9-03 | Required testing includes, where applicable: Integration tests. | Planned | — | — | Activation gate |
| PV-9-04 | Required testing includes, where applicable: Real chart rendering tests. | Planned | — | — | Activation gate |
| PV-9-05 | Required testing includes, where applicable: Reference runtime comparisons. | Planned | — | — | Activation gate |
| PV-9-06 | Required testing includes, where applicable: Golden frame comparisons. | Planned | — | — | Activation gate |
| PV-9-07 | Required testing includes, where applicable: CPU and GPU differential tests. | Planned | — | — | Activation gate |
| PV-9-08 | Required testing includes, where applicable: Browser and native differential tests. | Planned | — | — | Activation gate |
| PV-9-09 | Required testing includes, where applicable: Actual GUI workflow tests. | Planned | — | — | Activation gate |
| PV-9-10 | Required testing includes, where applicable: CLI and headless protocol tests. | Planned | — | — | Activation gate |
| PV-9-11 | Required testing includes, where applicable: Portable project round-trip tests. | Planned | — | — | Activation gate |
| PV-9-12 | Required testing includes, where applicable: Offline rendering tests. | Planned | — | — | Activation gate |
| PV-9-13 | Required testing includes, where applicable: Cache corruption and repair tests. | Planned | — | — | Activation gate |
| PV-9-14 | Required testing includes, where applicable: Batch queue persistence tests. | Planned | — | — | Activation gate |
| PV-9-15 | Required testing includes, where applicable: Interrupted rendering recovery tests. | Planned | — | — | Activation gate |
| PV-9-16 | Required testing includes, where applicable: Process termination and restart tests. | Planned | — | — | Activation gate |
| PV-9-17 | Required testing includes, where applicable: Invalid configuration tests. | Planned | — | — | Activation gate |
| PV-9-18 | Required testing includes, where applicable: Export verification failure tests. | Planned | — | — | Activation gate |
| PV-9-19 | Required testing includes, where applicable: Audio synchronization tests. | Planned | — | — | Activation gate |
| PV-9-20 | Required testing includes, where applicable: Variable-speed rendering tests. | Planned | — | — | Activation gate |
| PV-9-21 | Required testing includes, where applicable: Presentation sequence tests. | Planned | — | — | Activation gate |
| PV-9-22 | Required testing includes, where applicable: Replay rendering tests. | Planned | — | — | Activation gate |
| PV-9-23 | Required testing includes, where applicable: MV synchronization tests. | Planned | — | — | Activation gate |
| PV-9-24 | Required testing includes, where applicable: Alpha and color correctness tests. | Planned | — | — | Activation gate |
| PV-9-25 | Required testing includes, where applicable: Hardware capability detection tests. | Planned | — | — | Activation gate |
| PV-9-26 | Required testing includes, where applicable: Security tests for custom FFmpeg configurations and imported projects. | Planned | — | — | Activation gate |
| PV-9-27 | Required testing includes, where applicable: Platform-specific build and runtime tests. | Planned | — | — | Activation gate |
| PV-9-28 | Use representative real charts and engines rather than relying exclusively on synthetic fixtures. | Planned | — | — | Activation gate |
| PV-9-29 | Test strict rendering with optional features disabled to ensure no regressions. | Planned | — | — | Activation gate |
| PV-9-30 | Where a feature changes rendering behavior intentionally, verify that the change is limited to the enabled feature. | Planned | — | — | Activation gate |
| PV-9-31 | Do not claim a successful test when it was skipped, mocked, not executed or performed under materially different conditions. | Planned | — | — | Activation gate |
| PV-9-32 | Document unsupported combinations and actual platform limitations. | Planned | — | — | Activation gate |

## 10. Branch and release policy

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-10-01 | Perform implementation on dev and appropriate temporary integration branches. | Planned | — | — | Activation gate |
| PV-10-02 | Do not modify main until the relevant release acceptance requirements are satisfied. | Planned | — | — | Activation gate |
| PV-10-03 | Do not modify historical tags or published releases. | Planned | — | — | Activation gate |
| PV-10-04 | This campaign does not prescribe a specific version number or require all functionality to ship in one release. | Planned | — | — | Activation gate |
| PV-10-05 | Incremental releases are acceptable and preferable where they provide independently complete, verified functionality. | Planned | — | — | Activation gate |
| PV-10-06 | Before each release: Complete the relevant acceptance criteria. | Planned | — | — | Activation gate |
| PV-10-07 | Before each release: Verify regression tests. | Planned | — | — | Activation gate |
| PV-10-08 | Before each release: Verify release packaging. | Planned | — | — | Activation gate |
| PV-10-09 | Before each release: Verify supported build targets. | Planned | — | — | Activation gate |
| PV-10-10 | Before each release: Update relevant documentation. | Planned | — | — | Activation gate |
| PV-10-11 | Before each release: Prepare accurate release notes. | Planned | — | — | Activation gate |
| PV-10-12 | Before each release: Identify remaining campaign requirements. | Planned | — | — | Activation gate |
| PV-10-13 | Before each release: Obtain owner authorization before publishing unless an explicit standing release authorization applies. | Planned | — | — | Activation gate |
| PV-10-14 | Use official release workflows and verify the resulting published assets. | Planned | — | — | Activation gate |
| PV-10-15 | Do not claim release completion merely because a tag was pushed or a workflow was started. | Planned | — | — | Activation gate |

## 11. Long-running campaign and quota management

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-11-01 | If continuous autonomous execution is authorized: Maintain exactly one pending recovery watchdog. | Planned | — | — | Activation gate |
| PV-11-02 | If continuous autonomous execution is authorized: Preserve campaign state, completed work and outstanding requirements. | Planned | — | — | Activation gate |
| PV-11-03 | If continuous autonomous execution is authorized: Upon watchdog activation, immediately schedule and verify the next watchdog approximately five hours ahead. | Planned | — | — | Activation gate |
| PV-11-04 | If continuous autonomous execution is authorized: When approaching quota exhaustion, reschedule the existing watchdog to approximately one minute after the applicable quota reset. | Planned | — | — | Activation gate |
| PV-11-05 | If continuous autonomous execution is authorized: Do not create duplicate watchdogs, workers, builds or implementation tasks. | Planned | — | — | Activation gate |
| PV-11-06 | If continuous autonomous execution is authorized: Resume from the recorded campaign state. | Planned | — | — | Activation gate |
| PV-11-07 | If continuous autonomous execution is authorized: Do not restart completed work. | Planned | — | — | Activation gate |
| PV-11-08 | If continuous autonomous execution is authorized: Treat quota exhaustion as an interruption, not campaign completion. | Planned | — | — | Activation gate |
| PV-11-09 | If continuous autonomous execution is authorized: Respect all actual provider usage limits. | Planned | — | — | Activation gate |
| PV-11-10 | If continuous autonomous execution is authorized: Do not claim that a watchdog exists unless its scheduling has been verified. | Planned | — | — | Activation gate |
| PV-11-11 | If scheduling capabilities are unavailable, preserve a complete continuation record and explicitly report the limitation. | Planned | — | — | Activation gate |
| PV-11-12 | Cancel the watchdog only after final campaign acceptance and any authorized final release verification. | Planned | — | — | Activation gate |

## 12. Completion criteria

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-12-01 | The campaign is complete only when: All 14 approved feature areas have been implemented or verified as already satisfying their requirements. | Planned | — | — | Activation gate |
| PV-12-02 | The campaign is complete only when: Every applicable acceptance criterion has supporting evidence. | Planned | — | — | Activation gate |
| PV-12-03 | The campaign is complete only when: All required regression tests pass. | Planned | — | — | Activation gate |
| PV-12-04 | The campaign is complete only when: All unresolved limitations and blockers are accurately documented. | Planned | — | — | Activation gate |
| PV-12-05 | The campaign is complete only when: No unauthorized scope changes or exclusions exist. | Planned | — | — | Activation gate |
| PV-12-06 | The campaign is complete only when: Existing v1.2.0 functionality remains intact. | Planned | — | — | Activation gate |
| PV-12-07 | The campaign is complete only when: Supported interfaces and platforms have been verified to the extent claimed. | Planned | — | — | Activation gate |
| PV-12-08 | The campaign is complete only when: Documentation accurately reflects actual functionality. | Planned | — | — | Activation gate |
| PV-12-09 | The campaign is complete only when: Relevant authorized releases and their assets have been verified. | Planned | — | — | Activation gate |
| PV-12-10 | The campaign is complete only when: The final campaign tracker accurately reflects the repository state. | Planned | — | — | Activation gate |
| PV-12-11 | The campaign is complete only when: Unnecessary workers and recovery watchdogs have been terminated. | Planned | — | — | Activation gate |
| PV-12-12 | Produce a consolidated final report containing: Implemented features. | Planned | — | — | Activation gate |
| PV-12-13 | Produce a consolidated final report containing: Previously existing features verified during the campaign. | Planned | — | — | Activation gate |
| PV-12-14 | Produce a consolidated final report containing: Relevant commits and releases. | Planned | — | — | Activation gate |
| PV-12-15 | Produce a consolidated final report containing: Test and acceptance evidence. | Planned | — | — | Activation gate |
| PV-12-16 | Produce a consolidated final report containing: Performance measurements. | Planned | — | — | Activation gate |
| PV-12-17 | Produce a consolidated final report containing: Platform and frontend support matrix. | Planned | — | — | Activation gate |
| PV-12-18 | Produce a consolidated final report containing: Known limitations. | Planned | — | — | Activation gate |
| PV-12-19 | Produce a consolidated final report containing: Outstanding defects. | Planned | — | — | Activation gate |
| PV-12-20 | Produce a consolidated final report containing: Permanently excluded features. | Planned | — | — | Activation gate |
| PV-12-21 | Produce a consolidated final report containing: Maintenance recommendations. | Planned | — | — | Activation gate |

## 13. Transition to maintenance mode

| ID | Requirement and acceptance criterion | Status | Commits | Evidence | Limitations / blockers |
| --- | --- | --- | --- | --- | --- |
| PV-13-01 | After completing this campaign, do not generate another speculative feature roadmap. | Planned | — | — | Activation gate |
| PV-13-02 | Future development should primarily consist of: Upstream Sonolus compatibility. | Planned | — | — | Activation gate |
| PV-13-03 | Future development should primarily consist of: Bug fixes. | Planned | — | — | Activation gate |
| PV-13-04 | Future development should primarily consist of: Security fixes. | Planned | — | — | Activation gate |
| PV-13-05 | Future development should primarily consist of: Dependency maintenance. | Planned | — | — | Activation gate |
| PV-13-06 | Future development should primarily consist of: Platform and hardware compatibility. | Planned | — | — | Activation gate |
| PV-13-07 | Future development should primarily consist of: Regression prevention. | Planned | — | — | Activation gate |
| PV-13-08 | Future development should primarily consist of: Measurable performance improvements. | Planned | — | — | Activation gate |
| PV-13-09 | Future development should primarily consist of: Small, justified usability improvements. | Planned | — | — | Activation gate |
| PV-13-10 | New major features require a concrete demonstrated need and explicit project owner authorization. | Planned | — | — | Activation gate |
| PV-13-11 | Sono-Renderer is intended to become a finished, maintainable rendering utility, not an indefinitely expanding software ecosystem. | Planned | — | — | Activation gate |
| PV-13-12 | Begin by verifying the v1.2.0 release, auditing the repository against this specification, establishing the campaign tracker and producing a dependency-aware implementation plan. Then proceed with implementation according to the requirements above. | Planned | — | — | Activation gate |
