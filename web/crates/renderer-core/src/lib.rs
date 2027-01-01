#[path = "upstream/formats.rs"]
pub mod formats;
#[path = "upstream/particles.rs"]
pub mod particles;
#[path = "browser_presentation_assets.rs"]
pub mod presentation_assets;
#[path = "../../../../src/chart_presentation.rs"]
pub mod chart_presentation;
#[path = "upstream/render_ui.rs"]
pub mod render_ui;
#[path = "../../../../src/experimental_vm.rs"]
pub mod experimental_vm;
#[path = "../../../../src/runtime.rs"]
pub mod runtime;
#[path = "../../../../src/skin_render_mode.rs"]
pub mod skin_render_mode;
#[path = "upstream/sono_overlay_scoring.rs"]
pub mod sono_overlay_scoring;
#[path = "../../../../src/watch.rs"]
pub mod watch;
#[path = "../../../../src/watch_diagnostics.rs"]
pub mod watch_diagnostics;
#[path = "../../../../src/watch_runtime.rs"]
pub mod watch_runtime;
#[path = "../../../../src/watermark.rs"]
pub mod watermark;
#[path = "../../../../src/background_gen.rs"]
pub mod background_gen;

#[path = "../../../../src/watch_block_policy.rs"]
pub(crate) mod watch_block_policy;
#[path = "../../../../src/watch_memory_address.rs"]
pub(crate) mod watch_memory_address;
#[path = "../../../../src/watch_numeric.rs"]
pub(crate) mod watch_numeric;
#[path = "../../../../src/zip_member.rs"]
pub(crate) mod zip_member;

#[cfg(test)]
#[path = "runtime_browser_tests.rs"]
mod runtime_browser_tests;

mod sono_gcc;
pub mod watch_wasm_jit;

mod browser_chart_stage;
mod browser_export_end;
mod browser_formats;
mod browser_gpu;
mod browser_presentation;
mod renderer;
pub use browser_gpu::{PreparedGpuFrame, TextureInfo};

pub use renderer::{
    BrowserRenderer, EffectClipBinding, FrameAudioEvents, FrameLayer, FrameLayerKind, FramePacket,
    FrameTextureRef, RenderedFrame, UnsupportedFeature,
};

/// Experimental compiled chart logic, browser only.
#[cfg(target_arch = "wasm32")]
pub use runtime::jit_bridge as jit;
