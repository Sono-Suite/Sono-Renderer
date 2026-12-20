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

# Integrate Next Sekai Engine (NSE) Across Sono-Renderer

Implement first-class **Next Sekai Engine (NSE)** support in both the web and desktop versions of Sono-Renderer.

Repository: `Sono-Suite/Sono-Renderer`

## 1. Initial investigation

Before modifying anything:

- Inspect the existing desktop and web renderer architectures.
- Identify how engines are currently loaded, selected, initialized and executed.
- Investigate the official Next Sekai Engine repository:
  https://github.com/Next-SEKAI/sonolus-next-sekai-engine
- Identify its latest stable release and official distribution mechanism.
- Determine which engine assets, configurations and runtime components are required.
- Inspect existing NSE compatibility and identify opportunities for engine-specific optimizations.

Do not assume that the latest version is the same as a previously inspected version. Verify it against the official upstream source.

## 2. Web version: Node.js integration

Integrate NSE into the web version specifically through Node.js build tooling.

Requirements:

- Automatically acquire and bundle the latest verified stable NSE release during the build process.
- Pin the resolved version so builds remain reproducible.
- Do not require users to manually download an NSE engine ZIP.
- Ensure the engine and its required assets are included in the deployed web distribution.
- Avoid downloading the engine again on every page load.
- Preserve offline rendering functionality after the initial application distribution.
- Handle missing, corrupted or incompatible bundled assets gracefully.

Use the existing Node.js build infrastructure and preserve the current SvelteKit/Vite architecture.

## 3. Desktop version: NSE integration

Apply equivalent NSE integration to the desktop renderer.

Requirements:

- Bundle the same verified NSE release.
- Include the necessary engine assets in desktop packaging.
- Make NSE available without requiring a separate manual download.
- Preserve manual engine selection and support for external engine ZIPs.
- Ensure the desktop application can operate without internet connectivity after installation.

Do not redesign the desktop UI unnecessarily.

## 4. NSE-specific optimizations

Implement optimizations specifically for Next Sekai Engine wherever technically justified.

Investigate:

- Engine initialization and loading.
- Watch VM execution.
- Memory allocation and access patterns.
- Chart parsing and data preparation.
- Rendering and frame scheduling.
- Particle and effect processing.
- Audio initialization, playback and cleanup.
- Resource caching and reuse.

Requirements:

- Automatically detect whether the active engine is NSE.
- Enable NSE-specific optimizations by default.
- Retain the existing generic rendering path for other engines.
- Do not assume that NSE-specific behavior is universally compatible with other engines.
- Avoid unnecessary abstractions or duplicated implementations.
- Only introduce optimizations supported by actual implementation details or measurable performance improvements.

If an optimization requires changes to shared renderer code, ensure the generic engine path remains unaffected.

## 5. Version management

Establish a reliable source of truth for the bundled NSE version.

- Pin the exact upstream version.
- Record upstream provenance.
- Make updating NSE straightforward.
- Avoid silently changing engine versions between builds.
- Validate downloaded artifacts before packaging.
- Do not bundle release candidates or development builds unless explicitly requested.

Both desktop and web should use the same verified NSE release.

## 6. Compatibility and regression testing

Test both renderer targets.

At minimum:

- NSE engine initialization.
- NSE Watch execution.
- Existing Next Rush compatibility.
- Existing Horizon compatibility.
- Generic Sonolus engine fallback.
- Resource loading.
- Audio and particle behavior.
- Desktop packaging.
- Web production build.
- Offline operation.

Compare rendering output against existing reference fixtures wherever possible.

Record any unsupported behavior honestly. Do not claim full compatibility based solely on successful compilation.

## 7. Development constraints

These are important:

- Make the minimal necessary changes.
- Preserve my existing architecture wherever possible.
- Preserve my existing coding style.
- Keep code readable and maintainable.
- Do not minify, compress or unnecessarily restructure code.
- Do not perform unrelated housekeeping or refactoring.
- Do not redesign existing interfaces.
- Do not break existing engine selection workflows.
- Do not remove existing functionality.
- Keep desktop and web behavior consistent where appropriate.

This is an engine integration and optimization task, NOT a general renderer rewrite.

## 8. Final deliverables

After implementation:

1. Summarize the architecture changes.
2. Identify the exact NSE version bundled.
3. List all modified and added files.
4. Explain which NSE-specific optimizations were implemented.
5. Provide build and test results for both targets.
6. Document remaining compatibility limitations.
7. Provide a comparison of NSE rendering performance before and after optimization where measurable.

**Proceed with implementation.** Do not stop after producing an investigation report. If a required upstream capability or dependency cannot be verified, explain the limitation rather than inventing an implementation.

## 9. Next Sekai Skin integration

In addition to Next Sekai Engine, integrate the **Next Sekai Skin (NxSk)** into both the web and desktop versions of Sono-Renderer.

I have obtained permission from Burrito to bundle the Next Sekai Skin by default.

### Existing local reference

I have an existing skin package available at:

`C:\Users\Admin\Documents\GitHub\Sono-Renderer\TestingSuite\Sekai (NxSk) Skin(1).scp`

Use this as a reference and inspect its contents.

### Investigation

- Identify the official Next Sekai Skin distribution and upstream source.
- Determine whether an official npm package or another supported distribution mechanism exists.
- Identify the latest stable version.
- Compare the supplied `.scp` against the official distribution.
- Verify its required assets, configuration and compatibility with NSE.
- Do not assume the supplied package is the latest version.

### Integration

- Bundle the verified Next Sekai Skin by default.
- Include it in both web and desktop distributions.
- Make it available offline.
- Avoid requiring users to manually import the skin.
- Preserve manual skin selection and existing custom skin support.
- Ensure the skin works with the bundled NSE version.

### Optimizations

- Optimize skin asset loading and caching.
- Avoid repeatedly decompressing or parsing unchanged assets.
- Reuse prepared resources where safe.
- Avoid duplicating skin assets unnecessarily between rendering sessions.

### Compatibility

- NSE should use Next Sekai Skin by default.
- Other engines must retain their existing skin behavior.
- Do not force Next Sekai Skin onto incompatible engines.
- Preserve user overrides.

### Version management

Pin and document the exact skin version and its provenance. Keep the engine and skin versions independently identifiable.

Do not substitute an outdated local `.scp` for a newer verified upstream release.

Include the skin integration in the same testing, packaging and regression-testing process as NSE.

## 10. Next Sekai UI Presentation Pack integration

Also integrate the Next Sekai UI Presentation Pack into both the web and desktop versions of Sono-Renderer.

### Existing local reference

The package is available at:

`C:\Users\Admin\Documents\GitHub\Sono-Renderer\TestingSuite\Sekai UI Presentation Pack(1).zip`

Inspect this archive and establish:

- Its directory structure and contents.
- Its intended purpose within the Next Sekai ecosystem.
- Required resources and dependencies.
- Whether it contains UI assets, presentation definitions, effects, configurations, or other rendering resources.
- Its version and provenance.
- Its distribution and licensing requirements.

Use the supplied archive as a reference, but investigate whether a newer official distribution exists.

### Integration requirements

- Bundle the verified presentation pack by default.
- Include it in both web and desktop distributions.
- Ensure it works offline.
- Avoid requiring users to manually import the presentation pack.
- Preserve support for custom presentation packs.
- Ensure compatibility with the bundled Next Sekai Engine and Next Sekai Skin.
- Avoid duplicating assets unnecessarily.
- Implement appropriate caching and resource preparation.

Do not assume that the presentation pack is interchangeable with a skin or engine. Integrate it according to its actual format and intended runtime behavior.

## 11. Update renderer conformance goals

Update the existing conformance documentation and implementation goals to explicitly account for the bundled Next Sekai ecosystem.

**IMPORTANT: Extend the existing conformance requirements. Do not remove, weaken, replace, or silently downgrade any existing requirements.**

Preserve all existing:

- Sonolus compatibility requirements.
- Watch execution and VM conformance requirements.
- Rendering correctness requirements.
- Audio and particle requirements.
- Resource handling requirements.
- Platform-specific requirements.
- Existing test cases and compatibility targets.
- Known limitations and outstanding work.

Add the following new conformance targets:

### Next Sekai ecosystem conformance

1. **Next Sekai Engine**
   - Official engine initialization.
   - Engine configuration and resource loading.
   - Watch execution compatibility.
   - NSE-specific rendering behavior.
   - Engine lifecycle and cleanup.
2. **Next Sekai Skin**
   - Default skin availability.
   - Asset loading and decoding.
   - Skin rendering and presentation.
   - Compatibility with NSE.
   - Custom skin overrides.
3. **Next Sekai UI Presentation Pack**
   - Presentation resource loading.
   - UI and presentation rendering.
   - Required effects and assets.
   - Integration with NSE and Next Sekai Skin.
   - Custom presentation pack overrides.
4. **Cross-platform consistency**
   - Web and desktop use the same verified component versions.
   - Equivalent rendering behavior wherever platform capabilities permit.
   - Offline availability.
   - Reproducible packaging.
   - Regression testing against existing supported engines.

### Conformance reporting

Update the existing conformance matrix rather than creating a disconnected replacement.

For each requirement, distinguish:

- Implemented and verified.
- Implemented but not fully verified.
- Partially supported.
- Unsupported.
- Not yet investigated.

Do not mark a requirement as passing merely because the application builds successfully.

Preserve historical test results where useful, and clearly distinguish newly added NSE-specific tests from existing generic Sonolus tests.

The overall conformance goal must become a superset of the previous requirements.

## 12. Final integration expectations

The intended default bundled ecosystem is:

- Next Sekai Engine.
- Next Sekai Skin.
- Next Sekai UI Presentation Pack.

All three should be available in both desktop and web distributions, subject to their respective verified compatibility and distribution requirements.

Keep their versions independently identifiable and reproducibly pinned.

Continue supporting other Sonolus engines, skins and presentation packs.

Do not sacrifice generic compatibility to optimize NSE.

Maintain the existing minimal-change, readable-code and no-unnecessary-refactoring requirements throughout.

## 13. GitHub and GitHub Actions — actual implementation and delivery

You are expected to work directly with the GitHub repository, not merely generate suggested changes.

Repository: `Sono-Suite/Sono-Renderer`

### Git operations

1. Inspect the current Git branch, working tree and recent commit history.
2. Preserve any pre-existing user changes. Never overwrite or discard unrelated work.
3. Implement the requested changes directly in the repository.
4. Stage and commit the completed changes using meaningful, descriptive commit messages.
5. Push the implementation branch to GitHub.
6. Verify that the pushed commits are present on GitHub.
7. Provide the commit hashes and links in your final report.

Do not force-push, rewrite existing history, or overwrite unrelated commits.

If working directly on the default branch is prohibited or unsafe, use a dedicated implementation branch and open a pull request.

### GitHub Actions integration

Inspect all existing GitHub Actions workflows before making changes.

Use GitHub Actions to validate the implementation.

Where appropriate, extend existing workflows rather than creating redundant ones.

The CI pipeline should cover:

- Rust compilation and tests.
- Web Node.js dependency installation.
- NSE dependency/version verification.
- NSE engine bundling.
- Next Sekai Skin acquisition and asset verification.
- Presentation pack bundling.
- Web production build.
- Desktop compilation and packaging.
- Existing generic engine compatibility tests.
- NSE-specific conformance tests.
- Offline bundle verification.

### Reproducibility

Ensure CI builds use pinned dependency versions and reproducible inputs.

Do not silently download an arbitrary latest release during every production build.

Use an explicit version-update process that verifies upstream versions and asset hashes.

Do not expose credentials, API tokens or other secrets in workflow logs.

### GitHub Actions execution

After implementation:

1. Commit and push the changes.
2. Trigger the relevant GitHub Actions workflows.
3. Monitor their actual execution.
4. Investigate and fix failures caused by your implementation.
5. Rerun failed workflows after fixes.
6. Verify the final workflow status on GitHub.

Do not claim CI passed unless the workflows actually completed successfully.

If a workflow cannot run because of unavailable permissions, secrets, runners or infrastructure, report that explicitly.

### Final delivery requirements

Provide:

- GitHub repository and branch.
- Commit hashes and commit links.
- Files changed.
- GitHub Actions workflow links.
- Actual CI results.
- Build and packaging results for web and desktop.
- Remaining failures or limitations.

**Completion means implemented, committed, pushed and tested through GitHub Actions—not merely a proposed patch or local code changes.**

## 14. Automated release engineering and GitHub Releases

Extend the existing Sono-Renderer development and conformance goal to include automated release engineering and GitHub Releases.

### Release automation

Implement GitHub Actions workflows that build, validate, package, and publish release artifacts for:

- Windows x86-64 desktop renderer.
- Linux x86-64 desktop renderer.
- Standalone web renderer, including precompiled WASM artifacts and all required Node.js deployment files.
- Additional supported platforms where actual build and verification coverage exists.

### Packaging requirements

- Include all required runtime assets, dependencies, and deployment instructions.
- Bundle the pinned Next SEKAI engine and authorized resources where applicable.
- Preserve generic Sonolus compatibility and MV support.
- Generate SHA-256 checksums and machine-readable build manifests.
- Include applicable licenses and third-party notices.
- Exclude proprietary inspection corpora, official Sonolus APKs, recovered implementation material, secrets, test caches, and unnecessary development artifacts.

### CI/CD requirements

- Run appropriate regression tests before publishing.
- Use dependency caching to avoid unnecessary recompilation.
- Ensure the standalone web distribution requires only Node.js, without Rust tooling or access to the parent repository.
- Verify packaged executables and deployment artifacts rather than only verifying compilation.
- Use least-privilege GitHub Actions permissions.
- Support manual release workflow dispatch and version-tag-triggered releases.

### GitHub Releases

- Publish actual downloadable release binaries to the Sono-Suite/Sono-Renderer GitHub Releases page.
- Generate release notes describing changes, compatibility, known limitations, and verification status.
- Use prereleases for development builds while the broader conformance goal remains incomplete.
- Do not publish incomplete or insufficiently tested builds as stable releases.
- Do not create a new release for every ordinary commit.
- Never silently overwrite existing stable release artifacts.

Preserve the existing repository structure, coding style, functionality, and conformance acceptance criteria. Audit existing workflows before introducing new ones, and reuse existing build and packaging infrastructure wherever possible.

Implement and validate the complete release pipeline, including actual GitHub release publication when repository permissions permit. Record any remaining limitations accurately.

## 15. Development and stable branch policy

Use the existing `dev` and `main` branches for Sono-Suite/Sono-Renderer.

- `dev` is the primary development and integration branch. Perform ongoing conformance work, Next SEKAI optimizations, feature development, and experimental changes here.
- `main` is the stable production and release branch. Only promote validated changes from `dev` to `main`.
- Run CI on both branches.
- Publish development prereleases from `dev` and stable releases from validated version tags on `main`.
- Preserve both branches and their existing history.
- Do not force-push, reset remote branches, or automatically promote incomplete development work to main.
- Inspect existing branch differences before merging.
- Preserve known-good releases and document outstanding limitations.

Continue the existing development, conformance, optimization, and release engineering goals under this branching model.

## 16. Sono-Overlay integration and tracked reference fixtures

Integrate the authorized Sono-Overlay resources into Sono-Renderer while preserving the renderer's generic Sonolus behavior and existing overlay presentation behavior.

### License and redistribution review

- Verify the official Sono-Overlay source repository, upstream version, code license, artwork/resource terms, and redistribution permissions before bundling each component.
- Preserve upstream attribution, license notices, version or immutable commit identifiers, and SHA-256 hashes for every vendored component.
- The project owner confirms separate written permission for redistribution of the supplied UI Presentation Pack in both web and desktop Sono-Renderer distributions. Record that permission scope in provenance metadata; it does not authorize unrelated upstream assets.
- Keep source code licensed under AGPL-3.0 distinct from the artwork and other resources governed by Nexint's terms.
- Do not bundle unrelated inspection files, private reference corpora, assets lacking redistribution permission, or other unrelated upstream materials.

### Tracked resources and regression fixtures

- Vendor only the required, licensed Sono-Overlay source resources and reference fixtures into clearly named, tracked directories.
- Keep the Sono-Overlay reference regression assertions active in CI. They must use tracked fixtures and pass when the ignored local `TestingSuite/Sono-Overlay` corpus is absent.
- Verify tracked reference bytes against a machine-readable manifest containing upstream repository, version, immutable commit, source path, license identifier, file sizes, upstream Git blob identifiers, and SHA-256 hashes.
- Provide an explicit, reproducible update command that fetches only reviewed upstream files from a supplied immutable commit. CI and production builds must validate pinned local bytes and must not download an arbitrary latest release.
- Exclude test-only source fixtures and inspection material from desktop and standalone web release packages.

### Runtime integration and distribution

- Use the authorized, hash-pinned UI Presentation Pack for native desktop and browser rendering where applicable, preserving its offline behavior, default presentation, custom overrides, and resource caching.
- Keep native and browser resource resolution consistent and avoid duplicate copies of prepared assets.
- Retain Node-only standalone web deployment: no Rust toolchain, Cargo, or parent-repository access may be required for the standard production web build or deployment.
- Verify CI, release packaging, and resource installation preserve the renderer's existing default profile while making the authorized presentation pack available.

Continue development and verification on `dev`; leave `main` unchanged until stable release readiness is established.

## 17. Interactive Next SEKAI preview responsiveness and performance

Extend the existing performance objectives to explicitly prioritize interactive Next SEKAI preview responsiveness.

The intended experience is comparable to a highly optimized, dedicated Project SEKAI renderer, while retaining full generic Sonolus compatibility.

Investigate and optimize:

- Time from chart selection to the first visible preview frame.
- Playback startup latency.
- Sustained preview FPS and frame-time consistency.
- Timeline seeking and scrubbing latency.
- Repeated preview initialization.
- Resource decoding, preparation, and caching.
- VM instruction dispatch and callback execution.
- Entity scheduling and active entity management.
- GPU resource reuse and draw batching.
- MV decoding and composition without blocking interactive playback.

Distinguish preview latency from offline export throughput. Benchmark both independently.

Use the bundled Next SEKAI ecosystem to eliminate unnecessary preparation overhead and enable engine-specific optimizations wherever correctness permits.

Keep optimizations compatible with future NSE updates. Prefer automatically generated, engine-fingerprinted execution plans over hardcoded assumptions about individual engine versions.

Preserve generic execution as a fallback, custom resource support, MV support, and all existing conformance requirements.

Apply these improvements to both desktop and browser implementations.

Record before-and-after measurements using identical charts, resources, resolutions, and hardware. Do not claim performance parity with other renderers without comparable measurements.

## 18. GPU-first rendering and testing priority

Prioritize hardware-accelerated GPU rendering (`wgpu` on desktop and WebGPU in browser) across development, testing, benchmarking, and default interactive workflows:

- Use GPU (`wgpu` / WebGPU) as the primary execution path for rendering, preview, and video export tests whenever a GPU adapter is available.
- Keep CPU rendering as a reference oracle for differential parity checks and as a documented fallback when no suitable GPU adapter exists (such as software-only CI runners or unsupported browsers).
- Expand automated tests for real charts, skins (including `TestingSuite/Broken/Arrow.scp`), particles, MV compositing, and HUD/UI rendering to execute directly on GPU backends and verify CPU/GPU parity within justified tolerances.
- Record the exact GPU adapter/backend name, driver/environment, resolution, frame hashes, and timing metrics for every GPU test and benchmark run.
- Do not silently fall back from GPU to CPU during a GPU test or benchmark; report adapter availability explicitly and distinguish hardware GPU evidence from software-adapter or CPU-only evidence.
- Optimize GPU resource reuse, bind groups, texture uploads/atlases, instancing/draw batching, and MV compositing to maximize interactive preview FPS and export throughput while preserving Sonolus conformance.

## 19. Comprehensive optimization targets and benchmark discipline

Extend existing performance and NSE-responsiveness requirements with systematic, measurable optimization work across desktop (`wgpu`/CPU), Watch VM, resource pipelines, export, and browser/WASM:

### Watch VM and scheduler execution
- Profile and reduce instruction dispatch, AST/node traversal, and per-callback overhead (e.g., flat indexed execution plans, constant folding, dead-branch elimination, pre-resolved memory block offsets, and avoiding string/hash lookups in hot loops).
- Keep optimization plans automatically generated and engine-fingerprinted (no fragile hardcoded single-version hacks) while preserving binary32 semantics, callback ordering, and generic fallback correctness.
- Reduce entity scheduling, active-set scanning, and per-frame sorting overhead across large charts (especially dense Next SEKAI charts).

### Memory efficiency and allocation discipline
- Eliminate avoidable per-frame heap allocations, temporary `Vec`/snapshot cloning, and redundant image/buffer copies in steady-state preview and export loops.
- Enforce bounded caches for decoded textures, MV frames, audio PCM, and prepared chart state so memory usage stays predictable across long charts and repeated chart switches.
- Address near-1-GiB streaming/input memory pressure in FFmpeg and browser export paths where full-buffer allocations currently bottleneck large inputs.

### Persistent caching and async preparation
- Avoid repeatedly decompressing ZIP/SCP archives, decoding PNG atlases, parsing Watch/engine JSON, or regenerating derived metadata across chart switches, seeks, and restarts when content hashes match.
- Support asynchronous/background preparation for chart parsing, asset decoding, audio decoding, and MV decoding so interactive UI and playback threads stay responsive.

### GPU rendering and compositing throughput
- Minimize per-frame GPU state switches, pipeline rebuilds, bind-group allocations, and redundant texture uploads.
- Batch/instance compatible sprite, HUD, and particle draws while preserving exact Sonolus draw-order (`Z1`–`Z4`, `index`) and blending semantics.
- Keep MV composition, brightness/dimming, HUD/UI, and watermark compositing on the GPU wherever feasible to avoid unnecessary CPU readbacks and round-trips.

### Video export and audio throughput
- Pipeline frame rendering, GPU readback (when required), audio mixing, and encoder submission with bounded backpressure so CPU, GPU, and encoder stay utilized concurrently.
- Explore hardware-accelerated encoding paths where supported and verified without sacrificing output determinism or quality.

### Browser and WASM performance
- Minimize JS↔WASM boundary crossings and copies during rendering and preview scrubbing (batch draw/frame payloads and reuse typed arrays/buffers).
- Optimize WASM binary size, compilation/instantiation time, and cold-start bundle loading (parallel fetch, in-memory reuse, Cache API/IndexedDB persistence, and Worker offloading).
- Maintain parity between desktop GPU and browser WebGPU performance optimizations where platform APIs allow.

### Reproducible benchmarking and regression budgets
- Maintain reproducible benchmarks covering:
  - Cold and warm chart-selection-to-first-frame latency (ms).
  - Playback startup latency and timeline seek/scrub latency (ms, p50/p95).
  - Sustained interactive preview frame times and FPS (p50/p95/p99) at standard resolutions (e.g., 720p, 1080p) on hardware GPU and CPU reference.
  - Offline export throughput (FPS / real-time ratio) and peak memory/VRAM usage.
  - Watch VM preprocess and per-frame evaluation cost (ms).
- Record exact hardware, GPU adapter/backend, driver, resolution, chart/skin/engine hashes, and command lines for every measurement.
- Never claim speedups without comparable before/after measurements, and never loosen conformance or visual parity tolerances to hit a performance target.

### High-leverage next optimization targets
- **Zero-readback interactive GPU preview**: Render live desktop preview directly to a shared `wgpu::Texture` / swapchain viewport instead of synchronous `wait_map` + RGBA→RGB CPU readback (currently ~9.4 ms / 45% of a 20.7 ms 1080p60 frame), while reserving pipelined async double-buffered readback for offline export.
- **Watch VM super-instructions and sparse scheduling**: Extend `CompiledWatchGraph` with fused super-instructions (e.g., `Get+Add+Set`, `Multiply+Add`, flattened branches), register-based local temporaries, and sparse/lazy active-entity scheduling to cut steady-state VM frame cost further below ~2.3 ms.
- **Pre-compiled particle expressions and persistent SFX PCM cache**: Compile particle expression ASTs into flat indexed evaluators and cache decoded/resampled SFX PCM buffers by content hash so restarts and re-exports avoid repeated FFmpeg decodes.
- **Zero-copy GPU MV decoding and single-pass compositing**: Decode MV frames toward NV12/YUV GPU textures with WGSL color conversion and apply brightness/dimming/fade in the same render pass as sprite compositing.
- **Parallel and affine-fast-path CPU reference rasterizer**: Row/tile-parallelize the CPU fallback rasterizer (`src/runtime.rs`, currently ~528 ms/frame at 1080p), fast-path axis-aligned/affine quads to bypass Newton `inverse_bilinear`, and cache static background layers when transforms are unchanged.
- **Optional hardware video encoding**: Probe and support optional hardware encoders (`h264_nvenc`, `h264_amf`, `h264_qsv`, `vaapi`) alongside deterministic `libx264`, using a bounded ring overlapping render, readback, audio mix, and encode.
- **Content-addressed persistent prepared-asset cache**: Persist decoded 4096×4096 skin atlases, compiled Watch metadata, and decoded SFX PCM under `user_data_root()/cache/` (desktop) and IndexedDB/OPFS (browser) keyed by SHA-256 to make cold-launch chart-to-first-frame near-instant.
- **Browser `OffscreenCanvas` Worker and `wasm-opt` tuning**: Offload Watch VM stepping and WebGPU drawing to an `OffscreenCanvas` Web Worker to keep the SvelteKit UI thread responsive, reuse shared/persistent `Float32Array` draw views, and benchmark `wasm-opt -O3` size/compile-time gains.
- **Streaming near-1-GiB media inputs**: Replace full-buffer MV/FFmpeg `ArrayBuffer` clones in browser export with chunked/OPFS streaming or WebCodecs frame-accurate seeking to bound peak memory.

### Optimization amendment authorization
- The project owner explicitly authorizes extending this conformance goal with additional, reasonable, benchmark-backed optimization targets (without weakening, removing, or loosening any existing Sonolus correctness, parity, licensing, or compatibility criteria).
- Every added optimization target must preserve generic Sonolus compatibility, record reproducible before/after measurements on identical workloads/hardware, and never trade correctness or visual parity for speed.

## 20. True single-exe zero-setup, GUI responsiveness, E2E export benchmarking, and repo maintainability

### True zero-setup single-`.exe` and web experience
- A single `renderer.exe` copied into a brand-new empty directory — with only a **Level + MP3 (+ optional MV)** — must work out of the box with the built-in **Next Sekai Engine**, **Next Sekai Skin**, matching **effects (SFX)**, **particles**, and **background**, plus the **Sekai UI Presentation Pack** (with custom engine/skin/resource overrides always taking precedence).
- The web version must provide the same zero-setup default experience and be runnable from `web-node.zip` with **zero precompilation** (and `npm run build` in `web/` requiring zero Rust/Cargo/WASM compilation).
- Both `.exe` GUI and web must provide in-app **Check / Update NSE & Skin** controls with hash verification and offline fallback to the built-in copies (no CLI required for end users).
- **Never silently disable missing SFX, particles, or background.** Bundle the actual matching default resources so nothing is dropped; keep strict missing-resource errors when a resource is genuinely absent or mismatched.

### In-app GUI responsiveness and real end-to-end export benchmarking
- Address the reported slowness of the in-app desktop GUI (audit UI-thread blocking, synchronous disk/archive I/O, egui repaints, preview/validation latency, and render-queue overhead).
- Benchmark end-to-end performance using a **real full video export** with a **real `.scp` resource package** (skin + SFX + particles + background) writing to a **temporary output file that is deleted immediately after measurement**.
- Record exact breakdown timings (init/load, compatibility preflight, Watch preprocess, GPU render, readback, SFX/BGM audio mix, FFmpeg encode, total wall clock, peak memory, FPS, and GPU adapter/backend) and compare before/after honestly.

### Incremental technical-debt reduction for AI navigability
- Progressively split oversized monolithic files (such as `src/runtime.rs`, `src/composition.rs`, `src/render.rs`, `src/video_export.rs`) into focused submodules with zero behavioral change, backed by existing SHA-1/SHA-256 parity tests.
- Minimize `src/` ↔ `web/crates/renderer-core/src/upstream/` duplication and clear compiler warnings (such as `renderer-core` dead-code warnings).
- Maintain a concise codebase orientation map (`docs/CODEBASE_MAP.md` or `AGENTS.md`) documenting ownership, shared vs. mirrored files, benchmarks, and fixtures.

### Automated `dev` prereleases
- Whenever a batched milestone on `dev` passes GitHub Actions CI (`ci.yml`), automatically publish a `v<version>-preview.<N>` GitHub **prerelease** via `.github/workflows/release.yml` with the full Windows installer `.exe` + portable `.zip` (`renderer.exe`), Linux `.tar.gz`, standalone `web-node.zip`, checksums, and manifest.
- Keep `dev` → `main` merges and stable `vX.Y.Z` releases strictly manual (user-triggered).
