# Open v1.2.0 criteria

Generated 2026-12-27 from `CAMPAIGN_TRACKER.md`. No amendment row has been
assessed or marked Verified yet, so partly finished items are still listed.

Total open amendment criteria: 702.

Worker limits of five quoted below are superseded: the limit is three.

*Status note (2026-12-28): this list is a 2026-12-27 snapshot and is not updated. Its
premises for PUB-06, PUB-07 and CA-9-06 (an unpublished v1.2.0) are superseded: v1.2.0 was
published 2026-12-27 and v1.2.1 on 2026-12-28. No criterion here is marked met by this note.
See [CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md).*

## FP: v1.2.0 scope amendment: frontend parity and usability (owner, 2026-12-27) (2)

- **FP-0-01** Expand the current v1.2.0 campaign to include comprehensive, bidirectional feature parity between the native desktop application, browser renderer and experimental Svelte desktop application.
- **FP-0-02** This is authorized v1.2.0 work. Do not defer it to the post-v1.2.0 campaign.

## FP: 1. Comprehensive feature parity audit (15)

- **FP-1-01** Audit the actual implementations of: Native egui desktop application.
- **FP-1-02** Audit the actual implementations of: Browser-based Svelte renderer.
- **FP-1-03** Audit the actual implementations of: Experimental Svelte desktop application.
- **FP-1-04** Audit the actual implementations of: Shared application services and frontend adapter contracts.
- **FP-1-05** Audit the actual implementations of: CLI and headless interfaces where relevant.
- **FP-1-06** Update `docs/RENDERER_UI_FEATURE_PARITY.md` to establish a comprehensive feature-by-feature matrix.
- **FP-1-07** For every feature and setting, record: Availability in each frontend.
- **FP-1-08** For every feature and setting, record: Actual runtime implementation.
- **FP-1-09** For every feature and setting, record: Default values.
- **FP-1-10** For every feature and setting, record: Configuration persistence.
- **FP-1-11** For every feature and setting, record: Functional differences.
- **FP-1-12** For every feature and setting, record: Platform limitations.
- **FP-1-13** For every feature and setting, record: Verification evidence.
- **FP-1-14** For every feature and setting, record: Missing implementation or integration.
- **FP-1-15** Do not confuse a visible UI control with working functionality.

## FP: 2. Bidirectional feature parity (29)

- **FP-2-01** Implement missing functionality in both directions.
- **FP-2-02** Features available on desktop but missing from the browser should be implemented in the browser.
- **FP-2-03** Features available in the browser but missing from desktop should be implemented on desktop.
- **FP-2-04** Features available in either frontend should be accessible through the experimental Svelte desktop application where applicable.
- **FP-2-05** Audit all existing functionality, not merely the following examples: Chart acquisition and resource management.
- **FP-2-06** Audit all existing functionality, not merely the following examples: Engine selection and configuration.
- **FP-2-07** Audit all existing functionality, not merely the following examples: Quick Render.
- **FP-2-08** Audit all existing functionality, not merely the following examples: Preview and playback controls.
- **FP-2-09** Audit all existing functionality, not merely the following examples: Timeline seeking.
- **FP-2-10** Audit all existing functionality, not merely the following examples: Video export.
- **FP-2-11** Audit all existing functionality, not merely the following examples: Audio controls.
- **FP-2-12** Audit all existing functionality, not merely the following examples: Variable playback speed and pitch.
- **FP-2-13** Audit all existing functionality, not merely the following examples: MV configuration.
- **FP-2-14** Audit all existing functionality, not merely the following examples: Background configuration.
- **FP-2-15** Audit all existing functionality, not merely the following examples: HUD and presentation profiles.
- **FP-2-16** Audit all existing functionality, not merely the following examples: Intro and AP ending presentation.
- **FP-2-17** Audit all existing functionality, not merely the following examples: Replay touch visualization.
- **FP-2-18** Audit all existing functionality, not merely the following examples: Watermark configuration.
- **FP-2-19** Audit all existing functionality, not merely the following examples: Aspect ratios and output resolution.
- **FP-2-20** Audit all existing functionality, not merely the following examples: Encoder, decoder and rendering backend selection.
- **FP-2-21** Audit all existing functionality, not merely the following examples: Quality and performance settings.
- **FP-2-22** Audit all existing functionality, not merely the following examples: Experimental VM functionality.
- **FP-2-23** Audit all existing functionality, not merely the following examples: Render history.
- **FP-2-24** Audit all existing functionality, not merely the following examples: Progress reporting and cancellation.
- **FP-2-25** Audit all existing functionality, not merely the following examples: Settings persistence and reset behavior.
- **FP-2-26** Audit all existing functionality, not merely the following examples: Error reporting and recovery.
- **FP-2-27** Preserve existing functionality. Do not achieve parity by removing features from the more capable frontend.
- **FP-2-28** Where browser security restrictions, hardware capabilities or platform APIs make identical functionality impossible, implement the closest technically appropriate equivalent and document the precise limitation.
- **FP-2-29** Do not use platform limitations as a blanket excuse for incomplete implementation.

## FP: 3. Browser usability overhaul (19)

- **FP-3-01** Make the browser renderer substantially easier to use without reducing its capabilities.
- **FP-3-02** Review the complete workflow from opening the renderer to exporting a finished video.
- **FP-3-03** Prioritize: A straightforward Quick Render workflow comparable to native desktop.
- **FP-3-04** Prioritize: Clear chart and resource acquisition.
- **FP-3-05** Prioritize: Automatic resource resolution where supported.
- **FP-3-06** Prioritize: Sensible defaults.
- **FP-3-07** Prioritize: Logical grouping of settings.
- **FP-3-08** Prioritize: Progressive disclosure of advanced options.
- **FP-3-09** Prioritize: A dedicated Experiments section.
- **FP-3-10** Prioritize: Clear preview and export controls.
- **FP-3-11** Prioritize: Responsive layouts across desktop and tablet screen sizes.
- **FP-3-12** Prioritize: Elimination of duplicate, confusing or nonfunctional controls.
- **FP-3-13** Prioritize: Clear validation and actionable error messages.
- **FP-3-14** Prioritize: Accurate progress and stage reporting.
- **FP-3-15** Prioritize: Appropriate hardware and codec recommendations.
- **FP-3-16** Prioritize: Accessible explanations for unsupported configurations.
- **FP-3-17** Ordinary users should not need to understand WASM, WebGPU, WebCodecs or internal renderer architecture to export a chart.
- **FP-3-18** Preserve access to advanced controls.
- **FP-3-19** Do not perform an unnecessary visual redesign or sacrifice functionality for simplicity.

## FP: 4. Experimental Svelte desktop GUI (22)

- **FP-4-01** The experimental Svelte desktop application must actually work before v1.2.0 acceptance.
- **FP-4-02** Complete the existing implementation rather than replacing it with another frontend framework.
- **FP-4-03** Correct native window initialization and routing.
- **FP-4-04** Correct loading of bundled frontend assets.
- **FP-4-05** Functional native DesktopRendererAdapter integration.
- **FP-4-06** Native backend execution rather than accidentally running the browser WASM backend.
- **FP-4-07** Native file and directory selection.
- **FP-4-08** Chart acquisition and resource loading.
- **FP-4-09** Responsive preview and playback.
- **FP-4-10** Seeking and audio synchronization.
- **FP-4-11** Functional export, progress reporting and cancellation.
- **FP-4-12** Settings and profile persistence.
- **FP-4-13** Replay and presentation integration.
- **FP-4-14** Appropriate access to native rendering capabilities.
- **FP-4-15** Clear error handling.
- **FP-4-16** Reliable switching between egui and Svelte.
- **FP-4-17** Safe fallback to egui if Svelte initialization fails.
- **FP-4-18** Recovery from invalid saved frontend preferences.
- **FP-4-19** Retain the experimental classification and disabled-by-default policy.
- **FP-4-20** Once actual end-to-end validation succeeds, restore the user-facing experimental activation control. Do not expose a known-broken activation path.
- **FP-4-21** Compilation, mocked IPC tests and successful frontend builds are insufficient acceptance evidence.
- **FP-4-22** Launch the actual packaged desktop application and exercise representative workflows.

## FP: 5. Shared contracts and implementation (10)

- **FP-5-01** Consolidate shared functionality where appropriate.
- **FP-5-02** Continue adoption of: The canonical settings schema.
- **FP-5-03** Continue adoption of: Shared validation and default values.
- **FP-5-04** Continue adoption of: RendererBackendAdapter.
- **FP-5-05** Continue adoption of: AppService.
- **FP-5-06** Continue adoption of: Shared configuration and resource contracts.
- **FP-5-07** Ensure frontend settings reach the actual runtime and are not silently ignored.
- **FP-5-08** Avoid unnecessary duplication of business logic between egui, Svelte desktop and browser implementations.
- **FP-5-09** Preserve the standalone Node-only web build and existing headless protocol compatibility.
- **FP-5-10** Do not force browser-specific abstractions onto native rendering hot paths where doing so would introduce unnecessary overhead.

## FP: 6. Acceptance testing (22)

- **FP-6-01** Validate actual user workflows across all three graphical frontends.
- **FP-6-02** At minimum, exercise: Cold application startup.
- **FP-6-03** At minimum, exercise: Chart acquisition.
- **FP-6-04** At minimum, exercise: Resource loading.
- **FP-6-05** At minimum, exercise: Preview playback and seeking.
- **FP-6-06** At minimum, exercise: Settings changes and persistence.
- **FP-6-07** At minimum, exercise: Standard video export.
- **FP-6-08** At minimum, exercise: MV export.
- **FP-6-09** At minimum, exercise: Variable-speed export.
- **FP-6-10** At minimum, exercise: Presentation-enabled export.
- **FP-6-11** At minimum, exercise: Replay visualization where genuine compatible data is available.
- **FP-6-12** At minimum, exercise: Export cancellation and error recovery.
- **FP-6-13** At minimum, exercise: Experimental settings.
- **FP-6-14** At minimum, exercise: Frontend switching and fallback.
- **FP-6-15** Compare equivalent configurations across frontends using representative real charts.
- **FP-6-16** Preserve deterministic execution, rendering order, numerical correctness, audio synchronization and CPU/WGPU/browser parity.
- **FP-6-17** Distinguish: Implemented but unverified functionality.
- **FP-6-18** Distinguish: Verified real application functionality.
- **FP-6-19** Distinguish: Genuine platform limitations.
- **FP-6-20** Distinguish: Outstanding defects.
- **FP-6-21** Distinguish: Existing owner-approved waivers.
- **FP-6-22** Do not declare full feature parity while known missing functionality remains undocumented or unresolved.

## FP: 7. Campaign organization (11)

- **FP-7-01** Add this scope amendment to the canonical v1.2.0 campaign tracker with individual acceptance criteria.
- **FP-7-02** Sonnet remains responsible for architecture, integration, scheduling, review and acceptance.
- **FP-7-03** Maintain a maximum of five concurrently active Haiku workers.
- **FP-7-04** Use available worker slots for: Frontend feature inventory and parity audit.
- **FP-7-05** Use available worker slots for: Browser usability and missing functionality.
- **FP-7-06** Use available worker slots for: Native desktop missing functionality.
- **FP-7-07** Use available worker slots for: Experimental Svelte desktop integration.
- **FP-7-08** Use available worker slots for: Cross-frontend acceptance testing.
- **FP-7-09** These are scheduling suggestions, not permission to exceed the existing concurrency limit.
- **FP-7-10** Do not interrupt or restart current performance investigations or other active assignments.
- **FP-7-11** Coordinate shared file ownership and avoid redundant builds.

## FP: 8. Scope and release restrictions (6)

- **FP-8-01** This amendment concerns parity and usability for existing Sono-Renderer functionality.
- **FP-8-02** Do not prematurely implement the 14-feature post-v1.2.0 campaign.
- **FP-8-03** Preserve existing experimental classifications, architectural invariants, owner-approved waivers and permanent exclusions.
- **FP-8-04** Do not commit, push, modify tags or publish releases without owner authorization.
- **FP-8-05** Full applicable frontend feature parity, improved browser usability and a genuinely functional experimental Svelte desktop GUI are now part of the v1.2.0 acceptance gate.
- **FP-8-06** Register these requirements, integrate them into the current execution queue and continue working.

## CA: v1.2.0 scope amendment: CI/CD, application audit and final acceptance (owner, 2026-12-27) (1)

- **CA-0-01** Expand the current v1.2.0 campaign with continuous CI/CD validation, comprehensive application investigation and final integration requirements.

## CA: 1. Incremental Git and CI/CD authorization (15)

- **CA-1-01** You are now authorized to commit and push completed, reviewed implementation increments to `dev`.
- **CA-1-02** This supersedes the previous prohibition on commits and pushes within the scope of the current v1.2.0 campaign.
- **CA-1-03** Keep `dev` as the primary integration branch.
- **CA-1-04** Create logically grouped commits with accurate descriptions.
- **CA-1-05** Preserve unrelated owner changes and untracked files.
- **CA-1-06** Review worker changes before committing.
- **CA-1-07** Run appropriate targeted local tests before pushing.
- **CA-1-08** Push meaningful implementation increments rather than waiting until the entire campaign is complete.
- **CA-1-09** Use the GitHub CLI (`gh`) to inspect workflow runs, job statuses, failures and artifacts.
- **CA-1-10** Investigate and correct CI failures incrementally.
- **CA-1-11** Distinguish infrastructure failures from implementation failures.
- **CA-1-12** Reuse existing successful build and test evidence where valid.
- **CA-1-13** Avoid triggering redundant workflows for trivial or incomplete changes.
- **CA-1-14** Do not bypass branch protection, disable required checks, weaken tests or manipulate workflow results to obtain a passing status.
- **CA-1-15** Sonnet owns Git operations and integration. Haiku workers must not independently push competing changes.

## CA: 2. Continuous acceptance through GitHub Actions (19)

- **CA-2-01** Use CI/CD as an ongoing validation mechanism, not merely a final release step.
- **CA-2-02** Review the existing workflows and determine whether they adequately cover: Windows builds and tests.
- **CA-2-03** Review the existing workflows and determine whether they adequately cover: Linux builds and tests.
- **CA-2-04** Review the existing workflows and determine whether they adequately cover: macOS builds and tests.
- **CA-2-05** Review the existing workflows and determine whether they adequately cover: Native CPU rendering.
- **CA-2-06** Review the existing workflows and determine whether they adequately cover: WGPU rendering where available.
- **CA-2-07** Review the existing workflows and determine whether they adequately cover: Browser and WASM builds.
- **CA-2-08** Review the existing workflows and determine whether they adequately cover: Standalone Node-only web builds.
- **CA-2-09** Review the existing workflows and determine whether they adequately cover: Experimental Svelte desktop builds.
- **CA-2-10** Review the existing workflows and determine whether they adequately cover: Frontend tests and type checking.
- **CA-2-11** Review the existing workflows and determine whether they adequately cover: CLI and headless protocol compatibility.
- **CA-2-12** Review the existing workflows and determine whether they adequately cover: Formatting and applicable lint checks.
- **CA-2-13** Review the existing workflows and determine whether they adequately cover: Packaging and artifact integrity.
- **CA-2-14** Review the existing workflows and determine whether they adequately cover: Regression and differential testing.
- **CA-2-15** Improve workflow coverage where justified by identified gaps.
- **CA-2-16** Use `gh run list`, `gh run view`, `gh run watch`, `gh run download` and related commands as appropriate.
- **CA-2-17** Continue independent implementation and investigation while CI runs, provided the work does not invalidate the tested snapshot.
- **CA-2-18** Track which exact commit each successful workflow validates.
- **CA-2-19** A passing workflow on an older commit is not evidence that subsequent changes pass.

## CA: 3. Application-wide investigative audit (86)

- **CA-3-01** Conduct a comprehensive investigation of Sono-Renderer for existing functionality that may be broken, incomplete, misleading, inconsistent or incorrectly implemented.
- **CA-3-02** Do not limit the investigation to currently known defects.
- **CA-3-03** Approach the application as both a developer and an ordinary user attempting to render charts.
- **CA-3-04** Audit all supported interfaces, including native egui, browser Svelte, experimental Svelte desktop, CLI and headless APIs.
- **CA-3-05** Investigate the following categories and any additional existing functionality discovered during the audit.
- **CA-3-06** A. Controls and configuration: Controls that do nothing.
- **CA-3-07** A. Controls and configuration: Settings that never reach the runtime.
- **CA-3-08** A. Controls and configuration: Incorrect defaults.
- **CA-3-09** A. Controls and configuration: Settings that fail to persist.
- **CA-3-10** A. Controls and configuration: Reset behavior.
- **CA-3-11** A. Controls and configuration: Conflicting or duplicate controls.
- **CA-3-12** A. Controls and configuration: Invalid configuration combinations.
- **CA-3-13** A. Controls and configuration: Experimental options that activate unintended behavior.
- **CA-3-14** A. Controls and configuration: Settings that appear supported but are ignored.
- **CA-3-15** A. Controls and configuration: Incorrect capability detection.
- **CA-3-16** B. Rendering correctness: HUD placement and clipping.
- **CA-3-17** B. Rendering correctness: Particle rendering and blending.
- **CA-3-18** B. Rendering correctness: Background and MV behavior.
- **CA-3-19** B. Rendering correctness: Watermark positioning and scaling.
- **CA-3-20** B. Rendering correctness: Presentation sequences.
- **CA-3-21** B. Rendering correctness: Replay visualization.
- **CA-3-22** B. Rendering correctness: Aspect-ratio handling.
- **CA-3-23** B. Rendering correctness: Unusual resolutions and frame rates.
- **CA-3-24** B. Rendering correctness: Variable-speed rendering.
- **CA-3-25** B. Rendering correctness: Scoring and gameplay timing.
- **CA-3-26** B. Rendering correctness: CPU, WGPU and browser discrepancies.
- **CA-3-27** B. Rendering correctness: First-frame and final-frame behavior.
- **CA-3-28** B. Rendering correctness: Long-duration rendering.
- **CA-3-29** C. Audio and synchronization: Missing or duplicated sound effects.
- **CA-3-30** C. Audio and synchronization: BGM offsets.
- **CA-3-31** C. Audio and synchronization: Pitch preservation and pitch shifting.
- **CA-3-32** C. Audio and synchronization: Audio muting.
- **CA-3-33** C. Audio and synchronization: Preview audio synchronization.
- **CA-3-34** C. Audio and synchronization: MV synchronization.
- **CA-3-35** C. Audio and synchronization: Presentation audio.
- **CA-3-36** C. Audio and synchronization: Audio duration and sample timing.
- **CA-3-37** C. Audio and synchronization: Seeking and playback transitions.
- **CA-3-38** D. Resource and engine handling: Chart acquisition.
- **CA-3-39** D. Resource and engine handling: Engine resolution.
- **CA-3-40** D. Resource and engine handling: Resource overrides.
- **CA-3-41** D. Resource and engine handling: Missing or corrupted resources.
- **CA-3-42** D. Resource and engine handling: Cache behavior.
- **CA-3-43** D. Resource and engine handling: Resource hash validation.
- **CA-3-44** D. Resource and engine handling: Invalid URLs and failed downloads.
- **CA-3-45** D. Resource and engine handling: Engine compatibility.
- **CA-3-46** D. Resource and engine handling: Cold-cache and warm-cache behavior.
- **CA-3-47** D. Resource and engine handling: Offline behavior where currently supported.
- **CA-3-48** E. Export and encoding: Codec selection.
- **CA-3-49** E. Export and encoding: Hardware acceleration selection.
- **CA-3-50** E. Export and encoding: Software fallbacks.
- **CA-3-51** E. Export and encoding: Incorrect container or pixel-format combinations.
- **CA-3-52** E. Export and encoding: Encoder initialization failures.
- **CA-3-53** E. Export and encoding: Export cancellation.
- **CA-3-54** E. Export and encoding: Progress reporting and ETA accuracy.
- **CA-3-55** E. Export and encoding: Output duration and frame counts.
- **CA-3-56** E. Export and encoding: Incomplete or corrupted output.
- **CA-3-57** E. Export and encoding: Temporary file cleanup.
- **CA-3-58** E. Export and encoding: Repeated exports.
- **CA-3-59** E. Export and encoding: Resource leaks.
- **CA-3-60** F. Application lifecycle and reliability: Cold startup.
- **CA-3-61** F. Application lifecycle and reliability: Restart behavior.
- **CA-3-62** F. Application lifecycle and reliability: Application shutdown.
- **CA-3-63** F. Application lifecycle and reliability: Closing the application during export.
- **CA-3-64** F. Application lifecycle and reliability: Failed initialization.
- **CA-3-65** F. Application lifecycle and reliability: Invalid saved settings.
- **CA-3-66** F. Application lifecycle and reliability: Frontend switching.
- **CA-3-67** F. Application lifecycle and reliability: GPU device loss where testable.
- **CA-3-68** F. Application lifecycle and reliability: Repeated preview initialization.
- **CA-3-69** F. Application lifecycle and reliability: Memory growth over extended use.
- **CA-3-70** F. Application lifecycle and reliability: Error recovery.
- **CA-3-71** F. Application lifecycle and reliability: Unexpected crashes, hangs or deadlocks.
- **CA-3-72** G. Usability and edge cases: First-time user workflows.
- **CA-3-73** G. Usability and edge cases: Quick Render.
- **CA-3-74** G. Usability and edge cases: Narrow windows and tablet layouts.
- **CA-3-75** G. Usability and edge cases: Long chart titles and filenames.
- **CA-3-76** G. Usability and edge cases: Unicode and international filenames.
- **CA-3-77** G. Usability and edge cases: Missing permissions.
- **CA-3-78** G. Usability and edge cases: Unavailable output directories.
- **CA-3-79** G. Usability and edge cases: Empty or invalid inputs.
- **CA-3-80** G. Usability and edge cases: Repeated user actions.
- **CA-3-81** G. Usability and edge cases: Rapid settings changes.
- **CA-3-82** G. Usability and edge cases: Unusual but valid configurations.
- **CA-3-83** G. Usability and edge cases: Misleading error messages.
- **CA-3-84** G. Usability and edge cases: Controls that appear available when unsupported.
- **CA-3-85** This list is not exhaustive.
- **CA-3-86** Actively investigate other suspicious behavior discovered through source inspection, existing documentation, tests and actual application usage.

## CA: 4. Exploratory and adversarial testing (15)

- **CA-4-01** Do not rely exclusively on existing automated tests.
- **CA-4-02** Perform structured exploratory testing against real application builds and representative charts.
- **CA-4-03** Include: Boundary-value testing.
- **CA-4-04** Include: Unusual combinations of existing settings.
- **CA-4-05** Include: Repeated operations.
- **CA-4-06** Include: Rapid state transitions.
- **CA-4-07** Include: Invalid input handling.
- **CA-4-08** Include: Cancellation during different execution stages.
- **CA-4-09** Include: Configuration persistence across restarts.
- **CA-4-10** Include: Cross-frontend comparison.
- **CA-4-11** Include: Long-running preview and export sessions where justified.
- **CA-4-12** Use bounded, reproducible randomized configuration testing where appropriate.
- **CA-4-13** Record random seeds and failing configurations so discovered failures can be reproduced.
- **CA-4-14** Avoid meaningless random testing that merely consumes time or resources.
- **CA-4-15** Do not modify genuine user resources or delete existing data during destructive or failure-injection tests. Use isolated temporary fixtures.

## CA: 5. Defect investigation and correction authorization (21)

- **CA-5-01** You may investigate and fix confirmed defects in existing Sono-Renderer functionality without requesting individual owner authorization for every bug.
- **CA-5-02** 1. Record the observed or suspected behavior.
- **CA-5-03** 2. Establish the intended behavior.
- **CA-5-04** 3. Reproduce the defect where feasible.
- **CA-5-05** 4. Identify the root cause.
- **CA-5-06** 5. Implement an appropriate correction.
- **CA-5-07** 6. Add regression coverage.
- **CA-5-08** 7. Verify the correction through the relevant actual application path.
- **CA-5-09** 8. Record any remaining limitations.
- **CA-5-10** Distinguish confirmed defects from speculative concerns.
- **CA-5-11** Do not undertake large speculative rewrites or implement post-v1.2.0 features under the justification of bug fixing.
- **CA-5-12** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Unique issue identifiers.
- **CA-5-13** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Affected interfaces.
- **CA-5-14** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Severity and user impact.
- **CA-5-15** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Reproduction steps.
- **CA-5-16** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Root cause.
- **CA-5-17** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Implementation status.
- **CA-5-18** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Relevant commits.
- **CA-5-19** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Verification evidence.
- **CA-5-20** Create `docs/APPLICATION_AUDIT.md` containing an investigative ledger with: Remaining limitations.
- **CA-5-21** Prioritize crashes, incorrect rendering, data loss, unusable workflows and silent failures over minor cosmetic issues.

## CA: 6. Hardware and platform limitations (19)

- **CA-6-01** Complete all feasible software implementation, compatibility checks and validation using available resources.
- **CA-6-02** Where physical hardware or operating systems are unavailable, explicitly document the limitation.
- **CA-6-03** Examples include: AMD Radeon hardware.
- **CA-6-04** Examples include: Intel Arc and integrated graphics.
- **CA-6-05** Examples include: Physical macOS Metal execution.
- **CA-6-06** Examples include: Linux desktop GPU execution.
- **CA-6-07** Examples include: Hardware-specific encoding and decoding configurations.
- **CA-6-08** For each unavailable validation target, record: What functionality is implemented.
- **CA-6-09** For each unavailable validation target, record: What compile-time or CI evidence exists.
- **CA-6-10** For each unavailable validation target, record: What software fallback exists.
- **CA-6-11** For each unavailable validation target, record: What actual hardware verification remains unavailable.
- **CA-6-12** For each unavailable validation target, record: Why the verification cannot currently be completed.
- **CA-6-13** For each unavailable validation target, record: Exact recommended verification steps for future hardware access.
- **CA-6-14** For each unavailable validation target, record: Any known incompatibilities.
- **CA-6-15** Update `docs/COMPATIBILITY_MATRIX.md` and its machine-readable counterpart.
- **CA-6-16** Preserve existing owner-approved hardware waivers.
- **CA-6-17** Do not claim hardware compatibility merely because a build succeeds.
- **CA-6-18** Unavailable physical hardware does not automatically constitute a software defect, nor does it justify removing support.
- **CA-6-19** Do not introduce new acceptance waivers without owner approval.

## CA: 7. Preserve all current workstreams (15)

- **CA-7-01** Continue all existing v1.2.0 requirements, including: Native and browser performance investigation.
- **CA-7-02** Continue all existing v1.2.0 requirements, including: Confirmed performance optimizations.
- **CA-7-03** Continue all existing v1.2.0 requirements, including: Combo clipping validation.
- **CA-7-04** Continue all existing v1.2.0 requirements, including: Replay correctness and integration.
- **CA-7-05** Continue all existing v1.2.0 requirements, including: Presentation and aspect-ratio correctness.
- **CA-7-06** Continue all existing v1.2.0 requirements, including: Browser checkpoint seeking.
- **CA-7-07** Continue all existing v1.2.0 requirements, including: Shared settings and AppService integration.
- **CA-7-08** Continue all existing v1.2.0 requirements, including: Bidirectional frontend feature parity.
- **CA-7-09** Continue all existing v1.2.0 requirements, including: Browser usability improvements.
- **CA-7-10** Continue all existing v1.2.0 requirements, including: Functional experimental Svelte desktop GUI.
- **CA-7-11** Continue all existing v1.2.0 requirements, including: Documentation reconciliation.
- **CA-7-12** Use a maximum of five concurrently active Haiku workers.
- **CA-7-13** Schedule investigative audits and implementation tasks through available worker slots.
- **CA-7-14** Sonnet remains responsible for architecture, prioritization, integration, CI/CD, review and final acceptance.
- **CA-7-15** Avoid competing GPU benchmarks, overlapping source edits and redundant builds.

## CA: 8. Final integration into main (14)

- **CA-8-01** Once all current v1.2.0 work is complete: Review the complete campaign tracker.
- **CA-8-02** Once all current v1.2.0 work is complete: Resolve all outstanding actionable defects.
- **CA-8-03** Once all current v1.2.0 work is complete: Document genuinely unavailable validation and approved limitations.
- **CA-8-04** Once all current v1.2.0 work is complete: Verify frontend parity and usability acceptance.
- **CA-8-05** Once all current v1.2.0 work is complete: Verify the experimental Svelte desktop GUI through actual application execution.
- **CA-8-06** Once all current v1.2.0 work is complete: Complete required regression and compatibility testing.
- **CA-8-07** Once all current v1.2.0 work is complete: Verify CI on the final `dev` commit.
- **CA-8-08** Once all current v1.2.0 work is complete: Confirm documentation accurately describes the final implementation.
- **CA-8-09** Once all current v1.2.0 work is complete: Confirm the working tree contains no unintended changes.
- **CA-8-10** Once all current v1.2.0 work is complete: Review the complete `dev` versus `main` difference.
- **CA-8-11** You are authorized to integrate the completed, accepted v1.2.0 work into `main` after these requirements are satisfied.
- **CA-8-12** Push the integrated `main` branch and verify its CI workflows.
- **CA-8-13** Do not force-push or rewrite published branch history unnecessarily.
- **CA-8-14** If integration introduces failures, investigate and correct them before declaring completion.

## CA: 9. Release authorization boundary (6)

- **CA-9-01** Authorization to push `dev` and integrate into `main` is not authorization to publish a release.
- **CA-9-02** The existing unpublished v1.2.0 tag may point to an outdated commit.
- **CA-9-03** Report its relationship to the final accepted commit.
- **CA-9-04** Do not move the tag, initiate publication or modify historical releases without explicit owner authorization.
- **CA-9-05** After final main CI succeeds, report readiness for official v1.2.0 publication.
- **CA-9-06** The post-v1.2.0 campaign remains blocked until official publication and asset verification are complete.

## CA: 10. Final acceptance report (16)

- **CA-10-01** Produce a consolidated report containing: Completed implementation work.
- **CA-10-02** Produce a consolidated report containing: Application-wide audit findings.
- **CA-10-03** Produce a consolidated report containing: Confirmed and corrected defects.
- **CA-10-04** Produce a consolidated report containing: Frontend feature parity matrix.
- **CA-10-05** Produce a consolidated report containing: Actual GUI verification results.
- **CA-10-06** Produce a consolidated report containing: Performance measurements.
- **CA-10-07** Produce a consolidated report containing: Relevant commits and GitHub workflow runs.
- **CA-10-08** Produce a consolidated report containing: Platform and hardware compatibility evidence.
- **CA-10-09** Produce a consolidated report containing: Unavailable hardware validation.
- **CA-10-10** Produce a consolidated report containing: Owner-approved waivers.
- **CA-10-11** Produce a consolidated report containing: Remaining limitations.
- **CA-10-12** Produce a consolidated report containing: Final dev and main commit identities.
- **CA-10-13** Produce a consolidated report containing: Release readiness.
- **CA-10-14** Produce a consolidated report containing: Post-v1.2.0 campaign activation status.
- **CA-10-15** Do not declare the campaign complete while actionable defects or required implementation work remain.
- **CA-10-16** Register this amendment in the current campaign tracker and continue execution without restarting existing work.

## PUB: v1.2.0 amendment: automatic publication and transition (owner, 2026-12-27) (11)

- **PUB-01** All actionable v1.2.0 requirements complete and confirmed defects in scope resolved
- **PUB-02** Actual frontend workflows verified; regression and compatibility testing complete
- **PUB-03** Unavailable hardware validation documented; only existing owner waivers apply, no new ones
- **PUB-04** Documentation and tracker accurate
- **PUB-05** Final `dev` CI passes; accepted changes merged to `main`; `main` CI passes
- **PUB-06** Version numbers, release notes and packaging verified; existing v1.2.0 tag confirmed unpublished
- **PUB-07** Unpublished annotated v1.2.0 tag replaced on the accepted `main` commit (no other tag or published release touched)
- **PUB-08** Official release workflow run and monitored; failures fixed through `dev` and re-accepted; qualification not bypassed
- **PUB-09** Published release, all expected assets and integrity checks verified
- **PUB-10** Consolidated v1.2.0 report records commit, tag, workflow runs and assets
- **PUB-11** Post-v1.2.0 campaign then activated without further confirmation: audit all 14 areas, reuse evidence, baseline, implement. Its later releases follow its own specification

## VM: 1. Testing VM completeness and correctness (25)

- **VM-1-01** This phase must precede substantive production VM conformance conclusions.
- **VM-1-02** Locate and audit the existing Testing VM, reference interpreter, conformance harnesses, instruction registries and associated fixtures.
- **VM-1-03** Establish the exact supported upstream Sonolus specification and instruction set.
- **VM-1-04** Investigate: Missing or partially implemented instructions.
- **VM-1-05** Investigate: Incorrect instruction semantics.
- **VM-1-06** Investigate: Incorrect argument evaluation order.
- **VM-1-07** Investigate: Incorrect arity handling.
- **VM-1-08** Investigate: Memory access and mutation behavior.
- **VM-1-09** Investigate: Entity, shared and runtime memory semantics.
- **VM-1-10** Investigate: Control flow and callback execution.
- **VM-1-11** Investigate: Numerical precision and floating-point behavior.
- **VM-1-12** Investigate: Integer conversion and bitwise semantics.
- **VM-1-13** Investigate: Random number generation and determinism.
- **VM-1-14** Investigate: NaN, infinity, signed zero and exceptional numerical inputs.
- **VM-1-15** Investigate: Boundary conditions and invalid inputs.
- **VM-1-16** Investigate: Engine lifecycle and callback ordering.
- **VM-1-17** Investigate: Observable side effects.
- **VM-1-18** Complete the Testing VM against the applicable official Sonolus specification.
- **VM-1-19** Do not merely copy production VM implementations into the Testing VM. Preserve sufficient implementation independence to detect shared semantic errors.
- **VM-1-20** Use authoritative upstream documentation, available legitimate reference implementations, existing compatibility evidence and reproducible observations to establish expected behavior.
- **VM-1-21** Where semantics remain ambiguous, document the uncertainty instead of inventing behavior.
- **VM-1-22** Establish comprehensive instruction-level tests with independently justified expected results.
- **VM-1-23** Include normal cases, boundary cases, exceptional cases, stateful sequences and nested expressions.
- **VM-1-24** The Testing VM must not be considered complete simply because it agrees with the production VM.
- **VM-1-25** The Testing VM should prioritize transparency, correctness and reproducibility. Improve its execution efficiency where practical, but do not sacrifice its independence or clarity to match production VM throughput.

## VM: 2. Establish VM performance baselines (63)

- **VM-2-01** Before modifying production VM implementations, establish reproducible performance baselines.
- **VM-2-02** Read existing performance documentation, benchmark records, rejected optimization investigations and runtime architecture documentation.
- **VM-2-03** Reuse valid existing benchmark infrastructure.
- **VM-2-04** Record the exact baseline commit, build configuration, compiler version, hardware, runtime mode, engine version, chart identity and resource hashes.
- **VM-2-05** Benchmark applicable execution paths: Testing VM.
- **VM-2-06** Benchmark applicable execution paths: Native strict interpreter.
- **VM-2-07** Benchmark applicable execution paths: Browser/WASM strict interpreter.
- **VM-2-08** Benchmark applicable execution paths: Existing optimized interpreter paths.
- **VM-2-09** Benchmark applicable execution paths: Sono-GCC.
- **VM-2-10** Benchmark applicable execution paths: Watch-to-WASM JIT.
- **VM-2-11** Benchmark applicable execution paths: Additive mode.
- **VM-2-12** Benchmark applicable execution paths: Full Experimental mode.
- **VM-2-13** Benchmark applicable execution paths: Other existing execution backends discovered during the audit.
- **VM-2-14** Use release-optimized builds for production performance comparisons.
- **VM-2-15** Measure both isolated VM execution and representative end-to-end rendering workloads.
- **VM-2-16** Instruction-level microbenchmarks: Measure representative instruction categories: Scalar arithmetic.
- **VM-2-17** Instruction-level microbenchmarks: Measure representative instruction categories: Floating-point operations.
- **VM-2-18** Instruction-level microbenchmarks: Measure representative instruction categories: Mathematical functions.
- **VM-2-19** Instruction-level microbenchmarks: Measure representative instruction categories: Comparisons and conditional expressions.
- **VM-2-20** Instruction-level microbenchmarks: Measure representative instruction categories: Control flow.
- **VM-2-21** Instruction-level microbenchmarks: Measure representative instruction categories: Memory reads and writes.
- **VM-2-22** Instruction-level microbenchmarks: Measure representative instruction categories: Entity and shared memory access.
- **VM-2-23** Instruction-level microbenchmarks: Measure representative instruction categories: Random number generation.
- **VM-2-24** Instruction-level microbenchmarks: Measure representative instruction categories: Integer and bitwise operations.
- **VM-2-25** Instruction-level microbenchmarks: Measure representative instruction categories: Bulk memory operations.
- **VM-2-26** Instruction-level microbenchmarks: Measure representative instruction categories: Array operations and reductions.
- **VM-2-27** Instruction-level microbenchmarks: Measure representative instruction categories: Vector, matrix and quaternion operations.
- **VM-2-28** Instruction-level microbenchmarks: Measure representative instruction categories: Nested expression evaluation.
- **VM-2-29** Instruction-level microbenchmarks: Measure representative instruction categories: Callback dispatch.
- **VM-2-30** Instruction-level microbenchmarks: Ensure benchmarked computations produce observable results and are not eliminated by compiler optimization.
- **VM-2-31** Runtime-level benchmarks: Measure: Instruction dispatch throughput.
- **VM-2-32** Runtime-level benchmarks: Measure: Callback execution throughput.
- **VM-2-33** Runtime-level benchmarks: Measure: Watch evaluation time per frame.
- **VM-2-34** Runtime-level benchmarks: Measure: Entity traversal and active-entity processing.
- **VM-2-35** Runtime-level benchmarks: Measure: Memory allocation and initialization overhead.
- **VM-2-36** Runtime-level benchmarks: Measure: Memory access and cache behavior.
- **VM-2-37** Runtime-level benchmarks: Measure: Runtime initialization.
- **VM-2-38** Runtime-level benchmarks: Measure: Engine loading and compilation.
- **VM-2-39** Runtime-level benchmarks: Measure: Cold-start and warm-cache performance.
- **VM-2-40** Runtime-level benchmarks: Measure: Checkpoint creation and restoration where applicable.
- **VM-2-41** Runtime-level benchmarks: Measure: Seeking and state reconstruction.
- **VM-2-42** Runtime-level benchmarks: Measure: Peak and sustained memory usage.
- **VM-2-43** Runtime-level benchmarks: Measure: JIT compilation overhead.
- **VM-2-44** Runtime-level benchmarks: Measure: JIT break-even points.
- **VM-2-45** Real-engine benchmarks: Use representative locally available charts and engines, including where available: SIGNAL.
- **VM-2-46** Real-engine benchmarks: Use representative locally available charts and engines, including where available: DisplayHolic.
- **VM-2-47** Real-engine benchmarks: Use representative locally available charts and engines, including where available: Horizon.
- **VM-2-48** Real-engine benchmarks: Use representative locally available charts and engines, including where available: What's Up? Pop!
- **VM-2-49** Real-engine benchmarks: Use representative locally available charts and engines, including where available: Particle-heavy charts.
- **VM-2-50** Real-engine benchmarks: Use representative locally available charts and engines, including where available: Entity-heavy charts.
- **VM-2-51** Real-engine benchmarks: Use representative locally available charts and engines, including where available: Long-duration charts.
- **VM-2-52** Real-engine benchmarks: Use representative locally available charts and engines, including where available: Charts with substantial callback or memory activity.
- **VM-2-53** Real-engine benchmarks: Include multiple engines where available to avoid optimizing exclusively for NSE or Project SEKAI workloads.
- **VM-2-54** Real-engine benchmarks: Measure: Total execution time.
- **VM-2-55** Real-engine benchmarks: Measure: Simulation and Watch evaluation time.
- **VM-2-56** Real-engine benchmarks: Measure: Render preparation time.
- **VM-2-57** Real-engine benchmarks: Measure: Steady-state frame throughput.
- **VM-2-58** Real-engine benchmarks: Measure: End-to-end export throughput.
- **VM-2-59** Real-engine benchmarks: Measure: Frame-time distributions.
- **VM-2-60** Real-engine benchmarks: Measure: Peak memory usage.
- **VM-2-61** Real-engine benchmarks: Measure: Relevant CPU and GPU utilization.
- **VM-2-62** Real-engine benchmarks: Separate VM costs from rasterization, decoding, encoding and unrelated application overhead.
- **VM-2-63** Real-engine benchmarks: Do not claim a VM performance improvement solely because end-to-end rendering became faster.

## VM: 3. Production VM semantic audit (22)

- **VM-3-01** After establishing the relevant Testing VM semantics and production performance baselines, investigate the production execution paths.
- **VM-3-02** Include: Native strict interpreter.
- **VM-3-03** Include: Browser/WASM strict interpreter.
- **VM-3-04** Include: Existing optimized interpreter paths.
- **VM-3-05** Include: Sono-GCC.
- **VM-3-06** Include: Watch-to-WASM JIT.
- **VM-3-07** Include: Any other existing execution backend discovered during the audit.
- **VM-3-08** Compare each applicable instruction and observable runtime behavior against the validated Testing VM.
- **VM-3-09** Investigate whether optimizations alter: Evaluation order.
- **VM-3-10** Investigate whether optimizations alter: Floating-point results.
- **VM-3-11** Investigate whether optimizations alter: Memory mutation.
- **VM-3-12** Investigate whether optimizations alter: Random state.
- **VM-3-13** Investigate whether optimizations alter: Control flow.
- **VM-3-14** Investigate whether optimizations alter: Callback ordering.
- **VM-3-15** Investigate whether optimizations alter: Scoring.
- **VM-3-16** Investigate whether optimizations alter: Audio event generation.
- **VM-3-17** Investigate whether optimizations alter: Draw packet generation.
- **VM-3-18** Investigate whether optimizations alter: Particle behavior.
- **VM-3-19** Investigate whether optimizations alter: Runtime determinism.
- **VM-3-20** Preserve the pinned libm version, existing numerical correctness requirements and exact rendering order.
- **VM-3-21** Do not introduce unsafe fast-math transformations.
- **VM-3-22** Do not replace optimized production execution paths with slower reference implementations merely to simplify conformance.

## VM: 4. Experimental Sono-VM investigation (34)

- **VM-4-01** Audit all existing 91 experimental instructions and runtime extensions.
- **VM-4-02** Investigate: Instruction registration and dispatch.
- **VM-4-03** Investigate: Arity and argument validation.
- **VM-4-04** Investigate: Numerical behavior.
- **VM-4-05** Investigate: Bulk memory operations.
- **VM-4-06** Investigate: Array operations and reductions.
- **VM-4-07** Investigate: Integer and bitwise operations.
- **VM-4-08** Investigate: Vector, matrix and quaternion operations.
- **VM-4-09** Investigate: FP64 memory behavior.
- **VM-4-10** Investigate: Additive mode.
- **VM-4-11** Investigate: Full Experimental mode.
- **VM-4-12** Investigate: Official instruction precedence.
- **VM-4-13** Investigate: Mode isolation.
- **VM-4-14** Investigate: Cache namespace isolation.
- **VM-4-15** Investigate: Native and browser consistency where supported.
- **VM-4-16** Investigate: Unsupported backend behavior.
- **VM-4-17** Establish explicit semantics for existing experimental instructions where documentation is incomplete.
- **VM-4-18** Create independent reference implementations or independently derived expected-value tests where appropriate.
- **VM-4-19** Investigate whether experimental instructions are actually useful, correctly implemented, internally consistent and computationally efficient.
- **VM-4-20** Where applicable, benchmark experimental instructions against semantically equivalent sequences of official Sonolus instructions.
- **VM-4-21** Compare: Execution time.
- **VM-4-22** Compare: Dispatch overhead.
- **VM-4-23** Compare: Memory traffic.
- **VM-4-24** Compare: Allocation overhead.
- **VM-4-25** Compare: Numerical correctness.
- **VM-4-26** Compare: Scaling with input size.
- **VM-4-27** Compare: Native and browser performance.
- **VM-4-28** Do not assume that a dedicated experimental instruction is faster merely because it replaces multiple standard instructions.
- **VM-4-29** Measure the actual benefit.
- **VM-4-30** Investigate whether enabling experimental runtime modes introduces unnecessary overhead for engines that do not use experimental instructions.
- **VM-4-31** Record defects, redundant functionality, performance concerns and questionable design decisions, but do not remove instructions or redesign execution modes without owner authorization.
- **VM-4-32** Strict mode must remain the default and must not be affected by experimental functionality.
- **VM-4-33** Do not introduce new VM instructions.
- **VM-4-34** Preserve the experimental classification and disabled-by-default policies for Sono-GCC and WASM JIT.

## VM: 5. Differential and adversarial testing (22)

- **VM-5-01** Expand the existing conformance infrastructure to cover: Every applicable official instruction.
- **VM-5-02** Expand the existing conformance infrastructure to cover: Every existing experimental instruction.
- **VM-5-03** Expand the existing conformance infrastructure to cover: Cross-backend differential execution.
- **VM-5-04** Expand the existing conformance infrastructure to cover: Nested expression evaluation.
- **VM-5-05** Expand the existing conformance infrastructure to cover: Stateful instruction sequences.
- **VM-5-06** Expand the existing conformance infrastructure to cover: Memory boundary conditions.
- **VM-5-07** Expand the existing conformance infrastructure to cover: Repeated callback execution.
- **VM-5-08** Expand the existing conformance infrastructure to cover: Deterministic seeded randomized programs.
- **VM-5-09** Expand the existing conformance infrastructure to cover: Numerically difficult inputs.
- **VM-5-10** Expand the existing conformance infrastructure to cover: Optimizer-sensitive expressions.
- **VM-5-11** Expand the existing conformance infrastructure to cover: Real engine callback traces.
- **VM-5-12** Expand the existing conformance infrastructure to cover: Representative real chart execution.
- **VM-5-13** Use bounded, reproducible fuzzing or property-based testing where appropriate.
- **VM-5-14** Record failing seeds, inputs, execution modes and minimal reproductions.
- **VM-5-15** Distinguish: Instruction-level correctness.
- **VM-5-16** Distinguish: Runtime-level correctness.
- **VM-5-17** Distinguish: Engine-level compatibility.
- **VM-5-18** Distinguish: Rendering-level parity.
- **VM-5-19** Distinguish: Performance equivalence.
- **VM-5-20** A successful instruction test alone does not establish complete engine compatibility.
- **VM-5-21** Do not silently widen tolerances, weaken assertions or modify expected outputs merely to make production implementations pass.
- **VM-5-22** Investigate discrepancies before deciding whether the reference implementation, production implementation or test expectation is incorrect.

## VM: 6. Defect correction and performance preservation (30)

- **VM-6-01** You are authorized to correct confirmed VM semantic defects and implement justified VM performance improvements within the current v1.2.0 campaign.
- **VM-6-02** For each meaningful defect or optimization: 1. Establish the intended semantics.
- **VM-6-03** For each meaningful defect or optimization: 2. Reproduce the discrepancy or measured bottleneck.
- **VM-6-04** For each meaningful defect or optimization: 3. Identify the affected execution paths.
- **VM-6-05** For each meaningful defect or optimization: 4. Record the applicable performance baseline.
- **VM-6-06** For each meaningful defect or optimization: 5. Implement the smallest appropriate correction.
- **VM-6-07** For each meaningful defect or optimization: 6. Add regression coverage.
- **VM-6-08** For each meaningful defect or optimization: 7. Verify against the validated Testing VM.
- **VM-6-09** For each meaningful defect or optimization: 8. Verify relevant real-engine behavior.
- **VM-6-10** For each meaningful defect or optimization: 9. Repeat the applicable performance benchmarks.
- **VM-6-11** For each meaningful defect or optimization: 10. Record correctness and performance results.
- **VM-6-12** Investigate existing optimization opportunities involving: Instruction dispatch.
- **VM-6-13** Investigate existing optimization opportunities involving: Expression evaluation.
- **VM-6-14** Investigate existing optimization opportunities involving: Callback execution.
- **VM-6-15** Investigate existing optimization opportunities involving: Memory layout and locality.
- **VM-6-16** Investigate existing optimization opportunities involving: Dense entity memory.
- **VM-6-17** Investigate existing optimization opportunities involving: Allocation reuse.
- **VM-6-18** Investigate existing optimization opportunities involving: Redundant copying.
- **VM-6-19** Investigate existing optimization opportunities involving: Active-entity traversal.
- **VM-6-20** Investigate existing optimization opportunities involving: Repeated expression evaluation.
- **VM-6-21** Investigate existing optimization opportunities involving: Forecast evaluation.
- **VM-6-22** Investigate existing optimization opportunities involving: Runtime initialization.
- **VM-6-23** Investigate existing optimization opportunities involving: Cache behavior.
- **VM-6-24** Investigate existing optimization opportunities involving: Native and WASM execution overhead.
- **VM-6-25** Investigate existing optimization opportunities involving: JIT compilation and execution overhead.
- **VM-6-26** Investigate existing optimization opportunities involving: Safe deterministic parallelism where technically appropriate.
- **VM-6-27** Review historical optimization attempts before proposing changes.
- **VM-6-28** Do not repeat previously rejected optimizations without new evidence or materially different circumstances.
- **VM-6-29** Do not perform speculative VM rewrites.
- **VM-6-30** Preserve existing engine compatibility and distinguish intentional experimental behavior from strict Sonolus semantics.

## VM: 7. Performance regression acceptance gate (24)

- **VM-7-01** Production VM performance must not regress materially as a result of this campaign.
- **VM-7-02** Establish repeatable benchmark conditions and characterize normal measurement variability before defining regression thresholds.
- **VM-7-03** Record thresholds before evaluating candidate changes.
- **VM-7-04** Do not redefine thresholds after observing unfavorable results.
- **VM-7-05** Preserve or improve representative native strict VM throughput.
- **VM-7-06** Preserve or improve representative browser strict VM throughput.
- **VM-7-07** Preserve existing optimized execution paths.
- **VM-7-08** Preserve or improve callback execution performance.
- **VM-7-09** Preserve or improve representative real-engine Watch evaluation performance.
- **VM-7-10** Avoid material increases in startup overhead.
- **VM-7-11** Avoid material increases in memory consumption.
- **VM-7-12** Avoid introducing experimental-mode overhead into strict execution.
- **VM-7-13** Preserve existing end-to-end rendering performance where VM changes affect it.
- **VM-7-14** Evaluate individual representative workloads as well as aggregate results.
- **VM-7-15** An aggregate improvement must not conceal a substantial regression in an individual supported engine, execution backend or common workload.
- **VM-7-16** Where a correctness correction necessarily increases execution cost: Establish why the additional work is required.
- **VM-7-17** Where a correctness correction necessarily increases execution cost: Investigate alternative implementations.
- **VM-7-18** Where a correctness correction necessarily increases execution cost: Recover the lost performance where feasible.
- **VM-7-19** Where a correctness correction necessarily increases execution cost: Measure and document the remaining regression.
- **VM-7-20** Where a correctness correction necessarily increases execution cost: Obtain explicit owner approval before accepting an unavoidable material regression.
- **VM-7-21** Do not preserve an incorrect implementation merely because it is faster.
- **VM-7-22** Do not silently accept slower execution merely because the replacement implementation is easier to maintain.
- **VM-7-23** No material unresolved VM performance regression may be marked accepted without owner authorization.
- **VM-7-24** The Testing VM is a correctness oracle and is not required to match production throughput. Nevertheless, avoid unnecessary inefficiency that would make comprehensive conformance testing impractical.

## VM: 8. Benchmark methodology and reproducibility (23)

- **VM-8-01** Use controlled and reproducible measurements.
- **VM-8-02** Run performance benchmarks on a quiet host.
- **VM-8-03** Do not benchmark while other workers are compiling or performing competing CPU-intensive or GPU-intensive tasks.
- **VM-8-04** Use equivalent build optimization levels.
- **VM-8-05** Use equivalent engine, chart and resource configurations.
- **VM-8-06** Use identical numerical correctness and output quality requirements.
- **VM-8-07** Separate cold-cache and warm-cache measurements.
- **VM-8-08** Separate startup overhead from steady-state execution.
- **VM-8-09** Perform sufficient repetitions to characterize measurement noise.
- **VM-8-10** Report median results and relevant distributions.
- **VM-8-11** Record hardware and software configuration.
- **VM-8-12** Record exact benchmark commands.
- **VM-8-13** Preserve raw measurement results where practical.
- **VM-8-14** Compare against the recorded baseline commit.
- **VM-8-15** Verify that measured workloads actually execute the intended backend.
- **VM-8-16** Do not compare experimental execution paths against deliberately unoptimized strict implementations.
- **VM-8-17** Sono-GCC and WASM JIT must be compared against the current optimized interpreter.
- **VM-8-18** Distinguish compilation overhead from steady-state execution performance.
- **VM-8-19** For browser measurements, distinguish Chromium and Firefox where supported.
- **VM-8-20** Do not attribute browser performance differences to a specific subsystem without profiling evidence.
- **VM-8-21** Do not manufacture improvements through skipped instructions, reduced callback execution, altered numerical precision, omitted side effects, dropped frames or reduced rendering quality.
- **VM-8-22** Use deterministic output comparison alongside performance measurements.
- **VM-8-23** If a benchmark cannot be executed, document the limitation. Do not invent measurements.

## VM: 9. Continuous VM performance regression infrastructure (16)

- **VM-9-01** Integrate VM correctness and performance regression testing into the existing test infrastructure.
- **VM-9-02** Provide: Reusable instruction microbenchmarks.
- **VM-9-03** Provide: Reusable runtime benchmarks.
- **VM-9-04** Provide: Representative real-engine benchmark configurations.
- **VM-9-05** Provide: Machine-readable benchmark output.
- **VM-9-06** Provide: Baseline comparison tooling.
- **VM-9-07** Provide: Clear regression reporting.
- **VM-9-08** Provide: Reproducible benchmark commands.
- **VM-9-09** Provide: Correctness verification associated with benchmark workloads.
- **VM-9-10** Reuse existing infrastructure wherever possible.
- **VM-9-11** Integrate deterministic VM conformance tests into appropriate GitHub Actions workflows.
- **VM-9-12** Use CI performance checks only where the execution environment supports meaningful and sufficiently repeatable comparisons.
- **VM-9-13** Do not introduce flaky release gates based on noisy shared-runner timings.
- **VM-9-14** Where reliable CI timing comparisons are unavailable, use dedicated local benchmark evidence for performance acceptance.
- **VM-9-15** CI should still verify benchmark compilation, execution correctness and output schema compatibility where appropriate.
- **VM-9-16** Do not prematurely implement the separate post-v1.2.0 user-facing benchmark and render comparison feature. This work concerns internal VM development and regression infrastructure.

## VM: 10. Documentation and acceptance (36)

- **VM-10-01** Create `docs/VM_CONFORMANCE_AUDIT.md`, a machine-readable instruction conformance matrix and a dedicated VM performance report.
- **VM-10-02** Integrate relevant findings into the existing performance ledger.
- **VM-10-03** Record, for each instruction: Instruction name and category.
- **VM-10-04** Record, for each instruction: Official or experimental classification.
- **VM-10-05** Record, for each instruction: Applicable specification.
- **VM-10-06** Record, for each instruction: Expected semantics.
- **VM-10-07** Record, for each instruction: Testing VM implementation status.
- **VM-10-08** Record, for each instruction: Native implementation status.
- **VM-10-09** Record, for each instruction: Browser implementation status.
- **VM-10-10** Record, for each instruction: Alternative backend support.
- **VM-10-11** Record, for each instruction: Test coverage.
- **VM-10-12** Record, for each instruction: Verification evidence.
- **VM-10-13** Record, for each instruction: Relevant performance evidence.
- **VM-10-14** Record, for each instruction: Known limitations.
- **VM-10-15** Record, for each instruction: Unresolved discrepancies.
- **VM-10-16** The VM performance report must contain: Baseline commit and configuration.
- **VM-10-17** The VM performance report must contain: Benchmark environment.
- **VM-10-18** The VM performance report must contain: Exact reproduction commands.
- **VM-10-19** The VM performance report must contain: Before-and-after measurements.
- **VM-10-20** The VM performance report must contain: Instruction-level results.
- **VM-10-21** The VM performance report must contain: Runtime-level results.
- **VM-10-22** The VM performance report must contain: Real-engine results.
- **VM-10-23** The VM performance report must contain: Native and browser comparisons.
- **VM-10-24** The VM performance report must contain: Strict and experimental mode comparisons.
- **VM-10-25** The VM performance report must contain: Sono-GCC and WASM JIT comparisons.
- **VM-10-26** The VM performance report must contain: Startup and memory measurements.
- **VM-10-27** The VM performance report must contain: Identified bottlenecks.
- **VM-10-28** The VM performance report must contain: Implemented optimizations.
- **VM-10-29** The VM performance report must contain: Rejected optimizations.
- **VM-10-30** The VM performance report must contain: Remaining performance concerns.
- **VM-10-31** The VM performance report must contain: Measurement uncertainty.
- **VM-10-32** The VM performance report must contain: Any owner-approved unavoidable regressions.
- **VM-10-33** Update existing VM architecture, reference VM, conformance, testing and performance documentation.
- **VM-10-34** Clearly distinguish verified semantics and measured performance from assumptions.
- **VM-10-35** Testing VM completeness and correctness must be evaluated independently of production VM agreement.
- **VM-10-36** Any unresolved specification ambiguity or unavailable reference evidence must be documented explicitly.

## VM: CI. Campaign integration (11)

- **VM-CI-01** Register this workstream in the canonical v1.2.0 campaign tracker with individual correctness and performance acceptance criteria.
- **VM-CI-02** Maintain the existing maximum of five concurrently active Haiku workers.
- **VM-CI-03** Schedule the Testing VM investigation in the next available worker slot. Do not interrupt existing implementation tasks.
- **VM-CI-04** Sonnet must independently review reference semantics, conformance conclusions and performance methodology.
- **VM-CI-05** Once the Testing VM foundation is established, distribute independent production VM and experimental VM investigations across available workers.
- **VM-CI-06** Coordinate performance measurements with the existing native and browser performance workstreams.
- **VM-CI-07** Do not create redundant benchmark systems or competing measurement processes.
- **VM-CI-08** Continue incremental commits to dev and GitHub CI/CD validation.
- **VM-CI-09** Preserve existing hardware waivers, permanent exclusions, experimental policies and automatic v1.2.0 publication requirements.
- **VM-CI-10** This is a correctness, conformance and performance campaign for existing VM functionality, not authorization to develop a new engine ecosystem, compiler architecture or instruction set.
- **VM-CI-11** Do not begin the post-v1.2.0 feature campaign prematurely.

## VM: AC. Final acceptance criteria (13)

- **VM-AC-01** This workstream is complete only when: The Testing VM is complete against the applicable supported specification, with independently justified correctness evidence.
- **VM-AC-02** This workstream is complete only when: All applicable official instructions have documented conformance coverage.
- **VM-AC-03** This workstream is complete only when: All 91 existing experimental instructions have been investigated.
- **VM-AC-04** This workstream is complete only when: Production execution paths have been compared against the validated reference.
- **VM-AC-05** This workstream is complete only when: Confirmed semantic defects have been corrected and regression-tested.
- **VM-AC-06** This workstream is complete only when: Representative real engines and charts have been verified.
- **VM-AC-07** This workstream is complete only when: Existing strict and experimental execution policies remain intact.
- **VM-AC-08** This workstream is complete only when: Reproducible before-and-after performance benchmarks have been completed.
- **VM-AC-09** This workstream is complete only when: No material unapproved production VM performance regressions remain.
- **VM-AC-10** This workstream is complete only when: Relevant CI checks pass.
- **VM-AC-11** This workstream is complete only when: All remaining limitations are accurately documented.
- **VM-AC-12** Correctness and performance acceptance must both be satisfied before declaring the VM workstream complete.
- **VM-AC-13** Register this amendment and continue dependency-aware execution without restarting completed work.

## VM: VM specification target: Sonolus v1.1.5 (owner, 2026-12-27) (9)

- **VM-V-01** Sonolus v1.1.5, not v1.1.4, is the authoritative target of the whole VM workstream; v1.1.4 is historical compatibility only and never defines correctness or optimization acceptance.
- **VM-V-02** The Testing VM is audited against the complete v1.1.5 instruction set and runtime semantics.
- **VM-V-03** v1.1.4 to v1.1.5 differences are established from authoritative evidence: added instructions, changed semantics, memory behavior and callback requirements. A version identifier change is not evidence.
- **VM-V-04** Outdated v1.1.4 assumptions are identified in production and reference implementations, fixtures, registries, optimization passes and documentation.
- **VM-V-05** Native, browser/WASM, Sono-GCC and Watch-to-WASM JIT preserve applicable v1.1.5 semantics.
- **VM-V-06** Experimental extensions do not conflict with official v1.1.5 instructions; Additive mode keeps official v1.1.5 instruction precedence.
- **VM-V-07** Every VM optimization is designed, implemented and validated against v1.1.5 semantics, with benchmarks exercising representative v1.1.5-compatible workloads.
- **VM-V-08** The conformance matrix and performance reports record the specification version and reference evidence.
- **VM-V-09** Existing supported backward compatibility is preserved.

## Earlier campaign rows still open (not counted above)

- Baseline formatting and targeted regression checks (in progress)
- Intro over frozen first gameplay frame: interactive acceptance (reopened)
- AP ending over frozen final frame: interactive acceptance (reopened)
- Faithful Sono-Overlay animation lifecycle: interactive acceptance (reopened)
- Experimental 4:3 rendering and reference audit (reopened)
- Ultra-experimental arbitrary resolution auto-scaling (reopened)
- Experimental replay touch visualization: live replay acceptance (reopened)
- Combo sprite glow artifacts (reopened)
- Persistent experimental Svelte desktop toggle and restart (reopened)
- Experimental Svelte desktop shell feature parity (reopened)
- Automated API contract tests for the desktop adapter (unverified)
- Standardized API production adoption in the browser (unverified)
- Experiments tab across frontends (unverified)
- Settings: actual GUI and runtime acceptance (in progress)
- Full extended and release-acceptance tier on `dev` (planned)
- Browser seeking checkpoints; offline WebM backpressure; browser-check cleanup;
  settings schema and AppService adoption (planned or unverified)

Owner-waived (macOS Metal, Linux GPU, AMD/Intel, NV12) and owner-excluded items
(Android APK, Supernova Editor) are not listed as open.

## Registered after this list was generated

Also open; statuses and full criteria are in
[CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md). The counts above exclude them.

- Official instruction verification: VM-BIN-01 to VM-BIN-13
- VM phase order: VM-SEQ-01 to VM-SEQ-04
- Test infrastructure restructuring: VM-TEST-01 to VM-TEST-14
- Compilation coverage: CC-01 to CC-03
- Visual regression audit: VR-01 to VR-05
- Reference direction: VM-REF-01, VM-REF-02
- Watermark: WM-01 to WM-11
- Historical archive remediation: ARC-01 to ARC-04
- Documentation and disclosure: DOC-DISC-01
- Quantified native comparison: NC-01 to NC-09
- CI trigger policy and build information (owner assignments)
