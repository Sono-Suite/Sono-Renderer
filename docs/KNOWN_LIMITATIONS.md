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
- AMD Radeon DCC color-target corruption: **fixed on Vulkan** (`0/900` flips,
  `10/10` E2E deterministic) by dropping unused `TEXTURE_BINDING`/`COPY_DST`;
  **AMD hardware DX12** still shows `1/200`–`3/200` driver/silicon flips even
  on fresh textures (WARP software DX12 is `40/40` deterministic).
  `WGPU_BACKEND=vulkan|dx12|gl` is now honored.
- `coconut-next-sekai-1@v3` particle `start > 1.0`: official Sonolus v1.1.5
  `ParticleSystem` copies `Start`/`Duration` verbatim with no `[0, 1]` check;
  our `src/formats.rs` still warns and skips 18 effects in `Compat` / rejects
  in `Strict` pending test-expectation update.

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

- Live GitHub prereleases
  [`v1.0.3-preview.6`](https://github.com/Sono-Suite/Sono-Renderer/releases/tag/v1.0.3-preview.6)
  (`4f51a67f9829eb1ce5d0a766568a57d75bc127ac`; `ci.yml`
  [`50522970485`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50522970485)
  `6/6`, `release.yml`
  [`50524911327`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50524911327)
  `7/7`) and
  [`v1.0.3-preview.7`](https://github.com/Sono-Suite/Sono-Renderer/releases/tag/v1.0.3-preview.7)
  (`903e7818579a1a299da05366ed780416998c618b`; `isPrerelease: true`,
  `isDraft: false`, 12 attested assets; `ci.yml`
  [`50535796625`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50535796625)
  `6/6`, `release.yml`
  [`50537831840`](https://github.com/Sono-Suite/Sono-Renderer/actions/runs/50537831840)
  `7/7` incl. `publish` `155950593159`) are published with full Windows
  installer (`126,706,283` B), Windows portable ZIP (`130,574,104` B), Linux
  tarball (`131,673,232` B), standalone `web-node.zip` (`77,361,746` B),
  checksums, and manifests. True single-`.exe` zero-setup now embeds
  `next-sekai-engine.zip` (`2.19.0`), `next-sekai-skin.scp` (`v4`),
  `next-sekai-defaults.scp` (`effects@v5`, `particles@v3`, `backgrounds@v2`,
  `6,653,575` B, SHA-256
  `0734dc5cf5ad522fd2d7a36c10a0b5492f5b0708e30c2c71b27d45392bd363ac`), and the
  Presentation Pack (`6da6e312f308`), and the silent graceful-disable fallback
  has been removed (`src/offline.rs`, `src/compatibility.rs`). Real
  1,200-frame 1080p60 E2E video export (`Baumkuchen x Retry Now`, full stack:
  UI + particles + SFX + BGM + FFmpeg `ultrafast`, `AMD Radeon(TM) Graphics /
  Vulkan`) measured `Runtime UI` `81.696 s -> 9.586 s` (8.52×), total E2E
  `95.25 s -> 21.246 s` (4.48×), Render FPS `13.37 -> 67.1 FPS` (5.02×), with
  `0` CPU pixel diffs vs `HEAD`. Linux application feature parity (physical
  display/audio, UI-enabled export, bare-metal GPU), ARM64 Android runtime
  differential, intermittent AMD Vulkan alternate-hash investigation, and
  external deployment-origin HTTP cache checks remain open; Ubuntu 24.04 LTS is
  the acceptance baseline. macOS is outside the current support target. Windows
  installers are unsigned, and packaged assets still require a documented
  redistribution-rights review. (The earlier `v1.0.3-preview.1` workflow
  failure on `examples/watermark_validation.rs:165:5` `E0061` is resolved.)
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
