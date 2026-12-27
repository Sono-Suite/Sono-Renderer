# Application audit ledger

Opened 2026-12-27 for the v1.2.0 application-wide audit. "Confirmed" means
reproduced or proven from source; "Suspected" still needs reproduction.

| ID | Interfaces | Severity | Observation and reproduction | Root cause | Status | Commit | Verification / limitations |
| --- | --- | --- | --- | --- | --- | --- | --- |
| AUD-001 | native, browser | High | Combo number and glow clipped with hard edges at four digits (owner screenshot, combo 2545) | Isolation surface sized from the layout box, not the drawn glyphs | Fixed | `fix(hud)` | CPU and WGPU tests, real MV exports at five aspect ratios, browser CPU capture; browser WebGPU capture outstanding |
| AUD-002 | native, browser | High | Replay touches would never match a real replay | Decoder assumed seconds, a lifetime array and one delta chain; the established format differs | Fixed | — | Compatibility research and synthetic fixtures; no genuine replay file |
| AUD-003 | Svelte desktop | High | Desktop window opened on a route that returned 404 | Route and local-host handling | Partly committed | `fix(web)` (host list) | Real window validation in progress |
| AUD-004 | native | Low | AUTO badge cut off at the right edge of a 1080x1080 export (SIGNAL, t=235.5 s) | Not located: no `AUTO` badge string exists in `src/` or `web/src/`; the badge is drawn from skin sprites in the runtime | Suspected, open | — | Not settled. Needs the owner reference frame and the reference client's badge placement; the native source has no badge text to inspect |
| AUD-005 | browser | — | Reported as: page enables the presentation HUD by default while the shared default is off | **Not a defect (corrected 2026-12-27).** The page's `hudEnabled` controls the gameplay HUD overlay, which native and CLI also enable by default (`RenderConfig` uses `RendererUiConfig::reference_default()`, `enabled: true`). The compared `presentationEnabled` is the intro/ending master, a different setting, already off | Closed, no change | — | `src/render.rs`, `src/render_ui.rs`, `src/main.rs` test `direct_cli_hud_uses_reference_default_and_no_ui_remains_explicit`. The shared schema has no entry for the HUD switch itself |
| AUD-006 | browser | Low | Fast HUD is labelled Experimental in one place and Stable in another | Schema stability was `stable` and the Experiments panel badge read `Stable`, while the page option and native UI say Experimental | Fixed | — | `web/src/lib/renderer/fast-hud-labels.test.ts`; `settings-schema.test.ts` and `experiments-panel.test.ts` pass; full `npm test` 223/223 |
| AUD-007 | browser | Medium | Replay touches are not drawn on the WebGPU bitmap preview path; export asks for the CPU backend | Overlay composites only RGB frames; `presentPreviewFrame` (direct WebGPU) bypassed it silently | Fixed | — | `client.ts` forces the CPU RGB path while the overlay is enabled and makes direct presentation fall back. `replay-touch-preview.test.ts` (source wiring). Not verified in a browser; WebGPU preview with touches now uses CPU raster, which costs speed |
| AUD-008 | browser, native | Medium | A nested unknown field in a saved profile (for example `config.ui.future_flag`) is accepted and then dropped on the next save. Only top-level keys are checked | Unknown-field check covers the top-level config object only (`config_profiles.rs`) | Fixed | — | `config_profiles.rs`: the unknown-field check now recurses and compares stored keys with the typed config's round trip (the `presentation` subtree is excluded because it accepts camelCase aliases). `nested_unknown_config_fields_are_refused_not_silently_dropped` was the reproduction and is no longer ignored; `profiles_missing_optional_nested_fields_still_load` covers older profiles. Limitations: a profile from an older version containing a nested key that was later removed is now refused on load, not kept; removals since profiles were added were checked for config-tree fields, not exhaustively. Unknown keys inside `presentation` are not checked |
| AUD-009 | native | High | An unreadable or newer `workspace_preferences.json` is replaced by defaults on the next preference save, which destroys saved workspaces. Onboarding already blocked writes in this case | GUI did not record the load failure as a write block | Fixed | — | `gui::tests::unreadable_workspace_preferences_are_never_overwritten` passes. Writes stay blocked until restart; the load error remains visible |
| AUD-010 | native, browser | Low | `HTTPS://` or `Http://` chart URLs were rejected as an unrecognized prefix | URL scheme matched case-sensitively (`chart_acquisition.rs`) | Fixed | — | `chart_acquisition::tests::parse_chart_reference_scheme_is_case_insensitive_and_never_panics` passes, including non-ASCII input |
| AUD-011 | browser | Medium | Suspected: after the renderer worker reports a fatal `onerror`, later requests can wait forever with no error | `RendererWorkerClient` rejects pending requests on `onerror` but does not mark the worker failed or terminate it (`client.ts`) | Fixed | — | `web/tests/renderer-worker-client.test.ts` reproduces both hangs with a fake worker that stops replying after `onerror`. The fix terminates the worker on `onerror` and rejects later requests. Behaviour change: any worker `onerror` now ends the client for good, not only the requests in flight. Not reproduced with a real browser worker; whether a live worker reports fatal errors is unverified |
| AUD-012 | native | Low | Suspected: a holder whose profile lock was judged stale can delete a lock now owned by another process when it drops | `StoreLock::drop` removes the path without checking ownership (`config_profiles.rs`) | Fixed | — | `config_profiles::tests::stale_lock_holder_does_not_delete_successor_lock` reproduced the wrongful removal before the fix. Lock files now carry a per-acquisition token and are removed only while they still hold it. Limitation: the check and the remove are not atomic, though the window is very small. `job_manager.rs` has a separate `StoreLock` that is not changed |
| AUD-013 | native (headless `render-config --json-events`) | Medium | Ctrl+C during `render-config` ended the process without the documented `cancelled` event or exit code 130 (`docs/HEADLESS_EXPORT_API.md` sections 3 and 5). Confirmed by source inspection: the only Ctrl+C handler is in `admin run`, and the render-config path used the uncontrolled export entry point | No cancellation token reached the CLI export, and nothing forwarded Ctrl+C to one | Fixed | uncommitted | `main.rs`: the first Ctrl+C requests cooperative cancellation; a second exits 130. A typed `Cancelled` maps to a `cancelled` event and exit 130. Test: `video_export::tests::export_cancelled_before_start_returns_typed_cancellation_without_io`. Limitations: no live Ctrl+C was sent (no safe headless console-signal fixture on this host), so the signal path and staging-file removal after mid-export cancellation are unverified. The human `render-video` command has no Ctrl+C handler |
| AUD-014 | native, headless | Low | An unset engine, resources or level was reported as `engine input is missing or not a file: ` with nothing after the colon | An empty `PathBuf` was displayed as an empty string (`render.rs`, `validate_export_inputs`) | Fixed | uncommitted | Test: `render::tests::unset_export_input_is_reported_as_not_set_rather_than_an_empty_path`. The similar wording in `gui.rs` (about line 2922) was not changed and was not checked for empty paths |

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
