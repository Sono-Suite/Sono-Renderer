# Application audit ledger

Opened 2026-12-27 for the v1.2.0 application-wide audit. "Confirmed" means
reproduced or proven from source; "Suspected" still needs reproduction.

> **Note (2026-12-28):** The Commit column for AUD-013 and AUD-014 was updated on 2026-12-28 to `bcd22ed3`, which is an ancestor of `HEAD` and holds their tests (`video_export/tests.rs` and `render/tests.rs`). The AUD-004 fix is on `dev` as `91e2716f` (same patch as `1e9907e7`, which earlier text cites). AUD-004's status (partly fixed, still open) is unchanged. The round logs below are dated records.

| ID | Interfaces | Severity | Observation and reproduction | Root cause | Status | Commit | Verification / limitations |
| --- | --- | --- | --- | --- | --- | --- | --- |
| AUD-001 | native, browser | High | Combo number and glow clipped with hard edges at four digits (owner screenshot, combo 2545) | Isolation surface sized from the layout box, not the drawn glyphs | Fixed | `fix(hud)` | CPU and WGPU tests, real MV exports at five aspect ratios, browser CPU capture; browser WebGPU capture outstanding |
| AUD-002 | native, browser | High | Replay touches would never match a real replay | Decoder assumed seconds, a lifetime array and one delta chain; the established format differs | Fixed | — | Compatibility research and synthetic fixtures; no genuine replay file |
| AUD-003 | Svelte desktop | High | Desktop window opened on a route that returned 404 | Route and local-host handling | Partly committed | `fix(web)` (host list) | Real window validation in progress |
| AUD-004 | native | Low | AUTO badge cut off at the right edge of a 1080x1080 export (SIGNAL, t=235.5 s) | Reproduced natively at 1:1 in round 3 (t=0.45 s of the auto-scaled export); not clipped at 1920x1200, 2560x1080, 720x1280 or 1440x1080. Root cause: the host never wrote Runtime Environment indices 5-8 (safe area X min, X max, Y min, Y max), so engines read a zero-size safe area. Both engines read those indices as bounds and inset them (Horizon: min+0.05, max-0.05; Next Sekai: negated min and max clamp), which fits X in [-aspect, aspect] and Y in [-1, 1]. The official wiki gives no units or convention for these indices, so the convention rests on the engine reads. | Partly fixed, still Open. `set_screen_aspect_ratio` now supplies the full screen as the safe area (no cutout modelled) | `1e9907e7` (not reachable from any branch or tag; see note above) | Unit tests `watch_runtime::tests::screen_safe_area_tests` (watch_runtime lib tests 40/40; offline lib tests 20/20 pass). Before and after renders at 16:9, 4:3 and 1:1 (Horizon, Next Sekai Signal, Next RUSH Baumkuchen, 1-2 s from t=0 and t=10; Signal and Horizon 8 s from t=60; Signal Stage Cover Full Width): every frame identical, zero changed pixels. The AUTO badge did not appear in any of these renders, so its 1:1 position is neither fixed nor confirmed. Its visibility condition is unknown; a replay/autoplay state the offline renderer never sets is one candidate. Needed: a reference-client frame at 1:1 with the badge visible, or a render that shows it. |
| AUD-005 | browser | — | Reported as: page enables the presentation HUD by default while the shared default is off | **Not a defect (corrected 2026-12-27).** The page's `hudEnabled` controls the gameplay HUD overlay, which native and CLI also enable by default (`RenderConfig` uses `RendererUiConfig::reference_default()`, `enabled: true`). The compared `presentationEnabled` is the intro/ending master, a different setting, already off | Closed, no change | — | `src/render.rs`, `src/render_ui.rs`, `src/main.rs` test `direct_cli_hud_uses_reference_default_and_no_ui_remains_explicit`. The shared schema has no entry for the HUD switch itself |
| AUD-006 | browser | Low | Fast HUD is labelled Experimental in one place and Stable in another | Schema stability was `stable` and the Experiments panel badge read `Stable`, while the page option and native UI say Experimental | Fixed | — | `web/src/lib/renderer/fast-hud-labels.test.ts`; `settings-schema.test.ts` and `experiments-panel.test.ts` pass; full `npm test` 223/223 |
| AUD-007 | browser | Medium | Replay touches are not drawn on the WebGPU bitmap preview path; export asks for the CPU backend | Overlay composites only RGB frames; `presentPreviewFrame` (direct WebGPU) bypassed it silently | Fixed | — | `client.ts` forces the CPU RGB path while the overlay is enabled and makes direct presentation fall back. `replay-touch-preview.test.ts` (source wiring). Not verified in a browser; WebGPU preview with touches now uses CPU raster, which costs speed |
| AUD-008 | browser, native | Medium | A nested unknown field in a saved profile (for example `config.ui.future_flag`) is accepted and then dropped on the next save. Only top-level keys are checked | Unknown-field check covers the top-level config object only (`config_profiles.rs`) | Fixed | — | `config_profiles.rs`: the unknown-field check now recurses and compares stored keys with the typed config's round trip (the `presentation` subtree is excluded because it accepts camelCase aliases). `nested_unknown_config_fields_are_refused_not_silently_dropped` was the reproduction and is no longer ignored; `profiles_missing_optional_nested_fields_still_load` covers older profiles. Limitations: a profile from an older version containing a nested key that was later removed is now refused on load, not kept; removals since profiles were added were checked for config-tree fields, not exhaustively. Unknown keys inside `presentation` are not checked |
| AUD-009 | native | High | An unreadable or newer `workspace_preferences.json` is replaced by defaults on the next preference save, which destroys saved workspaces. Onboarding already blocked writes in this case | GUI did not record the load failure as a write block | Fixed | — | `gui::tests::unreadable_workspace_preferences_are_never_overwritten` passes. Writes stay blocked until restart; the load error remains visible |
| AUD-010 | native, browser | Low | `HTTPS://` or `Http://` chart URLs were rejected as an unrecognized prefix | URL scheme matched case-sensitively (`chart_acquisition.rs`) | Fixed | — | `chart_acquisition::tests::parse_chart_reference_scheme_is_case_insensitive_and_never_panics` passes, including non-ASCII input |
| AUD-011 | browser | Medium | Suspected: after the renderer worker reports a fatal `onerror`, later requests can wait forever with no error | `RendererWorkerClient` rejects pending requests on `onerror` but does not mark the worker failed or terminate it (`client.ts`) | Fixed | — | `web/tests/renderer-worker-client.test.ts` reproduces both hangs with a fake worker that stops replying after `onerror`. The fix terminates the worker on `onerror` and rejects later requests. Behaviour change: any worker `onerror` now ends the client for good, not only the requests in flight. Not reproduced with a real browser worker; whether a live worker reports fatal errors is unverified |
| AUD-012 | native | Low | Suspected: a holder whose profile lock was judged stale can delete a lock now owned by another process when it drops | `StoreLock::drop` removes the path without checking ownership (`config_profiles.rs`) | Fixed | — | `config_profiles::tests::stale_lock_holder_does_not_delete_successor_lock` reproduced the wrongful removal before the fix. Lock files now carry a per-acquisition token and are removed only while they still hold it. Limitation: the check and the remove are not atomic, though the window is very small. `job_manager.rs` has a separate `StoreLock` that is not changed |
| AUD-013 | native (headless `render-config --json-events`) | Medium | Ctrl+C during `render-config` ended the process without the documented `cancelled` event or exit code 130 (`docs/HEADLESS_EXPORT_API.md` sections 3 and 5). Confirmed by source inspection: the only Ctrl+C handler is in `admin run`, and the render-config path used the uncontrolled export entry point | No cancellation token reached the CLI export, and nothing forwarded Ctrl+C to one | Fixed | `bcd22ed3` | `main.rs`: the first Ctrl+C requests cooperative cancellation; a second exits 130. A typed `Cancelled` maps to a `cancelled` event and exit 130. Test: `video_export::tests::export_cancelled_before_start_returns_typed_cancellation_without_io`. Limitations: no live Ctrl+C was sent (no safe headless console-signal fixture on this host), so the signal path and staging-file removal after mid-export cancellation are unverified. The human `render-video` command has no Ctrl+C handler |
| AUD-014 | native, headless | Low | An unset engine, resources or level was reported as `engine input is missing or not a file: ` with nothing after the colon | An empty `PathBuf` was displayed as an empty string (`render.rs`, `validate_export_inputs`) | Fixed | `bcd22ed3` | Test: `render::tests::unset_export_input_is_reported_as_not_set_rather_than_an_empty_path`. The similar wording in `gui.rs` (about line 2922) was not changed and was not checked for empty paths |
| AUD-015 | native (MP4 export through `export_config` / `render-video` / `render-config`) | Medium | The watermark mode was ignored by MP4 export: with mode `none` the attribution line was still drawn, and `custom_with_default` and `custom_only` drew no moving watermark. Confirmed in round 3: the three mode frames were byte-identical at 1280x720 and 960x720 | `src/video_export.rs` built its frame sessions through `new_configured_with_sources`, which passed `WatermarkConfig::default()`; `RenderConfig.watermark` reached a session only in `src/render.rs` | Fixed. `ExportRequest` now carries `watermark`; `export_config_with_tools_controlled` materializes external assets once (`materialized_watermark`) and the frame session is built with `new_configured_with_sources_and_watermark`. Default output is unchanged because `RenderConfig::default()` already holds `WatermarkConfig::default()`. Discovery sessions (`EventSession`) draw nothing and keep the default. Test: `video_export::tests::watermark_modes_reach_the_mp4_export_path` (crf 0, real export, decoded first frame: `none` differs only inside the attribution line at x 14..403, y 322..351; `custom_with_default`, `custom_only` differ from default; `custom_only` differs from `none`). Not checked: egui preview screenshots and the browser path |

## Investigation notes (input, export, settings, browser lifecycle, CLI)

Reviewed by source inspection without a defect: export cancellation
(`export_control.rs`: child reaping, typed cancel), FFmpeg managed-install
staging, lock and SHA-256 gate (`ffmpeg.rs`), ZIP member selection and ambiguity
rejection (`zip_member.rs`), whole-chart end inference (`export_end.rs`),
staged-then-published export output (`video_export.rs`), render-config bounds
(`render.rs`, `RenderConfig::validate`), and the chart reference parser beyond
AUD-010.

Test runs for this audit:

- `cargo test --lib` (after the changes above): 912 passed, 1 failed, 19 ignored.
  The failure is `video_export::tests::mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition`,
  a CPU/WGPU MV composition check with a maximum channel difference of 3 against
  a limit of 2. It is deterministic on this host. It does not touch the files
  changed here, so the likely source is uncommitted work elsewhere in the tree
  (`offline.rs`, `runtime/memory.rs`, `watch_runtime/checkpoint*`). Not triaged.
- `npm test` in `web/`: 223 passed, 0 failed.
- `cargo fmt --all -- --check`: only `tests/reference_vm*` differ, which other workers own.

Not covered: real browser and WebGPU runs, real export and FFmpeg failure
injection, disk-full and output-directory-unavailable cases, audio, CLI end-to-end
runs, and the Svelte desktop shell.

## Investigation notes (round 2: CLI and headless protocol, output paths, cancellation, export metadata, CI)

Host and build: debug binary `target/debug/renderer.exe` from this tree
(`cargo build --locked --bin renderer`); no release build or benchmark was run.
No real engine or level fixture is available in the tree that can be used
without touching user data, and FFmpeg is not on `PATH`, so no complete MP4
export was produced. Probes used dummy input files in a temporary directory.
Per-user roots (`LOCALAPPDATA`, `XDG_*`, `HOME`) were not redirected during the
first manual probes, which left five failure diagnostics in the real
`performance/diagnostics` store. Those five records were removed by hand; the
protocol script redirects these roots.

### Headless protocol and CLI results (debug build)

| Case | Result |
| --- | --- |
| `capabilities --json` | One JSON object, `protocol_version` 1, event and exit-code tables match the docs. Pass |
| Missing file, no config argument, malformed JSON, unknown profile in an isolated store, missing output path, unset engine | Exit 2 with one `invalid_config` error line on stdout. Pass; the unset-engine message was defective (AUD-014) |
| Output directory unavailable (output parent is a regular file) | `started`, `progress` (preparing), `error` with `render_failed` and "creating output directory", exit 1, no `completed`. Pass. Permission-denied directories were not tested (no safe fixture) |
| Unicode directory name and a 220-character Unicode file name | The `started` event carries the full path; the run then stopped at engine parsing. Path handling passes; no full export with this path was run |
| Temporary-file cleanup after a failed run | No `sono-final-*` file remained in the output directory. This covers failure before frame production only |
| Stdout purity | Every stdout line in the cases above is a standalone JSON object with `protocol_version` 1; diagnostics go to stderr |
| Ctrl+C during `render-config` | Defective before the fix (AUD-013); fixed in source, not exercised live |
| Repeated exports, mid-export failure, FFmpeg failure injection, real encode | Not run. No complete export could be produced here |

Observed and not changed:

- `render_with_diagnostics` prints a structured diagnostic with outcome `failed` for a cancelled export; `DiagnosticOutcome::Cancelled` exists and could be used.
- `default-config` sets `notifications.native.enabled` to `true` for `render_completed` and `render_failed`. A headless or CI run can therefore raise desktop notifications. This may be intended; it needs an owner decision.
- Failed `render-config` runs write a failure record to the per-user diagnostics store (`render.rs`, failure branch). This is by design; tests must redirect the per-user roots.

### Export metadata and branding (WM-09, WM-10): static audit, no defect

- No Sono-Renderer FFmpeg invocation writes metadata. `src/` has no `-metadata`, `-map_metadata`, title, comment or encoder-tag argument; the muxing and encoding argument lists are in `video_export.rs` (about lines 1188 and 1992) and `composition.rs` (about lines 5732 and 6845). FFmpeg itself writes its default encoder tag (`Lavf`/`Lavc`). That was not checked against an output file here, because FFmpeg is not on `PATH`.
- The only Sono-specific text in an export is the visible attribution `※Made with「Sono-Renderer」by Nexint.` (`src/watermark.rs`, `ATTRIBUTION_TEXT`). It is on by default (`WatermarkConfig::default`). Its default is named in the GUI choices and documented in `docs/HEADLESS_EXPORT_API.md`.
- Removal is available without privilege in each frontend: the GUI `None` choice (`WatermarkMode::GUI_CHOICES`), CLI `--no-watermark` or `--watermark-mode none`, and the browser "Show attribution watermark" toggle (`web/src/lib/renderer/settings-schema.ts`). No license, account, paid or privileged check was found in the Rust sources.
- Conclusion: no undisclosed metadata branding, hidden attribution or privileged removal was found. Default-on visible attribution is a product decision for the owner, not a defect. WM-09 and WM-10 are audited. Owner confirmation is needed before the tracker marks them verified.

### Continuous integration (CA-2-11)

- Added `scripts/test_headless_protocol.py` (standard library only). It runs three check groups against the built executable: capabilities, refusals, and render failures (unavailable and Unicode output paths, and temporary-file cleanup). It redirects `LOCALAPPDATA`, `APPDATA`, `XDG_*` and `HOME` into its temporary directory and uses an isolated `--profile-store`.
- Wired into `.github/workflows/ci.yml`: the Windows job runs it on `target/release/renderer.exe` after the release build; the Linux job runs it on the extracted packaged executable after the smoke test.
- Local result: `python3 scripts/test_headless_protocol.py target/debug/renderer.exe` passes all three groups. The GitHub runs are not yet observed; this entry does not claim a passing CI run.

### Randomized and repeated testing (CA-4-12, CA-4-13)

No randomized configuration testing was run, so there are no seeds to record. Repeated export and cancellation tests remain open.

### Test runs for round 2

- `cargo test --locked --lib`: 942 passed, 1 failed, 18 ignored. The failure is the pre-existing `video_export::tests::mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition` (see round 1). The two new tests pass.
- `cargo test --locked --bin renderer`: 32 passed.
- `rustfmt --check --edition 2021` on `src/main.rs`, `src/render/tests.rs` and `src/video_export/tests.rs` reports no diff for the changed hunks. Pre-existing hunks outside those were left alone.
- `scripts/test_headless_protocol.py` against the debug binary: 3 of 3 groups pass.

### Not covered in round 2

Permission-denied output directories and disk-full cases; live Ctrl+C; complete exports through the engine with FFmpeg; repeated exports; FFmpeg failure injection; audio; the Svelte desktop shell; browser runs; randomized configuration testing.

## Round 3: owner-verification automation (2026-12-27)

Scope: the autonomous part of guide sections G, I, L and AUD-004. Renders used release builds with `--locked`, `LOCALAPPDATA` isolated to a scratch folder, and the checked-in FFmpeg 8.1 pair (`dependencies/ffmpeg/8.1/`). No window was opened and no input was sent. An ignored test that skips verifies nothing; none of the runs below skipped (no `skipping` line appeared in the logs).

| Test | Result | Evidence |
| --- | --- | --- |
| `real_chart_presentation_intro_and_ap_results_export` (ignored) | pass, exit 0 | `target/acceptance-output/chart-presentation-e2e.mp4`: 640x360, 150 frames, 5.0 s. Results start at frame 105 (3.50 s); audio onset 3.50 s |
| `real_chart_presentation_full_ap_ending_audio_fade_hold` (ignored) | pass, exit 0 | `target/acceptance-output/chart-presentation-full-ap-ending.mp4`: 640x360, 339 frames, 11.3 s. Chart 0-1.0 s, results from 1.0 s with no hard cut to black; fade to black 8.7-9.5 s; identical black frames 286-338 (hold). Audio onset 1.01 s, audible to about 9.3 s, silent by about 10.5 s; the audio stream lasts 11.31 s |
| `ap_ending_audio_is_stretched_and_cut_with_the_configured_length` | pass, exit 0 | unit test |
| `mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition` | FAIL, exit 101: `CPU/WGPU MV composition max channel difference: 3` (limit 2) | See the root-cause note below. The test and its limit are unchanged |
| `combo_number_surface_never_clips_real_glyphs_or_effects` (CPU) | pass, exit 0 | Crops at combo 1000, 1999, 2000 and 2545 (ages 9 and 13) were dumped with `SONO_COMBO_CLIP_DUMP` and inspected: no hard edge or box at the glow. The background is a synthetic checkerboard, so this does not cover a real background |
| `combo_number_surface_never_clips_on_wgpu` | pass, exit 0 | unit test |
| `real_signal_mv_export_combo_glow_capture` (ignored) | pass, exit 0 | `target/signal-glow-check/signal_live_mv_t15.png`. Combo is 142 at t=15, so no four-digit value is in this frame |
| `watermark::` | 33 passed, exit 0 | unit tests |
| `real_chart_presentation_4_3_1440x1080_export` (ignored) | pass, exit 0 | 90 frames at 1440x1080. Intro, gameplay and results frames inspected: no overlap or clipping; AUTO badge fully inside the frame |
| `real_arbitrary_resolution_auto_scaling_exports` (ignored) | pass, exit 0 | `target/acceptance-output/auto-scaling/`: 1080x1080 (AUD-004 clipping, see above), 1920x1200, 2560x1080, 720x1280 inspected; the other three are unclipped |
| `npm --prefix web test -- watermark` | 262 tests, 261 pass, 1 fail, exit 1 | The script ignores the filter and runs the full suite. The failure is `mv-black-bg-wasm.test.ts`: "expected 37 frontend methods, got 38". The WASM and renderer-wasm files were being changed in the working tree during the run, so this was not investigated further |

**mv_pipeline (round 4 status: open, not fixed).** The unscaled CPU MV path point-samples chroma (emulation against swscale on a 64x36 synthetic frame), so the NV12 shader's linear chroma sampler is a real gap there, up to 150 LSB on sharp chroma. Changing the sampler to nearest would only match that unscaled case; the app's scaled MV path (`scale=` before `format`) was not measured, so the change was not made. Even with matched chroma, the arithmetic rounding gap remains (max 3 on the emulation), which is above the test's limit of 2. The test, its limit and the NV12 waiver were left unchanged.

**mv_pipeline root cause (round 3 detail).** The CPU session decodes MV frames to RGBA with ffmpeg (`src/export_mv.rs`). The WGPU session passes `prefer_nv12` (`src/offline.rs`, `configure_mv`) and converts NV12 in the shader (`NV12_TO_RGBA_SHADER` in `src/gpu_render.rs`) with f32 arithmetic and a linear chroma sampler. Offline emulation on a 64x36 synthetic yuv420p frame (not the test fixture; scratch only) showed:
- The shader formula with point-sampled chroma differs from swscale RGBA by at most 3 (mean 1.43). This is arithmetic rounding, and it is the same size as the NV12 waiver (E5), but that waiver is for physical hardware and does not cover this test.
- With the shader's linear chroma sampling, the difference reaches 150 LSB on high-frequency chroma. The test fixture is smooth, which is why the test sees 3. This is a latent CPU/WGPU parity gap for sharp chroma edges, and it is not covered by any test.
Fixing it belongs in `src/gpu_render.rs` and needs an owner decision. Options: a point chroma sampler to match swscale, or aligned arithmetic. The limit of 2 was not changed, and the NV12 waiver was not extended.

**Other findings:** the AUTO clipping at 1:1 (AUD-004) and the watermark mode defect (AUD-015, fixed in round 4). The AP ending fade and hold, the audio onset and the 4:3 layout all match the test descriptions. The change from chart to results at 1.0 s is abrupt (mean luma 83 at frame 29, 41 at frame 30). Round 4 traced it: the AP ending export path (`src/video_export.rs`, about lines 3479-3532) reads only `results.duration_seconds`; `results.transition_seconds` is validated and stored but never read there. The Sono-Overlay reference lifecycle applies the 50% dim at the start of the ending, so the abrupt change matches the reference. Wiring the setting would change default output and the reference lifecycle, so it was not changed. Status: a dead control on this path, needs an owner decision (keep as documented-ignored, or implement).

**Not covered:** physical hardware, real browser and WebGPU runs, the egui watermark screenshots (the GUI was not run), the SIGNAL frame at t=235.5 s, and any reference client frame.

## Round 5: NV12 parity, AP results transition, AUTO badge (2026-12-27)

**NV12 CPU/GPU parity (AUD mv_pipeline, latent linear-chroma gap).** Evidence was taken on real footage (`TestingSuite/Diamond La Piece 1.mp4` and `La Piece Background.mp4`, one frame, read only) and on the synthetic fixtures. The CPU reference is ffmpeg swscale RGBA; the GPU path is NV12 plus `NV12_TO_RGBA_SHADER`. Offline emulation of the shader against swscale:
- Unscaled, untagged 1280x720: swscale matches BT.601 (max 3). BT.709 gives max 26. Point chroma (nearest) gives max 3; linear chroma gives max 33-35. Chroma is point-sampled in swscale's unscaled path.
- Untagged HD, before this round: `from_ffprobe` picked BT.709 for height >= 720 while swscale uses BT.601, so the GPU disagreed with the CPU. Fixed: untagged streams use BT.601 at every height (`src/export_mv.rs`).
- Scaled (1280x720 to 640x360): the CPU scales in YUV and converts to RGB in one swscale pass. The GPU path scales in NV12 and converts in the shader. Even with point chroma, max 33-34 and mean about 1.9 remain. This gap is not closed; the cause is not identified.
- Fix applied: the NV12 sampler is point (`Nearest`), not `Linear` (`src/gpu_render.rs`). Luma is sampled at texel centres, so it is exact either way.
- Remaining: arithmetic. swscale's integer fixed-point conversion differs from the shader's f32 by up to 3 on smooth and real content. `video_export::tests::mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition` still reports 3 against a limit of 2. The limit, the test and the NV12 waiver (E5) are unchanged. Closing this needs the shader to mirror swscale's fixed-point coefficients, or an owner-approved change of the CPU reference; it is not done.
- Speed: not measured end to end. The sampler change keeps the same number of texture fetches, so no slowdown is expected, but this is unmeasured.

**AP results transition (AUD-AP-TRANSITION).** The AP ending path read only `results.duration_seconds`; `results.transition_seconds` was validated but never used. Now `render_ap_ending_timeline_frame_with_transition` eases the 50% dim in over `transition_seconds` (same `smoothstep` as the results stage). Explicit means a positive `transition_seconds` in the serialized config. Every shipped default is 0 (`StageTiming::reference`, the web tests, and the field's serde default), so 0 keeps the reference bytes. Old profiles that omit the field load as 0 and keep the reference. A saved profile that carries a nonzero value was written by a user and now takes effect; this is the one behaviour change, and it is intentional. Tests: `chart_presentation::render::ap_ending_transition_tests` (3 pass: zero keeps reference bytes, an old profile without the field is the reference, a custom value eases in then matches the reference). The web schema is unchanged; web/ still has no custom-transition path for the AP ending and was not edited.

**AUTO badge at 1:1 (AUD-004).** Runtime Environment index 1 (screen aspect) and indices 5-8 (safe area X min, X max, Y min, Y max) are written by `set_screen_aspect_ratio` (`src/watch_runtime.rs`). The safe area is the full screen: X in [-aspect, aspect], Y in [-1, 1] (commit `1e9907e7`). Earlier rounds said indices 5-8 were never populated; that was superseded by `1e9907e7`. The Sonolus wiki documents them without formula or clamp, so the convention rests on the engine reads. The official 1.1.5 compiler source (`Sonolus/sonolus.js-compiler`) was checked at its `main` branch top level and its `index.watch.ts` entry, which do not declare these indices; the declarations in `build/` and `lib/` were not inspected. Status: partly fixed, still open. The one check still needed is the reference client's badge position at 1:1, or the compiler's declared safe-area defaults.

**Runtime Environment index 4 (replay, AUD-REPLAY-4).** The wiki defines index 4 as "Replay: 1 = Yes, 0 = No" (`https://wiki.sonolus.com/engine-specs/watch-blocks/runtime-environment`). The host now writes 1 in `set_replay_streams` only when a Replay Data gzip resource is attached (`set_replay_data_gzip`). Without Replay Data the index is not written, so default output is unchanged. The replay touch overlay (`set_replay_touch`, `src/replay_touch.rs`) is a renderer-side overlay and does not attach engine Replay Data, so it leaves index 4 at 0. The wiki does not say which engine gates depend on index 4, so the engine-side effect is documentation-supported, not independently verified. Tests: `watch_runtime::tests::ui_configuration_tests::runtime_environment_replay_index_is_one_only_when_replay_data_is_attached` (negative and positive, before and after preprocess; 40/40 `watch_runtime::` lib tests pass).

## Verification note (2026-12-28, Owner G)

- AUD-001..015 entries were re-read against the tree at `4221c9f9`. Commit column corrections are listed above. No status was changed.
- AUD-004 fix: cited as `1e9907e7`; on `dev` it is `91e2716f` (same patch).
- Not re-run in this pass: the test suites cited in each row. No new evidence was produced here; the CI state at `HEAD` (run `52351137946`, in progress when checked) is not yet known.
