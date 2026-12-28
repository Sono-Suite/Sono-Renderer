# Experimental Additive Particle Blending (`v1.1.2`)

> **Status:** Experimental, opt-in only.
> **Compatibility:** **`Strict` mode is completely unchanged.** Additive particle blending is available only when the engine explicitly opts in under **`Additive`** or **`FullExperimental`** VM modes.

## 1. Blend Modes

Defined in `src/particles.rs::ParticleBlendMode` (shared with `web/crates/renderer-core` on `wasm32`):

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleBlendMode {
    #[default]
    Normal,
    Additive,
}
```

### Blend Equations

| Mode | Color Equation (`RGB`) | Alpha Equation (`A`) | GPU `BlendState` |
| --- | --- | --- | --- |
| **`Normal`** (default) | `src * src_a + dst * (1 - src_a)` | `src_a + dst_a * (1 - src_a)` | `wgpu::BlendState::ALPHA_BLENDING` |
| **`Additive`** (experimental) | `clamp(dst + src * src_a, 0, 1)` | `src_a + dst_a * (1 - src_a)` | `ui_blend_state(1)` / `uiBlendState(1)` (`SrcAlpha`, `One`, `Add`) |

Both native CPU (`DisplayList::composite_particle_sprites`), browser CPU (shared `src/runtime/display_list.rs`), native WGPU (`Gpu::pipeline_additive`), and browser WebGPU (`WebGpuRenderer::pipelineAdditive`) implement the exact same equations.

## 2. Draw Ordering & Batching

- Particles retain their exact existing sort key: `(instance_id, group_index, copy, particle_index)`.
- GPU renderers batch contiguous runs of `(atlas_index, blend_mode)` without reordering overlapping draws.
- Zero extra textures, bind groups, or per-frame pipeline creations are allocated; `pipeline_additive` / `pipelineAdditive` shares the existing sprite shader, pipeline layout, and instance buffer.

## 3. Compatibility Rules

- **Strict mode:** Existing official Sonolus particle behavior is preserved verbatim (`ParticleBlendMode::Normal`).
- **Existing charts/engines:** All existing particle definitions default to `Normal` and produce bit-identical draw hashes (`hash_particle_draws` only folds the `"additive"` tag when `blend_mode == ParticleBlendMode::Additive`).
- **Unsupported usage:** Engines requesting additive blending in `Strict` mode should emit a compatibility diagnostic and fall back to `Normal`. *Note (2026-12-28): no such diagnostic is implemented, and no production path requests additive particle blending.*

## 4. Non-Goals

This extension intentionally covers only `Normal` and `Additive` particle blending. Programmable shaders, custom particle scripting, and a general-purpose material system are out of scope.
