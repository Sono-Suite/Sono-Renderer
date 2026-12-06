# Sono-Renderer — Consolidated Goal Specification

This document preserves the complete user-provided renderer repair and compatibility specification, the expanded official Sonolus conformance specification, the mandatory native Linux criteria, and the later documentation-consolidation requirements. The original source text is retained in full, and repeated requirements are intentionally preserved.

## Original renderer repair, compatibility, and consolidation specification
# Sono-Renderer — Comprehensive Renderer Repair, Compatibility Audit, and Consolidation

The Sono-Renderer repository has been migrated from another computer to my main PC. This is a fresh Codex session, so reconstruct the current project state from the repository itself rather than assuming previous session context is available.

Your task is to comprehensively investigate, repair, consolidate, and validate the renderer.

## 1. Repository and environment audit

Before making changes:

- Inspect the repository structure, Git status, recent commits, documentation, existing tests, and renderer architecture.
- Identify the current desktop Rust renderer, browser renderer, WASM implementation, shared components, and testing infrastructure.
- Identify incomplete implementations, stale compatibility paths, duplicated logic, and previous work that may not have been fully consolidated.
- Check for migration-related problems, including hardcoded absolute paths, missing dependencies, stale build caches, environment variables, and references to the previous computer.
- Preserve all existing user changes and untracked files.
- Do not reset the repository or discard existing work.
- Reuse existing build artifacts where valid instead of unnecessarily rebuilding everything.

## 2. Newly discovered broken packages

I have identified additional broken files, including:

- Files under `/TestingSuite/broken/`
- `arrow.scp`
- `holodreams+.zip` — specifically its engine files
- `hololive.scp`

Locate these files throughout the repository. Do not assume their exact locations or package structures.

Inspect each package and determine precisely why it fails.

For every failing package:

- Identify the package format and engine version.
- Inspect its engine configuration, Watch Runtime data, level data, resources, and dependencies.
- Reproduce the failure using the actual renderer.
- Capture the exact errors, incorrect behavior, or visual discrepancies.
- Trace the problem to its underlying implementation.
- Compare against the applicable Sonolus specifications and available reference implementations.
- Determine whether the issue is malformed input, unsupported functionality, package resolution, engine compatibility, VM behavior, rendering behavior, or another subsystem.

Do not assume that every broken package shares the same root cause.

Treat `holodreams+.zip` as an engine-resource compatibility investigation, not necessarily as a directly renderable chart package.

Preserve the original files unchanged.

## 3. Comprehensive renderer repair

Fix the underlying causes of the discovered failures.

Investigate relevant subsystems, including but not limited to:

- SCP and ZIP package loading.
- Engine and resource discovery.
- Package layout variations.
- Engine version compatibility.
- Watch Runtime initialization and execution.
- VM operations and evaluation semantics.
- Entity lifecycle and callback execution.
- Memory access and resource indexing.
- Skin sprites and texture atlases.
- Background rendering.
- Particle effects.
- Audio scheduling and synchronization.
- Rendering order, transforms, clipping, and blending.
- Configuration defaults and optional resources.
- Error handling and diagnostics.

Do not implement package-specific hacks merely to make the named examples pass.

Prefer general, specification-correct fixes that improve compatibility across engines and charts.

If a package requires functionality outside the renderer's currently supported scope, identify the missing functionality and implement it where feasible. Otherwise, report the limitation accurately.

Never silently substitute incorrect behavior just to prevent crashes.

## 4. Consolidate the renderer

The renderer has undergone substantial iterative development. Audit the architecture for accumulated duplication, inconsistent implementations, temporary workarounds, obsolete compatibility layers, and fragmented functionality.

Where appropriate:

- Consolidate equivalent implementations.
- Establish clear sources of truth for shared renderer behavior.
- Unify package parsing and resource resolution where practical.
- Reduce unnecessary duplication between desktop and browser implementations.
- Preserve platform-specific functionality where genuine platform differences require it.
- Centralize common compatibility behavior.
- Improve diagnostics so future broken packages can be investigated efficiently.
- Remove obsolete code only after establishing that it is genuinely unused.
- Update documentation to reflect the actual architecture.

Avoid unnecessary rewrites or architectural churn.

Consolidation must not sacrifice existing compatibility, performance, or rendering correctness.

## 5. Desktop and browser compatibility

Both desktop and browser renderer implementations are in scope for this task.

Where a bug originates in shared renderer semantics, fix it at the appropriate shared layer or ensure both implementations receive equivalent corrections.

Do not introduce desktop/browser behavioral divergence without a documented technical reason.

Preserve existing browser functionality, including:

- CPU rendering.
- WebGPU rendering.
- Rust/WASM execution.
- WebCodecs video export.
- FFmpeg compatibility export.
- Background export infrastructure.
- MV loading and timestamp-based decoding.
- MV brightness controls.
- BGM offset synchronization.
- Nonzero-range exports.
- Existing cancellation and progress-reporting behavior.

Previous validation demonstrated successful Firefox MV preview and export, including a full 7,606-frame chart export, and Edge CPU/WebGPU parity within a maximum channel error of one.

Treat these as historical validation results, not proof that the migrated repository still passes.

Near-1-GiB FFmpeg input support was previously unresolved because the existing full-buffer pipeline can require multiple large memory allocations. Do not claim this limitation has been resolved unless it is independently demonstrated.

## 6. Regression testing

Convert the newly discovered broken packages into reproducible regression cases.

For each package, establish:

- Behavior before the fix.
- Root cause.
- Behavior after the fix.
- Whether the package now loads.
- Whether the Watch Runtime executes correctly.
- Whether representative frames render correctly.
- Whether audio and export work where applicable.
- Whether desktop and browser behavior agree where applicable.

Run existing regression tests to detect unintended changes.

Test representative frames across chart timelines, not exclusively the opening frame.

Where possible, compare against trusted Sonolus reference output. Distinguish verified visual correctness from simply producing a nonempty image.

Include CPU/WebGPU parity checks where relevant.

Use targeted tests during development, followed by broader regression validation.

Do not declare a package fixed merely because it no longer crashes.

## 7. Storage and build discipline

The repository previously grew beyond 100 GiB due to build caches, duplicated fixture environments, and generated test artifacts.

Although it has now been migrated to my main PC, avoid repeating this problem.

- Reuse existing fixtures instead of creating unnecessary full copies.
- Avoid duplicating entire Android SDK or AVD environments.
- Avoid unnecessary full-chart exports when targeted frames are sufficient.
- Retain useful regression evidence without generating excessive intermediate files.
- Keep generated artifacts separate from source files.
- Inspect disk usage before unusually large builds or test operations.
- Do not delete existing fixtures, historical evidence, or user data without authorization.
- Do not rewrite Git history.

## 8. Execution requirements

Work autonomously through investigation, implementation, and validation.

Do not stop after producing an audit or a proposed plan. Implement the actual repairs.

Prioritize:

1. Renderer correctness.
2. Engine and package compatibility.
3. Regression prevention.
4. Desktop/browser consistency.
5. Architectural consolidation.
6. Performance and resource efficiency.
7. Documentation.

If context compaction occurs, preserve a concise progress record containing discovered root causes, completed fixes, pending work, and test results so the task can resume without repeating investigations.

Do not commit or push changes unless explicitly authorized.

## 9. Final deliverables

Provide a comprehensive report containing:

- Initial repository and migration state.
- Every discovered broken package.
- Root causes for each failure.
- Implemented fixes.
- Consolidated or removed code and the rationale.
- Files changed.
- Desktop and browser validation results.
- Before/after compatibility results.
- Visual correctness evidence.
- Remaining unsupported functionality.
- Any regressions or unresolved issues.
- Build and test commands used.
- Generated artifact locations.
- Final disk usage impact.

Include a compatibility matrix for every newly discovered broken package.

Clearly distinguish PASS, PARTIAL, FAIL, NOT APPLICABLE, and UNVERIFIED.

Do not conceal failures or claim correctness without supporting evidence.

The objective is not merely to make these specific files work. The objective is to make Sono-Renderer more robust, maintainable, consolidated, and compatible with a wider range of Sonolus engines and packages.

Begin by inspecting the repository and reproducing the newly reported failures.

## Expanded specification conformance and Linux support specification

Repair, consolidate, audit, and stabilize Sono-Renderer until the following acceptance criteria are satisfied:

## 1. Package compatibility and renderer repair

- All packages in TestingSuite/broken, including arrow.scp, holodreams+.zip engine files, and hololive.scp, have been investigated.
- All reproducible renderer defects exposed by these packages are repaired at their underlying source, without package-specific hacks.
- All renderable packages successfully load, execute, and render representative frames correctly.
- Desktop and browser renderer behavior is consistent.
- Existing working functionality passes regression testing.
- Redundant renderer implementations and obsolete compatibility workarounds are consolidated where safe.
- Every repaired defect has reproducible regression coverage.

## 2. Comprehensive official Sonolus semantics audit

Perform a comprehensive, systematic audit of Sono-Renderer against official Sonolus documentation, specifications, officially maintained source repositories, and official reference implementations.

Start with:

- https://wiki.sonolus.com/
- https://sonolus.com/
- https://github.com/sonolus

Discover additional authoritative sources through these official resources.

Do not rely exclusively on existing Sono-Renderer documentation, third-party engine implementations, historical assumptions, or previous compatibility patches.

Identify the Sonolus versions supported by the renderer and the versions required by the available engine and chart fixtures. Audit version-specific semantics rather than assuming that the latest specification applies identically to historical engines.

Build a comprehensive specification coverage matrix that enumerates all documented functionality relevant to the renderer.

Audit every relevant subsystem, including but not limited to:

- Engine package formats and resource resolution.
- Engine configuration and data structures.
- Watch Runtime semantics.
- Every documented Watch Runtime VM function and operation.
- Function argument evaluation order and evaluation frequency.
- Numeric precision, rounding, overflow, modulo, comparison, and exceptional values.
- Control flow, branching, loops, and short-circuit behavior.
- Memory blocks, addressing, permissions, initialization, and lifetime.
- Entity references, archetypes, imports, and shared memory.
- Entity lifecycle, callback ordering, and execution scheduling.
- Sequential and parallel callback semantics.
- Time, scaled time, time-scale groups, seeking, and timeline behavior.
- Initialization, preprocessing, spawning, updating, and termination.
- Randomness and deterministic execution where specified.
- Skin sprites, texture atlases, and resource indexing.
- Coordinate systems, transforms, geometry, and layout.
- Draw ordering, depth, clipping, blending, opacity, and interpolation.
- Background rendering and background transforms.
- Particle effects, transformations, lifetime, and scheduling.
- Audio effects, scheduling, synchronization, and BGM offsets.
- UI and HUD rendering.
- Options, configuration defaults, and optional resources.
- Replay data and Watch Runtime interactions.
- Version-specific differences, deprecated behavior, and compatibility requirements.
- Any additional renderer-related semantics discovered during the official specification audit.

This list is a starting point, not an exhaustive boundary. Derive the complete audit scope from the official documentation itself.

For each documented semantic requirement:

1. Identify the authoritative source, exact section, and relevant Sonolus version.
2. Locate the corresponding Sono-Renderer implementation.
3. Determine whether the implementation conforms to the specification.
4. Establish reproducible tests for the expected behavior, including relevant edge cases.
5. Repair incorrect, incomplete, inconsistent, or missing implementations.
6. Validate the corrected behavior.
7. Record the result in the specification coverage matrix.

Do not merely check whether a function exists. Verify its actual behavior, side effects, evaluation order, numerical semantics, and interactions with other runtime functionality.

Do not restrict the audit to defects exposed by currently available packages. Proactively identify latent compatibility defects before they appear in real charts.

Missing implementations must be implemented. Incorrect implementations must be corrected. Incomplete implementations must be completed.

## 3. Specification authority and ambiguity

Use the official specification as the primary source of truth.

Where official documentation is incomplete, ambiguous, or inconsistent:

- Investigate official source code and reference implementations.
- Compare behavior against the official Sonolus client using controlled fixtures.
- Distinguish documented requirements from empirically observed behavior.
- Investigate discrepancies between specification versions and actual client behavior.
- Do not invent semantics or silently adopt arbitrary behavior.
- Continue investigating unresolved ambiguities through additional authoritative sources and empirical testing.

Third-party engines and existing renderer behavior may provide useful evidence but must not override authoritative specifications without a documented justification.

Preserve links, version identifiers, commit references where available, and access dates for sources used in the audit.

## 4. Specification conformance testing

Create or extend a systematic Sonolus conformance test suite.

Include:

- Isolated tests for every documented Watch Runtime VM operation.
- Memory and lifecycle tests.
- Numerical edge-case tests.
- Evaluation-order and side-effect tests.
- Cross-operation interaction tests.
- Synthetic engine and chart fixtures where existing charts do not provide sufficient coverage.
- Real-world package regression tests.
- Desktop/browser behavioral parity tests.
- CPU/WebGPU visual parity tests.
- Differential tests against official Sonolus client behavior.

Do not use the current renderer implementation as the sole oracle for expected results.

Expected results must be independently justified through official specifications, mathematical derivation, or verified official client behavior.

Avoid tests that simply reproduce existing implementation assumptions.

Do not weaken assertions, increase error tolerances without justification, disable failing tests, or modify expected results merely to obtain passing tests.

When a test fails, investigate and correct the underlying implementation.

## 5. Consolidation and architecture

Consolidate fragmented, duplicated, obsolete, and inconsistent implementations where doing so improves maintainability and specification conformance.

Establish clear sources of truth for shared Sonolus semantics.

Prefer shared runtime implementations over independently maintained desktop and browser compatibility patches.

Preserve necessary platform-specific behavior and document justified implementation differences.

Avoid unnecessary architectural rewrites, package-specific workarounds, and speculative abstractions.

Ensure consolidation does not introduce behavioral regressions or reduce specification coverage.

## 6. Persistent audit and progress tracking

Maintain persistent documents inside the repository containing:

- Official source inventory.
- Specification coverage matrix.
- Package compatibility matrix.
- Discovered defects and their root causes.
- Implemented repairs.
- Completed and pending audit sections.
- Regression and conformance test results.
- Architectural consolidation decisions.
- Outstanding defects and unresolved specification ambiguities.

Each specification coverage entry must identify:

- Semantic requirement.
- Official source and relevant version.
- Relevant implementation location.
- Verification method.
- Test coverage.
- Current conformance status.
- Outstanding issues, if any.

Use explicit statuses:

- VERIFIED
- PARTIAL
- INCORRECT
- MISSING
- UNVERIFIED

Every status other than VERIFIED represents outstanding work that must be investigated and resolved before goal completion.

Do not use status classifications to exclude difficult renderer requirements from the audit.

Keep these documents updated throughout execution so that context compaction, connection failures, and session interruptions do not cause duplicated work or lost findings.

## 7. Execution constraints

Follow the detailed requirements in my previous message.

Continue iterating through investigation, official specification research, implementation, testing, and consolidation.

Do not consider successful compilation, absence of crashes, or production of nonempty rendered frames sufficient evidence of correctness.

Preserve original fixtures, existing user changes, and Git history.

Avoid excessive disk consumption, unnecessary full-chart exports, duplicated Android environments, and redundant testing artifacts.

Use targeted tests during implementation and broader regression validation after related fixes are consolidated.

Do not commit or push without explicit authorization.

The audit must encompass the complete Sonolus specification relevant to Sono-Renderer's intended functionality, including Watch Runtime execution, rendering, audio, engine compatibility, and package handling.

Do not narrow the audit scope to avoid difficult implementation work.

When an implementation approach fails, investigate alternative approaches. When existing tests are insufficient, create additional tests. When existing fixtures are insufficient, create synthetic fixtures. When documentation is insufficient, investigate official reference behavior.

Do not stop after identifying defects, writing recommendations, or producing an implementation plan. Implement and validate the actual repairs.

## 8. Completion criteria

Only mark the goal complete when:

- Every identified broken package has been investigated.
- Every discovered reproducible renderer defect has been repaired.
- Every relevant official Sonolus semantic requirement has an explicit coverage matrix entry.
- All relevant semantics have been systematically audited.
- Incorrect, incomplete, and missing semantics have been corrected.
- Every specification coverage entry is VERIFIED.
- Every repaired defect has reproducible regression coverage.
- Existing working functionality passes regression testing.
- Desktop and browser consistency has been validated.
- CPU/WebGPU rendering consistency has been validated.
- Architectural consolidation has been completed.
- A final compatibility and specification conformance report documents actual evidence, source references, architectural changes, and verification results.

Do not claim complete Sonolus conformance when relevant functionality remains unverified.

Do not redefine the goal around a smaller or easier subset of the requirements.

Do not mark the goal complete while outstanding defects, incomplete implementations, failed tests, or unverified semantic requirements remain.

Continue iterating until the acceptance criteria are satisfied.

The ultimate objective is a specification-driven, broadly compatible, maintainable Sono-Renderer implementation whose correctness is supported by comprehensive, systematic evidence rather than accumulated package-specific fixes.

## 9. Mandatory native Linux support

Linux support must be a mandatory acceptance criterion, not an optional enhancement. Satisfy all of the following:

- Produce a native Linux x86-64 release executable.
- Audit and eliminate unnecessary Windows-specific dependencies and assumptions.
- Share the renderer core and Sonolus runtime semantics across Windows, Linux, and browser implementations.
- Preserve desktop feature parity, including CPU/GPU rendering, package loading, audio, MV, brightness controls, and image/video export.
- Use Ubuntu 24.04 LTS as the initial Linux validation baseline.
- Validate using an actual Linux execution environment, including WSL2 where appropriate.
- Verify Windows/Linux rendering and runtime parity.
- Provide reproducible Linux build scripts, dependency documentation, and release packaging.
- Add Windows and Linux CI build validation.
- Preserve all existing Windows and browser functionality.

Linux implementation and validation results must be recorded in the persistent audit documents and final compatibility/conformance report. Do not mark the goal complete while any Linux requirement above remains unverified or incomplete.

## 10. Mandatory documentation consolidation and repository organization

Extend the existing goal to include comprehensive documentation consolidation and repository organization.

## Documentation audit

Inspect all documentation throughout the repository, including Markdown files, text files, implementation plans, audit reports, compatibility reports, testing documentation, progress logs, and historical investigation notes.

Identify:

- Duplicate documentation.
- Contradictory or outdated information.
- Superseded implementation plans.
- Fragmented architectural descriptions.
- Redundant validation reports.
- Historical progress logs that no longer reflect the implementation.
- Documentation describing functionality that has since changed or been removed.
- Important information that exists only in temporary reports.

## Documentation consolidation

Establish a clean, maintainable documentation structure with clear sources of truth.

Prefer a structure similar to:

- README.md — concise project overview, features, quick start, and AI disclosure.
- docs/ARCHITECTURE.md — renderer architecture, shared core, runtime, and platform-specific components.
- docs/BUILDING.md — Windows, Linux, and browser build instructions.
- docs/USAGE.md — renderer usage, configuration, and export functionality.
- docs/SONOLUS_SEMANTICS.md — specification interpretation and runtime behavior.
- docs/CONFORMANCE.md — official specification coverage matrix and verification evidence.
- docs/COMPATIBILITY.md — supported engine versions, package compatibility, and regression results.
- docs/TESTING.md — testing infrastructure, fixtures, conformance tests, and validation procedures.
- docs/DEVELOPMENT.md — development conventions and maintenance procedures.
- docs/PROGRESS.md — consolidated active development and audit progress.
- docs/archive/ — genuinely valuable historical documentation that should be retained but is no longer authoritative.

Adapt this structure to the actual repository rather than blindly creating unnecessary files.

Consolidate related information into existing authoritative documents instead of continuously generating new standalone reports.

Preserve SONOLUS_CONFORMANCE_GOAL.md and its complete acceptance criteria if it has been created. Otherwise, preserve the complete active goal specification in a permanent repository document.

## Documentation correctness

Cross-reference documentation against the actual implementation and verified test results.

- Correct outdated architectural descriptions.
- Remove superseded instructions.
- Update build commands and dependency requirements.
- Remove references to obsolete implementations.
- Correct inaccurate compatibility claims.
- Clearly distinguish verified functionality from ongoing work.
- Preserve official Sonolus source references and version-specific findings.
- Preserve the existing AI disclosure and its intended meaning.
- Preserve valuable technical findings, regression evidence, and historical context.

Do not remove unique information merely to reduce documentation size.

Merge unique information into the appropriate authoritative document before removing redundant documentation.

## Repository organization

Audit the repository for unnecessary organizational fragmentation.

Consolidate redundant scripts, test harnesses, configuration files, and generated report structures where appropriate.

Establish consistent naming conventions and directory organization.

Keep source code, documentation, test fixtures, generated artifacts, and temporary outputs clearly separated.

Update internal references, scripts, and documentation links when files are relocated.

Do not break existing workflows or introduce unnecessary directory restructuring.

Do not delete original fixtures, unique regression evidence, user data, or existing uncommitted work.

## Ongoing documentation discipline

Throughout the remaining renderer repair and specification audit:

- Update existing authoritative documentation instead of creating a new Markdown report for every investigation.
- Maintain one consolidated progress document.
- Maintain one authoritative specification coverage matrix.
- Maintain one authoritative package compatibility matrix.
- Keep detailed machine-readable test results in appropriately organized artifact directories.
- Avoid duplicating the same findings across multiple documents.
- Keep README.md concise and link to detailed documentation.
- Ensure documentation remains synchronized with implementation changes.

## Completion criteria

Documentation consolidation is a mandatory part of the existing goal.

Before marking the goal complete:

- All documentation must have been audited.
- Redundant documentation must have been consolidated.
- Contradictory and outdated documentation must have been corrected.
- Unique technical information must have been preserved.
- Documentation must accurately describe the final implementation.
- Internal documentation links must resolve correctly.
- Windows, Linux, and browser build and usage instructions must be current.
- The repository must have a clear, maintainable documentation hierarchy.

Report which documents were merged, relocated, archived, updated, or removed, and explain the rationale.

Do not weaken or replace any existing renderer repair, specification conformance, Linux support, or regression-testing requirements.

Continue executing the expanded goal.

## 11. Mandatory browser renderer regression repair

The production browser renderer has reported this regression:

`Error: te().load_resources_with_skin_name is not a function`

Replacing the `web/` directory alone did not resolve the error, while desktop rendering continued to work. Treat this as a mandatory production browser regression within the conformance goal. Do not declare success from compilation alone, remove skin-name functionality, or add a workaround that hides the underlying mismatch.

- Trace every `load_resources_with_skin_name` reference from the frontend through the generated JavaScript bindings to the Rust implementation.
- Verify the method is exported correctly through wasm-bindgen.
- Inspect the actual generated JavaScript and WASM artifacts, not only Rust source.
- Determine whether the production build contains outdated or mismatched generated artifacts.
- Investigate build scripts, artifact paths, service workers, browser caching, and deployment configuration.
- Perform a clean WASM and frontend production build.
- Reproduce the issue using the production build in a real browser.
- Verify package loading, default skin loading, custom skin selection, preview rendering, and video export.
- Add an automated frontend/WASM interface compatibility check that prevents future mismatches.
- Document the root cause and exact commands and directories needed for a correct production deployment.
- Preserve the existing conformance goal and all unrelated changes.

This regression is not closed until production-browser evidence demonstrates the required package, skin, preview, and export behavior against the generated production assets and the deployment instructions identify the correct artifact set.

## 12. Mandatory Node-only standard frontend build and artifact separation

The production npm build must remain usable by the existing Node.js-only Pterodactyl deployment, which can fail with `spawnSync cargo ENOENT` when Rust compilation is made an implicit part of the standard frontend build. Preserve the existing Express deployment workflow and do not add an unnecessary production dependency.

- Separate WASM compilation from the standard frontend build.
- Keep interface compatibility validation mandatory in the standard build.
- Allow `npm run build` to consume precompiled, matching WASM and JavaScript binding artifacts without requiring Cargo, rustup, or wasm-bindgen-cli.
- Provide `npm run build:full` to regenerate WASM artifacts and then perform the standard production build.
- Ensure CI generates and distributes the precompiled artifacts required by the standard build.
- Ensure production builds fail on missing, corrupt, stale, or frontend-incompatible bindings instead of silently bundling them.
- Preserve the artifact SHA-256 checks, wasm-bindgen version checks, and `RendererSession` interface validation.
- Preserve the existing Express deployment workflow.

## 13. Mandatory standalone `web/` artifact validation

Production deployments contain the complete `web/` directory and do not contain the parent Sono-Renderer repository. Therefore build-time source freshness verification and production artifact integrity/interface verification have distinct scopes.

- Keep `rendererSourceDigest()` and its checks confined to full-checkout WASM generation/source-freshness verification. Its inputs may include parent-repository files such as `src/` and `.cargo/` that do not exist in a production `web/` deployment.
- The standard `npm run build` must succeed from an isolated copy containing only `web/`, its installed Node dependencies, and matching precompiled WASM/JavaScript bindings; it must not need Rust or access to the parent repository.
- Production artifact validation must not hash or require files outside `web/`.
- Retain generated artifact SHA-256 verification, the wasm-bindgen version check against the web workspace lockfile, and `RendererSession` interface compatibility validation against generated declarations, JavaScript, and WASM exports.
- Test by copying only `web/` to an isolated directory and running the standard build with no access to the parent repository.
- Do not introduce another mandatory production dependency.

Record this separation, the isolated-copy command and result, and the required CI artifact workflow in the deployment documentation and consolidated progress evidence. These addenda extend the acceptance criteria above and do not replace or narrow any earlier renderer repair, Sonolus semantics, Linux, regression, or documentation requirement.
