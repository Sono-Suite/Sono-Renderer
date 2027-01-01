# Post-v1.2.0 specification

**Current status (2026-12-28): the activation gate has opened; v1.2.0 and v1.2.1 are
published** (checked with `gh release view`). Superseded: the earlier status
`BLOCKED_PENDING_RELEASE` (2026-12-27), which applied until v1.2.0 was published.
Also superseded: the v1.2.2 statement in the amendment below (see the note there);
the v1.2.2 scope is in [CONTINUATION.md](CONTINUATION.md).

Owner-approved roadmap for v1.2.1,
registered 2026-12-27 and subordinate to [GOAL.md](GOAL.md). Implementation,
prototyping and feature benchmarking start only after the activation gate, which
then opens automatically. Progress is tracked in
[POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md).

The campaign ends at a verified, **unpublished** v1.2.1 release candidate;
publishing it needs separate owner authorization. *Superseded 2026-12-28: v1.2.1 was
published on 2026-12-28 under the owner's 2026-12-27 authorization (see the amendment
below); this stopping point no longer applies.* Unfinished v1.2.0 VM and
performance requirements carry into this campaign with their priority and
evidence. Recovery follows [CONTINUATION.md](CONTINUATION.md); any watchdog text
below applies to whichever platform runs the campaign, using only its own timer.

## Owner amendment 2026-12-27 (later): v1.2.1 scope

v1.2.1 is authorized for publication and is limited to hardware acceleration: restore
hardware MV decoding, hardware encoding by default, experimental AMD and Intel hardware
encode and decode on by default, faster rendering, and the GPU test policy in AGENTS.md.
Everything else formerly marked v1.2.1 (FIX-01 to FIX-10, RM-01 and the carried-forward
v1.2.0 work) moves to v1.3.0. RM-02 is withdrawn: the NV12 video path is kept.
The version plan was later changed: there is no v1.2.2 work. Patch releases after v1.2.1 are allowed without limit, but v1.2.2 and later numbers are only for fixes the owner asks for after their own regression testing of v1.2.0 and v1.2.1. No patch work starts without a new owner instruction.
*Superseded 2026-12-28: the owner authorized v1.2.2 on 2026-12-28 for FIX-14, FIX-15 and FIX-17 only (see GOAL.md and CONTINUATION.md). v1.2.2 was published 2026-12-28T10:15Z (source `dbca6302`, release run `52268204309`).*

## Activation gate

All of the following, in addition to the specification's own prerequisites:

1. The current v1.2.0 campaign reaches acceptance under the non-blocking
   verification policy; no further owner confirmation is needed.
2. Current changes are reviewed and integrated.
3. The owner authorizes the v1.2.0 release.
4. The official release workflow completes successfully.
5. The published v1.2.0 release and its official assets are verified.

**Updated 2026-12-27:** the owner has pre-authorized v1.2.0 publication once its
acceptance criteria pass (gate 3), and the campaign activates automatically when
the published release and assets are verified. No further confirmation is needed.

The existing `v1.2.0` tag alone does not satisfy this gate. This campaign is
not a reason to publish v1.2.0 early.

## Owner-authorized execution amendments

The specification was written for Gemini/Antigravity. For Claude Code:

- Sonnet is the primary orchestrator, architect, reviewer and acceptance
  authority, subject to owner approval.
- Haiku workers replace Helium implementation workers.
- At most five workers are active at once. *Superseded 2026-12-27 (later): at most
  three workers; five applies only during the four-phase VM campaign (AGENTS.md).*
- Scheduling is dependency-aware and file ownership does not overlap.
- Duplicate builds, tests, benchmarks and investigations are avoided.
- The specification's quota-management and continuation principles still apply. *Suspended:
  the owner removed the scheduled-resumption rules from AGENTS.md on 2026-12-28.*
- Without verified watchdog scheduling, keep a durable continuation record.
- Do not take ownership of Gemini's existing watchdog or campaign
  infrastructure.

These change execution arrangements only. No requirement or acceptance
criterion is weakened. Completed v1.2.0 work that overlaps this specification
is reused with its evidence and not reimplemented.

## Owner amendment 2026-12-27: designated v1.2.1

*Superseded in part 2026-12-28 by the release split below: v1.2.1 is the
hardware-acceleration release only, and it is published. The bullets below are kept as history.*

This campaign is the **v1.2.1 development campaign**. All fourteen feature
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

*Superseded in part 2026-12-28: the v1.2.1 feature set and the sequence below were
replaced by the 2026-12-27 release split (v1.3.0 to v1.7.0). Kept as history.*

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

## Owner workstream 2026-12-27: legacy subsystem audit and consolidation

Additional post-v1.2.0 workstream (v1.4.0 in the release table); the fourteen feature groups are unchanged. No
work before the activation gate. The audit precedes implementation of
overlapping features, and integrates with the backend API, composition, queue,
cache, diagnostics and performance requirements instead of duplicating them.
Criteria are rows `PV-LA-*` in the tracker.

Goal: a smaller, more coherent, maintainable rendering platform, not a smaller
line count at the expense of useful functionality. Full chart editing,
general-purpose video editing, automatic transcription, voiceover workspaces and
editor-only interfaces are not priorities; reusable infrastructure inside them is
separated out, and the full legacy editors are not reactivated.

## Owner addition 2026-12-27: external renderer backend API

PV-LA-04 is expanded into the `PV-API-*` rows of the tracker, which carry the
acceptance criteria. It does not authorize a standalone SDK product beyond them.

## Owner amendment 2026-12-27: release split, then maintenance

This replaces the single v1.2.1 feature release. All fourteen feature groups and
acceptance criteria are unchanged.

*Amended by the owner, 2026-12-29: the former v1.4.0 is split into v1.4.0 (foundation)
and v1.5.0 (reliable rendering), and the releases after it move up by one. The table and
the release numbers below follow the new numbering.*

| Release | Theme | Contents |
| --- | --- | --- |
| v1.2.1 | Hardware acceleration | Restore hardware MV decoding, hardware encoding by default, experimental AMD and Intel hardware paths on by default, faster rendering, GPU test policy |
| v1.3.0 | Stabilise | VM verification, known issues, browser visual comparison, unused code, FIX-01 to FIX-10, RM-01, carried-forward v1.2.0 work |
| v1.3.3 | Patch | Custom-only watermark choice (NF-07; moved from v1.4.0 by the owner, 2026-12-30), browser watermark parity (NF-12), v3 generated background (NF-11), loading indicators and slider layout (FIX-34, FIX-35) |
| v1.3.4 | Patch | Web settings order and desktop image watermarks (NF-13), preview resume (FIX-28), MV toggle, slider names and preview buttons (FIX-37 to FIX-39) |
| v1.3.5 | Patch | Preview waits: seek and resume speed, background loading, sound effect pre-decoding (NF-14, NF-15), desktop preview button (NF-16) |
| v1.3.6 | Patch | Files load when chosen (NF-17), desktop console windows and interface lag (FIX-41, FIX-42), video seeking (FIX-43), output presets (NF-18) |
| v1.3.7 | Patch | Reload only changed files (NF-19), video-player preview controls and shortcuts (NF-20), simplified output settings (NF-21), export reuses the loaded preview renderer (NF-22), saved WebM export setting moved to MP4 once (NF-23) |
| v1.3.8 | Patch | Sono-GCC without a Rust toolchain and faster (NF-24, NF-25), optional web compiled chart logic, compiled-mode fixes (FIX-45 to FIX-50), memory growth stalls (FIX-48) |
| v1.4.0 | Foundation | Legacy subsystem audit and approved removals, shared job configuration, AUTO-PLAY badge option (NF-06) |
| v1.5.0 | Reliable rendering | 3.5, 3.4, 3.12, 3.11, 3.14, browser drag-and-drop |
| v1.5.0 (proposed) | Official-asset switch | NF-05: one opt-in setting to use ProSeka Faithful assets (see "Disabling the official Project SEKAI assets") |
| v1.6.0 | Unattended rendering | 3.1, 3.6, 3.3, 3.7 |
| v1.7.0 | Output options | 3.9, 3.2, 3.8, 3.10, loudness normalisation |
| v1.7.0 (proposed) | Generated background | NF-04: opt-in PJSK stage background generated from the cover jacket (see "Generated PJSK background") |
| v1.8.0 | Tooling and integration | 3.13, external renderer API, flash-risk report, Svelte desktop to parity and default |

Added features:

- **Browser drag-and-drop:** drop chart, audio, video, engine and resource files
  onto the renderer page, as the desktop application already allows.
- **Loudness normalisation:** optionally bring exported audio to a target
  loudness. Off by default.
- **Flash-risk report:** warn about rapid luminance flashes in a render.

- **Generated PJSK background** (owner request, 2026-12-28; release proposed as
  v1.7.0): build a Project SEKAI style stage background from the chart's cover
  jacket. Details below.

### Generated PJSK background

- **Opt-in.** Off by default; without it, background selection is unchanged.
- **Input:** the jacket that chart download already fetches, or an image the user
  chooses, which takes precedence.
- **Scheduling:** generation runs apart from rendering. It must not block the
  interface or slow frame rendering; generate once, reuse the result, and have it
  ready before an export that uses it starts.
- **Failure:** report it and keep the normally selected background.
- **References** (read 2026-12-28; no code or artwork copied):
  [UntitledCharts/pjsekai-background-gen-pillow-upd](https://github.com/UntitledCharts/pjsekai-background-gen-pillow-upd)
  (Python, GPL-3.0, v1 and v3 stage styles, after `sevenc-nanashi`'s Rust
  generator) and
  [SweetSea-ButImNotSweet/pjsekai-bg-generator](https://github.com/SweetSea-ButImNotSweet/pjsekai-bg-generator)
  (TypeScript, GPL-3.0).
- **Code (owner, 2026-12-28):** write an independent implementation; do not port
  or copy the GPL-3.0 code.
- **Artwork (owner, 2026-12-28):** use the existing stage frame and mask artwork.
  The feature stays explicitly opt-in, and the artwork must be easy to withdraw:
  keep it in its own directory with its source and credit recorded, so that the
  renderer builds and works without it. Its original source is not yet
  established.

### Disabling the official Project SEKAI assets

Owner request, 2026-12-28; release proposed as v1.5.0.

- One setting, in both desktop and browser, replaces the official assets with
  ProSeka Faithful ones. Off by default.
- Images come from `proseka-faithful/`; default skin, sound effects, particles and
  background come from ProSeka Faithful 0.8.4. The owner has its collaborators'
  permission; some assets inside are doubtful and must be checked before use.
- With the setting on, no official asset may be loaded silently. Where there is
  no replacement yet, including images identical in both sets, list it and leave
  it out or draw our own.
- Packaging must include what the setting needs, and must also be able to build a
  release without the official assets at all.

Optional, only if convenient and never holding up a release: reduced motion in
the browser (v1.5.0), video chapter list (v1.7.0), command-line shell completions
and a translation review round-trip (v1.8.0). The browser Levels page is for the
owner's own charts: do not change it for any of this.

Removals approved by the owner (the v1.4.0 audit; confirm no remaining
users first, and keep anything another feature needs):

- the unused Intel/AMD D3D12 video encoder (`src/d3d12_video_encode.rs`); *it is removed in
  v1.3.0, not at the v1.4.0 audit (decided 2026-12-28; confirmed unused)*;
- Chart Studio's editing tools, keeping the parts other features reuse.

The Svelte desktop interface is **kept**. The owner intends it to become the
default desktop interface eventually, for easier configuration and web
development shared between browser and desktop. Share new interface work between
them where practical from v1.4.0, and switch the default only after feature parity
is verified (v1.8.0, owner, 2026-12-29).

Deferred items: make the intro and AP ending, and 4:3 rendering, fully supported
after the owner's visual check; accept replay touch display after one look at a
real replay; arbitrary-resolution scaling stays experimental. Hardware waivers
cover testing only: keep the support and describe it as untested.

Each release is prepared and verified on its own and needs separate owner approval
to publish. No work starts without a new owner instruction. The owner may stop
after any release. After the last one the project is in maintenance: upstream
Sonolus updates, bug fixes and justified performance work.

**Reading note for the verbatim text (added 2026-12-28; the text below is unchanged).**
The owner's wording "Preserve CPU, WGPU and browser rendering parity where applicable"
(and the similar parity lines in the verbatim section, including its line about
"Preserve CPU, WGPU and browser rendering parity") is governed by the GPU policy in
AGENTS.md (owner, 2026-12-27, permanent). GPU output need not match CPU output pixel
for pixel; the deterministic CPU rasterizer is the reference; GPU tests guard only
against catastrophic faults. Read parity requirements under that policy.

## Supplied specification (verbatim)

Everything below this line is the owner's text, unchanged.

---

Sono-Renderer — Post-v1.2.0 Final Feature Development Campaign

1. Objective

Complete the remaining substantive features required to establish Sono-Renderer as a mature, comprehensive, engine-agnostic rendering utility.

This campaign is intended to conclude major feature development. Following completion, Sono-Renderer should primarily enter maintenance mode, with continued upstream compatibility, bug fixes, reliability improvements and justified performance optimizations.

Do not manufacture additional requirements, introduce speculative infrastructure or expand the project into an engine development platform, chart editor or nonlinear video editor.

2. Prerequisites

Before beginning implementation:

* Verify that v1.2.0 has been successfully released and its official release assets are published.
* Read AGENTS.md and all relevant architecture, compatibility, testing and implementation documentation.
* Inspect the current repository, existing implementation, recent commits, release history and outstanding defects.
* Preserve all completed v1.2.0 work and acceptance evidence.
* Audit every requirement below against existing functionality.
* Do not reimplement functionality that already satisfies its requirements.
* Identify partially implemented functionality and complete only the missing portions.
* Establish a dedicated post-v1.2.0 campaign tracker containing every requirement in this specification.
* Record the baseline commit, existing test results and known limitations.
* Do not modify historical releases or tags.

If v1.2.0 has not been successfully published, do not begin this campaign.

3. Approved feature requirements

3.1. Batch rendering

Implement or complete a persistent batch rendering workflow.

Requirements:

* Multiple queued rendering jobs.
* Independent chart, engine, resource and rendering configurations per job.
* Queue persistence across application restarts.
* Job ordering and prioritization.
* Pause, resume and cancellation controls where technically supported.
* Retry failed jobs without restarting successful jobs.
* Scheduled and unattended rendering.
* Completion and failure notifications.
* Accurate per-job and overall progress.
* Stage-specific progress reporting.
* Estimated completion times and rendering throughput.
* Clear failure reporting and recovery options.
* Appropriate resource and concurrency limits.

Reuse the existing job management infrastructure wherever possible. Do not introduce distributed rendering or remote worker infrastructure.

3.2. Compositing-ready export

Provide outputs suitable for external professional video editing and compositing applications.

Requirements:

* Transparent background rendering.
* Correct alpha-channel preservation.
* Alpha-capable video formats and codecs.
* Numbered image sequence export.
* PNG, TIFF, EXR and other justified image formats where supported.
* Separate gameplay, background, HUD and other render layers where technically feasible.
* Correct preservation of blending, ordering and compositing semantics.
* Separate audio stems.
* Consistent frame numbering, timing and synchronization across exported layers.
* Explicit straight-alpha and premultiplied-alpha handling where relevant.

Do not claim that separately exported layers reproduce the original composition when engine-specific blending or draw ordering makes this impossible.

Do not implement an internal compositing editor or NLE.

3.3. Portable projects

Implement self-contained, transferable and reproducible rendering projects.

Requirements:

* Preserve chart and engine information.
* Preserve required resource identities and hashes.
* Preserve rendering, audio, presentation and export configurations.
* Include required resources where redistribution is permitted.
* Support offline rendering when all required resources are available.
* Support importing and exporting portable projects.
* Validate project integrity.
* Detect missing, corrupted or incompatible resources.
* Preserve engine and renderer version information.
* Support project format versioning and migration.
* Reopen previous render history entries with their original configurations and resource identities.
* Support reproducibility across machines and supported platforms where technically possible.
* Clearly distinguish configuration reproducibility from guaranteed pixel-identical output.

Do not silently redistribute restricted assets, substitute incompatible engines or claim exact reproducibility when required historical resources are unavailable.

Reuse existing manifest, resource acquisition and hashing infrastructure.

3.4. Render preflight

Implement comprehensive validation before expensive rendering operations begin.

Requirements:

* Missing chart, engine and resource detection.
* Engine compatibility validation.
* Rendering configuration validation.
* Hardware capability detection.
* Encoder and decoder availability detection.
* Supported codec, container and pixel-format validation.
* GPU and rendering backend compatibility checks.
* Estimated output file size.
* Estimated temporary storage requirements.
* Available disk space validation.
* Output directory and permission checks.
* Detection of incompatible export settings.
* Actionable errors and warnings.
* Clear distinction between blocking errors and non-blocking warnings.

Preflight should prevent avoidable failures without unnecessarily preventing valid advanced configurations.

3.5. Render presets

Implement reusable rendering configurations.

Requirements:

* Save, edit, duplicate and delete presets.
* Import and export presets.
* Compare configurations and identify differences.
* Version and validate preset schemas.
* Preserve compatibility with existing configurations.
* Support configurable automatic output naming.
* Support naming variables such as chart title, difficulty, engine version, playback speed, resolution, frame rate and export format.
* Sanitize filenames and handle naming collisions.
* Provide useful default presets without restricting custom configurations.

Avoid duplicating existing profile or settings systems. Consolidate shared functionality where appropriate.

3.6. Resumable exports and crash recovery

Implement reliable recovery from interrupted rendering operations.

Requirements:

* Persistent runtime checkpoints.
* Segmented encoding where necessary.
* Recovery after application termination, system restart or rendering failure.
* Validation of checkpoint and segment integrity.
* Preservation of engine state, simulation timing, audio timing and resource identity.
* Correct handling of variable-speed rendering.
* Correct handling of presentation sequences.
* Correct handling of MV synchronization.
* Correct handling of replay rendering.
* Safe assembly of completed encoding segments.
* Detection of incompatible configuration changes.
* Restoration of unsaved application and project configurations where feasible.
* Safe mode for recovery from invalid GPU or experimental settings.
* Cleanup of abandoned temporary files without deleting recoverable jobs.

Recovered output must not contain duplicated frames, missing frames, audio discontinuities or invalid presentation timing.

If a codec or export configuration cannot support reliable recovery, clearly communicate that limitation instead of presenting unsupported functionality as complete.

Reuse existing runtime checkpoint infrastructure.

3.7. Arbitrary frame and thumbnail export

Implement direct export of any specific rendered frame.

Requirements:

* Select a frame by frame index or timestamp.
* Clearly distinguish chart time from output time where playback speed or presentation sequences affect timing.
* Export at a user-selected resolution.
* Correctly reconstruct engine state at the requested timestamp.
* Preserve gameplay, HUD, particles, background, MV, presentation and watermark behavior.
* Support transparent image output where applicable.
* Support justified image formats.
* Avoid encoding the entire video merely to obtain one frame.
* Reuse existing seeking and checkpoint infrastructure.
* Verify that exported frames match the corresponding full-render frames within applicable correctness requirements.

This is a rendering feature, not a thumbnail design editor.

3.8. Expanded rendering and export options

Expand output flexibility without sacrificing rendering correctness.

Requirements:

* Additional justified video codecs.
* Additional justified containers.
* Additional pixel formats.
* Higher bit-depth output where supported.
* Lossless and visually lossless export options.
* HDR output where the rendering and encoding pipeline genuinely supports it.
* Explicit color space, transfer function, matrix and color-range handling.
* Correct alpha handling.
* Spatial supersampling.
* Configurable downsampling.
* Engine-aware temporal supersampling and anti-aliasing.
* Engine-aware motion blur using actual subframe evaluation where feasible.
* Appropriate hardware acceleration and software fallback.
* Clear capability detection and unsupported-configuration reporting.

Do not label ordinary SDR content as HDR merely by changing metadata or encoding it at a higher bit depth.

Temporal sampling must not introduce additional unintended simulation side effects, duplicated audio events, altered scoring or nondeterministic engine behavior.

Maintain strict rendering behavior when these optional enhancements are disabled.

Do not implement native 3D rendering, programmable shaders or a custom graphics engine.

3.9. Audio-only export

Implement audio rendering independently of video encoding.

Requirements:

* Export fully mixed audio.
* Export isolated BGM.
* Export engine-generated sound effects.
* Export separate audio stems.
* Support separate audio tracks or multichannel configurations where appropriate.
* Support justified audio codecs and containers.
* Preserve playback speed and pitch configuration.
* Preserve presentation audio and timing.
* Preserve engine-generated audio events.
* Maintain rational sample timing and synchronization.
* Avoid unnecessary GPU rendering and video encoding.
* Verify output against the corresponding audiovisual render.

Do not assume that every engine exposes independently separable audio categories.

3.10. Custom FFmpeg profiles

Implement advanced user-defined encoding profiles.

Requirements:

* Configurable FFmpeg encoding arguments.
* Reusable custom profiles.
* Import and export support.
* Encoder and container compatibility validation.
* Clear reporting of invalid or unsupported arguments.
* Safe default configurations.
* Preview of effective encoding configuration.
* Compatibility with existing export presets and batch rendering.
* Preserve cancellation, progress reporting and error handling.
* Clearly identify configurations incompatible with direct hardware encoding or resumable exports.
* Prevent shell injection and unintended command execution.

Treat this as an advanced feature. Do not make ordinary rendering workflows dependent on manual FFmpeg configuration.

3.11. Resource cache management

Implement comprehensive resource cache controls.

Requirements:

* Inspect cached resources.
* Report cache size and storage usage.
* Identify resource types and identities.
* Validate cached resource integrity.
* Detect missing and corrupted resources.
* Selectively redownload damaged resources.
* Clean unused resources.
* Relocate the cache directory.
* Safely migrate existing cache contents.
* Support portable application storage where appropriate.
* Manage abandoned temporary rendering files.
* Prevent deletion of resources required by active or recoverable jobs.
* Clearly distinguish cached resources from irreplaceable project data.

Reuse existing resource acquisition, hashing and manifest systems.

Do not introduce unnecessary databases or remote cache infrastructure.

3.12. Export verification

Implement automatic and user-requested verification of completed exports.

Requirements:

* Verify output readability and container integrity.
* Verify expected video frame count.
* Verify output duration.
* Verify frame timestamps and ordering.
* Verify audio duration and synchronization.
* Verify expected codec, resolution, frame rate and pixel format.
* Verify alpha-channel and color metadata where applicable.
* Detect incomplete or corrupted outputs.
* Detect missing or duplicated frames where technically possible.
* Validate assembled resumable exports.
* Integrate verification results with batch rendering and render history.
* Clearly report verification failures and limitations.

Distinguish structural media verification from full visual correctness verification.

A successful encoder exit code alone is not sufficient evidence of a valid export.

3.13. Benchmark and render comparison mode

Implement reproducible performance and rendering comparison tools.

Requirements:

* Standardized benchmark configurations.
* Exportable benchmark reports.
* Separate simulation, rendering, decoding, encoding and total execution measurements.
* Relevant CPU, GPU and memory utilization measurements where available.
* Bottleneck identification based on measured evidence.
* Comparison between rendering backends and configurations.
* Frame-level visual comparison.
* Pixel difference visualization and numerical error measurements.
* Clearly recorded hardware, software, engine and resource versions.
* Distinguish cold-cache and warm-cache measurements.
* Distinguish startup overhead from steady-state throughput.
* Reuse existing benchmark and differential testing infrastructure.

Do not manufacture performance improvements through reduced correctness, incompatible configurations or misleading measurement methodology.

Do not enable experimental execution backends by default merely because they exist.

3.14. Diagnostic bundles

Implement exportable diagnostic information for troubleshooting.

Requirements:

* Relevant application logs.
* Renderer and engine version information.
* Operating system and hardware information.
* Rendering backend and encoder information.
* Relevant configuration information.
* Error and failure details.
* Resource integrity information.
* Relevant benchmark and verification results where available.
* Crash diagnostics where available.
* User-visible review of diagnostic contents.
* Sanitization of credentials, authentication tokens, private URLs and sensitive filesystem information.
* Explicit user-controlled export.

Do not automatically upload diagnostic bundles or introduce mandatory telemetry.

4. Permanently deferred and excluded features

The following are explicitly outside the scope of this campaign.

They are not backlog items, future milestones, hidden stretch goals or requirements to implement when other work is complete.

* Native 3D rendering.
* Programmable custom shaders.
* NSE forks.
* Other engine forks.
* Sonolus.py forks.
* Custom engine formats.
* Custom engine compilers.
* Multi-target engine compilation infrastructure.
* Standalone Sono SDK development.
* Multi-segment playback speed control.
* Integrated nonlinear video editing.
* Integrated chart editing.
* Replay analysis and coaching.
* Remote rendering workers.
* Distributed rendering.
* Native Android APK development.
* Supernova Editor integration.
* Modified Sonolus clients.

Do not implement these features directly or indirectly under alternative names.

Do not assign workers to investigate their implementation unless the project owner explicitly reverses the exclusion.

Preserve existing replay rendering, replay touch visualization, variable-speed rendering and supported experimental functionality. Excluding new features does not authorize removing existing functionality.

5. Experimental VM policy

Retain the existing 91 experimental Sono-VM instructions and existing experimental runtime functionality.

Requirements:

* Strict Sonolus compatibility remains the default.
* Experimental functionality remains isolated from strict execution.
* Existing experimental instructions do not constitute a permanent compatibility guarantee.
* Preserve existing FP64 and Full Experimental functionality.
* Preserve existing Additive functionality unless the owner explicitly approves a redesign.
* Do not speculatively redesign runtime modes.
* Do not introduce additional VM instructions merely to expand the instruction registry.
* Do not develop a custom engine ecosystem around experimental instructions.
* Preserve official Sonolus semantics and instruction precedence.

Additional instructions may only be considered when supported by a concrete engine use case, measurable performance benefit or relevant upstream specification change.

Do not add new instructions during this campaign without explicit owner authorization.

Sono-GCC and WASM JIT must remain experimental and disabled by default unless independently demonstrated correctness and performance improvements justify a separately authorized policy change.

6. Architecture and implementation requirements

Preserve the existing architecture and established repository invariants.

* Maintain engine-agnostic rendering.
* Maintain strict Sonolus compatibility.
* Preserve deterministic execution.
* Preserve existing floating-point correctness requirements.
* Preserve the established libm version and numerical behavior.
* Do not introduce unsafe fast-math optimizations.
* Preserve exact rendering order and blending semantics.
* Preserve CPU, WGPU and browser rendering parity where applicable.
* Preserve existing native and browser resource resolution behavior.
* Preserve existing presentation, watermark, MV, replay and audio behavior.
* Maintain the standalone Node-only web build.
* Preserve existing headless rendering interfaces and protocol compatibility.
* Reuse shared application services and frontend contracts.
* Maintain existing licensing and third-party notices.
* Avoid unnecessary dependencies.
* Avoid unnecessary architectural rewrites.
* Avoid duplicate implementations of shared functionality.

Implement appropriate functionality across the supported CLI, native desktop GUI, experimental Svelte desktop GUI and browser interfaces.

Platform-specific limitations are acceptable only when technically justified, explicitly documented and correctly surfaced to users.

Do not claim cross-platform or cross-frontend support without corresponding evidence.

Advanced features must not unnecessarily complicate the default Quick Render workflow.

7. Campaign organization

Use a dependency-aware implementation strategy.

Suggested workstreams:

Workstream A — Workflow and resource management

* Batch rendering.
* Render presets.
* Render preflight.
* Resource cache management.
* Portable projects.

Workstream B — Reliability and recovery

* Persistent checkpoints.
* Resumable exports.
* Crash recovery.
* Safe mode.
* Export verification.

Workstream C — Rendering and output

* Compositing export.
* Arbitrary frame export.
* Expanded rendering and export options.
* Audio-only export.
* Custom FFmpeg profiles.

Workstream D — Diagnostics and performance

* Benchmark mode.
* Render comparison.
* Diagnostic bundles.

Workstream E — Integration and acceptance

* Shared API integration.
* Frontend parity.
* CLI integration.
* Platform compatibility.
* Documentation.
* Continuous regression testing.
* Final acceptance.

These workstreams are organizational suggestions, not independent architectural subsystems.

Adjust execution order based on actual dependencies and repository findings.

Use no more than five concurrently active Helium implementation workers. Assign non-overlapping responsibilities and coordinate shared contracts before parallel implementation.

Reuse existing build artifacts, test fixtures and dependency caches wherever valid.

Do not repeatedly rebuild or rerun expensive tests without a concrete reason.

8. Campaign tracker and specification integrity

Maintain a canonical campaign tracker throughout development.

Every requirement must have:

* A unique identifier.
* Its original acceptance criteria.
* Current implementation status.
* Relevant implementation commits.
* Test and verification evidence.
* Known limitations.
* Outstanding dependencies or blockers.

Use meaningful statuses such as:

* Planned.
* In progress.
* Implemented — not verified.
* Verified.
* Blocked.
* Owner excluded.

Existing functionality may be marked Verified only when sufficient evidence demonstrates that it satisfies the actual requirement.

Workers must not:

* Weaken acceptance criteria.
* Remove requirements.
* Silently redefine requirements.
* Convert implementation evidence into verification evidence.
* Mark mock-only tests as real application acceptance.
* Introduce unauthorized exclusions.
* Treat unavailable hardware as successful hardware verification.
* Waive failed tests.
* Change project scope.
* Declare completion prematurely.

Only the project owner may authorize scope changes, exclusions or acceptance waivers.

Preserve the original specification alongside the evolving tracker.

9. Testing and acceptance

Use continuous acceptance testing rather than deferring all verification until the end.

Required testing includes, where applicable:

* Unit tests.
* Integration tests.
* Real chart rendering tests.
* Reference runtime comparisons.
* Golden frame comparisons.
* CPU and GPU differential tests.
* Browser and native differential tests.
* Actual GUI workflow tests.
* CLI and headless protocol tests.
* Portable project round-trip tests.
* Offline rendering tests.
* Cache corruption and repair tests.
* Batch queue persistence tests.
* Interrupted rendering recovery tests.
* Process termination and restart tests.
* Invalid configuration tests.
* Export verification failure tests.
* Audio synchronization tests.
* Variable-speed rendering tests.
* Presentation sequence tests.
* Replay rendering tests.
* MV synchronization tests.
* Alpha and color correctness tests.
* Hardware capability detection tests.
* Security tests for custom FFmpeg configurations and imported projects.
* Platform-specific build and runtime tests.

Use representative real charts and engines rather than relying exclusively on synthetic fixtures.

Test strict rendering with optional features disabled to ensure no regressions.

Where a feature changes rendering behavior intentionally, verify that the change is limited to the enabled feature.

Do not claim a successful test when it was skipped, mocked, not executed or performed under materially different conditions.

Document unsupported combinations and actual platform limitations.

10. Branch and release policy

Perform implementation on dev and appropriate temporary integration branches.

Do not modify main until the relevant release acceptance requirements are satisfied.

Do not modify historical tags or published releases.

This campaign does not prescribe a specific version number or require all functionality to ship in one release.

Incremental releases are acceptable and preferable where they provide independently complete, verified functionality.

Before each release:

* Complete the relevant acceptance criteria.
* Verify regression tests.
* Verify release packaging.
* Verify supported build targets.
* Update relevant documentation.
* Prepare accurate release notes.
* Identify remaining campaign requirements.
* Obtain owner authorization before publishing unless an explicit standing release authorization applies.

Use official release workflows and verify the resulting published assets.

Do not claim release completion merely because a tag was pushed or a workflow was started.

11. Long-running campaign and quota management

If continuous autonomous execution is authorized:

* Maintain exactly one pending recovery watchdog.
* Preserve campaign state, completed work and outstanding requirements.
* Upon watchdog activation, immediately schedule and verify the next watchdog approximately five hours ahead.
* When approaching quota exhaustion, reschedule the existing watchdog to approximately one minute after the applicable quota reset.
* Do not create duplicate watchdogs, workers, builds or implementation tasks.
* Resume from the recorded campaign state.
* Do not restart completed work.
* Treat quota exhaustion as an interruption, not campaign completion.
* Respect all actual provider usage limits.
* Do not claim that a watchdog exists unless its scheduling has been verified.

If scheduling capabilities are unavailable, preserve a complete continuation record and explicitly report the limitation.

Cancel the watchdog only after final campaign acceptance and any authorized final release verification.

12. Completion criteria

The campaign is complete only when:

* All 14 approved feature areas have been implemented or verified as already satisfying their requirements.
* Every applicable acceptance criterion has supporting evidence.
* All required regression tests pass.
* All unresolved limitations and blockers are accurately documented.
* No unauthorized scope changes or exclusions exist.
* Existing v1.2.0 functionality remains intact.
* Supported interfaces and platforms have been verified to the extent claimed.
* Documentation accurately reflects actual functionality.
* Relevant authorized releases and their assets have been verified.
* The final campaign tracker accurately reflects the repository state.
* Unnecessary workers and recovery watchdogs have been terminated.

Produce a consolidated final report containing:

* Implemented features.
* Previously existing features verified during the campaign.
* Relevant commits and releases.
* Test and acceptance evidence.
* Performance measurements.
* Platform and frontend support matrix.
* Known limitations.
* Outstanding defects.
* Permanently excluded features.
* Maintenance recommendations.

13. Transition to maintenance mode

After completing this campaign, do not generate another speculative feature roadmap.

Future development should primarily consist of:

* Upstream Sonolus compatibility.
* Bug fixes.
* Security fixes.
* Dependency maintenance.
* Platform and hardware compatibility.
* Regression prevention.
* Measurable performance improvements.
* Small, justified usability improvements.

New major features require a concrete demonstrated need and explicit project owner authorization.

Sono-Renderer is intended to become a finished, maintainable rendering utility, not an indefinitely expanding software ecosystem.

Begin by verifying the v1.2.0 release, auditing the repository against this specification, establishing the campaign tracker and producing a dependency-aware implementation plan. Then proceed with implementation according to the requirements above.
