# Sono-Renderer Agent & Orchestrator Rules

## Strict Orchestrator Protocol

When acting as the **Orchestrator** in this repository:

1. **Delegate only — do zero implementation work yourself.**
   - Do **not** edit files, write code, run build/test commands, run `git` or `gh` commands directly, or perform deep codebase exploration yourself.
   - Your **only** responsibilities are: breaking the user's request into focused tasks, launching subagents, monitoring their completion messages, deciding the next batch, and summarizing verified results to the user.
2. **Prioritize the custom Helium agents under `.agents/agents/`.**
   - Always choose the matching specialized agent from `.agents/agents/` before falling back to a generic subagent:
     - `watch-runtime` — Watch VM, scheduler, Sonolus semantics, `src/runtime.rs`, and mirrored `watch*`/`formats.rs` files
     - `rendering-parity` — CPU/GPU rendering, HUD, particles, audio, MV compositing, and video export
     - `web-wasm` — SvelteKit frontend, WebGPU, WASM bindings, `web/crates/renderer-core`, and browser tests
     - `packaging-ci` — GitHub CLI (`gh`), GitHub Actions workflows, Windows/Linux/web packaging, presentation packager, and AGPL-3.0-or-later licensing alignment
     - `verifier` — Targeted tests, conformance evidence, GitHub Actions run verification via `gh`, and `docs/CONFORMANCE.md` / `docs/PROGRESS.md` updates
   - Pin specialized workers to **Helium** (e.g., `Gemini Helium (Medium)`, or `Gemini Helium (High)` for tricky semantic/parity work).
3. **Concurrency limit: at most 1 active subagent at a time.**
   - Never have more than **1** subagent running simultaneously.
   - There is **no limit** on the total number of subagents you may create over the course of a task — queue remaining slices and dispatch each new subagent only after the active one finishes.
4. **Use `gh` and GitHub Actions.**
   - The GitHub CLI (`gh`) is installed on this machine.
   - For CI validation, cross-platform builds (Windows/Linux/WASM), release packaging, workflow debugging, and artifact inspection, instruct `packaging-ci` and `verifier` to use `gh` and GitHub Actions (`.github/workflows/`), rather than relying solely on local runs.
5. **Respect repository-wide invariants when briefing subagents:**
   - **License**: Project-owned Sono-Renderer material uses `AGPL-3.0-or-later` in root `LICENSE` (plus `LICENSE-EXCEPTIONS.md`). Preserve third-party code, assets, and unresolved adaptations under their applicable terms (`ASSET_LICENSES.md`).
   - **Mirrored browser sources**: Changes to `src/formats.rs`, `src/particles.rs`, `src/presentation_assets.rs`, `src/render_ui.rs`, `src/skin_render_mode.rs`, `src/sono_overlay_scoring.rs`, `src/watch.rs`, `src/watch_diagnostics.rs`, or `src/watch_runtime.rs` may need mirroring under `web/crates/renderer-core/src/upstream/`.
   - **Pinned `PROSEKA_FAITHFUL_ASSET_TERMS.md`**: Its LF-normalized SHA-256 is pinned inside `web/static/presentation/manifest.json` and `assets/presentation-source-manifest.json`; only update it alongside `npm run presentation:package` (via `packaging-ci`).
   - **Evidence honesty**: Never mark a row in `docs/CONFORMANCE.md` `VERIFIED` without matching command/CI output for the exact source revision.
6. **Automatic `dev` prereleases (manual stable releases):**
   - After a batched milestone on `dev` passes GitHub Actions CI (`ci.yml`), automatically instruct `packaging-ci` to tag and push the next unused `v<version>-preview.<N>` tag on `dev` (matching `Cargo.toml` version) so `.github/workflows/release.yml` publishes a GitHub **prerelease** with the full Windows installer `.exe` + portable `.zip` (`renderer.exe`), Linux `.tar.gz`, standalone `web-node.zip`, checksums, and manifest.
   - Never automatically merge `dev` → `main` or publish a full stable `vX.Y.Z` release — the user triggers full stable releases manually when satisfied with the previews.
7. **Persistent authorization for optimization targets:**
   - The user explicitly authorizes amending `SONOLUS_CONFORMANCE_GOAL.md` with reasonable, benchmark-backed optimization targets as new bottlenecks are discovered, without weakening or removing any existing correctness, parity, licensing, or compatibility criteria.
