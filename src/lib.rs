pub mod admin;
pub mod app_service;
pub mod audio;
pub mod audio_input;
pub mod audio_prepass_profile;
pub mod build_info;
pub mod cache_manager;
pub mod chart_acquisition;
pub mod chart_presentation;
pub mod chart_studio;
pub mod compatibility;
pub mod composition;
pub mod config_profiles;
mod content_hash;
pub mod media_audio;
pub mod replay_touch;
mod stall_watchdog;
pub use stall_watchdog::watchdog_error_event;
pub mod subtitles;
#[cfg(feature = "svelte-ui")]
pub mod svelte_preview_audio;
#[cfg(feature = "svelte-ui")]
pub mod svelte_ui;
pub mod tempo_analysis;
pub mod timeline_playback;
#[allow(dead_code)]
#[path = "../web/crates/renderer-core/src/watch_wasm_jit.rs"]
mod watch_wasm_jit;
pub use content_hash::sha256_file;
pub mod app_log;
/// Opt-in generated background (see `assets/pjsekai-background/README.md`).
pub mod background_gen;
pub mod background_jacket;
pub mod export_end;
pub mod export_media;
mod export_mv;
pub mod export_progress;
pub mod export_timeline;
pub mod ffmpeg;
pub mod formats;
pub mod gpu_render;
pub mod gui;
mod job_config;
pub mod job_manager;
pub mod localization;
pub mod media_acquisition;
pub mod notifications;
pub mod nse_updater;
#[cfg(windows)]
pub mod nvenc_d3d12;
pub mod offline;
mod onboarding;
pub mod output_path;
pub mod particles;
pub mod performance;
pub mod presentation_assets;
pub mod profiling;
pub mod project;
pub mod regression;
pub mod render;
pub mod render_diagnostics;
pub mod render_history;
pub mod render_manifest;
pub mod render_ui;
pub mod resource_resolver;
pub mod resource_selection;
pub mod runtime;
pub mod skin_render_mode;
pub mod sono_gcc;
pub mod sono_overlay_scoring;
mod store_paths;
pub mod video_export;
#[doc(hidden)]
pub mod vm_test_entry;
pub mod watch;
pub(crate) mod watch_block_policy;
pub mod watch_diagnostics;
pub(crate) mod watch_memory_address;
pub(crate) mod watch_numeric;
pub mod watch_runtime;
pub mod watermark;
pub mod workspace;
mod zip_member;

pub mod experimental_vm;
pub mod export_control;
