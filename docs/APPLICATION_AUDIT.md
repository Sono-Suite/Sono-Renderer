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