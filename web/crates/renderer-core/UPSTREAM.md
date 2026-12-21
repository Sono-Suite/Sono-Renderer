# Shared source and browser adaptations

`src/upstream/` contains shared implementation source mirrored from this
repository's root Rust package at the v1.0.3 baseline. Files include
`watch.rs`, `watch_runtime.rs`, `formats.rs`, `skin_render_mode.rs`,
`particles.rs`, `watch_diagnostics.rs`, `render_ui.rs`,
`sono_overlay_scoring.rs`, and `presentation_assets.rs`. The mirror is an
internal source-sharing arrangement; it does not indicate dependence on or
affiliation with an external product project.

`resources/default-ui.json` corresponds to the root UI profile at the baseline.
`src/browser_gpu.rs` adapts draw preparation from the native GPU renderer, and
`web/src/lib/renderer/sprites.wgsl` contains the corresponding shader source.
Browser loading and filesystem differences may require local adaptations.
Inspect import and generation scripts before changing a mirrored file.

The copied source retains the repository's `AGPL-3.0-or-later` license (with organization-only additional permissions in `LICENSE-EXCEPTIONS.md`). Legal terms
and attribution remain governed by the root `LICENSE` and third-party notices.
This document describes implementation provenance only.
