# v1.2.0 continuation record

Snapshot of 2026-12-27. Check the repository and CI before trusting it.

- Scope and acceptance: `CAMPAIGN_TRACKER.md` (v1.2.0 amendments at the end).
  Other ledgers: `APPLICATION_AUDIT.md`, `PERFORMANCE_LEDGER.md`,
  `RENDERER_UI_FEATURE_PARITY.md`.
- Authorized: commit and push to `dev`; merge to `main` after acceptance; then
  publish v1.2.0 and start the post-v1.2.0 campaign. No other releases or tags.
- Pushed code: `dev` at `7116a41` (combo clipping, web fixes, replay decoder,
  overlay intro/AP timeline); the commit carrying this record holds docs only.
- Uncommitted, browser parity (finished; 207 web tests and svelte-check passed;
  five later watermark tests run alone): `+page.svelte`, `ExperimentsPanel.svelte`,
  `renderer/components/`, browser adapter/client/worker/export, settings schema,
  replay loading, hardware default, and their tests. Commit together with the
  Svelte desktop work because `+page.svelte` imports `DesktopRenderer.svelte`.
  Watermark controls stay disabled until `renderer:wasm` is rebuilt.
- In progress: browser checkpoint seeking (`src/watch_runtime*`, renderer-core
  `renderer.rs` and `tests/checkpoint_seek_*`) and Svelte desktop
  (`src/svelte_ui.rs`, `DesktopRenderer.svelte`, desktop adapter/transport,
  `docs/EXPERIMENTAL_SVELTE_UI.md`). Unvalidated; after an interruption, inspect
  the tree and do not assume they completed.
- Not done: rendered and audio-sync verification of the new AP ending,
  `CHART_PRESENTATION_SPEC.md` update, Testing VM completion, performance
  measurements, application audit, egui gaps, cross-frontend acceptance, merge,
  certification, publication.
- Leave alone: `web/static/nse/manifest.json`, `scripts/__pycache__/`, and
  Gemini's campaign and watchdog.
- Resume with: "Continue the v1.2.0 campaign from docs/CONTINUATION.md."
- Recovery timer: session-only job `043f39fe`, 2026-12-27 04:03 EST (09:03 UTC).
- VM semantics/conformance/performance amendment registered (VM-* rows in the tracker); Testing VM audit (Phase 1) assigned first. No VM timing until the host is quiet.
- Owner, 2026-12-27: worker cap is now 3 (was 5). Do not stop running workers;
  start a new one only when fewer than 3 are active.
- The VM workstream adds to, and does not replace, the application-wide
  performance campaign.
- VM target is Sonolus v1.1.5 (VM-V-* rows), not v1.1.4.
- Owner: never take control of keyboard, mouse or foreground desktop without
  permission. Use headless/background automation; queue foreground-only tests
  and notify the owner first. Pass this to every worker that launches anything.
- Owner, 2026-12-27, subagent-first: Haiku workers do investigation,
  implementation, tests, profiling, parity and docs; Sonnet orchestrates,
  reviews actual changes, integrates and owns Git and release. Sonnet implements
  only when workers fail or cannot run, or delegation costs more than the fix.
  Max three workers, narrow scope, explicit file ownership, concise evidence-based
  reports; refill free slots; do not start large work when quota is low.
- Goal (owner `/goal`): finish every applicable criterion, publish and verify
  v1.2.0, then activate the post-v1.2.0 campaign. Stop only for genuine blockers.
- Queue for free slots: AP ending rendered and audio-sync verification; review
  and integration of browser parity; renderer WASM rebuild after checkpoint.
- Owner, 2026-12-27, non-blocking verification: see the amendment at the end of
  CAMPAIGN_TRACKER.md. Next free worker writes docs/OWNER_VERIFICATION_GUIDE.md
  (include scratchpad QUEUED steps for Svelte) and aligns release instructions
  (OPERATIONS.md, release notes); a later one implements the Svelte gaps.
- Pushed through `43240ae` (Svelte IPC, browser parity, Testing VM 182/191).
  Running: checkpoint seeking, AP ending verification, egui parity.
- Owner confirmed 2026-12-27: waiver authorized for v1.2.0 if certification
  cannot be completed; disclose it in release notes (tracker has the detail).
- Queued VM task: label each of the 22 new Testing VM instructions as
  independent evidence or production-derived assumption in the audit and matrix,
  and report conformance counts separately (random generator constants, time
  origin, boundary, instance ids, interpolation are suspect).
- Owner, 2026-12-27: build-resource, process-ownership and recovery amendment
  (end of CAMPAIGN_TRACKER.md). Put it in every worker brief.
- Cleanup is periodic (tracker). Open items: flaky typography cache test on
  Windows CI; browser `setPresentation` passes intro duration as legacy duration
  (`browser-adapter.ts:261,:275`); AP ending audio ~6 ms early (cause unknown);
  hung checkpoint test PID 14296 awaits owner.
- PID 14296 had already exited; lock clear. Still find why
  `checkpoint_tests::restored_checkpoints` hung before retrying, with timeouts.
- Queued: investigate the ~6 ms AP audio offset (mixing, sample rounding,
  encoder priming, mux timestamps or measurement method); no compensation
  without an established cause.
- Cleanup pass 2 done; kept web.zip, assets.zip, release-acceptance tar and
  artifacts/.
- Owner, 2026-12-27: VM modification scope amendment (tracker and VM audit).
  Include it in every VM worker brief.
- Done: checkpoint seeking (renderer-wasm rebuilt), egui parity, owner
  verification guide, AP audio cause. Open: exact checkpoint byte accounting and
  native offline cache epoch check need owner approval (`src/runtime/memory.rs`,
  `src/offline.rs`). Running: VM evidence labelling, Svelte feature gaps.
- Owner approved the memory accessor and offline.rs epoch check (worker
  assigned); small supporting infrastructure changes need no separate approval;
  AP audio limitation accepted.
- Svelte gaps committed. Queued: desktop durationSeconds via a pub(crate)
  probe helper in video_export.rs (covered by standing authorization), preview
  audio and real-time playback in the shell. Application audit assigned.
- Post-v1.2.0 campaign is now the v1.2.1 campaign (amendment in its spec and
  tracker); publishing v1.2.1 needs separate authorization.
- NEXT free slot (owner request, read-only, report before any implementation):
  audit (1) a reusable external backend API: loading, sessions, frames, preview,
  playback/seek, preview audio sync, export submit/progress/cancel/errors,
  config/profiles/experimental, CPU/GPU selection, disposal; separate
  AppService, Rust library, browser WASM, desktop IPC, headless CLI protocol and
  externally accessible APIs; can an independent frontend use it without
  reimplementing rendering? (2) watermark policy: app options default /
  custom+default / none; API options default / custom+default / custom only /
  none; no hidden or mandatory branding; check egui, browser, Svelte, CLI,
  headless, Rust/WASM by actual rendering; typography, placement, scaling, export
  consistency. Classify each as implemented+verified, partially verified,
  incomplete or absent, with paths, fields, test evidence and v1.2.0/v1.2.1
  coverage.
- v1.2.1 also has a legacy subsystem audit and consolidation workstream
  (PV-LA rows); not before the activation gate.
- Watermark consolidation is v1.2.0 scope (WM-* rows), assigned. External
  backend API is v1.2.1 (PV-API-* rows).

- NEXT free slot: CI trigger optimization (tracker). Known cause: ci.yml sets
  INPUTS_INTEGRATION for dev/main refs, so every push there classifies as ALL,
  and the concurrency group cancels in-progress branch runs. Until fixed, hold
  docs-only pushes while a run is active.

- Queued after CI trigger optimization: build information display (tracker).
- Firefox export performance is not yet diagnosed (ledger B1; the Firefox
  harness records no export timing). Performance work starts with adding that
  timing, headless, then measuring on a quiet host.
- Slot order (owner, 2026-12-27): 1) CI trigger fix; 2) open-criteria
  reconciliation (update existing trackers, no new tracking system): classify
  completed / partial / actionable / environment-limited / deferred / waived /
  excluded from real commits, tests and evidence; group into work packages
  traceable to original rows; separate implementation from documentation,
  procedural and verification items; identify the critical path to publication;
  implementation alone is not verification; no new gates. 3) build information,
  Svelte remainder, performance.
- Checkpoint invalidation and accounting committed. Renderer WASM rebuild is
  pending until the watermark and VM work is committed. CI trigger worker is
  running; reconciliation takes the next free slot.
- Owner request 2026-12-27, queued for the next free worker slot (within the VM
  audit, no new gate): re-audit the 30 `independent` entries. Per entry record
  which of these it has: independently built expected values, official
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  so far); exact sources, assumptions, edge cases covered, limits. Production /
  Testing VM agreement, duplicated algorithms or expectations copied from
  production do not count. Downgrade unsupported entries. Most arithmetic and
  trigonometry entries cite only mathematics, so check them against the binary.
- Owner clarification 2026-12-27: performance and VM work run now, not after
  release (tracker). This overrides any "non-gating, run later" reading of the
  critical path. Next free slots, in order: Firefox export timing instrumentation
  (first performance step; measure only when the host is quiet), then application
  defects AUD-008/011/012, then the next VM gaps from the 30-entry re-audit.
- Owner approval 2026-12-27: binary-level investigation of the whole official
  1.1.5 instruction set (tracker VM-BIN-01..12). Same Haiku worker as the
  30-entry audit; if replaced, resume from the audit's progress table, the matrix
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  and math; B3 easing; B4 memory reads, Set family and block operations; B5
  control flow and stack; B6 random, judge, time, beat, timescale, streams; B7
  draw, particle, audio, spawn, debug and export; B8 the rest and the nine
  missing. Sonnet reviews each batch before its classifications are accepted.
- Owner documentation policy 2026-12-27: maintenance procedure is in
  REFERENCE_VM.md. Before writing any VM documentation, commit message or source
  comment, read docs/investigation-notes/ (local only). Pushing to the public
  repository is on hold until the owner decides how to handle affected material.
- mv_pipeline CPU/WGPU test: fails locally on every commit that has it
  (2026-10-03 onwards); the pixel is the owner-waived 1-step rounding difference
  recorded in the tracker. Threshold unchanged. Known limitation, not a release
  blocker.
