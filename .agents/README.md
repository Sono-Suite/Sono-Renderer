# Sono-Renderer Helium Agents

This directory holds specialized **Helium** subagent definitions for Sono-Renderer, designed to be dispatched by the Orchestrator.

## Available Agents

| Agent | File | Primary Ownership |
| --- | --- | --- |
| `watch-runtime` | `.agents/agents/watch-runtime.md` | Watch VM, scheduler, Sonolus v1.1.5 semantics, `src/runtime.rs`, and mirrored `watch*` / `formats.rs` |
| `rendering-parity` | `.agents/agents/rendering-parity.md` | CPU/GPU rendering, HUD, particles (`libm =0.2.16`), audio, MV compositing, video export |
| `web-wasm` | `.agents/agents/web-wasm.md` | SvelteKit web app, WebGPU, WASM bindings, `web/crates/renderer-core`, browser tests |
| `packaging-ci` | `.agents/agents/packaging-ci.md` | GitHub CLI (`gh`), GitHub Actions (`.github/workflows/`), packaging, presentation packager, `AGPL-3.0-or-later` licensing alignment |
| `verifier` | `.agents/agents/verifier.md` | Running targeted checks, inspecting GitHub Actions via `gh`, verifying artifacts, updating `docs/CONFORMANCE.md` and `docs/PROGRESS.md` |

## Usage Notes

- **Orchestrator rules** live in [`AGENTS.md`](../AGENTS.md) at the repository root.
- The Orchestrator must **only run subagents** (no direct coding, editing, or command execution).
- At most **2 subagents** run concurrently; there is **no limit** on total subagents spawned across a task.
- Use **`gh`** and **GitHub Actions** for CI, cross-platform builds, log inspection, and release checks.
