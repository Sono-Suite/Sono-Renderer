//! FFmpeg-backed media export. Deterministic frames come from `offline`.

use crate::render_diagnostics::{tag_failure, FailurePhase};
use crate::runtime::{
    AudioEffectEvent, ScheduledEffect, ScheduledLoopedEffect, ScheduledLoopedEffectStop,
};
use crate::stall_watchdog::{
    reap, stall_stage, stall_timeout, wait_within, ChildWatchdog, HardwareStall, PhaseMonitor,
    StallStage, WatchedWriter, Workload,
};
use crate::{
    ffmpeg,
    offline::{
        hash_draw_commands, hash_rgb, AudioWindow, EventSession, FrameRange, FrameSession,
        PreparedFrame, RenderedFrame,
    },
    render::RenderConfig,
};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Seek, SeekFrom, Write},
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, AtomicU8, AtomicUsize, Ordering},
    time::{Duration, Instant},
};

// Video encoder selection. Hardware encoding is the default for every export.
// libx264 is used only for lossless (CRF 0), hw_video_encode=false, or an
// explicit SONO_RENDERER_EXPERIMENTAL_ENCODER=software. GPU output need not
// match CPU output pixel for pixel; hardware checks only guard against
// catastrophic faults.
#[path = "video_export/presentation_gpu.rs"]
mod presentation_gpu;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum HardwareEncoder {
    Nvenc,
    Amf,
    Qsv,
}

impl HardwareEncoder {
    /// Probe order for automatic selection.
    const PROBE_ORDER: [HardwareEncoder; 3] = [Self::Nvenc, Self::Amf, Self::Qsv];

    fn parse(value: &str) -> Option<Self> {
        match value {
            "nvenc" => Some(Self::Nvenc),
            "amf" => Some(Self::Amf),
            "qsv" => Some(Self::Qsv),
            _ => None,
        }
    }

    fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc",
            Self::Amf => "h264_amf",
            Self::Qsv => "h264_qsv",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Nvenc => "h264_nvenc (NVIDIA NVENC)",
            Self::Amf => "h264_amf (AMD AMF, experimental)",
            Self::Qsv => "h264_qsv (Intel Quick Sync, experimental)",
        }
    }

    /// Pixel format fed to the encoder. Both NV12 and YUV420P are accepted by
    /// every encoder; NV12 is the native input for the AMD and Intel paths.
    fn pixel_format(self) -> &'static str {
        match self {
            Self::Nvenc => "yuv420p",
            Self::Amf | Self::Qsv => "nv12",
        }
    }
}

/// Encoder arguments for a hardware encoder at the request's CRF. No offset is
/// applied; the value is only clamped to H.264's QP range.
fn hardware_encoder_args(encoder: HardwareEncoder, crf: u8) -> Vec<String> {
    let quality = crf.min(51).to_string();
    let q = quality.as_str();
    let args: Vec<&str> = match encoder {
        HardwareEncoder::Nvenc => vec![
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-rc",
            "vbr",
            "-cq",
            q,
            "-b:v",
            "0",
        ],
        HardwareEncoder::Amf => vec![
            "-c:v", "h264_amf", "-rc", "cqp", "-qp_i", q, "-qp_p", q, "-quality", "balanced",
        ],
        HardwareEncoder::Qsv => vec![
            "-c:v",
            "h264_qsv",
            "-global_quality",
            q,
            "-preset",
            "medium",
        ],
    };
    args.into_iter().map(str::to_owned).collect()
}

/// Full video-encoder argument list. `None` selects libx264 with the request's
/// preset and raw CRF.
fn video_encoder_args(encoder: Option<HardwareEncoder>, preset: &str, crf: u8) -> Vec<String> {
    match encoder {
        Some(hardware) => hardware_encoder_args(hardware, crf),
        None => vec![
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            preset.into(),
            "-crf".into(),
            crf.to_string(),
        ],
    }
}

/// Encoder decision for one export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VideoEncoderPlan {
    /// FFmpeg hardware encoder; `None` means libx264.
    ffmpeg: Option<HardwareEncoder>,
    /// Whether Direct NVENC (Windows, NVIDIA) may be attempted before FFmpeg.
    direct_nvenc: bool,
}

impl VideoEncoderPlan {
    const SOFTWARE: Self = Self {
        ffmpeg: None,
        direct_nvenc: false,
    };
}

/// Parsed `SONO_RENDERER_EXPERIMENTAL_ENCODER`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EncoderOverride {
    /// Unset or `auto`: probe hardware encoders in order, with libx264 retry.
    Auto,
    /// A named encoder (`nvenc`, `amf`, `qsv`) or `software` (`None`). No
    /// probe-driven selection and no libx264 retry.
    Forced(Option<HardwareEncoder>),
}

fn encoder_override_from_env() -> Result<EncoderOverride> {
    parse_encoder_override(&std::env::var("SONO_RENDERER_EXPERIMENTAL_ENCODER").unwrap_or_default())
}

fn parse_encoder_override(value: &str) -> Result<EncoderOverride> {
    let value = value.trim().to_ascii_lowercase();
    match value.as_str() {
        "" | "auto" => Ok(EncoderOverride::Auto),
        "software" => Ok(EncoderOverride::Forced(None)),
        other => match HardwareEncoder::parse(other) {
            Some(encoder) => Ok(EncoderOverride::Forced(Some(encoder))),
            None => bail!("unsupported video encoder override: {other}"),
        },
    }
}

#[derive(Debug, Serialize)]
pub struct ExportReport {
    pub performance: crate::performance::RenderPerformanceRecord,
    pub diagnostics: crate::render_diagnostics::RenderDiagnosticRecord,
    pub watch_traversals: u32,
    pub audio_prepass_checkpoints: Vec<crate::audio_prepass_profile::AudioPrepassCheckpoint>,
    pub mv: Option<std::path::PathBuf>,
    pub timeline: crate::export_timeline::ExportTimeline,
    pub chart_end: Option<crate::export_end::ChartEnd>,
    pub bgm_source_duration: Option<f64>,
    pub bgm_pcm_sample_frames: Option<u64>,
    pub ffmpeg_source: String,
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub submitted_frames: u64,
    pub fps: u32,
    pub timeline_start: f64,
    pub timeline_end: f64,
    pub bgm_offset: f64,
    pub audio_window: AudioWindow,
    pub sfx_event_sha1: String,
    /// Hash of mixed, pre-AAC SFX samples; absent when no playable SFX PCM was
    /// produced. Compressed audio bytes are not a stable PCM oracle.
    pub sfx_pcm_sha1: Option<String>,
    pub sfx_event_counts: SfxEventCounts,
    pub sfx_playback_events: usize,
    pub sfx_resources_used: usize,
    pub sfx_decoded_unique_resources: usize,
    pub sfx_ffmpeg_decodes: usize,
    pub event_pass_runtime_frames: u64,
    pub event_pass_callbacks: u64,
    pub event_pass_evaluations: u64,
    pub stream_runtime_frames: u64,
    pub stream_callbacks: u64,
    pub stream_evaluations: u64,
    pub watch_execution_status: String,
    pub stream_sono_gcc_regions_executed: u64,
    pub stream_sono_gcc_vm_to_native_cut_calls: u64,
    pub concurrent_sfx_prepass_used: bool,
    pub rgb_spool_bytes: u64,
    pub frame_pipeline: Option<FramePipelineStats>,
    pub deterministic_frame_hashes_match: Option<bool>,
    pub first_pass_hash: Option<String>,
    pub second_pass_hash: String,
    pub frame_diagnostics: Vec<FrameDiagnostic>,
    pub probe: Value,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FramePipelineStats {
    pub queue_capacity: usize,
    pub queue_high_water: usize,
    pub render_workers: usize,
    pub producer_watch_ms: f64,
    pub producer_snapshot_ms: f64,
    pub producer_blocked_ms: f64,
    pub queue_residence_ms: f64,
    pub consumer_waiting_ms: f64,
    pub render_ms: f64,
    pub output_ms: f64,
    pub first_frame_latency_ms: f64,
    pub render_phase_ms: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SfxEventCounts {
    pub audio_events: u64,
    pub scheduled_effects: u64,
    pub loop_starts: u64,
    pub loop_stops: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameDiagnostic {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mv_media_pts: Option<f64>,
    pub output_local_frame_index: u64,
    pub global_frame_index: u64,
    pub requested_timeline_time: f64,
    pub runtime_timeline: Option<f64>,
    pub runtime_update: [f64; 4],
    pub runtime_update_after_callbacks: [f64; 4],
    pub timescale: f64,
    pub callback_count: usize,
    pub vm_evaluations: u64,
    pub sono_gcc_regions_executed: u64,
    pub sono_gcc_vm_to_native_cut_calls: u64,
    pub runtime_frame_count: u64,
    pub runtime_entity_count: usize,
    pub active_entity_count: usize,
    pub draw_count: usize,
    pub raw_draw_sha1: String,
    pub rgb_sha1: String,
    pub target_entity_draws: Vec<EntityDrawDiagnostic>,
    #[serde(skip)]
    audio_events: Vec<AudioEffectEvent>,
    #[serde(skip)]
    scheduled_effects: Vec<ScheduledEffect>,
    #[serde(skip)]
    scheduled_looped_effects: Vec<ScheduledLoopedEffect>,
    #[serde(skip)]
    scheduled_looped_effect_stops: Vec<ScheduledLoopedEffectStop>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntityDrawDiagnostic {
    pub draw_node: usize,
    pub sprite_id: u32,
    pub corners: [[f64; 2]; 4],
    pub unlerp_values: Vec<UnlerpDiagnostic>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnlerpDiagnostic {
    pub node: usize,
    pub function: String,
    pub arguments: Vec<usize>,
    pub argument_values: Vec<Option<f64>>,
    pub result: f64,
}

#[derive(Clone)]
pub struct ExportRequest<'a> {
    pub engine: &'a Path,
    pub resources: &'a Path,
    pub level: &'a Path,
    pub music: &'a Path,
    pub mv: Option<&'a Path>,
    pub mv_background: f64,
    pub apply_engine_background_rotation: bool,
    pub resource_overrides: &'a crate::render::ResourceOverrides,
    pub output: &'a Path,
    pub start_time: f64,
    pub duration: f64,
    pub whole_chart: bool,
    pub fps: u32,
    pub width: u32,
    pub height: u32,
    pub video_crf: u8,
    pub video_preset: crate::render::VideoPreset,
    pub trace_entity_id: Option<usize>,
    pub level_option_overrides: &'a [(usize, f64)],
    pub skin_name: Option<&'a str>,
    pub particles_enabled: bool,
    pub sfx_enabled: bool,
    pub sfx_volume: f64,
    pub bgm_enabled: bool,
    pub bgm_volume: f64,
    pub playback_speed: f64,
    pub audio_speed_mode: crate::export_timeline::AudioSpeedMode,
    pub direct_gpu_encode: bool,
    pub hw_mv_decode: bool,
    pub hw_video_encode: bool,
    pub ffmpeg_filter_threads: bool,
    pub ui: &'a crate::render_ui::RendererUiConfig,
    pub presentation: &'a crate::chart_presentation::ChartPresentationConfig,
    /// Renderer watermark configuration; every frame session draws with it.
    pub watermark: &'a crate::watermark::WatermarkConfig,
    pub backend: crate::render::RenderBackend,
    pub execution_mode: crate::sono_gcc::WatchExecutionMode,
    pub watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy,
    pub watch_random_seed: u64,
    pub parallel_watch_updates: bool,
    pub watch_workers: Option<usize>,
    pub compile_sono_gcc_on_demand: bool,
    pub profile: bool,
    pub profile_frames: bool,
    pub validate_determinism: bool,
    pub concurrent_sfx_prepass: bool,
    pub frame_pipeline: bool,
    pub replay_touch: &'a crate::replay_touch::ReplayTouchOverlayConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PrepassPlan {
    None,
    FullValidation,
}

fn prepass_plan(_sfx_enabled: bool, validate_determinism: bool) -> PrepassPlan {
    if validate_determinism {
        PrepassPlan::FullValidation
    } else {
        PrepassPlan::None
    }
}

pub fn export_config(config: &RenderConfig) -> Result<ExportReport> {
    export_config_with_progress(config, Box::new(|_| {}))
}

pub fn export_config_with_progress(
    config: &RenderConfig,
    sink: crate::export_progress::ProgressSink,
) -> Result<ExportReport> {
    export_config_controlled(
        config,
        sink,
        crate::export_control::ExportControl::default(),
    )
}

pub fn export_config_controlled(
    config: &RenderConfig,
    sink: crate::export_progress::ProgressSink,
    control: crate::export_control::ExportControl,
) -> Result<ExportReport> {
    export_config_with_tools_controlled(config, sink, ffmpeg::resolve, control)
}

/// The watermark exactly as the frame sessions must draw it: external image
/// assets are loaded here, once, as `RenderConfig::materialized_config` does.
fn materialized_watermark(config: &RenderConfig) -> Result<crate::watermark::WatermarkConfig> {
    let mut watermark = config.watermark.clone();
    if watermark.enabled && watermark.loaded_assets.is_empty() && !watermark.assets.is_empty() {
        watermark.load_external_data()?;
    }
    Ok(watermark)
}

/// Checks, before any rendering, that the final atomic publish can replace
/// `output`. It never creates, truncates or deletes the destination: an existing
/// file is opened for writing without truncation only to test access.
pub(crate) fn preflight_output_destination(output: &Path) -> Result<()> {
    match fs::metadata(output) {
        Ok(metadata) if metadata.is_dir() => bail!(
            "output path is a directory, not an MP4 file: {} (pass a file path such as {})",
            output.display(),
            output.join("video.mp4").display()
        ),
        Ok(_) => fs::OpenOptions::new()
            .write(true)
            .open(output)
            .map(drop)
            .with_context(|| {
                format!(
                    "output file exists but cannot be replaced: {} (nothing was rendered; make it writable or choose another output path)",
                    output.display()
                )
            }),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            Err(error).with_context(|| format!("checking output path {}", output.display()))
        }
    }
}

/// Resource names the export pipeline selects from an engine package.
pub(crate) struct SelectedResourceNames {
    pub(crate) skin: String,
    pub(crate) effect: Option<String>,
    pub(crate) particle: Option<String>,
    pub(crate) background: Option<String>,
}

/// Selects skin, effect, particle and background names exactly as the export
/// pipeline does: explicit overrides win, then the engine's resource defaults.
/// `NEXT_SEKAI_DEFAULT_NAME` resolves to the bundled Next SEKAI default, read from the bundled files.
pub(crate) fn select_resource_names(
    package: &crate::formats::EnginePackage,
    skin_override: Option<&str>,
    overrides: &crate::render::ResourceOverrides,
) -> Result<SelectedResourceNames> {
    select_resource_names_with(
        &package.metadata,
        skin_override,
        overrides,
        &crate::resource_selection::NextSekaiBundle::active(),
    )
}

/// `select_resource_names` with an explicit bundle, so the bundled Next SEKAI files are injectable.
pub(crate) fn select_resource_names_with(
    metadata: &crate::formats::EngineMetadata,
    skin_override: Option<&str>,
    overrides: &crate::render::ResourceOverrides,
    bundle: &crate::resource_selection::NextSekaiBundle,
) -> Result<SelectedResourceNames> {
    use crate::resource_selection::{next_sekai_name_in, ResourceCategory};
    let resource_defaults: std::collections::BTreeMap<_, _> =
        metadata.resource_defaults().into_iter().collect();
    // The Next SEKAI default names the bundled engine's item, never the selected engine's.
    let next_sekai = |category: ResourceCategory| next_sekai_name_in(bundle, category);
    let default_skin = || {
        resource_defaults
            .get("skins")
            .cloned()
            .or_else(|| metadata.skin_name.clone())
    };
    let skin = match skin_override {
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME) => {
            Some(next_sekai(ResourceCategory::Skin)?)
        }
        None => default_skin(),
        Some(name) => Some(name.to_owned()),
    }
    .context("engine has no default skin name")?;
    // `NONE_NAME` loads nothing for that category and never falls back to a default.
    let effect = choose_resource_name(
        overrides.effect_name.as_deref(),
        || {
            resource_defaults
                .get("effects")
                .cloned()
                .or_else(|| metadata.effect_name.clone())
        },
        || next_sekai(ResourceCategory::Effect),
    )?;
    let particle = choose_resource_name(
        overrides.particle_name.as_deref(),
        || {
            resource_defaults
                .get("particles")
                .cloned()
                .or_else(|| metadata.particle_name.clone())
        },
        || next_sekai(ResourceCategory::Particle),
    )?;
    let background = choose_resource_name(
        overrides.background_name.as_deref(),
        || {
            resource_defaults
                .get("backgrounds")
                .cloned()
                .or_else(|| metadata.background_name.clone())
        },
        || next_sekai(ResourceCategory::Background),
    )?;
    Ok(SelectedResourceNames {
        skin,
        effect,
        particle,
        background,
    })
}

/// An explicit name wins, `NONE_NAME` means "load nothing", `NEXT_SEKAI_DEFAULT_NAME` uses the
/// bundled default, and an absent name uses `fallback`.
fn choose_resource_name(
    explicit: Option<&str>,
    fallback: impl FnOnce() -> Option<String>,
    next_sekai: impl FnOnce() -> Result<String>,
) -> Result<Option<String>> {
    Ok(match explicit {
        Some(crate::resource_selection::NONE_NAME) => None,
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME) => Some(next_sekai()?),
        Some(name) => Some(name.to_owned()),
        None => fallback(),
    })
}

/// Loads the named resources the Watch session needs for `config`, using the same
/// names, sources and loaders as the export pipeline. Nothing is rendered.
pub fn preflight_selected_resources(config: &RenderConfig) -> Result<()> {
    config.check_resource_inputs()?;
    preflight_selected_resources_untagged(config)
        .map_err(|error| tag_failure(FailurePhase::InputValidation, error))
}

fn preflight_selected_resources_untagged(config: &RenderConfig) -> Result<()> {
    let mut headless = config.clone();
    for notice in crate::resource_selection::finalize_headless(&mut headless)? {
        eprintln!("warning: {notice}");
    }
    let config = &headless;
    let package = crate::formats::load_engine(&config.engine)?;
    let selected =
        select_resource_names(&package, config.skin.as_deref(), &config.resource_overrides)?;
    let overrides = &config.resource_overrides;
    crate::formats::load_skin_sprite_names(
        config
            .resource_overrides
            .skin
            .as_deref()
            .unwrap_or(&config.resources),
        &selected.skin,
    )?;
    if let Some(name) = selected.effect.as_deref() {
        crate::formats::load_effect_clip_names(
            overrides.effects.as_deref().unwrap_or(&config.resources),
            name,
        )
        .with_context(|| format!("resolving selected effect resource {name:?}"))?;
    }
    if let Some(name) = selected.particle.as_deref() {
        crate::formats::load_particle_effect_names(
            overrides.particles.as_deref().unwrap_or(&config.resources),
            name,
        )
        .with_context(|| format!("resolving selected particle resource {name:?}"))?;
    }
    if let Some(name) = selected.background.as_deref() {
        crate::formats::load_background_runtime_quad(
            overrides.background.as_deref().unwrap_or(&config.resources),
            name,
            f64::from(config.width) / f64::from(config.height),
        )
        .with_context(|| format!("resolving selected background resource {name:?}"))?;
    }
    Ok(())
}

fn export_config_with_tools_controlled(
    config: &RenderConfig,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
    control: crate::export_control::ExportControl,
) -> Result<ExportReport> {
    let mut headless = config.clone();
    // Cancellation is honoured before any input is read.
    config.validate()?;
    control.check()?;
    // Input files are checked before any archive is read, so a missing or
    // unreadable file is reported as input validation.
    config.check_input_files()?;
    let notices = crate::resource_selection::finalize_headless(&mut headless)
        .map_err(|error| tag_failure(FailurePhase::InputValidation, error))?;
    for notice in notices {
        eprintln!("warning: {notice}");
    }
    let config = &headless;
    let output = config
        .output
        .as_deref()
        .context("video output path is required")?;
    if config.layers.bgm && config.music.is_none() {
        bail!("BGM is enabled but no music file is selected");
    }
    let options: Vec<_> = config
        .level_options
        .iter()
        .map(|item| (item.index, item.value))
        .collect();
    let watermark = materialized_watermark(config)?;
    export_using_tools_controlled(
        ExportRequest {
            engine: &config.engine,
            resources: &config.resources,
            level: &config.level,
            music: config.music.as_deref().unwrap_or(&config.resources),
            mv: config.mv.as_deref().filter(|_| config.mv_enabled),
            mv_background: config.mv_background,
            apply_engine_background_rotation: config.apply_engine_background_rotation,
            resource_overrides: &config.resource_overrides,
            output,
            start_time: config.start_time,
            duration: config.duration,
            whole_chart: config.whole_chart,
            fps: config.fps,
            width: config.width,
            height: config.height,
            video_crf: config.video_crf,
            video_preset: config.video_preset,
            trace_entity_id: config.trace_entity_id,
            level_option_overrides: &options,
            skin_name: config.skin.as_deref(),
            particles_enabled: config.layers.particles,
            sfx_enabled: config.layers.sfx,
            sfx_volume: config.sfx_volume,
            bgm_enabled: config.layers.bgm,
            bgm_volume: config.bgm_volume,
            playback_speed: config.playback_speed,
            audio_speed_mode: config.audio_speed_mode,
            direct_gpu_encode: config.direct_gpu_encode,
            hw_mv_decode: config.hw_mv_decode,
            hw_video_encode: config.hw_video_encode,
            ffmpeg_filter_threads: config.ffmpeg_filter_threads,
            ui: &config.ui,
            presentation: &config.presentation,
            watermark: &watermark,
            backend: config.backend,
            execution_mode: config.execution_mode,
            watch_compatibility_policy: config.watch_compatibility_policy,
            watch_random_seed: config.watch_random_seed,
            parallel_watch_updates: config.parallel_watch_updates,
            watch_workers: config.watch_workers,
            compile_sono_gcc_on_demand: config.compile_sono_gcc_on_demand,
            profile: config.profile,
            profile_frames: config.profile_frames,
            validate_determinism: config.validate_determinism,
            concurrent_sfx_prepass: config.concurrent_sfx_prepass,
            frame_pipeline: config.frame_pipeline,
            replay_touch: &config.replay_touch,
        },
        sink,
        resolve_tools,
        control,
    )
}

#[derive(Debug)]
struct VideoEncoderFailure(String);

impl std::fmt::Display for VideoEncoderFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for VideoEncoderFailure {}

fn is_video_encoder_failure(error: &anyhow::Error) -> bool {
    if error.chain().any(|cause| cause.is::<VideoEncoderFailure>())
        || stall_stage(error) == Some(StallStage::VideoEncoder)
    {
        return true;
    }
    let raw_frame_write = error
        .chain()
        .any(|cause| cause.to_string().contains("writing raw RGB frame"));
    raw_frame_write
        && error.chain().any(|cause| {
            cause
                .downcast_ref::<std::io::Error>()
                .is_some_and(|io| io.kind() == std::io::ErrorKind::BrokenPipe)
        })
}

/// Runs one export attempt. A hardware failure is retried exactly once with
/// libx264, but only for automatic selection; forced encoders report errors.
fn run_with_encoder_fallback<T>(
    control: &crate::export_control::ExportControl,
    plan: VideoEncoderPlan,
    may_fall_back: bool,
    mut run: impl FnMut(VideoEncoderPlan) -> Result<T>,
) -> Result<T> {
    control.check()?;
    if plan == VideoEncoderPlan::SOFTWARE || !may_fall_back {
        return run(plan);
    }
    match run(plan) {
        Err(error) => {
            control.check()?;
            if !is_video_encoder_failure(&error) {
                return Err(error);
            }
            let message = format!(
                "Hardware video encoder failed ({error:#}); retrying the export once with libx264."
            );
            control.log(&message);
            eprintln!("{message}");
            control.check()?;
            run(VideoEncoderPlan::SOFTWARE)
                .context("libx264 retry after hardware video encoder failure")
        }
        Ok(result) => Ok(result),
    }
}

/// Runs one export attempt. If hardware decoding was allowed and the video
/// decoder stops making progress, retries once with software decoding.
fn run_with_decoder_fallback<T>(
    control: &crate::export_control::ExportControl,
    hw_decode: &std::cell::Cell<bool>,
    mut run: impl FnMut(bool) -> Result<T>,
) -> Result<T> {
    match run(hw_decode.get()) {
        Err(error) if hw_decode.get() && stall_stage(&error) == Some(StallStage::VideoDecoder) => {
            control.check()?;
            let message = format!(
                "Hardware video decoding stalled ({error:#}); retrying the export with software decoding."
            );
            control.log(&message);
            eprintln!("{message}");
            hw_decode.set(false);
            run(false).context("software decoding retry after a video decoder stall")
        }
        result => result,
    }
}

/// Chooses the encoder for one export and logs a single line naming it.
fn choose_video_encoder(
    request: &ExportRequest<'_>,
    installation: &ffmpeg::FfmpegInstallation,
    control: &crate::export_control::ExportControl,
    override_: EncoderOverride,
) -> Result<VideoEncoderPlan> {
    let (plan, reason) = match override_ {
        EncoderOverride::Forced(None) => (
            VideoEncoderPlan::SOFTWARE,
            "SONO_RENDERER_EXPERIMENTAL_ENCODER=software",
        ),
        _ if request.video_crf == 0 => (VideoEncoderPlan::SOFTWARE, "lossless CRF 0"),
        _ if !request.hw_video_encode => (VideoEncoderPlan::SOFTWARE, "hw_video_encode disabled"),
        EncoderOverride::Forced(Some(encoder)) => (
            VideoEncoderPlan {
                ffmpeg: Some(encoder),
                direct_nvenc: encoder == HardwareEncoder::Nvenc,
            },
            "forced by SONO_RENDERER_EXPERIMENTAL_ENCODER",
        ),
        EncoderOverride::Auto => {
            let mut chosen = None;
            for encoder in HardwareEncoder::PROBE_ORDER {
                if probe_hardware_encoder(
                    &installation.ffmpeg,
                    encoder,
                    request.width,
                    request.height,
                    request.fps,
                    request.video_crf,
                    control,
                )? {
                    chosen = Some(encoder);
                    break;
                }
            }
            let reason = if chosen.is_some() {
                "first encoder that passed the one-frame probe"
            } else {
                "no hardware encoder passed the probe"
            };
            (
                VideoEncoderPlan {
                    ffmpeg: chosen,
                    direct_nvenc: true,
                },
                reason,
            )
        }
    };
    let name = plan
        .ffmpeg
        .map_or("libx264 (software)", HardwareEncoder::label);
    let message = format!("Video encoder selected: {name}; reason: {reason}.");
    control.log(&message);
    eprintln!("{message}");
    Ok(plan)
}

// In-process, short-lived cache; changed FFmpeg binaries or expiry are re-probed.
fn probe_hardware_encoder(
    ffmpeg: &Path,
    encoder: HardwareEncoder,
    width: u32,
    height: u32,
    fps: u32,
    crf: u8,
    control: &crate::export_control::ExportControl,
) -> Result<bool> {
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;
    type Cache = BTreeMap<
        (std::path::PathBuf, HardwareEncoder, u32, u32, u32),
        (u64, Option<SystemTime>, Instant, bool),
    >;
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    control.check()?;
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || width % 2 != 0
        || height % 2 != 0
        || fps == 0
        || fps > 240
    {
        return Ok(false);
    }
    let metadata = fs::metadata(ffmpeg).context("reading FFmpeg metadata for encoder probe")?;
    let key = (
        ffmpeg
            .canonicalize()
            .unwrap_or_else(|_| ffmpeg.to_path_buf()),
        encoder,
        width,
        height,
        fps,
    );
    let modified = metadata.modified().ok();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(entries) = cache.lock() {
        if let Some((size, mtime, checked, result)) = entries.get(&key) {
            if *size == metadata.len()
                && *mtime == modified
                && checked.elapsed() < Duration::from_secs(60)
            {
                return Ok(*result);
            }
        }
    }
    let mut command = Command::new(ffmpeg);
    crate::export_control::hide_child_window(&mut command);
    let mut probe_stderr = tempfile::tempfile().context("creating encoder probe diagnostics")?;
    let source = format!("color=c=black:s={width}x{height}:r={fps}");
    let probe_encoder_args = hardware_encoder_args(encoder, crf);
    command
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            &source,
            "-frames:v",
            "1",
            "-an",
        ])
        .args(["-vf", &format!("format={}", encoder.pixel_format())])
        .args(&probe_encoder_args)
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(probe_stderr.try_clone()?));
    let mut reason = String::new();
    let available = match command.spawn() {
        Ok(mut child) => {
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                if control.is_cancelled() {
                    let _ = child.kill();
                    let _ = child.wait();
                    control.check()?;
                }
                match child.try_wait() {
                    Ok(Some(status)) => break status.success(),
                    Ok(None) if Instant::now() < deadline => {
                        std::thread::sleep(Duration::from_millis(25))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        reason = "probe timed out or could not be polled".into();
                        break false;
                    }
                }
            }
        }
        Err(error) => {
            reason = format!("could not start probe: {error}");
            false
        }
    };
    control.check()?;
    if !available {
        probe_stderr.seek(SeekFrom::Start(0))?;
        let mut bytes = Vec::new();
        probe_stderr.take(4096).read_to_end(&mut bytes)?;
        let detail = String::from_utf8_lossy(&bytes);
        let message = format!(
            "Hardware encoder probe unavailable for {}: {} {}",
            encoder.ffmpeg_name(),
            reason,
            detail.trim()
        );
        control.log(&message);
        eprintln!("{message}");
    }
    if let Ok(mut entries) = cache.lock() {
        if entries.len() >= 32 && !entries.contains_key(&key) {
            entries.pop_first();
        }
        entries.insert(key, (metadata.len(), modified, Instant::now(), available));
    }
    Ok(available)
}

struct JoinOnDrop<T> {
    handle: Option<std::thread::JoinHandle<T>>,
    cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
}

impl<T> JoinOnDrop<T> {
    fn new(handle: Option<std::thread::JoinHandle<T>>) -> Self {
        Self {
            handle,
            cancel: None,
        }
    }

    fn with_cancel(
        handle: Option<std::thread::JoinHandle<T>>,
        cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) -> Self {
        Self {
            handle,
            cancel: Some(cancel),
        }
    }

    fn take(&mut self) -> Option<std::thread::JoinHandle<T>> {
        self.handle.take()
    }
}

impl<T> Drop for JoinOnDrop<T> {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            if let Some(cancel) = &self.cancel {
                cancel.store(true, std::sync::atomic::Ordering::Release);
            }
            let _ = handle.join();
        }
    }
}

/// The encoder process, shared with its stall watchdog. Killed on drop.
struct ExportChild(std::sync::Arc<std::sync::Mutex<std::process::Child>>);
impl ExportChild {
    fn new(child: std::process::Child) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(child)))
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, std::process::Child> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
    fn kill(&self) {
        reap(&mut self.lock());
    }
}
impl Drop for ExportChild {
    fn drop(&mut self) {
        self.kill();
    }
}

pub fn export(request: ExportRequest<'_>) -> Result<ExportReport> {
    export_with_progress(request, Box::new(|_| {}))
}

pub fn export_with_progress(
    request: ExportRequest<'_>,
    sink: crate::export_progress::ProgressSink,
) -> Result<ExportReport> {
    export_using_tools(request, sink, ffmpeg::resolve)
}

fn export_using_tools(
    request: ExportRequest<'_>,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
) -> Result<ExportReport> {
    export_using_tools_controlled(request, sink, resolve_tools, Default::default())
}

fn export_using_tools_controlled(
    request: ExportRequest<'_>,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
    control: crate::export_control::ExportControl,
) -> Result<ExportReport> {
    control.check()?;
    let override_ = encoder_override_from_env()?;
    let installation = resolve_tools()?;
    let plan = choose_video_encoder(&request, &installation, &control, override_)?;
    let sink = std::sync::Arc::new(std::sync::Mutex::new(sink));
    let hw_decode = std::cell::Cell::new(request.hw_mv_decode);
    control.set_watch_job(request.output.display().to_string());
    // Device-loss reports from before this export belong to other devices.
    let _ = crate::stall_watchdog::DEVICE_LOSS.take();
    let monitor = {
        let watched = control.clone();
        PhaseMonitor::start(move || watched.watch_tick())
    };
    let result = run_with_encoder_fallback(
        &control,
        plan,
        override_ == EncoderOverride::Auto,
        |attempt| {
            run_with_decoder_fallback(&control, &hw_decode, |hw_mv_decode| {
                let sink = sink.clone();
                let forward: crate::export_progress::ProgressSink = Box::new(move |event| {
                    (sink.lock().expect("export progress sink poisoned"))(event);
                });
                let mut request = request.clone();
                request.hw_mv_decode = hw_mv_decode;
                export_using_tools_controlled_once(
                    request,
                    forward,
                    || Ok(installation.clone()),
                    control.clone(),
                    attempt,
                )
            })
        },
    );
    drop(monitor);
    settle_watched(result, &control)
}

/// A watchdog stall stops the export through cancellation, so it is checked
/// before the result: a stalled export never reports success, and a stall is
/// never reported as a cancellation.
fn settle_watched<T>(
    result: Result<T>,
    control: &crate::export_control::ExportControl,
) -> Result<T> {
    match control.watchdog_stall() {
        Some(stall) => Err(anyhow::Error::new(stall)),
        None => result,
    }
}

/// Workload facts for the phase watchdog, from the export request.
fn export_workload(request: &ExportRequest<'_>, frames: u64) -> Workload {
    Workload {
        chart_seconds: Some(frames as f64 / f64::from(request.fps.max(1))),
        frame_count: Some(frames),
        width: Some(request.width),
        height: Some(request.height),
        fps: Some(f64::from(request.fps)),
        effects: u32::from(request.particles_enabled),
    }
}

/// Keeps a stall as a stall, and wraps any other encoder failure so the
/// libx264 fallback runs for it.
#[cfg_attr(not(windows), allow(dead_code))] // Used by the Windows NVENC path only.
fn encoder_failure(error: anyhow::Error, context: String) -> anyhow::Error {
    if stall_stage(&error).is_some() {
        error.context(context)
    } else {
        VideoEncoderFailure(format!("{context}: {error:#}")).into()
    }
}

/// Whole-chart schedule end in seconds for the chart configured in `config`.
/// Reuses the whole-chart discovery path (`export_end::discover`) with the same
/// engine/level/resource setup as export. Only chart schedule evidence is
/// measured; SFX and BGM tails are not added.
pub(crate) fn probe_chart_duration(config: &RenderConfig) -> Result<f64> {
    let mut resource_cache = crate::resource_resolver::ResourceCache::default();
    let resolved = crate::resource_resolver::resolve_local_chart_resources(
        &mut resource_cache,
        &config.level,
        (!config.engine.as_os_str().is_empty()).then_some(config.engine.as_path()),
        None,
        None,
        &Default::default(),
    )?;
    let package = crate::formats::load_engine(&resolved.engine_path)?;
    let level = crate::formats::load_level(&resolved.level_path)?;
    let selected =
        select_resource_names(&package, config.skin.as_deref(), &config.resource_overrides)?;
    let skin_name = selected.skin.as_str();
    let effect_name = selected.effect.as_deref();
    let particle_name = selected.particle.as_deref();
    let background_name = selected.background.as_deref();
    let options: Vec<_> = config
        .level_options
        .iter()
        .map(|item| (item.index, item.value))
        .collect();
    let mut discovery = crate::offline::EventSession::new_configured_with_sources(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        &config.resources,
        skin_name,
        background_name,
        effect_name,
        particle_name,
        config.width,
        config.height,
        config.fps,
        &options,
        config.layers.particles,
        false,
        false,
        &config.resource_overrides,
    )?;
    discovery.set_execution_mode_with_compile_policy(
        config.execution_mode,
        config.compile_sono_gcc_on_demand,
    );
    discovery
        .set_watch_compatibility(config.watch_compatibility_policy, config.watch_random_seed)?;
    discovery.set_parallel_updates(config.parallel_watch_updates, config.watch_workers)?;
    let end = crate::export_end::discover(
        &mut discovery,
        config.fps,
        None,
        &crate::formats::EffectAssets {
            clips: std::collections::BTreeMap::new(),
        },
        &std::collections::BTreeMap::new(),
        None,
        &package.watch,
    )?;
    Ok(end.watch_end)
}

fn export_using_tools_controlled_once(
    mut request: ExportRequest<'_>,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
    control: crate::export_control::ExportControl,
    encoder_plan: VideoEncoderPlan,
) -> Result<ExportReport> {
    let sfx_decode_snapshot = crate::audio::decode_cache_stats();
    crate::render::validate_mv_background(request.mv_background)?;
    control.check()?;
    use crate::export_progress::{ExportPhase, ProgressTracker, ProgressWriter};
    let progress = ProgressTracker::new(sink);
    progress.attach_watch(control.phase_watch());
    progress.phase(ExportPhase::Preparing, None);
    let export_started_at = Instant::now();
    let export_started_unix_ms = crate::performance::unix_time_ms();
    let export_start = request.profile.then(Instant::now);
    let mut profile = request.profile.then(|| {
        crate::profiling::ProfileCollector::new(
            request.profile_frames,
            match request.backend {
                crate::render::RenderBackend::Cpu => "cpu",
                crate::render::RenderBackend::Wgpu => "wgpu",
            },
            (request.width, request.height),
            request.fps,
        )
    });
    let startup_start = request.profile.then(Instant::now);
    for (label, path) in [
        ("engine", request.engine),
        ("resources", request.resources),
        ("level data", request.level),
    ] {
        if !path.is_file() {
            return Err(tag_failure(
                FailurePhase::InputValidation,
                anyhow::anyhow!(
                    "{label} input is not an accessible file: {}",
                    path.display()
                ),
            ));
        }
    }
    if request.bgm_enabled && !request.music.is_file() {
        return Err(tag_failure(
            FailurePhase::InputValidation,
            anyhow::anyhow!(
                "BGM input is not an accessible file: {}",
                request.music.display()
            ),
        ));
    }
    if request.width % 2 != 0 || request.height % 2 != 0 {
        return Err(tag_failure(
            FailurePhase::InputValidation,
            anyhow::anyhow!("H.264 yuv420p output requires even frame dimensions"),
        ));
    }
    crate::output_path::reject_reserved_device_name(request.output)
        .map_err(|error| tag_failure(FailurePhase::OutputSetup, error))?;
    preflight_output_destination(request.output)
        .map_err(|error| tag_failure(FailurePhase::OutputSetup, error))?;
    if let Some(parent) = request
        .output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating output directory {}", parent.display()))
            .map_err(|error| tag_failure(FailurePhase::OutputSetup, error))?;
    }
    if let Ok(output_path) = request.output.canonicalize() {
        for input in [
            Some(request.engine),
            Some(request.resources),
            Some(request.level),
            Some(request.music),
            request.mv,
            request.resource_overrides.particles.as_deref(),
            request.resource_overrides.effects.as_deref(),
            request.resource_overrides.background.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if input.canonicalize().ok().as_ref() == Some(&output_path) {
                bail!("export output must not overwrite an input file");
            }
        }
    }
    // Validate before initializing any runtime/discovery pass.
    FrameRange::new(request.start_time, request.duration, request.fps)?;
    let chart_loading = control.phase_scope(
        crate::stall_watchdog::Phase::ChartLoading,
        crate::stall_watchdog::Backend::Cpu,
        Workload::default(),
    );
    let mut resource_cache = crate::resource_resolver::ResourceCache::default();
    let resolved = crate::resource_resolver::resolve_local_chart_resources(
        &mut resource_cache,
        request.level,
        (!request.engine.as_os_str().is_empty()).then_some(request.engine),
        request.bgm_enabled.then_some(request.music),
        request
            .presentation
            .metadata_overrides
            .cover_path
            .as_deref(),
        &request.presentation.metadata_overrides,
    )?;
    let package = crate::formats::load_engine(&resolved.engine_path)?;
    let level = crate::formats::load_level(&resolved.level_path)?;
    let selected = select_resource_names(&package, request.skin_name, request.resource_overrides)?;
    let skin_name = selected.skin.as_str();
    let effect_name = selected.effect.as_deref();
    let particle_name = selected.particle.as_deref();
    let background_name = selected.background.as_deref();
    let bgm_offset = level.bgm_offset.unwrap_or(0.0);
    if !bgm_offset.is_finite() {
        bail!("level bgmOffset must be finite");
    }
    drop(chart_loading);
    let installation = resolve_tools()?;
    let bgm_source_duration = request
        .bgm_enabled
        .then(|| crate::export_media::source_duration(&installation, request.music))
        .transpose()?;
    let effect_assets = request
        .sfx_enabled
        .then_some(effect_name)
        .flatten()
        .map(|name| {
            crate::formats::load_effect_assets_optional(
                request
                    .resource_overrides
                    .effects
                    .as_deref()
                    .unwrap_or(request.resources),
                name,
            )
        })
        .transpose()?
        .flatten()
        .unwrap_or_else(|| crate::formats::EffectAssets {
            clips: std::collections::BTreeMap::new(),
        });
    let bindings = if request.sfx_enabled {
        crate::offline::effect_clip_bindings(&package.watch)?
    } else {
        std::collections::BTreeMap::new()
    };
    let mut initial_sono_gcc_metrics = None;
    let chart_end = if request.whole_chart {
        let mut discovery = EventSession::new_configured_with_sources(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            request.resources,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            request.width,
            request.height,
            request.fps,
            request.level_option_overrides,
            request.particles_enabled,
            false,
            false,
            request.resource_overrides,
        )?;
        discovery.set_execution_mode_with_compile_policy(
            request.execution_mode,
            request.compile_sono_gcc_on_demand,
        );
        discovery.set_watch_compatibility(
            request.watch_compatibility_policy,
            request.watch_random_seed,
        )?;
        discovery.set_parallel_updates(request.parallel_watch_updates, request.watch_workers)?;
        discovery.set_export_control(control.clone());
        let end = crate::export_end::discover(
            &mut discovery,
            request.fps,
            bgm_source_duration.map(|duration| {
                crate::export_timeline::media_to_watch_time(duration, bgm_offset).max(0.0)
            }),
            &effect_assets,
            &bindings,
            Some(&progress),
            &package.watch,
        )?;
        initial_sono_gcc_metrics = discovery.performance_compile_metrics();
        control.log(format!(
            "Whole-chart end: {:.6}s ({})",
            end.watch_end, end.confidence
        ));
        let aligned_start =
            (request.start_time * f64::from(request.fps)).ceil() / f64::from(request.fps);
        if end.watch_end <= aligned_start {
            bail!("whole-chart start is at or beyond the inferred end");
        }
        request.duration = end.watch_end - aligned_start;
        eprintln!(
            "Whole-chart end: {:.6}s ({}, {}; {} persistent non-input entities)",
            end.watch_end, end.confidence, end.policy, end.persistent_entity_count
        );
        Some(end)
    } else {
        None
    };
    let range = FrameRange::new(request.start_time, request.duration, request.fps)?;
    let timeline =
        crate::export_timeline::ExportTimeline::new(request.start_time, range, bgm_offset)?
            .with_playback_speed(request.playback_speed, request.audio_speed_mode)?;
    let unity_speed = crate::export_timeline::is_unity_speed(timeline.playback_speed);
    let output_frames = crate::export_timeline::output_frame_count(
        timeline.chart_duration,
        request.fps,
        timeline.playback_speed,
    );
    if output_frames > crate::offline::MAX_EXPORT_FRAMES {
        bail!(
            "speed-scaled output has {output_frames} frames (limit: {})",
            crate::offline::MAX_EXPORT_FRAMES
        );
    }
    let output_range = if unity_speed {
        range
    } else {
        FrameRange {
            first_index: 0,
            frame_count: output_frames,
            fps: range.fps,
        }
    };
    let projected_pcm_bytes = timeline.projected_audio_pcm_bytes();
    if projected_pcm_bytes > crate::export_timeline::LARGE_AUDIO_PCM_WARN_BYTES {
        let warning = format!(
            "Warning: projected audio PCM size is {:.1} MiB (> {:.0} MiB). Consider switching audio speed mode to Mute or rendering a shorter range.",
            projected_pcm_bytes as f64 / (1024.0 * 1024.0),
            crate::export_timeline::LARGE_AUDIO_PCM_WARN_BYTES as f64 / (1024.0 * 1024.0),
        );
        control.log(&warning);
        eprintln!("{warning}");
    }
    let intro_frames = request
        .presentation
        .effective_intro_frames(output_range.fps, request.whole_chart);
    let results_frames = request
        .presentation
        .effective_results_frames(output_range.fps, request.whole_chart);
    let presentation_active = intro_frames > 0 || results_frames > 0;
    let total_video_frames = intro_frames + output_range.frame_count + results_frames;
    let total_video_duration = total_video_frames as f64 / f64::from(output_range.fps);
    let intro_samples =
        crate::export_timeline::sample_at_frame(intro_frames, u64::from(output_range.fps), 1);
    let total_audio_samples = if presentation_active {
        crate::export_timeline::sample_at_frame(total_video_frames, u64::from(output_range.fps), 1)
    } else {
        0
    };
    let audio = crate::offline::audio_window(timeline.watch_start, bgm_offset)?;
    progress.phase(ExportPhase::Preparing, Some(total_video_frames));

    let replay_touch_track = crate::replay_touch::load_replay_touch_track(request.replay_touch)?;
    let watch_traversals = std::cell::Cell::new(0);
    let watch_execution_status = std::cell::RefCell::new(String::new());
    let sono_gcc_metrics = std::cell::RefCell::new(initial_sono_gcc_metrics);
    let compile_report = std::cell::RefCell::new(None);
    let make_session = || {
        let mut session = FrameSession::new_configured_with_sources_and_watermark(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            request.resources,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            request.width,
            request.height,
            request.fps,
            request.level_option_overrides,
            request.particles_enabled,
            request.ui.clone(),
            request.start_time,
            request.duration,
            request.backend,
            request.profile,
            request.trace_entity_id.is_some(),
            request.resource_overrides,
            request.watermark.clone(),
            None,
        )?;
        if !unity_speed {
            session.set_playback_speed(timeline.playback_speed)?;
            session.set_watch_start_time(timeline.watch_start)?;
            session.set_watch_end_time(Some(timeline.watch_start + timeline.chart_duration));
        }
        session.set_execution_mode_with_compile_policy(
            request.execution_mode,
            request.compile_sono_gcc_on_demand,
        );
        session.set_watch_compatibility(
            request.watch_compatibility_policy,
            request.watch_random_seed,
        )?;
        session.set_parallel_updates(request.parallel_watch_updates, request.watch_workers)?;
        session.set_apply_engine_background_rotation(request.apply_engine_background_rotation);
        session.set_auto_play_badge(
            request
                .presentation
                .auto_play_badge
                .then_some(request.presentation.aspect_mode),
        );
        if request.replay_touch.enabled {
            session.set_replay_touch(replay_touch_track.clone(), request.replay_touch.clone())?;
        }
        if sono_gcc_metrics.borrow().is_none() {
            *sono_gcc_metrics.borrow_mut() = session.performance_compile_metrics();
        }
        *compile_report.borrow_mut() = Some(session.compile_report());
        *watch_execution_status.borrow_mut() = format!(
            "{}; {}",
            session.execution_mode_status(),
            session.parallel_updates_status()
        );
        if let Some(path) = request.mv {
            crate::export_mv::with_hw_mv_decode_setting(request.hw_mv_decode, || {
                session.configure_mv(&installation, path, timeline, &control)
            })?;
            session.set_mv_background(request.mv_background);
        }
        session.set_export_control(control.clone());
        watch_traversals.set(watch_traversals.get() + 1);
        Ok::<_, anyhow::Error>(session)
    };
    // Only explicit determinism validation has a second playback traversal.
    let plan = prepass_plan(request.sfx_enabled, request.validate_determinism);
    let concurrent_sfx_prepass_used = false;
    let rgb_spool_bytes = 0;
    let mut expected_frames: Option<Vec<FrameDiagnostic>> = None;
    if plan == PrepassPlan::FullValidation {
        progress.phase(ExportPhase::Validating, None);
        let initialization = make_session()?;
        let preflight_start = Instant::now();
        expected_frames = Some(render_diagnostic_pass(
            initialization,
            output_range,
            &package.watch,
            request.trace_entity_id,
            profile.as_mut(),
        )?);
        if let Some(p) = profile.as_mut() {
            p.record(
                "Full determinism validation preflight",
                preflight_start.elapsed(),
            );
            p.record_preflight_wrapper(preflight_start.elapsed());
        }
    } else if let Some(p) = profile.as_mut() {
        p.record(
            "Initialization/startup",
            startup_start.map_or(Duration::ZERO, |t| t.elapsed()),
        );
    }
    let audio_prepass_checkpoints = Vec::new();
    let event_pass_runtime_frames = 0;
    let event_pass_callbacks = 0;
    let event_pass_evaluations = 0;
    let compute_hashes = request.profile || request.validate_determinism;
    let first_pass_hash = expected_frames.as_ref().map(|frames| {
        hash_sequence(
            &frames
                .iter()
                .map(|frame| frame.rgb_sha1.clone())
                .collect::<Vec<_>>(),
        )
    });
    // FFmpeg process startup and the streaming FrameSession/resource setup are
    // preparation work. Keep them out of the Rendering phase wall span.
    let workload = export_workload(&request, total_video_frames);
    #[cfg_attr(not(windows), allow(unused_variables))] // Read by the Windows NVENC producer.
    let request_backend_is_wgpu = request.backend == crate::render::RenderBackend::Wgpu;
    let init_scope = control.phase_scope(
        crate::stall_watchdog::Phase::Initialization,
        crate::stall_watchdog::Backend::Cpu,
        workload,
    );
    progress.phase(ExportPhase::Preparing, Some(total_video_frames));
    let ffmpeg_start = request.profile.then(Instant::now);
    let mut command = Command::new(&installation.ffmpeg);
    crate::export_control::hide_child_window(&mut command);
    let filter_threads = match std::env::var("SONO_EXPERIMENTAL_FILTER_THREADS") {
        Ok(value) => {
            let trimmed = value.trim().to_ascii_lowercase();
            if matches!(trimmed.as_str(), "0" | "false" | "off" | "no") {
                None
            } else {
                trimmed.parse::<usize>().ok().filter(|&v| v > 0)
            }
        }
        Err(_) if request.ffmpeg_filter_threads => Some(
            std::thread::available_parallelism()
                .map(|n| n.get().clamp(1, 8))
                .unwrap_or(4),
        ),
        Err(_) => None,
    };
    if let Some(threads) = filter_threads {
        let threads = threads.to_string();
        command.args(["-filter_threads", &threads, "-threads", &threads]);
    }
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgb24",
        "-video_size",
        &format!("{}x{}", request.width, request.height),
        "-framerate",
        &request.fps.to_string(),
    ]);
    command.args(["-i", "pipe:0"]);
    // An MP4 track timescale equal to this integer FPS represents every frame
    // duration exactly. FFmpeg's default timescale can round rates such as 239
    // FPS (for short clips, 27 frames were probed as 240 FPS).
    let video_track_timescale = request.fps.to_string();
    let pixel_format = encoder_plan
        .ffmpeg
        .map_or("yuv420p", HardwareEncoder::pixel_format);
    command.args([
        "-vf",
        &format!("format={pixel_format}"),
        "-frames:v",
        &total_video_frames.to_string(),
        "-t",
        &format!("{:.12}", total_video_duration),
    ]);
    let encoder_args = video_encoder_args(
        encoder_plan.ffmpeg,
        request.video_preset.ffmpeg_name(),
        request.video_crf,
    );
    command.args(encoder_args);
    command.args([
        "-pix_fmt",
        pixel_format,
        "-video_track_timescale",
        &video_track_timescale,
        "-movflags",
        "+faststart",
    ]);
    let output_directory = request
        .output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let final_file = staged_export_file(output_directory)?;

    // Overlap independent BGM decode/prepare and SFX clip pre-decoding with
    // session creation, NVENC init, and the entire video Rendering phase.
    let audio_muted = timeline.audio_speed_mode == crate::export_timeline::AudioSpeedMode::Mute;
    let bgm_active = request.bgm_enabled && request.bgm_volume > 0.0 && !audio_muted;
    let sfx_active = request.sfx_enabled && request.sfx_volume > 0.0 && !audio_muted;
    let mut bgm_prep_handle = JoinOnDrop::new(if bgm_active {
        let install = installation.clone();
        let music = request.music.to_path_buf();
        let bgm_timeline = timeline;
        let bgm_control = control.clone();
        std::thread::Builder::new()
            .name("sono-bgm-prepare".into())
            .spawn(move || {
                crate::export_media::prepare_bgm_controlled(
                    &install,
                    &music,
                    bgm_timeline,
                    &bgm_control,
                )
                .map(Some)
            })
            .ok()
    } else {
        None
    });
    let sfx_cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let mut sfx_predecode_handle = JoinOnDrop::with_cancel(
        if sfx_active {
            let mut seen = std::collections::BTreeSet::<[u8; 20]>::new();
            let mut unique_clips = Vec::new();
            for name in bindings.values() {
                if let Some(Some(bytes)) = effect_assets.clips.get(name) {
                    if !bytes.is_empty() {
                        let digest: [u8; 20] = {
                            use sha1::Digest;
                            let mut h = sha1::Sha1::new();
                            h.update(bytes);
                            h.finalize().into()
                        };
                        if seen.insert(digest) {
                            unique_clips.push(bytes.clone());
                        }
                    }
                }
            }
            if unique_clips.is_empty() {
                None
            } else {
                let sfx_cancel_worker = sfx_cancel.clone();
                std::thread::Builder::new()
                    .name("sono-sfx-predecode".into())
                    .spawn(move || {
                        crate::audio::predecode_clip_payloads(&unique_clips, &sfx_cancel_worker)
                    })
                    .ok()
            }
        } else {
            None
        },
        sfx_cancel,
    );

    // Intro and ending frames are built once here and shared by the direct NVENC
    // and FFmpeg paths, so both produce the same screens.
    let pres_metadata = presentation_active.then(|| {
        crate::chart_presentation::resolve_metadata(
            &request.presentation.metadata_overrides,
            level.metadata.as_ref(),
        )
    });
    let pres_jacket = if presentation_active {
        crate::chart_presentation::render::load_jacket_bitmap(
            request
                .presentation
                .metadata_overrides
                .cover_path
                .as_deref(),
            Some(request.level),
        )
    } else {
        None
    };
    let pres_results = if results_frames > 0 {
        Some(resolve_presentation_results(request.presentation, &level))
    } else {
        None
    };
    // The first gameplay frame, frozen behind the intro.
    let intro_base_rgb = match pres_metadata.as_ref() {
        Some(_) if intro_frames > 0 && output_range.frame_count > 0 => {
            let first_global = output_range.index(0)?;
            let mut preview_session = make_session()?;
            Some(
                preview_session
                    .render_global_frame_into(first_global, Vec::new())?
                    .rgb,
            )
        }
        _ => None,
    };

    #[cfg(windows)]
    let direct_nvenc_opt_out_env = std::env::var("SONO_DIRECT_NVENC")
        .ok()
        .is_some_and(|v| crate::export_mv::is_env_opt_out(&v));
    #[cfg(windows)]
    let direct_nvenc_env_allowed =
        !direct_nvenc_opt_out_env && crate::nvenc_d3d12::direct_nvenc_requested();
    #[cfg(windows)]
    let use_direct_nvenc = request.backend == crate::render::RenderBackend::Wgpu
        && request.direct_gpu_encode
        && request.hw_video_encode
        && !compute_hashes
        && direct_nvenc_env_allowed
        && encoder_plan.direct_nvenc
        && request.video_crf != 0
        // The replay touch overlay is composited on CPU RGB, which direct NVENC never reads back.
        && !request.replay_touch.requires_rgb_readback();
    #[cfg(windows)]
    if !use_direct_nvenc && request.backend == crate::render::RenderBackend::Wgpu {
        let reason = if !request.direct_gpu_encode {
            "direct_gpu_encode disabled"
        } else if !request.hw_video_encode {
            "hw_video_encode disabled"
        } else if compute_hashes {
            "profiling or determinism hash validation enabled"
        } else if direct_nvenc_opt_out_env {
            "disabled via SONO_DIRECT_NVENC"
        } else if !crate::nvenc_d3d12::direct_nvenc_requested() {
            "disabled via SONO_EXPERIMENTAL_DIRECT_NVENC"
        } else if !encoder_plan.direct_nvenc {
            "software or non-NVIDIA encoder selected"
        } else if request.video_crf == 0 {
            "lossless CRF 0"
        } else if request.replay_touch.requires_rgb_readback() {
            "replay touch overlay needs RGB readback"
        } else {
            "conditions not met"
        };
        let msg = format!("Direct NVENC skipped ({reason}); using FFmpeg pipeline.");
        control.log(&msg);
        eprintln!("{msg}");
    }
    #[cfg(not(windows))]
    let use_direct_nvenc = false;

    drop(init_scope);
    // On the CPU backend the frames are rasterized on the CPU inside this phase,
    // so its expected cost is the CPU cost even when FFmpeg encodes on hardware.
    let encode_backend = if request.backend == crate::render::RenderBackend::Wgpu
        && (encoder_plan.ffmpeg.is_some() || encoder_plan.direct_nvenc)
    {
        crate::stall_watchdog::Backend::Hardware
    } else {
        crate::stall_watchdog::Backend::Cpu
    };
    // Frames beat this scope as they complete; it ends once frames are written.
    let encoding_scope = control.phase_scope(
        crate::stall_watchdog::Phase::Encoding,
        encode_backend,
        workload,
    );
    #[cfg(windows)]
    let direct_nvenc_result = if use_direct_nvenc {
        let session_and_enc = make_session().and_then(|streaming_session| {
            let cq = request.video_crf.min(51);
            let cfg = crate::nvenc_d3d12::NvencEncoderConfig {
                width: request.width,
                height: request.height,
                fps_num: request.fps,
                fps_den: 1,
                cq,
                gop_length: request.fps.saturating_mul(2),
                color_space: crate::nvenc_d3d12::NvencColorSpace::Bt601Limited,
                ring_size: 4,
            };
            let nvenc = streaming_session.create_direct_nvenc_encoder(cfg)?;
            Ok((streaming_session, nvenc, cq))
        });
        match session_and_enc {
            Err(err) => {
                let msg = format!(
                    "Warning: direct GPU-resident video encode unavailable ({err:#}); falling back to FFmpeg pipeline."
                );
                control.log(&msg);
                eprintln!("{msg}");
                None
            }
            Ok((mut streaming_session, mut nvenc, cq)) => {
                let bitstream_file = tempfile::Builder::new()
                    .prefix("sono-video-")
                    .suffix(".h264")
                    .tempfile_in(output_directory)?;
                eprintln!("Direct GPU-resident video encoder: nvenc-d3d12 (ARGB/BGRA8, CQ {cq})");
                let mut writer = std::io::BufWriter::with_capacity(
                    1024 * 1024,
                    bitstream_file
                        .reopen()
                        .context("reopening direct NVENC Annex-B output file")?,
                );
                if let Some(p) = profile.as_mut() {
                    p.begin_render();
                }
                progress.phase(ExportPhase::Rendering, None);
                let render_resources = streaming_session.render_resources();
                let trace_entity_id = request.trace_entity_id;
                let watch_pkg = &package.watch;
                let frame_count = output_range.frame_count;
                let nvenc_queue_depth = std::env::var("SONO_DIRECT_NVENC_QUEUE_DEPTH")
                    .ok()
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .map(|n| n.clamp(1, 8))
                    .unwrap_or(FRAME_QUEUE_CAPACITY);
                // Presentation inputs, borrowed so the consumer thread can use them.
                let intro_count = intro_frames;
                let results_count = results_frames;
                let output_fps = output_range.fps;
                let presentation_config = request.presentation;
                let presentation_meta = pres_metadata.as_ref();
                let presentation_jacket = pres_jacket.as_ref();
                let presentation_results = pres_results.as_ref();
                let presentation_base = intro_base_rgb.as_deref();
                let presentation_gpu = request.backend == crate::render::RenderBackend::Wgpu;
                let presentation_hw_decode = request.hw_mv_decode;
                let presentation_width = request.width;
                let presentation_height = request.height;
                let ffmpeg_path = &installation.ffmpeg;
                let (tx, rx) = std::sync::mpsc::sync_channel::<(
                    u64,
                    u64,
                    f64,
                    crate::offline::PreparedFrame,
                )>(nvenc_queue_depth);
                let cancelled = std::sync::atomic::AtomicBool::new(false);
                let progress_ref = &progress;
                let control_ref = &control;
                let (producer_res, consumer_res) = std::thread::scope(|scope| {
                    let cancelled_ref = &cancelled;
                    let consumer = scope.spawn(move || -> Result<Vec<FrameDiagnostic>> {
                        if intro_count > 0 {
                            if let Some(meta) = presentation_meta {
                                write_intro_presentation_frames(
                                    &mut |idx, rgb| {
                                        encode_presentation_frame_to_nvenc(
                                            &mut nvenc,
                                            &mut writer,
                                            rgb,
                                            idx,
                                            control_ref,
                                            progress_ref,
                                        )
                                    },
                                    presentation_width,
                                    presentation_height,
                                    output_fps,
                                    intro_count,
                                    presentation_config,
                                    meta,
                                    presentation_jacket,
                                    presentation_base,
                                    presentation_gpu,
                                )?;
                            }
                        }
                        let mut actual_frames = Vec::with_capacity(frame_count as usize);
                        let mut recv_wait = Duration::ZERO;
                        let mut encode_wall = Duration::ZERO;
                        loop {
                            let recv_start = Instant::now();
                            let Ok((segment_index, global_index, timeline, prepared)) = rx.recv()
                            else {
                                recv_wait += recv_start.elapsed();
                                break;
                            };
                            recv_wait += recv_start.elapsed();
                            if cancelled_ref.load(std::sync::atomic::Ordering::Relaxed)
                                || control_ref.is_cancelled()
                            {
                                cancelled_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                                break;
                            }
                            let enc_start = Instant::now();
                            let (report, ui_state) =
                                crate::offline::FrameSession::encode_prepared_frame_to_nvenc(
                                    &render_resources,
                                    false,
                                    prepared,
                                    &mut nvenc,
                                    &mut writer,
                                    intro_count + segment_index,
                                )
                                .map_err(|e| {
                                    cancelled_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                                    encoder_failure(
                                        e,
                                        format!(
                                            "direct NVENC encode failed at frame {global_index}"
                                        ),
                                    )
                                })?;
                            encode_wall += enc_start.elapsed();
                            let rendered = RenderedFrame {
                                report,
                                rgb: Vec::new(),
                                mv_media_pts: None,
                                profile: None,
                                ui_state,
                            };
                            actual_frames.push(frame_diagnostic(
                                segment_index,
                                global_index,
                                timeline,
                                &rendered,
                                watch_pkg,
                                trace_entity_id,
                                false,
                            ));
                            progress_ref.frame();
                        }
                        if cancelled_ref.load(std::sync::atomic::Ordering::Relaxed)
                            || control_ref.is_cancelled()
                        {
                            return Ok(actual_frames);
                        }
                        if results_count > 0 {
                            if let (Some(meta), Some(results)) =
                                (presentation_meta, presentation_results)
                            {
                                // The ending freezes the last gameplay frame, read back from
                                // the frame NVENC just encoded.
                                let last_frame_rgb = if actual_frames.is_empty() {
                                    None
                                } else {
                                    Some(nvenc.read_last_input_rgb24().map_err(|e| {
                                        VideoEncoderFailure(format!(
                                            "direct NVENC could not read the last frame: {e:#}"
                                        ))
                                    })?)
                                };
                                let results_base = intro_count + frame_count;
                                write_results_presentation_frames(
                                    &mut |idx, rgb| {
                                        encode_presentation_frame_to_nvenc(
                                            &mut nvenc,
                                            &mut writer,
                                            rgb,
                                            results_base + idx,
                                            control_ref,
                                            progress_ref,
                                        )
                                    },
                                    presentation_width,
                                    presentation_height,
                                    output_fps,
                                    results_count,
                                    presentation_config,
                                    meta,
                                    results,
                                    presentation_jacket,
                                    ffmpeg_path,
                                    presentation_hw_decode,
                                    control_ref,
                                    last_frame_rgb.as_deref(),
                                    presentation_gpu,
                                )?;
                            }
                        }
                        nvenc.finish(&mut writer).map_err(|e| {
                            VideoEncoderFailure(format!("direct NVENC finish/EOS failed: {e:#}"))
                        })?;
                        writer
                            .flush()
                            .context("flushing direct NVENC Annex-B output")?;
                        drop(writer);
                        eprintln!(
                            "Direct NVENC consumer ({}f): recv_wait {:.1}ms, encode_wall {:.1}ms",
                            actual_frames.len(),
                            recv_wait.as_secs_f64() * 1000.0,
                            encode_wall.as_secs_f64() * 1000.0,
                        );
                        Ok(actual_frames)
                    });

                    let producer = (|| -> Result<()> {
                        let mut prep_wall = Duration::ZERO;
                        let mut send_wait = Duration::ZERO;
                        let raster_backend = if request_backend_is_wgpu {
                            crate::stall_watchdog::Backend::Gpu
                        } else {
                            crate::stall_watchdog::Backend::Cpu
                        };
                        let watch_scope = control_ref.phase_scope(
                            crate::stall_watchdog::Phase::WatchEvaluation,
                            crate::stall_watchdog::Backend::Cpu,
                            workload,
                        );
                        let raster_scope = control_ref.phase_scope(
                            crate::stall_watchdog::Phase::Rasterization,
                            raster_backend,
                            workload,
                        );
                        for segment_index in 0..frame_count {
                            if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                                break;
                            }
                            control.check().inspect_err(|_| {
                                cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                            })?;
                            let global_index = output_range.index(segment_index)?;
                            let prep_start = Instant::now();
                            let prepared = streaming_session
                                .prepare_global_frame(global_index)
                                .inspect_err(|_| {
                                    cancelled.store(true, std::sync::atomic::Ordering::Relaxed);
                                })?;
                            prep_wall += prep_start.elapsed();
                            watch_scope.beat();
                            raster_scope.beat();
                            let send_start = Instant::now();
                            if tx
                                .send((
                                    segment_index,
                                    global_index,
                                    output_range.time(global_index),
                                    prepared,
                                ))
                                .is_err()
                            {
                                send_wait += send_start.elapsed();
                                break;
                            }
                            send_wait += send_start.elapsed();
                        }
                        eprintln!(
                            "Direct NVENC producer ({}f): prepare_wall {:.1}ms, send_wait {:.1}ms",
                            frame_count,
                            prep_wall.as_secs_f64() * 1000.0,
                            send_wait.as_secs_f64() * 1000.0,
                        );
                        Ok(())
                    })();
                    drop(tx);
                    let consumer = consumer
                        .join()
                        .unwrap_or_else(|_| Err(anyhow::anyhow!("direct NVENC consumer panicked")));
                    (producer, consumer)
                });
                let actual_frames = match (producer_res, consumer_res) {
                    (Err(e), _) => return Err(e),
                    (Ok(()), Err(e)) => {
                        control.check()?;
                        let msg = format!("Direct NVENC failed ({e:#}).");
                        control.log(&msg);
                        eprintln!("{msg}");
                        return Err(e);
                    }
                    (Ok(()), Ok(frames)) => frames,
                };
                // A cancel that arrived during the consumer's last frames must not
                // produce a short video.
                control.check()?;
                progress.validate_complete()?;
                let audio_requests = collect_audio_requests(&actual_frames);
                if let Some(p) = profile.as_mut() {
                    p.finish_render();
                }
                progress.phase(ExportPhase::AudioMixing, None);
                Some((bitstream_file, actual_frames, audio_requests))
            }
        }
    } else {
        None
    };
    #[cfg(not(windows))]
    let direct_nvenc_result: Option<(tempfile::NamedTempFile, Vec<FrameDiagnostic>, _)> = None;

    let (video_file, direct_h264_input, actual_frames, audio_requests, frame_pipeline_stats) =
        if let Some((bitstream_file, frames, requests)) = direct_nvenc_result {
            (bitstream_file, true, frames, requests, None)
        } else {
            let video_file = tempfile::Builder::new()
                .prefix("sono-video-")
                .suffix(".mp4")
                .tempfile_in(output_directory)?;
            command.args(["-an"]).arg(video_file.path());
            if encoder_plan.ffmpeg.is_some() {
                let detail = format!("Hardware encoder command: {command:?}");
                control.log(&detail);
                eprintln!("{detail}");
            }
            // Drain FFmpeg diagnostics to a file so a noisy failure cannot fill a
            // stderr pipe while the render worker is blocked writing video frames.
            let mut ffmpeg_stderr_capture =
                tempfile::tempfile().context("creating temporary FFmpeg diagnostic capture")?;
            let ffmpeg_stderr_writer = ffmpeg_stderr_capture
                .try_clone()
                .context("cloning FFmpeg diagnostic capture handle")?;
            let mut process = command
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::from(ffmpeg_stderr_writer))
                .spawn()
                .with_context(|| {
                    format!("launching FFmpeg at {}", installation.ffmpeg.display())
                })?;
            let stdin = process.stdin.take();
            let child = ExportChild::new(process);
            if let Some(p) = profile.as_mut() {
                p.record(
                    "FFmpeg startup",
                    ffmpeg_start.map_or(Duration::ZERO, |t| t.elapsed()),
                );
            }

            let mut frame_pipeline_stats = None;
            let stdin = WatchedWriter {
                inner: stdin.context("FFmpeg process did not expose its raw-video input")?,
                watchdog: ChildWatchdog::new(child.0.clone(), stall_timeout(), control.clone()),
            };
            let stdin = ProgressWriter::new(
                stdin,
                progress.clone(),
                request.width as usize * request.height as usize * 3,
            )
            .with_control(control.clone());
            let mut shared_stdin = SharedPipeWriter::new(stdin);
            let (actual_frames, audio_requests) = {
                let streaming_session_start = request.profile.then(Instant::now);
                let streaming_session = make_session()?;
                if let Some(p) = profile.as_mut() {
                    p.record(
                        "Streaming session initialization",
                        streaming_session_start.map_or(Duration::ZERO, |t| t.elapsed()),
                    );
                    p.begin_render();
                }
                progress.phase(ExportPhase::Rendering, None);
                if intro_frames > 0 {
                    if let Some(meta) = pres_metadata.as_ref() {
                        write_intro_presentation_frames(
                            &mut |_, rgb| shared_stdin.write_all(rgb).map_err(anyhow::Error::from),
                            request.width,
                            request.height,
                            output_range.fps,
                            intro_frames,
                            request.presentation,
                            meta,
                            pres_jacket.as_ref(),
                            intro_base_rgb.as_deref(),
                            request.backend == crate::render::RenderBackend::Wgpu,
                        )?;
                    }
                }
                let frame_bytes = request.width as usize * request.height as usize * 3;
                let last_frame_capture = if results_frames > 0 {
                    Some(std::sync::Arc::new(std::sync::Mutex::new(Vec::new())))
                } else {
                    None
                };
                let gameplay_writer = LastFrameCaptureWriter {
                    inner: shared_stdin.clone(),
                    frame_bytes,
                    last_frame: last_frame_capture.clone(),
                };
                let frames = if request.frame_pipeline {
                    match stream_frames_pipelined(
                        streaming_session,
                        output_range,
                        gameplay_writer,
                        expected_frames.as_deref(),
                        &package.watch,
                        request.trace_entity_id,
                        request.profile,
                        compute_hashes,
                    ) {
                        Ok(result) => {
                            frame_pipeline_stats = Some(result.stats.clone());
                            if let Some(p) = profile.as_mut() {
                                p.set_pipeline_steady_window(
                                    output_range.frame_count.saturating_sub(1),
                                    Duration::from_secs_f64(
                                        (result.stats.render_phase_ms
                                            - result.stats.first_frame_latency_ms)
                                            .max(0.0)
                                            / 1000.0,
                                    ),
                                );
                                eprintln!("Pipeline stage totals overlap across frames; render includes nested raster/GPU wait/readback/unpack/UI. Producer blocked time and queue residence are correlated and must not be summed.");
                                for record in &result.records {
                                    if let Some(frame_profile) = record.profile.as_ref() {
                                        p.record_frame(
                                            "stream",
                                            record.global_index,
                                            record.timeline,
                                            frame_profile,
                                            record.diagnostics,
                                            record.output,
                                            record.wall,
                                            "FFmpeg handoff",
                                        );
                                        p.finish_stream_frame_profile(
                                            record.wall,
                                            Duration::ZERO,
                                            frame_profile.total,
                                            record.diagnostics,
                                            record.output,
                                        );
                                    }
                                }
                                eprintln!(
                            "Frame pipeline: queue capacity {}/{}, render workers {}, Watch {:.1}ms, snapshot {:.1}ms, producer blocked {:.1}ms, queue residence {:.1}ms, consumer waiting {:.1}ms, render {:.1}ms, FFmpeg output {:.1}ms, first-frame latency {:.1}ms",
                            result.stats.queue_high_water,
                            result.stats.queue_capacity,
                            result.stats.render_workers,
                            result.stats.producer_watch_ms,
                            result.stats.producer_snapshot_ms,
                            result.stats.producer_blocked_ms,
                            result.stats.queue_residence_ms,
                            result.stats.consumer_waiting_ms,
                            result.stats.render_ms,
                            result.stats.output_ms,
                            result.stats.first_frame_latency_ms,
                        );
                            }
                            (result.diagnostics, result.audio_requests)
                        }
                        Err(error) => {
                            child.kill();
                            return Err(error).context("streaming pipelined RGB frames to FFmpeg");
                        }
                    }
                } else {
                    match stream_frames(
                        streaming_session,
                        output_range,
                        gameplay_writer,
                        expected_frames.as_deref(),
                        &package.watch,
                        request.trace_entity_id,
                        profile.as_mut(),
                        "FFmpeg handoff",
                        "FFmpeg final input flush/close",
                        None,
                        compute_hashes,
                    ) {
                        Ok(frames) => {
                            let requests = collect_audio_requests(&frames);
                            (frames, requests)
                        }
                        Err(error) => {
                            child.kill();
                            return Err(error)
                                .context("streaming deterministic RGB frames to FFmpeg");
                        }
                    }
                };
                if results_frames > 0 {
                    if let (Some(meta), Some(results)) =
                        (pres_metadata.as_ref(), pres_results.as_ref())
                    {
                        let last_frame_rgb = last_frame_capture
                            .as_ref()
                            .and_then(|arc| arc.lock().ok())
                            .filter(|buf| buf.len() == frame_bytes)
                            .map(|buf| buf.clone());
                        write_results_presentation_frames(
                            &mut |_, rgb| shared_stdin.write_all(rgb).map_err(anyhow::Error::from),
                            request.width,
                            request.height,
                            output_range.fps,
                            results_frames,
                            request.presentation,
                            meta,
                            results,
                            pres_jacket.as_ref(),
                            &installation.ffmpeg,
                            request.hw_mv_decode,
                            &control,
                            last_frame_rgb.as_deref(),
                            request.backend == crate::render::RenderBackend::Wgpu,
                        )?;
                    }
                }
                drop(shared_stdin);
                if let Some(p) = profile.as_mut() {
                    p.finish_render();
                }
                frames
            };
            progress.validate_complete()?;
            progress.phase(ExportPhase::AudioMixing, None);
            let finalize_start = request.profile.then(Instant::now);
            // Flushing and rewriting the index takes far longer than one frame.
            let finalize_limit = stall_timeout() * 10;
            let finalization = control.phase_scope(
                crate::stall_watchdog::Phase::Finalization,
                crate::stall_watchdog::Backend::Cpu,
                workload,
            );
            let output =
                wait_for_finalization(|| child.lock().try_wait(), finalize_limit, &control)
                    .context("waiting for FFmpeg to finish the video");
            drop(finalization);
            let output = output?;
            ffmpeg_stderr_capture
                .seek(SeekFrom::Start(0))
                .context("rewinding FFmpeg diagnostic capture")?;
            let mut ffmpeg_stderr = String::new();
            ffmpeg_stderr_capture
                .read_to_string(&mut ffmpeg_stderr)
                .context("reading FFmpeg diagnostic capture")?;
            if let Some(p) = profile.as_mut() {
                p.record(
                    "FFmpeg finalization",
                    finalize_start.map_or(Duration::ZERO, |t| t.elapsed()),
                );
            }
            if !output.success() {
                return Err(VideoEncoderFailure(format!(
                    "FFmpeg failed with status {:?}: {}",
                    output.code(),
                    ffmpeg_stderr.trim()
                ))
                .into());
            }
            (
                video_file,
                false,
                actual_frames,
                audio_requests,
                frame_pipeline_stats,
            )
        };
    drop(encoding_scope);
    // Audio comes exclusively from the authoritative rendering Watch producer.
    let audio_requests = if request.sfx_enabled {
        audio_requests
    } else {
        empty_audio_requests()
    };
    let sfx_event_sha1 = if compute_hashes {
        hash_audio_requests(&audio_requests)?
    } else {
        SKIPPED_HASH.to_owned()
    };
    let sfx_event_counts = count_audio_requests(&audio_requests);
    let audio_start = Instant::now();
    let bgm_pcm = if let Some(handle) = bgm_prep_handle.take() {
        handle
            .join()
            .map_err(|_| anyhow::anyhow!("background BGM preparation thread panicked"))??
    } else if bgm_active {
        Some(crate::export_media::prepare_bgm_controlled(
            &installation,
            request.music,
            timeline,
            &control,
        )?)
    } else {
        None
    };
    let (events, scheduled, loop_starts, loop_stops) = audio_requests;
    if let Some(handle) = sfx_predecode_handle.take() {
        let _ = handle.join();
    }
    let (
        sfx_file,
        sfx_pcm_sha1,
        sfx_warnings,
        sfx_playback_events,
        sfx_unique_resources,
        sfx_ffmpeg_decodes,
    ) = if sfx_active && unity_speed {
        let effect_mix = crate::audio::mix_effects_wav_with_pcm_hash(
            &effect_assets,
            &bindings,
            &events,
            &scheduled,
            &loop_starts,
            &loop_stops,
            timeline.watch_start,
            timeline.duration,
            request.sfx_volume,
            request.profile,
        )?;
        let file = effect_mix
            .wav
            .as_ref()
            .map(|bytes| {
                let mut file = tempfile::Builder::new().suffix(".wav").tempfile()?;
                file.write_all(bytes)?;
                Ok::<_, anyhow::Error>(file)
            })
            .transpose()?;
        (
            file,
            effect_mix.pcm_sha1,
            effect_mix.warnings,
            effect_mix.playback_events,
            effect_mix.unique_resources,
            effect_mix.ffmpeg_decodes,
        )
    } else if sfx_active {
        let mix = crate::audio::mix_effects_wav_to_file(
            &effect_assets,
            &bindings,
            &events,
            &scheduled,
            &loop_starts,
            &loop_stops,
            timeline.watch_start,
            timeline.chart_duration,
            request.sfx_volume,
            request.profile,
        )?;
        let filtered_file = if let Some(raw_wav) = &mix.wav_file {
            crate::audio::apply_sfx_speed_filter(
                &installation,
                raw_wav.path(),
                timeline,
                timeline.audio_sample_frames,
                &control,
            )?
        } else {
            None
        };
        (
            filtered_file,
            mix.pcm_sha1,
            mix.warnings,
            mix.playback_events,
            mix.unique_resources,
            mix.ffmpeg_decodes,
        )
    } else {
        (None, None, Vec::new(), 0, 0, 0)
    };
    control.check()?;
    for warning in &sfx_warnings {
        control.log(format!("Warning: {warning}"));
        eprintln!("warning: {warning}");
    }
    control.log(format!(
        "SFX audio: {} playback events, {} unique resources, {} FFmpeg decodes",
        sfx_playback_events, sfx_unique_resources, sfx_ffmpeg_decodes
    ));
    let sfx_decode_totals = crate::audio::decode_cache_stats();
    control.log(format!(
        "SFX decode cache for export: {} new unique resources, {} FFmpeg decodes; process totals {} resources / {} decodes",
        sfx_decode_totals.0.saturating_sub(sfx_decode_snapshot.0),
        sfx_decode_totals.1.saturating_sub(sfx_decode_snapshot.1),
        sfx_decode_totals.0,
        sfx_decode_totals.1
    ));
    if let Some(p) = profile.as_mut() {
        p.record("Post-render audio preparation", audio_start.elapsed());
    }
    progress.phase(ExportPhase::AudioEncoding, None);
    let results_start_samples = crate::export_timeline::sample_at_frame(
        intro_frames + output_range.frame_count,
        u64::from(output_range.fps),
        1,
    );
    let ap_ending_audio_file = if results_frames > 0
        && resolve_presentation_results(request.presentation, &level).is_all_perfect
    {
        write_ap_ending_temp_file(request.width, request.height)
    } else {
        None
    };
    // The AP ending audio (`layer 15`, frames 3620..4000) is stretched with the
    // configured ending length and stops with it, even though the MP4 is longer.
    let ap_ending_audio_samples =
        crate::export_timeline::sample_at_frame(results_frames, u64::from(output_range.fps), 1);
    let ap_ending_time_scale = crate::chart_presentation::render::ending_time_scale(
        request.presentation.results.duration_seconds,
    );
    let has_audio = bgm_active || sfx_file.is_some() || ap_ending_audio_file.is_some();
    let preferred_aac_encoder = if has_audio && cfg!(windows) {
        match std::env::var("SONO_AUDIO_ENCODER") {
            Ok(v) if v.trim().eq_ignore_ascii_case("aac") => "aac",
            _ => "aac_mf",
        }
    } else {
        "aac"
    };
    let run_mux = |aac_encoder: &str| -> Result<std::process::Output> {
        let mut mux = Command::new(&installation.ffmpeg);
        crate::export_control::hide_child_window(&mut mux);
        mux.args(["-hide_banner", "-loglevel", "error", "-y"]);
        if direct_h264_input {
            mux.args(["-framerate", &request.fps.to_string(), "-f", "h264", "-i"])
                .arg(video_file.path());
        } else {
            mux.arg("-i").arg(video_file.path());
        }
        if let Some(file) = &bgm_pcm {
            mux.args(["-f", "s16le", "-ar", "44100", "-ac", "2", "-i"])
                .arg(file.path());
        }
        if let Some(file) = &sfx_file {
            mux.arg("-i").arg(file.path());
        }
        if let Some(file) = &ap_ending_audio_file {
            mux.arg("-i").arg(file.path());
        }
        mux.args(audio_map_args_with_ending_audio(
            bgm_active,
            sfx_file.is_some(),
            ap_ending_audio_file.is_some(),
            request.bgm_volume,
            intro_samples,
            results_start_samples,
            total_audio_samples,
            ap_ending_audio_samples,
            ap_ending_time_scale,
        ));
        mux.args([
            "-c:v",
            "copy",
            "-video_track_timescale",
            &video_track_timescale,
            "-t",
            &format!("{:.12}", total_video_duration),
            "-movflags",
            "+faststart",
        ]);
        if has_audio {
            mux.args(["-c:a", aac_encoder, "-b:a", "192k"]);
        }
        control
            .output(mux.arg(final_file.path()))
            .context("muxing collected Watch audio with encoded video")
    };
    let muxing = control.phase_scope(
        crate::stall_watchdog::Phase::Muxing,
        crate::stall_watchdog::Backend::Cpu,
        workload,
    );
    let mut mux_result = run_mux(preferred_aac_encoder)?;
    if !mux_result.status.success() && preferred_aac_encoder != "aac" {
        let detail = String::from_utf8_lossy(&mux_result.stderr);
        control.log(format!(
            "Warning: {preferred_aac_encoder} audio encode failed ({detail}); retrying with standard aac."
        ));
        mux_result = run_mux("aac")?;
    }
    drop(muxing);
    if !mux_result.status.success() {
        bail!(
            "post-render audio mux failed: {}",
            String::from_utf8_lossy(&mux_result.stderr)
        );
    }
    progress.phase(ExportPhase::Finalizing, None);
    let probe_start = request.profile.then(Instant::now);
    let probe_output = control.output(crate::export_control::hide_child_window(&mut Command::new(&installation.ffprobe))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration,start_time:stream=index,codec_type,codec_name,width,height,pix_fmt,r_frame_rate,avg_frame_rate,time_base,duration,nb_frames,start_time",
            "-of",
            "json",
            &final_file.path().to_string_lossy(),
        ])
        )
        .context("launching FFprobe on rendered MP4")?;
    if let Some(p) = profile.as_ref() {
        let _ = p;
    }
    if !probe_output.status.success() {
        bail!(
            "FFprobe failed with status {:?}: {}",
            probe_output.status.code(),
            String::from_utf8_lossy(&probe_output.stderr).trim()
        );
    }
    let probe: Value =
        serde_json::from_slice(&probe_output.stdout).context("decoding FFprobe JSON result")?;
    validate_probe(
        &probe,
        total_video_frames,
        request.width,
        request.height,
        request.fps,
        total_video_duration,
        // Must match the mux: the ALL PERFECT ending audio is also an audio stream.
        has_audio,
    )?;
    if let Some(p) = profile.as_mut() {
        p.record(
            "FFprobe validation",
            probe_start.map_or(Duration::ZERO, |t| t.elapsed()),
        );
    }
    let second_pass_hash = if compute_hashes {
        hash_sequence(
            &actual_frames
                .iter()
                .map(|frame| frame.rgb_sha1.clone())
                .collect::<Vec<_>>(),
        )
    } else {
        SKIPPED_HASH.to_owned()
    };
    let stream_runtime_frames = actual_frames
        .iter()
        .map(|frame| frame.runtime_frame_count)
        .sum();
    let stream_callbacks = actual_frames
        .iter()
        .map(|frame| frame.callback_count as u64)
        .sum();
    let stream_evaluations = actual_frames.iter().map(|frame| frame.vm_evaluations).sum();
    let stream_sono_gcc_regions_executed = actual_frames
        .iter()
        .map(|frame| frame.sono_gcc_regions_executed)
        .sum();
    let stream_sono_gcc_vm_to_native_cut_calls = actual_frames
        .iter()
        .map(|frame| frame.sono_gcc_vm_to_native_cut_calls)
        .sum();
    let deterministic_frame_hashes_match = expected_frames
        .as_ref()
        .map(|expected| compare_frame_diagnostics(expected, &actual_frames));
    if let (Some(p), Some(start)) = (profile.as_mut(), export_start) {
        p.record("Total export", start.elapsed());
        p.print(start.elapsed());
    }
    let mut watch_execution_status = watch_execution_status.borrow().clone();
    // A program compiled on another thread arrives after the session is made.
    let compiled = compile_report
        .borrow()
        .as_ref()
        .and_then(|report| report.lock().ok()?.clone());
    if let Some((status, metrics)) = compiled {
        let parallel = watch_execution_status.split_once("; parallel ");
        let parallel = parallel.map(|(_, rest)| format!("; parallel {rest}"));
        watch_execution_status = status + &parallel.unwrap_or_default();
        if sono_gcc_metrics.borrow().is_none() {
            *sono_gcc_metrics.borrow_mut() =
                metrics.map(crate::offline::watch_compile_metrics_to_performance);
        }
    }
    control.check()?;
    publish_validated_export(final_file, request.output)?;
    progress.phase(ExportPhase::Complete, None);
    let mut stage_timings = progress
        .phase_timings()
        .into_iter()
        .map(|(phase, elapsed)| crate::performance::stage(format!("{phase:?}"), elapsed, 1))
        .collect::<Vec<_>>();
    if let Some(profile) = &profile {
        stage_timings.extend(profile.attribution_timings());
    }
    let mut performance_config = RenderConfig::default();
    performance_config.engine = request.engine.to_path_buf();
    performance_config.resources = request.resources.to_path_buf();
    performance_config.level = request.level.to_path_buf();
    performance_config.music = request.bgm_enabled.then(|| request.music.to_path_buf());
    performance_config.mv = request.mv.map(Path::to_path_buf);
    performance_config.mv_enabled = request.mv.is_some();
    performance_config.mv_background = request.mv_background;
    performance_config.resource_overrides = request.resource_overrides.clone();
    performance_config.output = Some(request.output.to_path_buf());
    performance_config.start_time = request.start_time;
    performance_config.duration = request.duration;
    performance_config.whole_chart = request.whole_chart;
    performance_config.fps = request.fps;
    performance_config.width = request.width;
    performance_config.height = request.height;
    performance_config.video_crf = request.video_crf;
    performance_config.video_preset = request.video_preset;
    performance_config.level_options = request
        .level_option_overrides
        .iter()
        .map(|(index, value)| crate::render::LevelOptionValue {
            index: *index,
            value: *value,
        })
        .collect();
    performance_config.skin = request.skin_name.map(str::to_owned);
    performance_config.layers = crate::render::RenderLayers {
        particles: request.particles_enabled,
        sfx: request.sfx_enabled,
        bgm: request.bgm_enabled,
    };
    performance_config.sfx_volume = request.sfx_volume;
    performance_config.bgm_volume = request.bgm_volume;
    performance_config.playback_speed = timeline.playback_speed;
    performance_config.audio_speed_mode = timeline.audio_speed_mode;
    performance_config.ui = request.ui.clone();
    performance_config.backend = request.backend;
    performance_config.execution_mode = request.execution_mode;
    performance_config.parallel_watch_updates = request.parallel_watch_updates;
    performance_config.watch_workers = request.watch_workers;
    performance_config.compile_sono_gcc_on_demand = request.compile_sono_gcc_on_demand;
    performance_config.profile = request.profile;
    performance_config.profile_frames = request.profile_frames;
    performance_config.validate_determinism = request.validate_determinism;
    performance_config.concurrent_sfx_prepass = request.concurrent_sfx_prepass;
    performance_config.frame_pipeline = request.frame_pipeline;
    let mut performance = crate::performance::RenderPerformanceRecord::new(
        &performance_config,
        export_started_unix_ms,
        crate::performance::unix_time_ms(),
        export_started_at.elapsed(),
        stage_timings,
        frame_pipeline_stats
            .as_ref()
            .map(crate::performance::pipeline),
        output_range.frame_count,
        stream_runtime_frames,
        stream_callbacks,
        stream_evaluations,
        stream_sono_gcc_regions_executed,
        watch_execution_status.clone(),
    );
    if let Some(profile) = &profile {
        performance.environment.gpu_identity = profile.adapter_identity();
    }
    performance.sono_gcc_compilation = sono_gcc_metrics.into_inner();
    if let Some(metrics) = &performance.sono_gcc_compilation {
        performance.gcc_cache_state = Some(metrics.cache_state.clone());
    }
    let exclusive_phase_ms = performance
        .stage_timings
        .iter()
        .filter(|stage| stage.semantics == crate::performance::StageSemantics::ExclusiveWallSpan)
        .map(|stage| stage.duration_ms)
        .sum::<f64>();
    let bookkeeping_residual_ms = performance.execution_time_ms - exclusive_phase_ms;
    if bookkeeping_residual_ms > 0.0 {
        performance.stage_timings.push(crate::performance::stage(
            "Export setup and record finalization",
            Duration::from_secs_f64(bookkeeping_residual_ms / 1000.0),
            1,
        ));
    }
    let ffmpeg_source = match &installation.source {
        ffmpeg::FfmpegSource::SharedAddons => "shared addons".to_owned(),
        ffmpeg::FfmpegSource::Managed => "managed".to_owned(),
        ffmpeg::FfmpegSource::SystemPath => "system PATH".to_owned(),
    };
    let mut diagnostics = crate::render_diagnostics::RenderDiagnosticRecord::from_export(
        &performance,
        &ffmpeg_source,
        &probe,
        deterministic_frame_hashes_match,
    );
    let (particle_warnings, watch_warnings): (Vec<_>, Vec<_>) = control
        .logged_once_messages()
        .into_iter()
        .partition(|warning| warning.starts_with("particle resource "));
    diagnostics.append_watch_compatibility_warnings(watch_warnings);
    diagnostics.append_particle_resource_warnings(particle_warnings);
    Ok(ExportReport {
        performance,
        diagnostics,
        watch_traversals: watch_traversals.get(),
        audio_prepass_checkpoints,
        mv: request.mv.map(Path::to_path_buf),
        timeline,
        chart_end,
        bgm_source_duration,
        bgm_pcm_sample_frames: bgm_pcm.as_ref().map(|_| timeline.audio_sample_frames),
        ffmpeg_source,
        ffmpeg_path: installation.ffmpeg.display().to_string(),
        ffprobe_path: installation.ffprobe.display().to_string(),
        submitted_frames: output_range.frame_count,
        fps: range.fps,
        timeline_start: range.start_time(),
        timeline_end: range.time(range.first_index + range.frame_count),
        bgm_offset,
        audio_window: audio,
        sfx_event_sha1,
        sfx_pcm_sha1: sfx_pcm_sha1.clone(),
        sfx_event_counts,
        sfx_playback_events,
        sfx_resources_used: sfx_unique_resources,
        sfx_decoded_unique_resources: sfx_decode_totals.0.saturating_sub(sfx_decode_snapshot.0),
        sfx_ffmpeg_decodes: sfx_decode_totals.1.saturating_sub(sfx_decode_snapshot.1),
        event_pass_runtime_frames,
        event_pass_callbacks,
        event_pass_evaluations,
        stream_runtime_frames,
        stream_callbacks,
        stream_evaluations,
        watch_execution_status,
        stream_sono_gcc_regions_executed,
        stream_sono_gcc_vm_to_native_cut_calls,
        concurrent_sfx_prepass_used,
        rgb_spool_bytes: if concurrent_sfx_prepass_used {
            rgb_spool_bytes
        } else {
            0
        },
        frame_pipeline: frame_pipeline_stats,
        deterministic_frame_hashes_match,
        first_pass_hash,
        second_pass_hash,
        frame_diagnostics: actual_frames,
        probe,
    })
}

fn render_diagnostic_pass(
    mut session: FrameSession<'_>,
    range: FrameRange,
    watch: &crate::watch::WatchData,
    target_entity_id: Option<usize>,
    mut profile: Option<&mut crate::profiling::ProfileCollector>,
) -> Result<Vec<FrameDiagnostic>> {
    (0..range.frame_count)
        .map(|segment_index| {
            let loop_start = profile.as_ref().map(|_| Instant::now());
            let frame_index = range.index(segment_index)?;
            let frame = session.render_global_frame(frame_index)?;
            let diagnostic_start = profile.as_ref().map(|_| Instant::now());
            let diagnostic = frame_diagnostic(
                segment_index,
                frame_index,
                range.time(frame_index),
                &frame,
                watch,
                target_entity_id,
                true,
            );
            let diagnostic_time = diagnostic_start.map_or(Duration::ZERO, |start| start.elapsed());
            if let (Some(p), Some(frame_profile), Some(start)) =
                (profile.as_deref_mut(), frame.profile.as_ref(), loop_start)
            {
                p.record_preflight(frame_profile, diagnostic_time, start.elapsed());
            }
            Ok(diagnostic)
        })
        .collect()
}

fn stream_frames(
    mut session: FrameSession<'_>,
    range: FrameRange,
    mut stdin: impl Write,
    expected_frames: Option<&[FrameDiagnostic]>,
    watch: &crate::watch::WatchData,
    target_entity_id: Option<usize>,
    profile: Option<&mut crate::profiling::ProfileCollector>,
    handoff_label: &'static str,
    flush_label: &'static str,
    cancellation: Option<&AtomicU8>,
    compute_hashes: bool,
) -> Result<Vec<FrameDiagnostic>> {
    if expected_frames.is_some_and(|frames| frames.len() != range.frame_count as usize) {
        bail!("determinism validation returned an unexpected number of frames");
    }
    let mut actual_frames = Vec::with_capacity(range.frame_count as usize);
    let mut rgb_buf = Vec::new();
    let mut profile = profile;
    let overlap_gpu = session.render_resources().backend() == crate::render::RenderBackend::Wgpu;
    let finish_and_emit = |segment_index: usize,
                           global_index: u64,
                           frame_wall_start: Option<Instant>,
                           frame: RenderedFrame,
                           stdin: &mut dyn Write,
                           profile: &mut Option<&mut crate::profiling::ProfileCollector>,
                           actual_frames: &mut Vec<FrameDiagnostic>|
     -> Result<Vec<u8>> {
        let frame_profile = frame.profile.clone();
        let diagnostic_start = profile.as_ref().map(|_| Instant::now());
        let diagnostic = frame_diagnostic(
            segment_index as u64,
            global_index,
            range.time(global_index),
            &frame,
            watch,
            target_entity_id,
            compute_hashes,
        );
        if let Some(expected) = expected_frames.map(|frames| &frames[segment_index]) {
            if !frame_hashes_match(expected, &diagnostic) {
                bail!("frame {global_index} changed between deterministic passes");
            }
        }
        let diagnostic_time = diagnostic_start.map_or(Duration::ZERO, |start| start.elapsed());
        let handoff_start = profile.as_ref().map(|_| Instant::now());
        stdin
            .write_all(&frame.rgb)
            .with_context(|| format!("writing raw RGB frame {global_index} to export output"))?;
        let handoff_time = handoff_start.map_or(Duration::ZERO, |start| start.elapsed());
        actual_frames.push(diagnostic);
        if let (Some(start), Some(p), Some(frame_profile)) = (
            frame_wall_start,
            profile.as_deref_mut(),
            frame_profile.as_ref(),
        ) {
            let bookkeeping_start = Instant::now();
            let wall = start.elapsed();
            p.record_frame(
                "stream",
                global_index,
                range.time(global_index),
                frame_profile,
                diagnostic_time,
                handoff_time,
                wall,
                handoff_label,
            );
            let bookkeeping = bookkeeping_start.elapsed();
            p.finish_stream_frame_profile(
                wall,
                bookkeeping,
                frame_profile.total,
                diagnostic_time,
                handoff_time,
            );
        }
        Ok(frame.rgb)
    };
    if overlap_gpu {
        let mut pending: Option<(usize, u64, crate::offline::PendingGpuPreparedFrame<'static>)> =
            None;
        let mut interval_start = profile.as_ref().map(|_| Instant::now());
        for segment_index in 0..range.frame_count as usize {
            if cancellation.is_some_and(|token| token.load(Ordering::Acquire) != 0) {
                bail!("stream rendering cancelled after concurrent SFX prepass failure");
            }
            let global_index = range.index(segment_index as u64)?;
            let next = session.submit_global_gpu_frame(global_index)?;
            if let Some((prev_seg, prev_global, prev_pending)) =
                pending.replace((segment_index, global_index, next))
            {
                let frame = prev_pending.finish_into(std::mem::take(&mut rgb_buf))?;
                rgb_buf = finish_and_emit(
                    prev_seg,
                    prev_global,
                    interval_start,
                    frame,
                    &mut stdin,
                    &mut profile,
                    &mut actual_frames,
                )?;
                interval_start = profile.as_ref().map(|_| Instant::now());
            }
        }
        if let Some((prev_seg, prev_global, prev_pending)) = pending.take() {
            let frame = prev_pending.finish_into(std::mem::take(&mut rgb_buf))?;
            rgb_buf = finish_and_emit(
                prev_seg,
                prev_global,
                interval_start,
                frame,
                &mut stdin,
                &mut profile,
                &mut actual_frames,
            )?;
        }
        let _ = rgb_buf;
    } else {
        for segment_index in 0..range.frame_count as usize {
            if cancellation.is_some_and(|token| token.load(Ordering::Acquire) != 0) {
                bail!("stream rendering cancelled after concurrent SFX prepass failure");
            }
            let frame_wall = profile.as_ref().map(|_| Instant::now());
            let global_index = range.index(segment_index as u64)?;
            let frame =
                session.render_global_frame_into(global_index, std::mem::take(&mut rgb_buf))?;
            rgb_buf = finish_and_emit(
                segment_index,
                global_index,
                frame_wall,
                frame,
                &mut stdin,
                &mut profile,
                &mut actual_frames,
            )?;
        }
    }
    let flush_start = profile.as_ref().map(|_| Instant::now());
    stdin.flush().context("flushing raw RGB frames to FFmpeg")?;
    drop(stdin);
    if let (Some(start), Some(p)) = (flush_start, profile.as_deref_mut()) {
        p.record(flush_label, start.elapsed());
    }
    Ok(actual_frames)
}

fn frame_hashes_match(first: &FrameDiagnostic, second: &FrameDiagnostic) -> bool {
    first.raw_draw_sha1 == second.raw_draw_sha1 && first.rgb_sha1 == second.rgb_sha1
}

const FRAME_QUEUE_CAPACITY: usize = 2;
const MAX_GPU_RENDER_WORKERS: usize = 4;

struct PreparedJob {
    local_index: u64,
    global_index: u64,
    timeline: f64,
    ready_at: Instant,
    frame: PreparedFrame,
}

struct PendingRenderJob {
    local_index: u64,
    global_index: u64,
    timeline: f64,
    ready_at: Instant,
}

struct CompletedRenderJob {
    job: PendingRenderJob,
    render_started: Instant,
    render_time: Duration,
    result: Result<RenderedFrame>,
}

fn render_worker_loop(
    receiver: std::sync::mpsc::Receiver<PreparedJob>,
    sender: std::sync::mpsc::SyncSender<CompletedRenderJob>,
    resources: std::sync::Arc<crate::offline::FrameRenderResources>,
    profile_enabled: bool,
) {
    while let Ok(job) = receiver.recv() {
        let PreparedJob {
            local_index,
            global_index,
            timeline,
            ready_at,
            frame,
        } = job;
        let metadata = PendingRenderJob {
            local_index,
            global_index,
            timeline,
            ready_at,
        };
        let render_started = Instant::now();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            crate::offline::render_prepared_frame(resources.clone(), profile_enabled, frame)
        }))
        .unwrap_or_else(|_| Err(anyhow::anyhow!("GPU render worker panicked")));
        let render_time = render_started.elapsed();
        let failed = result.is_err();
        if sender
            .send(CompletedRenderJob {
                job: metadata,
                render_started,
                render_time,
                result,
            })
            .is_err()
            || failed
        {
            break;
        }
    }
}

struct PipelineFrameRecord {
    global_index: u64,
    timeline: f64,
    profile: Option<crate::offline::FrameStageProfile>,
    diagnostics: Duration,
    output: Duration,
    wall: Duration,
}

struct PipelineWorkerResult {
    diagnostics: Vec<FrameDiagnostic>,
    records: Vec<PipelineFrameRecord>,
    consumer_waiting: Duration,
    queue_residence: Duration,
    render: Duration,
    output: Duration,
    first_frame_latency: Duration,
}

struct PipelineResult {
    audio_requests: AudioRequests,
    diagnostics: Vec<FrameDiagnostic>,
    stats: FramePipelineStats,
    records: Vec<PipelineFrameRecord>,
}

fn stream_frames_pipelined(
    mut session: FrameSession<'_>,
    range: FrameRange,
    mut stdin: impl Write + Send,
    expected_frames: Option<&[FrameDiagnostic]>,
    watch: &crate::watch::WatchData,
    target_entity_id: Option<usize>,
    profile_enabled: bool,
    compute_hashes: bool,
) -> Result<PipelineResult> {
    if expected_frames.is_some_and(|frames| frames.len() != range.frame_count as usize) {
        bail!("determinism validation returned an unexpected number of frames");
    }
    let resources = session.render_resources();
    let render_workers = if resources.backend() == crate::render::RenderBackend::Wgpu {
        std::env::var("SONO_WGPU_IN_FLIGHT")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .unwrap_or(1)
            .clamp(1, MAX_GPU_RENDER_WORKERS)
    } else {
        1
    };
    let (sender, receiver) = std::sync::mpsc::sync_channel::<PreparedJob>(FRAME_QUEUE_CAPACITY);
    let outstanding = AtomicUsize::new(0);
    let high_water = AtomicUsize::new(0);
    let cancelled = AtomicBool::new(false);
    let pipeline_start = Instant::now();
    let worker_watch = watch;
    let worker_cancelled = &cancelled;
    let worker_outstanding = &outstanding;

    std::thread::scope(|scope| {
        let worker = scope.spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                std::thread::scope(|render_scope| {
                    let mut records = Vec::with_capacity(range.frame_count as usize);
                    let mut diagnostics = Vec::with_capacity(range.frame_count as usize);
                    let mut consumer_waiting = Duration::ZERO;
                    let mut queue_residence = Duration::ZERO;
                    let mut render_total = Duration::ZERO;
                    let mut output_total = Duration::ZERO;
                    let mut first_frame_latency = Duration::ZERO;
                    let mut emit = |job: PendingRenderJob,
                                    render_started: Instant,
                                    render_time: Duration,
                                    result: Result<RenderedFrame>|
                     -> Result<Vec<u8>> {
                        let mut rendered = result?;
                        render_total += render_time;
                        queue_residence += render_started.duration_since(job.ready_at);
                        if let Some(frame_profile) = rendered.profile.as_mut() {
                            frame_profile.total = frame_profile.vm
                                + frame_profile.preparation
                                + frame_profile.backend_wall
                                + frame_profile.runtime_ui;
                        }
                        let diagnostic_start = Instant::now();
                        let diagnostic = frame_diagnostic(
                            job.local_index,
                            job.global_index,
                            job.timeline,
                            &rendered,
                            worker_watch,
                            target_entity_id,
                            compute_hashes,
                        );
                        let diagnostics_time = diagnostic_start.elapsed();
                        if let Some(expected) =
                            expected_frames.map(|frames| &frames[job.local_index as usize])
                        {
                            if !frame_hashes_match(expected, &diagnostic) {
                                bail!(
                                    "frame {} changed between deterministic passes",
                                    job.global_index
                                );
                            }
                        }
                        let output_start = Instant::now();
                        stdin.write_all(&rendered.rgb).with_context(|| {
                            format!("writing raw RGB frame {} to FFmpeg", job.global_index)
                        })?;
                        let output_time = output_start.elapsed();
                        output_total += output_time;
                        if records.is_empty() {
                            first_frame_latency = pipeline_start.elapsed();
                        }
                        records.push(PipelineFrameRecord {
                            global_index: job.global_index,
                            timeline: job.timeline,
                            profile: rendered.profile,
                            diagnostics: diagnostics_time,
                            output: output_time,
                            wall: job.ready_at.elapsed(),
                        });
                        diagnostics.push(diagnostic);
                        Ok(rendered.rgb)
                    };
                    if render_workers == 1 {
                        let mut rgb_buf = Vec::new();
                        if resources.backend() == crate::render::RenderBackend::Wgpu {
                            let mut pending: Option<(
                                PendingRenderJob,
                                Instant,
                                crate::offline::PendingGpuPreparedFrame<'static>,
                            )> = None;
                            loop {
                                let wait_start = Instant::now();
                                let job = match receiver.recv() {
                                    Ok(job) => job,
                                    Err(_) => {
                                        consumer_waiting += wait_start.elapsed();
                                        break;
                                    }
                                };
                                consumer_waiting += wait_start.elapsed();
                                worker_outstanding.fetch_sub(1, Ordering::AcqRel);
                                if worker_cancelled.load(Ordering::Acquire) {
                                    break;
                                }
                                let render_started = Instant::now();
                                let next = crate::offline::submit_prepared_gpu_frame(
                                    resources.clone(),
                                    profile_enabled,
                                    job.frame,
                                )?;
                                let meta = PendingRenderJob {
                                    local_index: job.local_index,
                                    global_index: job.global_index,
                                    timeline: job.timeline,
                                    ready_at: job.ready_at,
                                };
                                if let Some((prev_meta, prev_started, prev_pending)) =
                                    pending.replace((meta, render_started, next))
                                {
                                    let result =
                                        prev_pending.finish_into(std::mem::take(&mut rgb_buf));
                                    let render_time = prev_started.elapsed();
                                    rgb_buf = emit(prev_meta, prev_started, render_time, result)?;
                                }
                            }
                            if let Some((prev_meta, prev_started, prev_pending)) = pending.take() {
                                let result = prev_pending.finish_into(std::mem::take(&mut rgb_buf));
                                let render_time = prev_started.elapsed();
                                rgb_buf = emit(prev_meta, prev_started, render_time, result)?;
                            }
                            let _ = rgb_buf;
                        } else {
                            loop {
                                let wait_start = Instant::now();
                                let job = match receiver.recv() {
                                    Ok(job) => job,
                                    Err(_) => {
                                        consumer_waiting += wait_start.elapsed();
                                        break;
                                    }
                                };
                                consumer_waiting += wait_start.elapsed();
                                worker_outstanding.fetch_sub(1, Ordering::AcqRel);
                                if worker_cancelled.load(Ordering::Acquire) {
                                    break;
                                }
                                let render_started = Instant::now();
                                let result = crate::offline::render_prepared_frame_into(
                                    resources.clone(),
                                    profile_enabled,
                                    job.frame,
                                    std::mem::take(&mut rgb_buf),
                                );
                                let render_time = render_started.elapsed();
                                rgb_buf = emit(
                                    PendingRenderJob {
                                        local_index: job.local_index,
                                        global_index: job.global_index,
                                        timeline: job.timeline,
                                        ready_at: job.ready_at,
                                    },
                                    render_started,
                                    render_time,
                                    result,
                                )?;
                            }
                        }
                    } else {
                        let (result_sender, result_receiver) =
                            std::sync::mpsc::sync_channel::<CompletedRenderJob>(render_workers);
                        let mut worker_senders = Vec::with_capacity(render_workers);
                        for _ in 0..render_workers {
                            let (job_sender, job_receiver) = std::sync::mpsc::sync_channel(0);
                            worker_senders.push(job_sender);
                            let result_sender = result_sender.clone();
                            let render_resources = resources.clone();
                            render_scope.spawn(move || {
                                render_worker_loop(
                                    job_receiver,
                                    result_sender,
                                    render_resources,
                                    profile_enabled,
                                )
                            });
                        }
                        drop(result_sender);
                        let mut completed = BTreeMap::new();
                        let mut next_to_write = 0u64;
                        let mut submitted = 0u64;
                        let mut worker_index = 0usize;
                        let mut source_closed = false;
                        while next_to_write < range.frame_count {
                            if worker_cancelled.load(Ordering::Acquire) {
                                source_closed = true;
                            }
                            while !source_closed
                                && submitted.saturating_sub(next_to_write) < render_workers as u64
                            {
                                let wait_start = Instant::now();
                                let job = match receiver.recv() {
                                    Ok(job) => job,
                                    Err(_) => {
                                        consumer_waiting += wait_start.elapsed();
                                        source_closed = true;
                                        break;
                                    }
                                };
                                consumer_waiting += wait_start.elapsed();
                                worker_outstanding.fetch_sub(1, Ordering::AcqRel);
                                if worker_cancelled.load(Ordering::Acquire) {
                                    source_closed = true;
                                    break;
                                }
                                worker_senders[worker_index].send(job).map_err(|_| {
                                    anyhow::anyhow!("GPU render worker closed its input queue")
                                })?;
                                worker_index = (worker_index + 1) % render_workers;
                                submitted += 1;
                            }

                            if submitted == next_to_write {
                                if source_closed {
                                    break;
                                }
                                continue;
                            }
                            let finished = result_receiver
                                .recv()
                                .context("receiving completed GPU frame")?;
                            completed.insert(finished.job.local_index, finished);
                            while let Some(finished) = completed.remove(&next_to_write) {
                                emit(
                                    finished.job,
                                    finished.render_started,
                                    finished.render_time,
                                    finished.result,
                                )?;
                                next_to_write += 1;
                            }
                        }
                        drop(worker_senders);
                    }
                    drop(emit);
                    stdin
                        .flush()
                        .context("flushing pipelined RGB frames to FFmpeg")?;
                    drop(stdin);
                    Ok(PipelineWorkerResult {
                        diagnostics,
                        records,
                        consumer_waiting,
                        queue_residence,
                        render: render_total,
                        output: output_total,
                        first_frame_latency,
                    })
                })
            }))
            .unwrap_or_else(|_| Err(anyhow::anyhow!("frame render/output worker panicked")));
            if result.is_err() {
                worker_cancelled.store(true, Ordering::Release);
            }
            result
        });

        let mut audio_requests = empty_audio_requests();
        let mut producer_result: Result<(Duration, Duration, Duration)> =
            Ok((Duration::ZERO, Duration::ZERO, Duration::ZERO));
        let producer_panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for local_index in 0..range.frame_count {
                if cancelled.load(Ordering::Acquire) {
                    producer_result = Err(anyhow::anyhow!(
                        "frame pipeline cancelled after worker failure"
                    ));
                    break;
                }
                let global_index = match range.index(local_index) {
                    Ok(index) => index,
                    Err(error) => {
                        producer_result = Err(error);
                        break;
                    }
                };
                let prepared = match session.prepare_global_frame(global_index) {
                    Ok(prepared) => prepared,
                    Err(error) => {
                        producer_result =
                            Err(error).context("preparing Watch frame for render pipeline");
                        break;
                    }
                };
                append_report_events(&mut audio_requests, &prepared.report);
                let (watch_time, snapshot_time) = prepared.producer_timings();
                let current = producer_result.as_mut().unwrap();
                current.0 += watch_time;
                current.1 += snapshot_time;
                let ready_at = Instant::now();
                let was_full = outstanding.load(Ordering::Acquire) >= FRAME_QUEUE_CAPACITY;
                let send_start = Instant::now();
                outstanding.fetch_add(1, Ordering::AcqRel);
                let send_result = sender.send(PreparedJob {
                    local_index,
                    global_index,
                    timeline: range.time(global_index),
                    ready_at,
                    frame: prepared,
                });
                let send_time = send_start.elapsed();
                if send_result.is_err() {
                    outstanding.fetch_sub(1, Ordering::AcqRel);
                    producer_result = Err(anyhow::anyhow!(
                        "frame render/output worker closed the queue"
                    ));
                    break;
                }
                if was_full {
                    producer_result.as_mut().unwrap().2 += send_time;
                }
                high_water.fetch_max(
                    outstanding
                        .load(Ordering::Acquire)
                        .min(FRAME_QUEUE_CAPACITY),
                    Ordering::AcqRel,
                );
            }
        }));
        if producer_panic.is_err() {
            producer_result = Err(anyhow::anyhow!("Watch frame producer panicked"));
        }
        drop(sender);
        if producer_result.is_err() {
            cancelled.store(true, Ordering::Release);
        }
        let worker_result = worker
            .join()
            .unwrap_or_else(|_| Err(anyhow::anyhow!("frame render/output worker panicked")));
        match worker_result {
            Err(error) => Err(error),
            Ok(worker_result) => {
                let (watch_time, snapshot_time, blocked_time) = producer_result?;
                if worker_result.records.len() != range.frame_count as usize {
                    bail!("frame pipeline stopped before all frames were rendered");
                }
                let render_phase = pipeline_start.elapsed();
                Ok(PipelineResult {
                    audio_requests,
                    diagnostics: worker_result.diagnostics,
                    stats: FramePipelineStats {
                        queue_capacity: FRAME_QUEUE_CAPACITY,
                        queue_high_water: high_water.load(Ordering::Acquire),
                        render_workers,
                        producer_watch_ms: watch_time.as_secs_f64() * 1000.0,
                        producer_snapshot_ms: snapshot_time.as_secs_f64() * 1000.0,
                        producer_blocked_ms: blocked_time.as_secs_f64() * 1000.0,
                        queue_residence_ms: worker_result.queue_residence.as_secs_f64() * 1000.0,
                        consumer_waiting_ms: worker_result.consumer_waiting.as_secs_f64() * 1000.0,
                        render_ms: worker_result.render.as_secs_f64() * 1000.0,
                        output_ms: worker_result.output.as_secs_f64() * 1000.0,
                        first_frame_latency_ms: worker_result.first_frame_latency.as_secs_f64()
                            * 1000.0,
                        render_phase_ms: render_phase.as_secs_f64() * 1000.0,
                    },
                    records: worker_result.records,
                })
            }
        }
    })
}

fn compare_frame_diagnostics(first: &[FrameDiagnostic], second: &[FrameDiagnostic]) -> bool {
    first.len() == second.len()
        && first
            .iter()
            .zip(second)
            .all(|(a, b)| frame_hashes_match(a, b))
}

const SKIPPED_HASH: &str = "skipped";

fn frame_diagnostic(
    output_index: u64,
    global_index: u64,
    time: f64,
    frame: &RenderedFrame,
    watch: &crate::watch::WatchData,
    target_entity_id: Option<usize>,
    compute_hashes: bool,
) -> FrameDiagnostic {
    let target_entity_draws = target_entity_id.map_or_else(Vec::new, |entity_id| {
        frame
            .report
            .display_list
            .sprites
            .iter()
            .filter(|draw| {
                draw.provenance.as_ref().and_then(|source| source.entity_id) == Some(entity_id)
            })
            .map(|draw| {
                let unlerp_values = draw
                    .trace
                    .as_ref()
                    .into_iter()
                    .flat_map(|trace| trace.node_values.iter())
                    .filter_map(|(&node_id, &value)| {
                        let node = watch.nodes.get(node_id)?;
                        let function = node.func.as_deref()?;
                        if !matches!(function, "Unlerp" | "UnlerpClamped") {
                            return None;
                        }
                        let arguments: Vec<usize> = node
                            .args
                            .iter()
                            .filter_map(|arg| arg.as_u64().and_then(|id| usize::try_from(id).ok()))
                            .collect();
                        let argument_values = arguments
                            .iter()
                            .map(|argument| {
                                draw.trace
                                    .as_ref()
                                    .and_then(|trace| trace.node_values.get(argument).copied())
                            })
                            .collect();
                        Some(UnlerpDiagnostic {
                            node: node_id,
                            function: function.to_owned(),
                            arguments,
                            argument_values,
                            result: value,
                        })
                    })
                    .collect();
                EntityDrawDiagnostic {
                    draw_node: draw
                        .provenance
                        .as_ref()
                        .map_or(usize::MAX, |source| source.draw_node),
                    sprite_id: draw.sprite_id,
                    corners: draw.corners,
                    unlerp_values,
                }
            })
            .collect()
    });
    FrameDiagnostic {
        mv_media_pts: frame.mv_media_pts,
        output_local_frame_index: output_index,
        global_frame_index: global_index,
        requested_timeline_time: time,
        runtime_timeline: frame.report.timeline,
        runtime_update: frame.report.runtime_update,
        runtime_update_after_callbacks: frame.report.runtime_update_after_callbacks,
        timescale: frame.report.timescale,
        callback_count: frame.report.callbacks.len(),
        vm_evaluations: frame.report.vm_evaluations,
        sono_gcc_regions_executed: frame.report.runtime_profile.sono_gcc_regions_executed,
        sono_gcc_vm_to_native_cut_calls: frame
            .report
            .runtime_profile
            .sono_gcc_vm_to_native_cut_calls,
        runtime_frame_count: if frame.report.runtime_profile.frame_count > 0 {
            frame.report.runtime_profile.frame_count
        } else if output_index == 0 {
            global_index + 1
        } else {
            1
        },
        runtime_entity_count: frame.report.runtime_entity_count,
        active_entity_count: frame.report.active_entity_count,
        draw_count: frame.report.display_list.sprites.len(),
        raw_draw_sha1: if compute_hashes {
            hash_draw_commands(&frame.report.display_list)
        } else {
            String::new()
        },
        rgb_sha1: if compute_hashes {
            hash_rgb(&frame.rgb)
        } else {
            String::new()
        },
        target_entity_draws,
        audio_events: frame.report.audio_events.clone(),
        scheduled_effects: frame.report.scheduled_effects.clone(),
        scheduled_looped_effects: frame.report.scheduled_looped_effects.clone(),
        scheduled_looped_effect_stops: frame.report.scheduled_looped_effect_stops.clone(),
    }
}

type AudioRequests = (
    Vec<AudioEffectEvent>,
    Vec<ScheduledEffect>,
    Vec<ScheduledLoopedEffect>,
    Vec<ScheduledLoopedEffectStop>,
);

fn empty_audio_requests() -> AudioRequests {
    (Vec::new(), Vec::new(), Vec::new(), Vec::new())
}

fn hash_audio_requests(requests: &AudioRequests) -> Result<String> {
    let bytes = serde_json::to_vec(requests).context("serializing collected SFX event sequence")?;
    Ok(hex::encode(Sha1::digest(bytes)))
}

fn count_audio_requests(requests: &AudioRequests) -> SfxEventCounts {
    SfxEventCounts {
        audio_events: requests.0.len() as u64,
        scheduled_effects: requests.1.len() as u64,
        loop_starts: requests.2.len() as u64,
        loop_stops: requests.3.len() as u64,
    }
}

fn append_report_events(requests: &mut AudioRequests, report: &crate::watch_runtime::FrameReport) {
    requests.0.extend(report.audio_events.iter().cloned());
    requests.1.extend(report.scheduled_effects.iter().cloned());
    requests
        .2
        .extend(report.scheduled_looped_effects.iter().cloned());
    requests
        .3
        .extend(report.scheduled_looped_effect_stops.iter().cloned());
}

fn collect_audio_requests(frames: &[FrameDiagnostic]) -> AudioRequests {
    let mut requests = empty_audio_requests();
    for frame in frames {
        requests.0.extend(frame.audio_events.iter().cloned());
        requests.1.extend(frame.scheduled_effects.iter().cloned());
        requests
            .2
            .extend(frame.scheduled_looped_effects.iter().cloned());
        requests
            .3
            .extend(frame.scheduled_looped_effect_stops.iter().cloned());
    }
    requests
}

/// Creates the staged MP4 next to the output, deleted unless published.
///
/// It is opened as an ordinary file: `tempfile`'s default sets the Windows
/// temporary attribute, which only `persist` clears and a rename would keep.
fn staged_export_file(directory: &std::path::Path) -> std::io::Result<tempfile::NamedTempFile> {
    tempfile::Builder::new()
        .prefix("sono-final-")
        .suffix(".mp4")
        .make_in(directory, |path| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
        })
}

/// Moves the validated temporary MP4 to the requested output path.
///
/// `tempfile::NamedTempFile::persist` on Windows fails for destinations whose
/// path exceeds MAX_PATH, after the whole render has completed, while
/// `std::fs::rename` handles them. A failed move drops the staged file, so no
/// partial output is left behind.
fn publish_validated_export(
    staged: tempfile::NamedTempFile,
    output: &std::path::Path,
) -> Result<()> {
    let staged_path = staged.into_temp_path();
    std::fs::rename(&staged_path, output).context("publishing validated export")
}

#[cfg(test)]
fn collect_event_only_requests(
    session: EventSession<'_>,
    range: FrameRange,
    profile_enabled: bool,
    cancellation: &AtomicU8,
) -> Result<EventPassOutput> {
    collect_event_only_requests_with_progress(session, range, profile_enabled, cancellation, None)
}

#[cfg(test)]
fn collect_event_only_requests_with_progress(
    mut session: EventSession<'_>,
    range: FrameRange,
    profile_enabled: bool,
    cancellation: &AtomicU8,
    progress: Option<&crate::export_progress::ProgressTracker>,
) -> Result<EventPassOutput> {
    let mut requests = empty_audio_requests();
    let mut checkpoint_accumulator =
        profile_enabled.then(crate::audio_prepass_profile::Checkpoints::new);
    let mut checkpoints = Vec::new();
    let mut previous_index = None;
    let (mut runtime_frames, mut callbacks, mut evaluations) = (0, 0, 0);
    for segment_index in 0..range.frame_count {
        if cancellation.load(Ordering::Acquire) != 0 {
            bail!("SFX event pass cancelled after concurrent render failure");
        }
        let frame_index = range.index(segment_index)?;
        let report = session.advance_global_frame(frame_index)?;
        if let Some(progress) = progress {
            progress.pulse();
        }
        append_report_events(&mut requests, &report);
        runtime_frames += previous_index.map_or(frame_index + 1, |previous| frame_index - previous);
        previous_index = Some(frame_index);
        callbacks += report.callbacks.len() as u64;
        evaluations += report.vm_evaluations;
        if let Some(accumulator) = checkpoint_accumulator.as_mut() {
            if let Some(checkpoint) = accumulator.observe(
                &report,
                session.runtime(),
                (frame_index + 1) as f64 / f64::from(range.fps),
                segment_index + 1 == range.frame_count,
            ) {
                eprintln!(
                    "AudioPrepass checkpoint {}",
                    serde_json::to_string(&checkpoint)?
                );
                checkpoints.push(checkpoint);
            }
        }
    }
    Ok(EventPassOutput {
        checkpoints,
        requests,
        runtime_frames,
        callbacks,
        evaluations,
    })
}

#[cfg(test)]
struct EventPassOutput {
    checkpoints: Vec<crate::audio_prepass_profile::AudioPrepassCheckpoint>,
    requests: AudioRequests,
    runtime_frames: u64,
    callbacks: u64,
    evaluations: u64,
}

fn hash_sequence(hashes: &[String]) -> String {
    let mut digest = Sha1::new();
    for hash in hashes {
        digest.update(hash.as_bytes());
    }
    hex::encode(digest.finalize())
}

fn audio_map_args(has_bgm: bool, has_sfx: bool) -> Vec<String> {
    audio_map_args_with_volume(has_bgm, has_sfx, 1.0)
}

fn audio_map_args_with_ending_audio(
    has_bgm: bool,
    has_sfx: bool,
    has_ending_audio: bool,
    bgm_volume: f64,
    intro_samples: u64,
    results_start_samples: u64,
    total_samples: u64,
    ap_audio_samples: u64,
    ap_time_scale: f64,
) -> Vec<String> {
    if !has_ending_audio {
        return audio_map_args_with_volume_and_padding(
            has_bgm,
            has_sfx,
            bgm_volume,
            intro_samples,
            total_samples,
        );
    }
    let pad = format!(
        "adelay={intro_samples}S:all=1,apad=whole_len={total_samples},atrim=end_sample={total_samples},asetpts=N/SR/TB"
    );
    let ap_tempo = ap_ending_tempo_filters(ap_time_scale);
    let ap_pad = format!(
        "aresample=44100,aformat=channel_layouts=stereo,{ap_tempo}atrim=end_sample={ap_audio_samples},asetpts=N/SR/TB,adelay={results_start_samples}S:all=1,apad=whole_len={total_samples},atrim=end_sample={total_samples},asetpts=N/SR/TB"
    );
    let apply_volume = has_bgm && (bgm_volume - 1.0).abs() > 1e-6;
    let mut chains = Vec::new();
    let mut labels = Vec::new();
    let mut next_input = 1usize;
    if has_bgm {
        if apply_volume {
            chains.push(format!("[{next_input}:a]volume={bgm_volume:.6},{pad}[bgm]"));
        } else {
            chains.push(format!("[{next_input}:a]{pad}[bgm]"));
        }
        labels.push("[bgm]");
        next_input += 1;
    }
    if has_sfx {
        chains.push(format!("[{next_input}:a]{pad}[sfx]"));
        labels.push("[sfx]");
        next_input += 1;
    }
    chains.push(format!("[{next_input}:a]{ap_pad}[ap]"));
    labels.push("[ap]");
    let (out_label, filter) = if labels.len() == 1 {
        ("[ap]", chains.join(";"))
    } else {
        let mix_in = labels.concat();
        let count = labels.len();
        chains.push(format!(
            "{mix_in}amix=inputs={count}:duration=first:normalize=0[aout]"
        ));
        ("[aout]", chains.join(";"))
    };
    vec![
        "-map".into(),
        "0:v:0".into(),
        "-map".into(),
        out_label.into(),
        "-filter_complex".into(),
        filter,
    ]
}

// Visible ALL PERFECT ending frames: the `.object` AP ending ends at object frame
// `380` (relative to `3620`), so a longer configured ending is black hold after it
// and the AP MP4 / audio are never read past that point.
/// `atempo` chain (with a trailing comma) that stretches the AP ending audio by
/// `time_scale` without changing pitch. Empty for the reference length. One
/// `atempo` instance accepts 0.5 to 100, so larger changes are chained.
fn ap_ending_tempo_filters(time_scale: f64) -> String {
    let mut tempo = 1.0 / time_scale;
    let mut filters = String::new();
    if !tempo.is_finite() || tempo <= 0.0 || tempo == 1.0 {
        return filters;
    }
    while tempo < 0.5 {
        filters.push_str("atempo=0.5,");
        tempo /= 0.5;
    }
    while tempo > 100.0 {
        filters.push_str("atempo=100,");
        tempo /= 100.0;
    }
    filters.push_str(&format!("atempo={tempo:.9},"));
    filters
}

fn write_ap_ending_temp_file(width: u32, height: u32) -> Option<tempfile::NamedTempFile> {
    let ap_member = if u64::from(width) * 3 <= u64::from(height) * 4 {
        "assets/ap_43.mp4"
    } else {
        "assets/ap.mp4"
    };
    let bytes = crate::presentation_assets::read_embedded_pack_member(ap_member)?;
    let mut file = tempfile::Builder::new()
        .prefix("sono-ap-")
        .suffix(".mp4")
        .tempfile()
        .ok()?;
    std::io::Write::write_all(&mut file, &bytes).ok()?;
    file.flush().ok()?;
    Some(file)
}

fn audio_map_args_with_volume_and_padding(
    has_bgm: bool,
    has_sfx: bool,
    bgm_volume: f64,
    intro_samples: u64,
    total_samples: u64,
) -> Vec<String> {
    if intro_samples == 0 && total_samples == 0 {
        return audio_map_args_with_volume(has_bgm, has_sfx, bgm_volume);
    }
    let pad = format!(
        "adelay={intro_samples}S:all=1,apad=whole_len={total_samples},atrim=end_sample={total_samples},asetpts=N/SR/TB"
    );
    let apply_volume = has_bgm && (bgm_volume - 1.0).abs() > 1e-6;
    match (has_bgm, has_sfx) {
        (true, true) => {
            let bgm_chain = if apply_volume {
                format!("[1:a]volume={bgm_volume:.6},{pad}[bgm]")
            } else {
                format!("[1:a]{pad}[bgm]")
            };
            let filter =
                format!("{bgm_chain};[2:a]{pad}[sfx];[bgm][sfx]amix=inputs=2:duration=first:normalize=0[aout]");
            vec![
                "-map".into(),
                "0:v:0".into(),
                "-map".into(),
                "[aout]".into(),
                "-filter_complex".into(),
                filter,
            ]
        }
        (true, false) => {
            let filter = if apply_volume {
                format!("[1:a]volume={bgm_volume:.6},{pad}[bgm]")
            } else {
                format!("[1:a]{pad}[bgm]")
            };
            vec![
                "-map".into(),
                "0:v:0".into(),
                "-map".into(),
                "[bgm]".into(),
                "-filter_complex".into(),
                filter,
            ]
        }
        (false, true) => vec![
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "[sfx]".into(),
            "-filter_complex".into(),
            format!("[1:a]{pad}[sfx]"),
        ],
        (false, false) => vec!["-map".into(), "0:v:0".into()],
    }
}

struct SharedPipeWriter<W>(std::sync::Arc<std::sync::Mutex<W>>);

impl<W> SharedPipeWriter<W> {
    fn new(inner: W) -> Self {
        Self(std::sync::Arc::new(std::sync::Mutex::new(inner)))
    }
}

impl<W> Clone for SharedPipeWriter<W> {
    fn clone(&self) -> Self {
        Self(std::sync::Arc::clone(&self.0))
    }
}

impl<W: Write> Write for SharedPipeWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("shared export pipe lock poisoned"))?
            .write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.0
            .lock()
            .map_err(|_| std::io::Error::other("shared export pipe lock poisoned"))?
            .flush()
    }
}

struct LastFrameCaptureWriter<W> {
    inner: W,
    frame_bytes: usize,
    last_frame: Option<std::sync::Arc<std::sync::Mutex<Vec<u8>>>>,
}

impl<W: Write> Write for LastFrameCaptureWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Some(target) = self.last_frame.as_ref() {
            if buf.len() == self.frame_bytes && self.frame_bytes > 0 {
                if let Ok(mut guard) = target.lock() {
                    if guard.len() != self.frame_bytes {
                        guard.resize(self.frame_bytes, 0);
                    }
                    guard.copy_from_slice(buf);
                }
            }
        }
        self.inner.write(buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Receives one composed RGB24 presentation frame with its index in the screen.
type PresentationFrameSink<'a> = dyn FnMut(u64, &[u8]) -> Result<()> + 'a;

/// Encodes one presentation frame on the direct NVENC path. Failures are
/// encoder failures, so the export falls back to FFmpeg like gameplay does.
#[cfg(windows)]
fn encode_presentation_frame_to_nvenc(
    nvenc: &mut crate::nvenc_d3d12::NvencD3d12Encoder,
    out: &mut impl Write,
    rgb: &[u8],
    frame_idx: u64,
    control: &crate::export_control::ExportControl,
    progress: &crate::export_progress::ProgressTracker,
) -> Result<()> {
    control.check()?;
    nvenc.encode_rgb24(rgb, frame_idx, out).map_err(|e| {
        encoder_failure(
            e,
            format!("direct NVENC encode failed at presentation frame {frame_idx}"),
        )
    })?;
    progress.frame();
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_intro_presentation_frames(
    emit: &mut PresentationFrameSink<'_>,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u64,
    config: &crate::chart_presentation::ChartPresentationConfig,
    metadata: &crate::chart_presentation::ResolvedChartMetadata,
    jacket: Option<&crate::render_ui::UiBitmap>,
    frozen_first_gameplay_frame: Option<&[u8]>,
    use_gpu: bool,
) -> Result<()> {
    let mut compositor = presentation_compositor(use_gpu, width, height);
    let total_seconds = frame_count as f64 / f64::from(fps.max(1));
    let frame_bytes = width as usize * height as usize * 3;
    let mut rgb = vec![0u8; frame_bytes];
    for idx in 0..frame_count {
        if let Some(base) = frozen_first_gameplay_frame {
            if base.len() == frame_bytes {
                rgb.copy_from_slice(base);
            } else {
                rgb.fill(0);
            }
        } else {
            rgb.fill(0);
        }
        let local_seconds = idx as f64 / f64::from(fps.max(1));
        let composed = gpu_composed(&mut compositor, |gpu| {
            gpu.intro_frame(
                &mut rgb,
                config,
                metadata,
                jacket,
                local_seconds,
                total_seconds,
            )
        });
        if !composed {
            crate::chart_presentation::render::render_intro_frame(
                &mut rgb,
                width,
                height,
                config,
                metadata,
                jacket,
                local_seconds,
                total_seconds,
            );
        }
        emit(idx, rgb.as_slice())
            .with_context(|| format!("writing presentation intro frame {idx}"))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_results_presentation_frames(
    emit: &mut PresentationFrameSink<'_>,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u64,
    config: &crate::chart_presentation::ChartPresentationConfig,
    metadata: &crate::chart_presentation::ResolvedChartMetadata,
    results: &crate::chart_presentation::ChartResultsSummary,
    jacket: Option<&crate::render_ui::UiBitmap>,
    ffmpeg_path: &Path,
    hw_decode: bool,
    control: &crate::export_control::ExportControl,
    frozen_last_gameplay_frame: Option<&[u8]>,
    use_gpu: bool,
) -> Result<()> {
    let mut compositor = presentation_compositor(use_gpu, width, height);
    let total_seconds = frame_count as f64 / f64::from(fps.max(1));
    let frame_bytes = width as usize * height as usize * 3;
    let mut rgb = vec![0u8; frame_bytes];
    // For ALL PERFECT results, decode the embedded Sono-Overlay `ap.mp4`
    // (`ap_43.mp4` for 4:3) via FFmpeg and screen-blend it over the dimmed
    // frozen final gameplay frame, preserving the original animated AP ending.
    let ap_temp = results
        .is_all_perfect
        .then(|| write_ap_ending_temp_file(width, height))
        .flatten();
    let time_scale =
        crate::chart_presentation::render::ending_time_scale(config.results.duration_seconds);
    let mut ap_child = ap_temp.as_ref().and_then(|file| {
        let mut cmd = Command::new(ffmpeg_path);
        crate::export_control::hide_child_window(&mut cmd);
        cmd.args(["-hide_banner", "-loglevel", "error"]);
        // Any vendor's decoder; ffmpeg falls back to software by itself.
        if crate::export_mv::resolve_hw_mv_decode(hw_decode) {
            cmd.args(["-hwaccel", "auto"]);
        }
        cmd.arg("-i")
            .arg(file.path())
            .args([
                "-vf",
                &format!(
                    "scale={width}:{height}:flags=lanczos,setpts=PTS*{time_scale:.9},fps={}",
                    fps.max(1)
                ),
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "-frames:v",
                &frame_count.to_string(),
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        cmd.spawn().ok()
    });
    let mut ap_stdout = ap_child.as_mut().and_then(|c| c.stdout.take());
    let ap_child = ap_child.map(ExportChild::new);
    let ap_watchdog = ap_child
        .as_ref()
        .map(|child| ChildWatchdog::new(child.0.clone(), stall_timeout(), control.clone()));
    let ap_backend = if hw_decode {
        crate::stall_watchdog::Backend::Hardware
    } else {
        crate::stall_watchdog::Backend::Cpu
    };
    let ap_workload = Workload {
        chart_seconds: Some(frame_count as f64 / f64::from(fps.max(1))),
        frame_count: Some(frame_count),
        width: Some(width),
        height: Some(height),
        fps: Some(f64::from(fps)),
        effects: 0,
    };
    let mut ap_decoding = ap_child.as_ref().map(|_| {
        control.phase_scope(
            crate::stall_watchdog::Phase::Decoding,
            ap_backend,
            ap_workload,
        )
    });
    let mut ap_buf = vec![0u8; frame_bytes];
    for idx in 0..frame_count {
        if let Some(base) = frozen_last_gameplay_frame {
            if base.len() == frame_bytes {
                rgb.copy_from_slice(base);
            } else {
                rgb.fill(0);
            }
        } else {
            rgb.fill(0);
        }
        let local_seconds = idx as f64 / f64::from(fps.max(1));
        let ap_frame_ok = match (ap_stdout.as_mut(), ap_watchdog.as_ref()) {
            (Some(stdout), Some(watchdog)) => {
                let read = watchdog.watch(StallStage::VideoDecoder, || {
                    std::io::Read::read_exact(stdout, &mut ap_buf)
                });
                control.check()?;
                match read {
                    Ok(()) => {
                        if let Some(scope) = &ap_decoding {
                            scope.beat();
                        }
                        true
                    }
                    Err(error) => {
                        let error = anyhow::Error::from(error);
                        // A stalled hardware decoder is retried in software; any
                        // other failure draws the static results screen.
                        if hw_decode && stall_stage(&error).is_some() {
                            return Err(error.context("decoding the ending animation"));
                        }
                        if stall_stage(&error).is_some() {
                            // Still the static screen, but a stall is never silent.
                            control.record_watchdog_fallback(
                                crate::stall_watchdog::Phase::Decoding,
                                ap_backend,
                                stall_timeout(),
                                format!(
                                    "ending animation decoder stalled ({error:#}); the static results screen was used"
                                ),
                            );
                        }
                        ap_stdout = None;
                        ap_decoding = None;
                        false
                    }
                }
            }
            _ => false,
        };
        let composed = gpu_composed(&mut compositor, |gpu| {
            if ap_frame_ok {
                gpu.ending_video_frame(
                    &mut rgb,
                    &ap_buf,
                    idx,
                    fps.max(1),
                    config.results.duration_seconds,
                    config.results.transition_seconds,
                )
            } else {
                gpu.results_frame(
                    &mut rgb,
                    config,
                    metadata,
                    results,
                    jacket,
                    local_seconds,
                    total_seconds,
                )
            }
        });
        if composed {
        } else if ap_frame_ok {
            crate::chart_presentation::render::render_ap_ending_timeline_frame_with_transition(
                &mut rgb,
                &ap_buf,
                idx,
                fps.max(1),
                config.results.duration_seconds,
                config.results.transition_seconds,
            );
        } else {
            crate::chart_presentation::render::render_results_frame_with_video(
                &mut rgb,
                width,
                height,
                config,
                metadata,
                results,
                jacket,
                local_seconds,
                total_seconds,
                false,
            );
        }
        emit(idx, rgb.as_slice())
            .with_context(|| format!("writing presentation results frame {idx}"))?;
    }
    drop(ap_decoding);
    drop(ap_stdout);
    drop(ap_watchdog);
    if let Some(child) = ap_child {
        // Its output is closed, so it exits by itself unless it is stuck.
        let _ = wait_within(&mut child.lock(), Duration::from_secs(5));
    }
    drop(ap_temp);
    Ok(())
}

/// Waits for FFmpeg to exit after its input closes. The limit is a stall
/// limit: exceeding it kills nothing here, but returns a [`HardwareStall`] so
/// the encoder fallback can run. Cancellation is honoured while waiting.
fn wait_for_finalization(
    mut try_wait: impl FnMut() -> std::io::Result<Option<std::process::ExitStatus>>,
    limit: Duration,
    control: &crate::export_control::ExportControl,
) -> Result<std::process::ExitStatus> {
    let started = Instant::now();
    loop {
        control.check()?;
        if let Some(status) = try_wait()? {
            return Ok(status);
        }
        if started.elapsed() >= limit {
            return Err(HardwareStall {
                stage: StallStage::VideoEncoder,
                waited: limit,
            }
            .into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn presentation_compositor(
    use_gpu: bool,
    width: u32,
    height: u32,
) -> Option<presentation_gpu::Compositor> {
    if !use_gpu {
        return None;
    }
    presentation_gpu::Compositor::new(width, height)
        .map_err(|error| eprintln!("Drawing intro/results on the CPU: {error:#}"))
        .ok()
}

/// Run one GPU composition; after a failure the rest of the screen uses the CPU.
fn gpu_composed(
    compositor: &mut Option<presentation_gpu::Compositor>,
    compose: impl FnOnce(&mut presentation_gpu::Compositor) -> Result<()>,
) -> bool {
    let Some(gpu) = compositor.as_mut() else {
        return false;
    };
    match compose(gpu) {
        Ok(()) => true,
        Err(error) => {
            eprintln!("Drawing intro/results on the CPU: {error:#}");
            *compositor = None;
            false
        }
    }
}

fn resolve_presentation_results(
    config: &crate::chart_presentation::ChartPresentationConfig,
    level: &crate::formats::LevelData,
) -> crate::chart_presentation::ChartResultsSummary {
    if matches!(
        config.results_source,
        crate::chart_presentation::ResultDataMode::Manual
    ) {
        if let Some(manual) = config.manual_results.clone() {
            return manual;
        }
    }
    let forecast_cfg = crate::sono_overlay_scoring::ForecastConfig {
        level_rating: crate::chart_presentation::resolve_metadata(
            &config.metadata_overrides,
            level.metadata.as_ref(),
        )
        .level
        .and_then(|s| s.parse::<f64>().ok()),
        ..Default::default()
    };
    match crate::sono_overlay_scoring::simulate(level, &forecast_cfg) {
        Ok(forecast) => crate::chart_presentation::summary_from_autoplay_forecast(&forecast),
        Err(_) => crate::chart_presentation::ChartResultsSummary {
            source: crate::chart_presentation::ResultDataSource::AutoplayForecast,
            score: 0,
            perfect: 0,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 0,
            is_all_perfect: false,
            is_full_combo: false,
            potentially_incomplete: true,
        },
    }
}

fn audio_map_args_with_volume(has_bgm: bool, has_sfx: bool, bgm_volume: f64) -> Vec<String> {
    let apply_volume = has_bgm && (bgm_volume - 1.0).abs() > 1e-6;
    match (has_bgm, has_sfx) {
        (true, true) => {
            let filter = if apply_volume {
                format!("[1:a]volume={bgm_volume:.6}[bgm];[bgm][2:a]amix=inputs=2:duration=first:normalize=0[aout]")
            } else {
                "[1:a][2:a]amix=inputs=2:duration=first:normalize=0[aout]".into()
            };
            vec![
                "-map".into(),
                "0:v:0".into(),
                "-map".into(),
                "[aout]".into(),
                "-filter_complex".into(),
                filter,
            ]
        }
        (true, false) if apply_volume => vec![
            "-map".into(),
            "0:v:0".into(),
            "-map".into(),
            "[bgm]".into(),
            "-filter_complex".into(),
            format!("[1:a]volume={bgm_volume:.6}[bgm]"),
        ],
        (true, false) => vec!["-map".into(), "0:v:0".into(), "-map".into(), "1:a:0".into()],
        (false, true) => vec!["-map".into(), "0:v:0".into(), "-map".into(), "1:a:0".into()],
        (false, false) => vec!["-map".into(), "0:v:0".into()],
    }
}

fn validate_probe(
    probe: &Value,
    frames: u64,
    width: u32,
    height: u32,
    fps: u32,
    expected_duration: f64,
    has_audio: bool,
) -> Result<()> {
    let streams = probe
        .get("streams")
        .and_then(Value::as_array)
        .context("FFprobe JSON has no streams array")?;
    let video = streams.iter().find(|s| s["codec_type"] == "video");
    let audio = streams.iter().find(|s| s["codec_type"] == "audio");
    let video = video.context("export has no video stream")?;
    if has_audio && audio.is_none() {
        bail!("export has no audio stream");
    }
    if video["width"].as_u64() != Some(u64::from(width))
        || video["height"].as_u64() != Some(u64::from(height))
    {
        bail!("FFprobe video dimensions do not match requested frame size");
    }
    let actual_frames = video["nb_frames"]
        .as_str()
        .and_then(|value| value.parse::<u64>().ok())
        .context("FFprobe video frame count is missing or invalid")?;
    if actual_frames != frames {
        bail!("FFprobe video frame count does not match submitted frame count");
    }
    if streams.len() != if has_audio { 2 } else { 1 } {
        bail!(
            "expected exactly one video and one audio stream, got {}",
            streams.len()
        );
    }
    let frame_rate = video["avg_frame_rate"]
        .as_str()
        .context("FFprobe average video frame rate is missing")?;
    if parse_rational(frame_rate).context("invalid FFprobe average video frame rate")?
        != f64::from(fps)
    {
        bail!("FFprobe video frame rate does not match requested FPS");
    }
    if video["codec_name"].as_str().is_none_or(str::is_empty) {
        bail!("FFprobe did not report video codec");
    }
    if video["codec_name"] != "h264" || video["pix_fmt"] != "yuv420p" {
        bail!("FFprobe codecs or pixel format differ from the configured MP4 output");
    }
    if has_audio && audio.is_some_and(|stream| stream["codec_name"] != "aac") {
        bail!("FFprobe audio codec differs from the configured MP4 output");
    }
    let video_tol = 1.0 / f64::from(fps);
    // AAC-LC encodes in 1024-sample frames (~23.22 ms @ 44.1 kHz), which exceeds
    // a single 60 fps video frame (16.67 ms). Allow up to two AAC frames of upper
    // quantization/priming slack on audio and container duration while keeping
    // the video stream duration and truncation checks strict at 1/fps.
    const AAC_FRAME_SECONDS: f64 = 1024.0 / 44_100.0;
    let format_upper_tol = if has_audio {
        video_tol + 2.0 * AAC_FRAME_SECONDS
    } else {
        video_tol
    };
    let duration = probe["format"]["duration"]
        .as_str()
        .and_then(|value| value.parse::<f64>().ok())
        .context("FFprobe format duration is missing or invalid")?;
    if duration < expected_duration - video_tol || duration > expected_duration + format_upper_tol {
        bail!("FFprobe output duration differs from the requested frame sequence");
    }
    for (is_audio, stream) in
        std::iter::once((false, video)).chain(audio.into_iter().map(|s| (true, s)))
    {
        let stream_duration = stream["duration"]
            .as_str()
            .and_then(|value| value.parse::<f64>().ok())
            .context("FFprobe stream duration is missing or invalid")?;
        let upper_tol = if is_audio {
            video_tol + 2.0 * AAC_FRAME_SECONDS
        } else {
            video_tol
        };
        if stream_duration < expected_duration - video_tol
            || stream_duration > expected_duration + upper_tol
        {
            bail!("FFprobe stream duration differs from the requested segment");
        }
        let start = stream["start_time"]
            .as_str()
            .and_then(|value| value.parse::<f64>().ok())
            .context("FFprobe stream start time is missing or invalid")?;
        if start.abs() > 1e-6 {
            bail!("FFprobe stream does not start at output time zero");
        }
    }
    Ok(())
}

fn parse_rational(value: &str) -> Option<f64> {
    let (numerator, denominator) = value.split_once('/')?;
    let numerator = numerator.parse::<f64>().ok()?;
    let denominator = denominator.parse::<f64>().ok()?;
    (denominator != 0.0).then_some(numerator / denominator)
}

#[cfg(test)]
mod tests;
