# Current limitations

This page describes the checked-in implementation and known validation gaps.
Historical audits remain available in the [feature audit](reports/follow-ups/FEATURE_EXISTENCE_AUDIT.md),
[release-candidate certification](reports/audits/RELEASE_CANDIDATE_CERTIFICATION.md), and
[Follow-up #48 convergence report](reports/follow-ups/SONO_RENDERER_FOLLOWUP_48_CONVERGENCE.md).
A feature being present in code does not mean that every engine, device,
workflow, or packaged build has been validated.

## Renderer and charts

- Sono-Renderer renders through `EngineWatchData`; it does not implement the
  Sonolus client's interactive Play or Preview modes. The desktop **Program
  Preview** is a still-frame Watch render.
- Sono-Renderer accepts the optional Watch memory-length fields
  `entityMemoryLength`, `entityDataLength`, and `entitySharedMemoryLength`, with
  defaults 64/32/32. The live Engine Watch Data schema omits these fields, but
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  has none of them. The renderer parser defaults therefore match the v1.1.5
  data-model metadata. JSON serialization and allocation semantics remain
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  actually version 1.1.4/build 16. Static comparison of the official
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  methods relative to 1.1.4, so v1.1.5 out-of-range read/write behavior remains
  `PARTIAL` pending versioned semantics and runtime comparison. Commit
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  (`ExportValue` in `src/runtime.rs`, float `CallbackOrder(f32)` matching .NET
  `Single.CompareTo`, audio `last_play` loop guard `if !looping`, and
  `f64::from(10.8_f32)` `LevelOption` assertion). Commit
  `5d14c16651f8b25594083c64f176dc10c02a696c` on `dev` (CI run
  [`50475151936`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50475151936),
  `6/6` `success`) landed all 5 remaining official Sonolus v1.1.5
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  (`4004`, `LevelWatchContext+885`) preprocess-only (),
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  `value`, `LevelWatchContext.StreamSet` (`LevelWatchContext.txt:8577`) no-op
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  `fmodf(fmodf(lhs, rhs) + rhs, rhs)`, and `RandomInteger`/`Random`
  () Unity.Mathematics
  xorshift32 PRNG + `saturating conversion`/`+Inf -> i32::MIN`. analysis output is not
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  and [conformance matrix](CONFORMANCE.md). The renderer's 256 MiB allocation
  safeguard is a project limit, not a Sonolus limit.
- Watch semantics remain incomplete for some engines. Stack operations,
  `Random`/`RandomInteger`, and mutable `StreamSet` now align with the
  Additional compatibility research, detailed investigation records and supporting evidence are maintained in the local TestingSuite workspace and are not included in the public repository.
  but lack an ARM64 Android runtime differential; seeding/state lifecycle
  and historical version applicability remain unverified. Set Watch
  Compatibility to Strict to reject compatibility-approximated operations,
  or use the default Permissive policy to run them with one warning per family
  per render job. Replay stream data can be attached through the Watch/offline
  frame APIs. Curved Draw operations use a tessellated CPU/GPU path but have
  not been pixel-compared with a real Sonolus client in both render modes.
  Check the compatibility report before relying on an unfamiliar engine.
- Chart Studio is retained in source but has no route in the default desktop
  navigation. Its guide describes implementation available to builds that
  register the workflow. It has a generic structural/raw editor for supported
  canonical LevelData and can preserve unknown JSON fields through
  export/reimport. It is not an engine-specific spatial chart editor and
  cannot infer gameplay semantics or entity relationships from compiled Watch
  behavior. Rich authoring requires an optional content-matched declarative
  schema; no engine-authored rich schema is bundled. Runtime compatibility
  remains a separate question. The renderer can still be used directly with
  engine, level, resources, and music without opening Chart Studio.
- Sono-GCC is optional and compiles only eligible regions on supported
  Windows toolchains. It requires `rustc` for native compilation and can fall
  back to the Watch VM. The VM remains the semantic reference. GCC is not
  guaranteed to make a complete render faster.

## Presentation Studio

Presentation Studio is retained in source but has no route in the default
desktop navigation. Its detailed guide describes the optional editor
implementation, not a standard desktop workflow.

- A composition can use rendered gameplay as ordinary video, but it cannot
  embed a live Watch session or bind authoritative Watch state directly.
- Masks are limited to the implemented rectangle and ellipse primitives;
  freeform paths and mask combinations are not available. Blend modes beyond
  normal alpha, several advanced transitions, rich text spans, and some of the
  advanced style controls requested in Follow-up #37 are not implemented.
- Template responsiveness uses normalized/scaled layout rules and a
  full-canvas cover rule; it is not a general constraint or breakpoint system.
  Review portrait layouts manually, especially inset and multi-view designs.
- The NLE compositor uses FFmpeg filters and project media. Preview and export
  integration tests pass, but a human-operated desktop editing/export session
  has not been certified in this review.

## Audio, tempo, and subtitles

- Microphone recording is implemented, but real-device enumeration, operating
  system permissions, hot-plug, long-duration drift, and packaged-device
  capture were not verified in this review. Speaker monitoring is not
  implemented. Captures stay local and begin only after an explicit action.
- Automatic subtitles use an optional local Whisper-compatible runtime and
  model. Pinned runtime installation is implemented for Windows and Linux
  x86-64; the Linux Ubuntu 24.04.5 WSL2 install path has passed its live
  download/extraction/version check. No model is bundled by default. Linux
  model installation, real-speech accuracy, multilingual behavior, and
  packaged inference remain unverified. No cloud upload is performed by this
  local transcription path.
- Tempo analysis is available, but it has not been validated against a labeled
  real-song corpus and does not claim reliable variable-tempo mapping for all
  music.
- yt-dlp acquisition is optional and requires an explicit URL workflow and
  network access. It is not needed to import local files.

## Localization and hosted administration

- Localization infrastructure and ten release catalogs exist, but the
  application is not fully localized. Most secondary screens, dialogs,
  inspector text, errors, help, and accessibility labels remain English;
  translations are not fully human-reviewed or visually certified.
- The optional hosted admin console reports Windows process/system CPU,
  process working-set memory, and process I/O counters. GPU/VRAM and physical
  disk throughput remain unavailable. Non-Windows hosts report these metrics
  as unavailable. Its process log ring is bounded, secret-redacted, and only
  retained in memory while the admin-enabled process is running; it is not a
  durable general logging archive. Render-job events remain durable with job
  history.

## Installation and validation

- The native Linux x86-64 release build and archive were produced in Ubuntu
  24.04.5 LTS under WSL2, and GitHub Actions CI run
  [`50475151936`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50475151936)
  on commit `5d14c16651f8b25594083c64f176dc10c02a696c` succeeded across all 6
  jobs (`nse-engine-bundle` 29s, `windows-x86_64` **10m56s** down from 32m48s,
  `browser-renderer-wasm` 1m37s, `linux-x86_64` 4m15s,
  `browser-renderer-production (ubuntu-24.04)` 1m24s,
  `browser-renderer-production (windows-2022)` 2m24s) and uploaded all 5
  artifacts (`sono-renderer-nse-engine`, `sono-renderer-wasm`,
  `sono-renderer-linux-x86_64`, `sono-renderer-web-ubuntu-24.04`,
  `sono-renderer-web-windows-2022`). Prerelease `v1.0.3-preview.1` workflow run
  [`50476550178`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50476550178)
  **failed** (`gh release view v1.0.3-preview.1`: `release not found`):
  `release-metadata` (`155749153328`, 18s), `pinned-resources` (`155749251888`,
  23s), `linux-x86_64` (`155749369080`, 9m41s), `renderer-wasm` (`155749369137`,
  3m9s), and `web-node` (`155750267333`, 2m13s) succeeded, while
  `windows-x86_64` (`155749369076`, 9m34s) failed in
  `cargo clippy --locked --all-targets` (`examples/watermark_validation.rs:165:5`
  `error[E0061]`: missing argument #23 `Option<&Path>` to
  `FrameSession::new_configured_with_sources_and_watermark` at
  `src/offline.rs:756:12`), skipping `publish` (`155752068494`).
  Hosted CI has not yet re-run on the new uncommitted optimization wave on top
  of `5d14c16` (`render_ui.rs` + `upstream/render_ui.rs` + `renderer.rs` cached
  validation & O(N) isolation groups, `gpu_render.rs` `PACK_RGB_SHADER`,
  `webgpu.ts` reusable `rgbBuffer`, `Navbar.svelte` 0 warnings,
  `src/runtime.rs` `QuadInverse` CPU rasterizer 2.48x faster,
  `CompiledWatchGraph` `Const`/`GetConst`/`SetConst` 1.80x / 4.46x cumulative,
  rebuilt WASM
  `daafcd2278d7a3f309374b1632ccccec38a872bb1886071d371489a64e86d228`,
  `sono_renderer_renderer_bg.wasm` `2,986,731` bytes, SHA-256
  `0ab360102bdf0512589146ff6eb785d98ad63b956af64b0c4933530cde996b61`). Prior
  commit `b7a024692cf01c8dadbc8e6dd44f2831c7819436` also passed CI run
  [`50453538593`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50453538593)
  (`6/6`, 33m7s). Linux application feature parity (physical display/audio,
  UI-enabled export, bare-metal GPU) and prerelease publication completion remain
  incomplete; Ubuntu 24.04 LTS is the acceptance baseline. macOS is outside the
  current support target. Windows installers are unsigned, and packaged assets
  still require a documented redistribution-rights review.
- FFmpeg/FFprobe are not bundled. A Windows first MP4 export may need network
  access to obtain the pinned FFmpeg build. This review used the shared local
  add-on pair, so it does not certify first-run download or offline clean
  installation.
- No clean-machine GUI, installed GUI, microphone, Whisper-model, live yt-dlp
  URL acquisition, notification delivery, or full flagship workflow
  certification was available in this environment. Windows and Linux yt-dlp
  provider checks are unit-level only; no external URL was requested here.
- Composition recovery checkpoints are atomic and the application now prompts
  before closing with unsaved Presentation Studio edits. An abrupt crash or
  power loss can still lose edits made since the most recent checkpoint.
- The application has no crash-bundle/safe-mode workflow or project file
  association. Uninstall intentionally keeps per-user application data.

See [the feature-existence audit](reports/follow-ups/FEATURE_EXISTENCE_AUDIT.md),
[installation guidance](INSTALLATION.md), and
[release-candidate certification](reports/audits/RELEASE_CANDIDATE_CERTIFICATION.md) for
the supporting evidence and current release decision.
