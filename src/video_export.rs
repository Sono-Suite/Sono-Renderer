//! FFmpeg-backed media export. Deterministic frames come from `offline`.

use crate::runtime::{
    AudioEffectEvent, ScheduledEffect, ScheduledLoopedEffect, ScheduledLoopedEffectStop,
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

// Explicit opt-in for controlled encoder measurements. The default remains
// libx264; unavailable NVENC is an error from FFmpeg, never a silent fallback.
fn experimental_video_encoder_args(
    selection: Option<&str>,
    preset: &str,
    quality: &str,
) -> Result<Vec<String>> {
    let args: Vec<&str> = match selection {
        None => vec!["-c:v", "libx264", "-preset", preset, "-crf", quality],
        Some("nvenc") => vec![
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-rc",
            "vbr",
            "-cq",
            quality,
            "-b:v",
            "0",
        ],
        Some(other) => bail!("unsupported experimental video encoder: {other}"),
    };
    Ok(args.into_iter().map(str::to_owned).collect())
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

fn export_config_with_tools_controlled(
    config: &RenderConfig,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
    control: crate::export_control::ExportControl,
) -> Result<ExportReport> {
    config.validate()?;
    control.check()?;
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
    if error.chain().any(|cause| cause.is::<VideoEncoderFailure>()) {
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

fn auto_nvenc_quality(crf: u8) -> Option<u8> {
    (crf != 0).then(|| crf.saturating_add(4).min(51))
}

fn run_auto_encoder<T>(
    control: &crate::export_control::ExportControl,
    hardware_available: bool,
    mut run: impl FnMut(bool) -> Result<T>,
) -> Result<T> {
    control.check()?;
    if !hardware_available {
        control.log(
            "Experimental auto encoder: hardware unavailable or lossless requested; using libx264.",
        );
        eprintln!(
            "Experimental auto encoder: hardware unavailable or lossless requested; using libx264."
        );
        return run(false);
    }
    match run(true) {
        Err(error) => {
            control.check()?;
            if !is_video_encoder_failure(&error) {
                return Err(error);
            }
            let message = format!(
                "Experimental auto encoder: NVENC failed ({error:#}); restarting with libx264."
            );
            control.log(&message);
            eprintln!("{message}");
            control.check()?;
            run(false).context("software fallback after experimental NVENC failure")
        }
        Ok(result) => Ok(result),
    }
}

// In-process, short-lived cache; changed FFmpeg binaries or expiry are re-probed.
fn probe_nvenc(
    ffmpeg: &Path,
    width: u32,
    height: u32,
    fps: u32,
    control: &crate::export_control::ExportControl,
) -> Result<bool> {
    use std::sync::{Mutex, OnceLock};
    use std::time::SystemTime;
    type Cache =
        BTreeMap<(std::path::PathBuf, u32, u32, u32), (u64, Option<SystemTime>, Instant, bool)>;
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
    let metadata = fs::metadata(ffmpeg).context("reading FFmpeg metadata for NVENC probe")?;
    let key = (
        ffmpeg
            .canonicalize()
            .unwrap_or_else(|_| ffmpeg.to_path_buf()),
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
    let mut probe_stderr = tempfile::tempfile().context("creating NVENC probe diagnostics")?;
    let source = format!("color=c=black:s={width}x{height}:r={fps}");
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
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-f",
            "null",
            "-",
        ])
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
            "Experimental NVENC probe unavailable: {} {}",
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

struct ExportChild(std::process::Child);
impl std::ops::Deref for ExportChild {
    type Target = std::process::Child;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl std::ops::DerefMut for ExportChild {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
impl Drop for ExportChild {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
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
    if std::env::var("SONO_RENDERER_EXPERIMENTAL_ENCODER")
        .ok()
        .as_deref()
        != Some("auto")
    {
        return export_using_tools_controlled_once(request, sink, resolve_tools, control, None);
    }
    control.check()?;
    let installation = resolve_tools()?;
    let hardware = auto_nvenc_quality(request.video_crf).is_some()
        && probe_nvenc(
            &installation.ffmpeg,
            request.width,
            request.height,
            request.fps,
            &control,
        )?;
    let message = format!(
        "Experimental auto encoder: NVENC probe {}; rendering-adapter affinity is not verified.",
        if hardware {
            "passed"
        } else {
            "unavailable or lossless requested"
        }
    );
    control.log(&message);
    eprintln!("{message}");
    let sink = std::sync::Arc::new(std::sync::Mutex::new(sink));
    run_auto_encoder(&control, hardware, |nvenc| {
        let sink = sink.clone();
        let forward: crate::export_progress::ProgressSink = Box::new(move |event| {
            (sink.lock().expect("export progress sink poisoned"))(event);
        });
        export_using_tools_controlled_once(
            request.clone(),
            forward,
            || Ok(installation.clone()),
            control.clone(),
            Some(if nvenc { "auto-nvenc" } else { "software" }),
        )
    })
}

fn export_using_tools_controlled_once(
    mut request: ExportRequest<'_>,
    sink: crate::export_progress::ProgressSink,
    resolve_tools: impl FnOnce() -> Result<ffmpeg::FfmpegInstallation>,
    control: crate::export_control::ExportControl,
    encoder_override: Option<&str>,
) -> Result<ExportReport> {
    let sfx_decode_snapshot = crate::audio::decode_cache_stats();
    crate::render::validate_mv_background(request.mv_background)?;
    control.check()?;
    use crate::export_progress::{ExportPhase, ProgressTracker, ProgressWriter};
    let progress = ProgressTracker::new(sink);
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
            bail!(
                "{label} input is not an accessible file: {}",
                path.display()
            );
        }
    }
    if request.bgm_enabled && !request.music.is_file() {
        bail!(
            "BGM input is not an accessible file: {}",
            request.music.display()
        );
    }
    if let Some(parent) = request
        .output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating output directory {}", parent.display()))?;
    }
    if request.width % 2 != 0 || request.height % 2 != 0 {
        bail!("H.264 yuv420p output requires even frame dimensions");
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
    let resource_defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin_name = request
        .skin_name
        .or_else(|| {
            resource_defaults
                .get("skins")
                .map(String::as_str)
                .or(package.metadata.skin_name.as_deref())
        })
        .context("engine has no default skin name")?;
    let effect_name = resource_defaults
        .get("effects")
        .map(String::as_str)
        .or(package.metadata.effect_name.as_deref());
    let particle_name = resource_defaults
        .get("particles")
        .map(String::as_str)
        .or(package.metadata.particle_name.as_deref());
    let particle_name = request
        .resource_overrides
        .particle_name
        .as_deref()
        .or(particle_name);
    let background_name = resource_defaults
        .get("backgrounds")
        .map(String::as_str)
        .or(package.metadata.background_name.as_deref());
    let bgm_offset = level.bgm_offset.unwrap_or(0.0);
    if !bgm_offset.is_finite() {
        bail!("level bgmOffset must be finite");
    }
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

    let watch_traversals = std::cell::Cell::new(0);
    let watch_execution_status = std::cell::RefCell::new(String::new());
    let sono_gcc_metrics = std::cell::RefCell::new(initial_sono_gcc_metrics);
    let make_session = || {
        let mut session = FrameSession::new_configured_with_sources(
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
        if sono_gcc_metrics.borrow().is_none() {
            *sono_gcc_metrics.borrow_mut() = session.performance_compile_metrics();
        }
        *watch_execution_status.borrow_mut() = format!(
            "{}; {}",
            session.execution_mode_status(),
            session.parallel_updates_status()
        );
        session.set_export_control(control.clone());
        if let Some(path) = request.mv {
            crate::export_mv::with_hw_mv_decode_setting(request.hw_mv_decode, || {
                session.configure_mv(&installation, path, timeline)
            })?;
            session.set_mv_background(request.mv_background);
        }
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
    let video_crf = if encoder_override == Some("auto-nvenc") {
        auto_nvenc_quality(request.video_crf)
            .context("lossless NVENC is not supported by the auto experiment")?
            .to_string()
    } else {
        request.video_crf.to_string()
    };
    command.args([
        "-vf",
        "format=yuv420p",
        "-frames:v",
        &total_video_frames.to_string(),
        "-t",
        &format!("{:.12}", total_video_duration),
    ]);
    let experimental_encoder = std::env::var("SONO_RENDERER_EXPERIMENTAL_ENCODER").ok();
    let encoder_selection = match encoder_override {
        Some("auto-nvenc") => Some("nvenc"),
        Some("software") => None,
        _ => experimental_encoder.as_deref(),
    };
    let encoder_args = experimental_video_encoder_args(
        encoder_selection,
        request.video_preset.ffmpeg_name(),
        &video_crf,
    )?;
    if encoder_selection.is_some() {
        eprintln!("Experimental video encoder: {}", encoder_args[1]);
    }
    command.args(encoder_args);
    command.args([
        "-pix_fmt",
        "yuv420p",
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
    let final_file = tempfile::Builder::new()
        .prefix("sono-final-")
        .suffix(".mp4")
        .tempfile_in(output_directory)?;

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
        && !presentation_active
        && !compute_hashes
        && direct_nvenc_env_allowed
        && encoder_override != Some("software");
    #[cfg(windows)]
    if !use_direct_nvenc && request.backend == crate::render::RenderBackend::Wgpu {
        let reason = if !request.direct_gpu_encode {
            "direct_gpu_encode disabled"
        } else if !request.hw_video_encode {
            "hw_video_encode disabled"
        } else if presentation_active {
            "chart presentation intro/results active"
        } else if compute_hashes {
            "profiling or determinism hash validation enabled"
        } else if direct_nvenc_opt_out_env {
            "disabled via SONO_DIRECT_NVENC"
        } else if !crate::nvenc_d3d12::direct_nvenc_requested() {
            "disabled via SONO_EXPERIMENTAL_DIRECT_NVENC"
        } else if encoder_override == Some("software") {
            "software encoder explicitly selected"
        } else {
            "conditions not met"
        };
        let msg = format!("Direct NVENC skipped ({reason}); using FFmpeg pipeline.");
        control.log(&msg);
        eprintln!("{msg}");
    }
    #[cfg(not(windows))]
    let use_direct_nvenc = false;

    #[cfg(windows)]
    let direct_nvenc_result = if use_direct_nvenc {
        let session_and_enc = make_session().and_then(|streaming_session| {
            let cq = if encoder_override == Some("auto-nvenc") {
                auto_nvenc_quality(request.video_crf)
                    .unwrap_or(request.video_crf)
                    .min(51)
            } else {
                request.video_crf.min(51)
            };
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
                    "Warning: direct GPU-resident video encode unavailable ({err:#}); falling back to FFmpeg pipeline (Intel/AMD D3D12 Video Encode is unvalidated and uses FFmpeg automatically)."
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
                                    segment_index,
                                )
                                .map_err(|e| {
                                    cancelled_ref.store(true, std::sync::atomic::Ordering::Relaxed);
                                    VideoEncoderFailure(format!(
                                        "direct NVENC encode failed at frame {global_index}: {e:#}"
                                    ))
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
            if encoder_override.is_some() {
                let detail = format!("Experimental encoder command: {command:?}");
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
            let mut child = ExportChild(
                command
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::from(ffmpeg_stderr_writer))
                    .spawn()
                    .with_context(|| {
                        format!("launching FFmpeg at {}", installation.ffmpeg.display())
                    })?,
            );
            if let Some(p) = profile.as_mut() {
                p.record(
                    "FFmpeg startup",
                    ffmpeg_start.map_or(Duration::ZERO, |t| t.elapsed()),
                );
            }

            let mut frame_pipeline_stats = None;
            let stdin = child
                .stdin
                .take()
                .context("FFmpeg process did not expose its raw-video input")?;
            let stdin = ProgressWriter::new(
                stdin,
                progress.clone(),
                request.width as usize * request.height as usize * 3,
            )
            .with_control(control.clone());
            let mut shared_stdin = SharedPipeWriter::new(stdin);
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
                        let first_frame_rgb = if output_range.frame_count > 0 {
                            let first_global = output_range.index(0)?;
                            let mut preview_session = make_session()?;
                            Some(
                                preview_session
                                    .render_global_frame_into(first_global, Vec::new())?
                                    .rgb,
                            )
                        } else {
                            None
                        };
                        write_intro_presentation_frames(
                            &mut shared_stdin,
                            request.width,
                            request.height,
                            output_range.fps,
                            intro_frames,
                            request.presentation,
                            meta,
                            pres_jacket.as_ref(),
                            first_frame_rgb.as_deref(),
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
                            let _ = child.kill();
                            let _ = child.wait();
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
                            let _ = child.kill();
                            let _ = child.wait();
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
                            &mut shared_stdin,
                            request.width,
                            request.height,
                            output_range.fps,
                            results_frames,
                            request.presentation,
                            meta,
                            results,
                            pres_jacket.as_ref(),
                            &installation.ffmpeg,
                            last_frame_rgb.as_deref(),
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
            let output = loop {
                control.check()?;
                if let Some(status) = child.try_wait()? {
                    break status;
                }
                std::thread::sleep(Duration::from_millis(25));
            };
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
    let mut mux_result = run_mux(preferred_aac_encoder)?;
    if !mux_result.status.success() && preferred_aac_encoder != "aac" {
        let detail = String::from_utf8_lossy(&mux_result.stderr);
        control.log(format!(
            "Warning: {preferred_aac_encoder} audio encode failed ({detail}); retrying with standard aac."
        ));
        mux_result = run_mux("aac")?;
    }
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
        bgm_active || sfx_file.is_some(),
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
    let watch_execution_status = watch_execution_status.borrow().clone();
    control.check()?;
    final_file
        .persist(request.output)
        .map_err(|error| error.error)
        .context("publishing validated export")?;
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
    let ap_pad = format!(
        "aresample=44100,aformat=channel_layouts=stereo,adelay={results_start_samples}S:all=1,apad=whole_len={total_samples},atrim=end_sample={total_samples},asetpts=N/SR/TB"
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

#[allow(clippy::too_many_arguments)]
fn write_intro_presentation_frames(
    writer: &mut impl Write,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u64,
    config: &crate::chart_presentation::ChartPresentationConfig,
    metadata: &crate::chart_presentation::ResolvedChartMetadata,
    jacket: Option<&crate::render_ui::UiBitmap>,
    frozen_first_gameplay_frame: Option<&[u8]>,
) -> Result<()> {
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
        writer
            .write_all(&rgb)
            .with_context(|| format!("writing presentation intro frame {idx}"))?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn write_results_presentation_frames(
    writer: &mut impl Write,
    width: u32,
    height: u32,
    fps: u32,
    frame_count: u64,
    config: &crate::chart_presentation::ChartPresentationConfig,
    metadata: &crate::chart_presentation::ResolvedChartMetadata,
    results: &crate::chart_presentation::ChartResultsSummary,
    jacket: Option<&crate::render_ui::UiBitmap>,
    ffmpeg_path: &Path,
    frozen_last_gameplay_frame: Option<&[u8]>,
) -> Result<()> {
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
    let mut ap_child = ap_temp.as_ref().and_then(|file| {
        let mut cmd = Command::new(ffmpeg_path);
        crate::export_control::hide_child_window(&mut cmd);
        cmd.args(["-hide_banner", "-loglevel", "error", "-i"])
            .arg(file.path())
            .args([
                "-vf",
                &format!("scale={width}:{height}:flags=lanczos,fps={}", fps.max(1)),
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
        let ap_frame_ok = if let Some(stdout) = ap_stdout.as_mut() {
            if std::io::Read::read_exact(stdout, &mut ap_buf).is_ok() {
                true
            } else {
                ap_stdout = None;
                false
            }
        } else {
            false
        };
        if ap_frame_ok {
            crate::chart_presentation::render::render_ap_ending_frame(&mut rgb, &ap_buf, 0.50);
            let fade = crate::chart_presentation::render::ending_black_fade_opacity(local_seconds);
            if fade > 0.0 {
                let inv = 1.0 - fade.clamp(0.0, 1.0);
                for ch in &mut rgb {
                    *ch = (f64::from(*ch) * inv).round().clamp(0.0, 255.0) as u8;
                }
            }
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
        writer
            .write_all(&rgb)
            .with_context(|| format!("writing presentation results frame {idx}"))?;
    }
    drop(ap_stdout);
    if let Some(mut child) = ap_child {
        let _ = child.wait();
    }
    drop(ap_temp);
    Ok(())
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
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn experimental_encoder_is_opt_in_and_default_is_unchanged() {
        assert_eq!(
            experimental_video_encoder_args(None, "medium", "23").unwrap(),
            ["-c:v", "libx264", "-preset", "medium", "-crf", "23"]
        );
        assert_eq!(
            experimental_video_encoder_args(Some("nvenc"), "medium", "23").unwrap(),
            [
                "-c:v",
                "h264_nvenc",
                "-preset",
                "p4",
                "-rc",
                "vbr",
                "-cq",
                "23",
                "-b:v",
                "0"
            ]
        );
        assert!(experimental_video_encoder_args(Some("other"), "medium", "23").is_err());
    }

    #[test]
    fn experimental_auto_retries_only_encoder_failures() {
        let control = crate::export_control::ExportControl::default();
        let mut choices = Vec::new();
        let result = run_auto_encoder(&control, true, |hardware| {
            choices.push(hardware);
            if hardware {
                Err(VideoEncoderFailure("encoder failed".into()).into())
            } else {
                Ok(7)
            }
        })
        .unwrap();
        assert_eq!(result, 7);
        assert_eq!(choices, [true, false]);

        let mut choices = Vec::new();
        run_auto_encoder(&control, false, |hardware| {
            choices.push(hardware);
            Ok(())
        })
        .unwrap();
        assert_eq!(choices, [false]);

        let mut choices = Vec::new();
        let failure: Result<()> = run_auto_encoder(&control, true, |hardware| {
            choices.push(hardware);
            Err(anyhow::anyhow!("render failed"))
        });
        assert!(failure.is_err());
        assert_eq!(choices, [true]);

        let write_error = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
            .context("writing raw RGB frame 4 to FFmpeg");
        assert!(is_video_encoder_failure(&write_error));
        let unrelated = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
            .context("reading some other stream");
        assert!(!is_video_encoder_failure(&unrelated));

        let cancelled = crate::export_control::ExportControl::default();
        cancelled.cancel();
        let result: Result<()> = run_auto_encoder(&cancelled, true, |_| panic!("must not start"));
        assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
        let during_attempt = crate::export_control::ExportControl::default();
        let mut choices = Vec::new();
        let result: Result<()> = run_auto_encoder(&during_attempt, true, |hardware| {
            choices.push(hardware);
            during_attempt.cancel();
            Err(VideoEncoderFailure("encoder failed while cancelling".into()).into())
        });
        assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
        assert_eq!(choices, [true]);
        assert_eq!(auto_nvenc_quality(0), None);
        assert_eq!(auto_nvenc_quality(23), Some(27));
        assert_eq!(auto_nvenc_quality(50), Some(51));
        assert!(!probe_nvenc(Path::new("not-used"), 0, 1080, 60, &control).unwrap());
        assert!(!probe_nvenc(Path::new("not-used"), 1921, 1080, 60, &control).unwrap());
    }

    #[test]
    fn cancelled_overwrite_preserves_original_output_file() {
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("existing.mp4");
        let original_bytes = b"original-video-content-must-survive";
        std::fs::write(&output, original_bytes).unwrap();
        let mut staged = tempfile::Builder::new()
            .prefix("sono-final-")
            .suffix(".mp4")
            .tempfile_in(dir.path())
            .unwrap();
        std::io::Write::write_all(&mut staged, b"partial-new-render").unwrap();
        let control = crate::export_control::ExportControl::default();
        control.cancel();
        let publish: Result<()> = (|| {
            control.check()?;
            staged
                .persist(&output)
                .map_err(|e| e.error)
                .context("publishing validated export")?;
            Ok(())
        })();
        assert!(publish
            .unwrap_err()
            .is::<crate::export_control::Cancelled>());
        assert_eq!(std::fs::read(&output).unwrap(), original_bytes);
    }

    #[test]
    fn join_on_drop_reaps_background_worker_on_early_return() {
        let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = finished.clone();
        {
            let _guard = JoinOnDrop::new(Some(std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(50));
                flag.store(true, std::sync::atomic::Ordering::Release);
            })));
        }
        assert!(finished.load(std::sync::atomic::Ordering::Acquire));
    }

    #[test]
    #[ignore = "real FFmpeg export integration: run explicitly for the current Windows toolchain"]
    fn real_automatic_ap_chart_export_contains_gameplay_ui() {
        real_ap_chart_export(false);
    }

    #[test]
    #[ignore = "real FFmpeg export integration: run explicitly for the current Windows toolchain"]
    fn real_optional_score_count_chart_export() {
        real_ap_chart_export(true);
    }

    #[test]
    #[ignore = "real FFmpeg export integration: verifies Intro -> Chart -> AP Results MP4"]
    fn real_chart_presentation_intro_and_ap_results_export() {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine = repository.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources =
            repository.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        let level = repository.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        if !engine.is_file() || !resources.is_file() || !level.is_file() {
            eprintln!("skipping real_chart_presentation_intro_and_ap_results_export: local TestingSuite fixtures unavailable");
            return;
        }
        let tools = crate::export_mv::tests::tools()
            .expect("checked-in FFmpeg 8.1 pair for real export validation");
        let output_directory = repository.join("target/acceptance-output");
        std::fs::create_dir_all(&output_directory).unwrap();
        let output_path = output_directory.join("chart-presentation-e2e.mp4");
        let mut config = RenderConfig::default();
        config.engine = engine;
        config.resources = resources;
        config.level = level;
        config.output = Some(output_path.clone());
        config.start_time = 0.0;
        config.duration = 2.0;
        config.fps = 30;
        config.width = 640;
        config.height = 360;
        config.backend = crate::render::RenderBackend::Cpu;
        config.presentation.enabled = true;
        config.presentation.intro_enabled = true;
        config.presentation.results_enabled = true;
        config.presentation.only_on_full_chart = false;
        config.presentation.intro.duration_seconds = 1.5;
        config.presentation.intro.transition_seconds = 0.3;
        config.presentation.results.duration_seconds = 1.5;
        config.presentation.results.transition_seconds = 0.3;
        config.presentation.metadata_overrides.title = Some("Baumkuchen x Retry Now".into());
        config.presentation.metadata_overrides.artists = Some("Various Artists".into());
        config.presentation.metadata_overrides.difficulty = Some("MASTER".into());
        config.presentation.metadata_overrides.level = Some("31".into());
        let report = export_using_tools(
            ExportRequest {
                engine: &config.engine,
                resources: &config.resources,
                level: &config.level,
                music: &config.resources,
                mv: None,
                mv_background: 0.0,
                apply_engine_background_rotation: false,
                resource_overrides: &config.resource_overrides,
                output: &output_path,
                start_time: config.start_time,
                duration: config.duration,
                whole_chart: false,
                fps: config.fps,
                width: config.width,
                height: config.height,
                video_crf: config.video_crf,
                video_preset: config.video_preset,
                trace_entity_id: None,
                level_option_overrides: &[],
                skin_name: None,
                particles_enabled: false,
                sfx_enabled: false,
                sfx_volume: 0.0,
                bgm_enabled: false,
                bgm_volume: 0.0,
                playback_speed: 1.0,
                audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                direct_gpu_encode: false,
                hw_mv_decode: false,
                hw_video_encode: false,
                ffmpeg_filter_threads: false,
                ui: &config.ui,
                presentation: &config.presentation,
                backend: crate::render::RenderBackend::Cpu,
                execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                watch_compatibility_policy: config.watch_compatibility_policy,
                watch_random_seed: config.watch_random_seed,
                parallel_watch_updates: false,
                watch_workers: None,
                compile_sono_gcc_on_demand: false,
                profile: false,
                profile_frames: false,
                validate_determinism: false,
                concurrent_sfx_prepass: false,
                frame_pipeline: false,
            },
            Box::new(|_| {}),
            move || Ok(tools),
        )
        .unwrap();
        assert!(
            output_path.is_file(),
            "expected MP4 output at {}",
            output_path.display()
        );
        let video = report.probe["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["codec_type"] == "video")
            .expect("video stream");
        let nb_frames: u64 = video["nb_frames"].as_str().unwrap().parse().unwrap();
        assert_eq!(
            nb_frames, 150,
            "expected 45 intro + 60 chart + 45 results = 150 frames"
        );
        let duration: f64 = video["duration"].as_str().unwrap().parse().unwrap();
        assert!(
            (duration - 5.0).abs() < 0.1,
            "unexpected duration {duration}"
        );
    }

    #[test]
    fn audio_padding_preserves_legacy_filter_and_pads_both_stems_equally() {
        let legacy = audio_map_args_with_volume_and_padding(true, true, 1.0, 0, 0);
        let orig = audio_map_args_with_volume(true, true, 1.0);
        assert_eq!(legacy, orig);
        let padded = audio_map_args_with_volume_and_padding(true, true, 0.8, 66150, 220500);
        let joined = padded.join(" ");
        assert!(joined.contains("[1:a]volume=0.800000,adelay=66150S:all=1,apad=whole_len=220500,atrim=end_sample=220500"));
        assert!(joined
            .contains("[2:a]adelay=66150S:all=1,apad=whole_len=220500,atrim=end_sample=220500"));
    }

    fn real_ap_chart_export(animate_score_count: bool) {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine = repository.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources =
            repository.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        let level = repository.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        if !engine.is_file() || !resources.is_file() || !level.is_file() {
            eprintln!("skipping real_ap_chart_export: local TestingSuite fixtures unavailable");
            return;
        }
        let tools = crate::export_mv::tests::tools()
            .expect("checked-in FFmpeg 8.1 pair for real export validation");
        let output_directory = repository.join("target/acceptance-output");
        std::fs::create_dir_all(&output_directory).unwrap();
        let mut config = RenderConfig::default();
        config.engine = engine;
        config.resources = resources;
        config.level = level;
        config.output = Some(output_directory.join(format!(
            "sono-overlay-scoring-{}.mp4",
            crate::performance::unix_time_ms()
        )));
        config.start_time = 0.0;
        config.duration = 4.0;
        config.fps = 60;
        config.width = 1920;
        config.height = 1080;
        config.level_options = vec![
            crate::render::LevelOptionValue {
                index: 1,
                value: 10.8,
            },
            crate::render::LevelOptionValue {
                index: 22,
                value: 1.0,
            },
        ];
        config.layers.particles = false;
        config.layers.sfx = false;
        config.layers.bgm = false;
        config.backend = crate::render::RenderBackend::Cpu;
        let (imported_ui, import_report) = crate::render_ui::RendererUiConfig::import_asset_pack(
            repository.join("assets/presentation-pack.json"),
            None,
        )
        .unwrap();
        assert_eq!(
            imported_ui.profile_name,
            "Sono-Renderer supplied presentation reference — Sono-Overlay reference HUD"
        );
        assert_eq!(
            imported_ui.assets[&imported_ui.fonts["combo"].glyph_assets["8"]],
            PathBuf::from("pack://combo.p8")
        );
        assert_eq!(
            imported_ui.assets[&imported_ui.fonts["combo-burst"].glyph_assets["8"]],
            PathBuf::from("pack://combo.b8")
        );
        assert_eq!(
            imported_ui.fonts["combo.glyph-family.n"].glyph_assets["8"],
            "combo.n8"
        );
        assert!(import_report
            .unconfigured_element_families
            .iter()
            .all(|family| family != "combo.glyph-family.n"));
        config.ui = if animate_score_count {
            crate::render_ui::RendererUiConfig::reference_default()
        } else {
            imported_ui
        };
        config.ui.animate_score_count = animate_score_count;
        config.ui.enabled = true;
        // Exercise the user-facing default: no scoring block and no manual
        // event file. The shared render session must prepare All Perfect data.
        config.ui.scoring = None;
        assert_eq!(
            config.ui.resolved_scoring_source(),
            crate::render_ui::UiScoringSource::SonoOverlay
        );
        let level = crate::formats::load_level(&config.level).unwrap();
        let forecast = crate::sono_overlay_scoring::simulate(
            &level,
            &crate::sono_overlay_scoring::ForecastConfig::default(),
        )
        .unwrap();
        let first_note = forecast
            .events
            .iter()
            .find(|event| !event.skill_activation)
            .unwrap();
        // The forecast intentionally uses a strict event-time boundary; the
        // event is visible on the first output sample after its timestamp.
        let first_note_state = forecast.state_at(first_note.time + 1.0 / 60.0).unwrap();
        assert!(first_note_state.score > 0.0);
        assert!(first_note_state.combo > 0);
        assert_eq!(first_note_state.judgment.as_deref(), Some("PERFECT"));
        let combo_46_event = forecast
            .frames
            .iter()
            .find(|frame| frame.combo == 46 && frame.source_entity.is_some())
            .expect("real Baumkuchen chart has an All Perfect combo-46 event");
        let combo_46_time = combo_46_event.time;
        // Export three consecutive late-pop frames where the Lua source
        // enables both Glow and Light. The full age sequence is captured by
        // the compositor test; this integration checks its real MP4 path.
        config.start_time = combo_46_time + 9.0 / 60.0;
        config.duration = if animate_score_count { 15.0 } else { 3.0 } / 60.0;
        if animate_score_count {
            let mut prepared = config.ui.clone();
            prepared.prepare_scoring_for_level(&level);
            let state = prepared
                .gameplay_state_at_with_frame_rate(config.start_time, 60.0)
                .unwrap()
                .unwrap();
            assert!(state.variables["display_score_count"] < state.score);
            println!(
                "Opt-in main score: displayed={}, authoritative={}",
                state.variables["display_score_count"], state.score
            );
            prepared.prepare_external_data().unwrap();
            let mut samples = Vec::new();
            for frame in [0, 7, 14] {
                let time = config.start_time + f64::from(frame) / 60.0;
                let mut gameplay = prepared
                    .gameplay_state_at_with_frame_rate(time, 60.0)
                    .unwrap()
                    .unwrap();
                samples.push(serde_json::json!({
                    "frame": frame, "time": time, "score": gameplay.score,
                    "displayed": gameplay.variables["display_score_count"]
                }));
                let frame_state = crate::render_ui::UiFrameState {
                    time,
                    frame_rate: 60.0,
                    gameplay: Some(gameplay.clone()),
                    ..Default::default()
                };
                let mut animated = vec![0; 1920 * 1080 * 3];
                crate::render_ui::render_gameplay_ui(
                    &mut animated,
                    1920,
                    1080,
                    &prepared,
                    &frame_state,
                )
                .unwrap();
                image::RgbImage::from_raw(1920, 1080, animated.clone())
                    .unwrap()
                    .save(output_directory.join(format!("score-count-preview-{frame}.png")))
                    .unwrap();
                let mut immediate = vec![0; animated.len()];
                let mut instant_config = prepared.clone();
                instant_config.animate_score_count = false;
                gameplay.variables.remove("display_score_count");
                let instant_state = crate::render_ui::UiFrameState {
                    gameplay: Some(gameplay),
                    ..frame_state
                };
                crate::render_ui::render_gameplay_ui(
                    &mut immediate,
                    1920,
                    1080,
                    &instant_config,
                    &instant_state,
                )
                .unwrap();
                assert_ne!(animated, immediate);
                image::RgbImage::from_raw(1920, 1080, immediate)
                    .unwrap()
                    .save(output_directory.join(format!("score-count-immediate-{frame}.png")))
                    .unwrap();
            }
            std::fs::write(
                output_directory.join("score-count-samples.json"),
                serde_json::to_vec_pretty(&samples).unwrap(),
            )
            .unwrap();
        }

        let report = export_config_with_tools_controlled(
            &config,
            Box::new(|_| {}),
            || Ok(tools.clone()),
            crate::export_control::ExportControl::default(),
        )
        .unwrap();
        assert_eq!(
            report.submitted_frames,
            if animate_score_count { 15 } else { 3 }
        );
        assert!(config.output.as_ref().unwrap().metadata().unwrap().len() > 0);
        assert_eq!(report.probe["streams"][0]["codec_name"], "h264");
        assert_eq!(report.probe["streams"][0]["width"], 1920);
        assert_eq!(report.probe["streams"][0]["height"], 1080);
        assert!(report
            .watch_execution_status
            .contains("Sono VM / interpreter selected"));
        println!(
            "Generated real gameplay-HUD MP4 around combo 46 at chart time {combo_46_time:.6}: {}",
            config.output.as_ref().unwrap().display(),
        );
    }

    struct SlowSink(Duration);

    impl Write for SlowSink {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            std::thread::sleep(self.0);
            Ok(buffer.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct BrokenSink;

    impl Write for BrokenSink {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "simulated FFmpeg stdin closure",
            ))
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct PanickingSink;

    impl Write for PanickingSink {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
            panic!("simulated output worker panic")
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    struct DiscardSink;

    impl Write for DiscardSink {
        fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
            Ok(buffer.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    // End-to-end seam uses the same exporter and installed tools without
    // asking unit-test executables to provision FFmpeg in target/debug/deps.
    #[test]
    fn single_watch_export_audio_pipeline_offsets_and_failure_cleanup() {
        let Some(tools) = crate::export_mv::tests::tools() else {
            return;
        };
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping single_watch_export_audio_pipeline_offsets_and_failure_cleanup: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let skin = defaults.get("skins").unwrap();
        let effect = defaults.get("effects").unwrap();
        let assets = crate::formats::load_effect_assets_optional(&resources, effect)
            .unwrap()
            .unwrap();
        let binding = crate::offline::effect_clip_bindings(&package.watch)
            .unwrap()
            .into_iter()
            .find(|(_, name)| {
                assets
                    .clips
                    .get(name)
                    .and_then(Option::as_ref)
                    .is_some_and(|v| !v.is_empty())
            })
            .unwrap();
        let fixture = crate::export_mv::tests::fixture(&tools, false);
        let engine = fixture.path().join("engine.zip");
        let level_path = fixture.path().join("level.json");
        let music = fixture.path().join("bgm.wav");
        let mv = fixture.path().join("timestamped.mkv");
        fs::write(
            &music,
            crate::audio::wav_header(44100, 1, &[10000_i16.to_le_bytes(); 44100].concat()),
        )
        .unwrap();
        let mut ui = crate::render_ui::RendererUiConfig::default();
        ui.intentionally_empty = true;
        // All calls are valid signatures. Immediate Play runs in initialize,
        // per-frame Play exercises post-preprocess events, and scheduled events
        // straddle nonzero export starts and the output end.
        for (backend, pipeline, start, offset, sfx, whole, validate) in [
            (
                crate::render::RenderBackend::Cpu,
                false,
                0.0,
                0.1,
                true,
                false,
                false,
            ),
            (
                crate::render::RenderBackend::Cpu,
                true,
                0.3,
                -0.15,
                true,
                false,
                false,
            ),
            (
                crate::render::RenderBackend::Wgpu,
                true,
                0.0,
                -0.1,
                true,
                false,
                false,
            ),
            (
                crate::render::RenderBackend::Wgpu,
                false,
                0.3,
                0.1,
                false,
                false,
                false,
            ),
            (
                crate::render::RenderBackend::Cpu,
                true,
                0.0,
                0.0,
                true,
                true,
                false,
            ),
            (
                crate::render::RenderBackend::Wgpu,
                true,
                0.0,
                0.0,
                true,
                true,
                false,
            ),
            (
                crate::render::RenderBackend::Cpu,
                false,
                0.0,
                0.0,
                true,
                false,
                true,
            ),
        ] {
            let mut presentation_reference = None;
            for percent in [100.0, 40.0, 0.0] {
                let watch: crate::watch::WatchData = serde_json::from_value(serde_json::json!({
                "archetypes":[{"name":"Note","hasInput":true,"spawnTime":{"index":0},"despawnTime":{"index":1},"preprocess":{"index":7},
                    "initialize": if whole { serde_json::Value::Null } else { serde_json::json!({"index":8}) },
                    "updateSequential": if whole { serde_json::Value::Null } else { serde_json::json!({"index":8}) }}],
                "skin":{"sprites":[]}, "effect":{"clips":[{"id":binding.0,"name":binding.1}]},
                "nodes":[{"value":0},{"value":0.8},{"value":binding.0},{"value":0.15},{"value":1.45},
                    {"func":"PlayScheduled","args":[2,3,0]}, {"func":"PlayScheduled","args":[2,4,0]},
                    {"func":"Execute","args":[5,6]}, {"func":"Play","args":[2,0]}]
            })).unwrap();
                let mut archive = zip::ZipWriter::new(fs::File::create(&engine).unwrap());
                for (name, value) in [
                    (
                        "engine.json",
                        serde_json::json!({"skin_name":skin,"effect_name":effect}),
                    ),
                    ("EngineConfiguration", serde_json::json!({"options":[]})),
                    ("EngineWatchData", serde_json::to_value(&watch).unwrap()),
                ] {
                    archive
                        .start_file(name, zip::write::SimpleFileOptions::default())
                        .unwrap();
                    archive
                        .write_all(&serde_json::to_vec(&value).unwrap())
                        .unwrap();
                }
                archive.finish().unwrap();
                let level: crate::formats::LevelData = serde_json::from_value(
                serde_json::json!({"bgmOffset":offset,"entities":[{"archetype":"Note","data":[]}]}),
            )
            .unwrap();
                fs::write(&level_path, serde_json::to_vec(&level).unwrap()).unwrap();
                let output = fixture.path().join("export.mp4");
                let phases = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
                let captured = phases.clone();
                let report = export_using_tools(
                    ExportRequest {
                        engine: &engine,
                        resources: &resources,
                        level: &level_path,
                        music: &music,
                        mv: Some(&mv),
                        mv_background: percent,
                        apply_engine_background_rotation: false,
                        resource_overrides: &crate::render::ResourceOverrides::default(),
                        output: &output,
                        start_time: start,
                        duration: 0.75,
                        whole_chart: whole,
                        fps: 12,
                        width: 64,
                        height: 36,
                        video_crf: 18,
                        video_preset: crate::render::VideoPreset::Medium,
                        trace_entity_id: None,
                        level_option_overrides: &[],
                        skin_name: None,
                        particles_enabled: false,
                        sfx_enabled: sfx,
                        sfx_volume: 1.0,
                        bgm_enabled: true,
                        bgm_volume: 1.0,
                        playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                        audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                        direct_gpu_encode: false,
                        hw_mv_decode: true,
                        hw_video_encode: false,
                        ffmpeg_filter_threads: true,
                        ui: &ui,
                        presentation: &crate::chart_presentation::ChartPresentationConfig::default(
                        ),
                        backend,
                        execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                        watch_compatibility_policy:
                            crate::runtime::WatchCompatibilityPolicy::Permissive,
                        watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                        parallel_watch_updates: true,
                        watch_workers: None,
                        compile_sono_gcc_on_demand: true,
                        profile: true,
                        profile_frames: false,
                        validate_determinism: validate,
                        concurrent_sfx_prepass: true,
                        frame_pipeline: pipeline,
                    },
                    Box::new(move |event| captured.lock().unwrap().push(event.phase)),
                    || Ok(tools.clone()),
                )
                .unwrap();
                assert_eq!(report.performance.workload.execution_mode, "interpreter");
                assert_eq!(report.performance.frames, report.submitted_frames);
                assert_eq!(report.performance.pipeline_overlap.is_some(), pipeline);
                assert!(report.performance.profiling_detail_enabled);
                assert_eq!(
                    report.diagnostics.performance_record_id.as_deref(),
                    Some(report.performance.id.as_str())
                );
                let validation = &report.diagnostics.media.as_ref().unwrap().output_validation;
                assert!(validation.ffprobe_succeeded);
                assert_eq!(validation.submitted_frames, report.submitted_frames);
                assert_eq!(validation.width, Some(64));
                assert_eq!(validation.height, Some(36));
                for phase in [
                    "Preparing",
                    "Rendering",
                    "AudioMixing",
                    "AudioEncoding",
                    "Finalizing",
                ] {
                    assert!(report.performance.stage_timings.iter().any(|stage| {
                        stage.name == phase
                            && stage.semantics
                                == crate::performance::StageSemantics::ExclusiveWallSpan
                    }));
                }
                let invariants = (
                    report.submitted_frames,
                    report.timeline.watch_start.to_bits(),
                    report.timeline.duration.to_bits(),
                    report.sfx_event_sha1.clone(),
                    report
                        .frame_diagnostics
                        .iter()
                        .map(|f| {
                            (
                                f.global_frame_index,
                                f.runtime_update.map(f64::to_bits),
                                f.mv_media_pts.map(f64::to_bits),
                            )
                        })
                        .collect::<Vec<_>>(),
                );
                if let Some((old, hash)) = &presentation_reference {
                    assert_eq!(&invariants, old);
                    assert_ne!(&report.second_pass_hash, hash);
                } else {
                    presentation_reference = Some((invariants, report.second_pass_hash.clone()));
                }
                assert_eq!(report.watch_traversals, if validate { 2 } else { 1 });
                assert_eq!(report.event_pass_runtime_frames, 0);
                assert_eq!(report.rgb_spool_bytes, 0);
                assert!(!report.concurrent_sfx_prepass_used);
                assert_eq!(
                    report.stream_runtime_frames,
                    (report.timeline_end * 12.0).round() as u64
                );
                assert_eq!(
                    report.bgm_pcm_sample_frames,
                    Some(report.timeline.audio_sample_frames)
                );
                assert_eq!(report.probe["streams"][1]["start_time"], "0.000000");
                if validate {
                    assert_eq!(report.deterministic_frame_hashes_match, Some(true));
                }
                let range = FrameRange::new(start, report.timeline.duration, 12).unwrap();
                let reference = EventSession::new_configured(
                    &watch,
                    &[],
                    &serde_json::json!({"options":[]}),
                    &level,
                    &resources,
                    skin,
                    None,
                    Some(effect),
                    None,
                    64,
                    36,
                    12,
                    &[],
                    false,
                    false,
                    false,
                )
                .unwrap();
                let events =
                    collect_event_only_requests(reference, range, false, &AtomicU8::new(0))
                        .unwrap();
                assert_eq!(
                    report.sfx_event_sha1,
                    hash_audio_requests(&if sfx {
                        events.requests
                    } else {
                        empty_audio_requests()
                    })
                    .unwrap()
                );
                if sfx && !whole {
                    assert!(report.sfx_event_counts.audio_events > 0);
                }
                let phases = phases.lock().unwrap();
                assert!(phases.contains(&crate::export_progress::ExportPhase::AudioMixing));
                assert!(phases.contains(&crate::export_progress::ExportPhase::AudioEncoding));
                assert_eq!(
                    phases.last(),
                    Some(&crate::export_progress::ExportPhase::Complete)
                );
                assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .starts_with("sono-")));
            }
        }

        // The same real renderer is also exercised through the persistent job
        // manager: a failed job must leave its sibling queued job runnable,
        // and the successful result is atomically published at the requested
        // output path without exposing the staging filename.
        let queue_store = fixture.path().join("render-jobs.json");
        let broken_engine = fixture.path().join("removed-engine.zip");
        fs::copy(&engine, &broken_engine).unwrap();
        let make_job_config = |engine_path: std::path::PathBuf, output: std::path::PathBuf| {
            let mut config = crate::render::RenderConfig::default();
            config.engine = engine_path;
            config.resources = resources.clone();
            config.level = level_path.clone();
            config.output = Some(output);
            config.duration = 2.0;
            config.fps = 12;
            config.width = 64;
            config.height = 36;
            config.ui = crate::render_ui::RendererUiConfig::default();
            config.ui.intentionally_empty = true;
            config.backend = crate::render::RenderBackend::Cpu;
            config.job_manager.max_concurrent_jobs = 2;
            config.layers.particles = false;
            config.layers.sfx = false;
            config.layers.bgm = false;
            config.notifications.enabled = false;
            config.profile = true;
            config
        };
        let manager = crate::job_manager::RenderJobManager::open_at(
            &queue_store,
            crate::job_manager::JobManagerConfig {
                max_concurrent_jobs: 2,
                ..crate::job_manager::JobManagerConfig::default()
            },
        )
        .unwrap();
        let profile_manager = crate::config_profiles::ConfigProfileManager::open_at(
            fixture.path().join("config-profiles.json"),
        )
        .unwrap();
        let failed_id = manager
            .enqueue(
                make_job_config(
                    broken_engine.clone(),
                    fixture.path().join("should-not-exist.mp4"),
                ),
                None,
            )
            .unwrap();
        fs::remove_file(&broken_engine).unwrap();
        let queued_output = fixture.path().join("job-manager-render.mp4");
        let vm_profile_config = make_job_config(engine.clone(), queued_output.clone());
        let vm_profile = profile_manager
            .create("Queue VM fixture", vm_profile_config.clone())
            .unwrap();
        let completed_id = manager
            .enqueue_from_profile(
                vm_profile_config.clone(),
                None,
                vm_profile.id.clone(),
                vm_profile.name.clone(),
            )
            .unwrap();
        let mut updated_vm_profile = vm_profile_config.clone();
        updated_vm_profile.duration = 4.0;
        profile_manager
            .update(&vm_profile.id, updated_vm_profile)
            .unwrap();
        let gcc_output = fixture.path().join("job-manager-gcc-render.mp4");
        let mut gcc_config = make_job_config(engine.clone(), gcc_output.clone());
        gcc_config.execution_mode = crate::sono_gcc::WatchExecutionMode::SonoGcc;
        let gcc_profile = profile_manager
            .create("Queue GCC fixture", gcc_config.clone())
            .unwrap();
        let gcc_id = manager
            .enqueue_from_profile(
                gcc_config,
                None,
                gcc_profile.id.clone(),
                gcc_profile.name.clone(),
            )
            .unwrap();
        profile_manager.delete(&gcc_profile.id).unwrap();
        manager.start().unwrap();
        manager.wait_until_idle().unwrap();
        let failed = manager.inspect(&failed_id).unwrap();
        let completed = manager.inspect(&completed_id).unwrap();
        let gcc = manager.inspect(&gcc_id).unwrap();
        assert_eq!(failed.state, crate::job_manager::JobState::Failed);
        assert!(failed.diagnostic.is_some());
        assert_eq!(
            completed.state,
            crate::job_manager::JobState::Completed,
            "VM profile job failed: {:?}",
            completed.diagnostic
        );
        assert_eq!(
            gcc.state,
            crate::job_manager::JobState::Completed,
            "Sono-GCC profile job failed: {:?}",
            gcc.diagnostic
        );
        assert_eq!(
            completed.profile_id.as_deref(),
            Some(vm_profile.id.as_str())
        );
        assert_eq!(completed.profile_name.as_deref(), Some("Queue VM fixture"));
        assert_eq!(completed.config.duration, vm_profile_config.duration);
        assert_eq!(gcc.profile_id.as_deref(), Some(gcc_profile.id.as_str()));
        assert_eq!(gcc.profile_name.as_deref(), Some("Queue GCC fixture"));
        assert!(profile_manager.get(&gcc_profile.id).is_err());
        assert!(queued_output.is_file());
        assert!(gcc_output.is_file());
        let (Some(vm_started), Some(vm_finished), Some(gcc_started), Some(gcc_finished)) = (
            completed.started_unix_time_ms,
            completed.finished_unix_time_ms,
            gcc.started_unix_time_ms,
            gcc.finished_unix_time_ms,
        ) else {
            panic!("completed integration jobs must retain their execution intervals");
        };
        assert!(
            vm_started < gcc_finished && gcc_started < vm_finished,
            "two-worker renderer jobs did not overlap: VM {vm_started}..{vm_finished}, GCC {gcc_started}..{gcc_finished}"
        );
        let vm_outcome = completed.outcome.as_ref().unwrap();
        let gcc_outcome = gcc.outcome.as_ref().unwrap();
        let performance_store = crate::performance::PerformanceStore::open_default().unwrap();
        let vm_performance = performance_store
            .get(vm_outcome.performance_record_id.as_deref().unwrap())
            .unwrap();
        let gcc_performance = performance_store
            .get(gcc_outcome.performance_record_id.as_deref().unwrap())
            .unwrap();
        assert_eq!(
            gcc_performance.gcc_codegen_version.as_deref(),
            Some(crate::sono_gcc::compiler_identity().0)
        );
        assert_eq!(
            gcc_performance.gcc_runtime_abi.as_deref(),
            Some(crate::sono_gcc::compiler_identity().1)
        );
        let history_store = manager.history_store().unwrap();
        let failed_history = history_store
            .get(&crate::render_history::history_id(&failed_id, 1))
            .unwrap();
        let vm_history = history_store
            .get(&crate::render_history::history_id(&completed_id, 1))
            .unwrap();
        let gcc_history = history_store
            .get(&crate::render_history::history_id(&gcc_id, 1))
            .unwrap();
        assert_eq!(
            failed_history.status,
            crate::render_history::HistoryStatus::Failed
        );
        assert!(failed_history.error.is_some());
        assert!(failed_history.diagnostic_record_id.is_some());
        assert_eq!(
            vm_history.status,
            crate::render_history::HistoryStatus::Completed
        );
        assert_eq!(
            vm_history.profile_id.as_deref(),
            Some(vm_profile.id.as_str())
        );
        assert_eq!(
            vm_history.config_snapshot.duration,
            vm_profile_config.duration
        );
        assert_eq!(
            vm_history.performance_record_id.as_deref(),
            Some(vm_performance.id.as_str())
        );
        assert!(vm_history.diagnostic_record_id.is_some());
        assert_eq!(
            gcc_history.status,
            crate::render_history::HistoryStatus::Completed
        );
        assert_eq!(
            gcc_history.profile_id.as_deref(),
            Some(gcc_profile.id.as_str())
        );
        assert_eq!(
            gcc_history.performance_record_id.as_deref(),
            Some(gcc_performance.id.as_str())
        );
        assert_eq!(gcc_history.cache_state, gcc_performance.gcc_cache_state);
        assert!(vm_performance.queue_wait_time_ms.is_some());
        assert!(gcc_performance.queue_wait_time_ms.is_some());
        assert!(vm_performance.total_user_latency_ms.unwrap() >= vm_performance.execution_time_ms);
        assert!(
            gcc_performance.total_user_latency_ms.unwrap() >= gcc_performance.execution_time_ms
        );
        assert!(gcc_performance.gcc_cache_state.is_some());
        let backend_comparison =
            crate::performance::compare_records(&vm_performance, &gcc_performance);
        if gcc_performance.gcc_cache_state.as_deref() == Some("fallback") {
            assert!(!backend_comparison.comparable);
            assert!(backend_comparison
                .differences
                .iter()
                .any(|difference| difference == "effective Watch execution backend"));
        } else {
            assert!(backend_comparison.comparable);
        }
        assert_eq!(vm_outcome.rgb_sequence_sha1, gcc_outcome.rgb_sequence_sha1);
        assert_eq!(vm_outcome.sfx_event_sha1, gcc_outcome.sfx_event_sha1);
        assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains("partial.mp4")));

        // A manifest exported from the real VM history record must preserve
        // resolved inputs after the source profile changes, then submit a new
        // ordinary queue job and link its own history result to the manifest.
        let manifest_path = fixture.path().join("vm-render.sonomanifest.json");
        let manifest_generation_started = Instant::now();
        let manifest = crate::render_manifest::RenderManifest::from_history_with_performance(
            &vm_history,
            Some(&vm_performance),
        )
        .unwrap();
        let manifest_generation_elapsed = manifest_generation_started.elapsed();
        let manifest_input_bytes = manifest
            .inputs
            .iter()
            .filter(|input| input.active)
            .filter_map(|input| input.size_bytes)
            .sum::<u64>();
        manifest.save_atomic(&manifest_path).unwrap();
        let manifest = crate::render_manifest::RenderManifest::load(&manifest_path).unwrap();
        let manifest_verification_started = Instant::now();
        let verification = manifest.verify(&Default::default()).unwrap();
        let manifest_verification_elapsed = manifest_verification_started.elapsed();
        eprintln!(
            "RENDER_MANIFEST_IO active_inputs={} input_mib={:.2} generate_ms={:.3} verify_ms={:.3}",
            manifest.inputs.iter().filter(|input| input.active).count(),
            manifest_input_bytes as f64 / (1024.0 * 1024.0),
            manifest_generation_elapsed.as_secs_f64() * 1000.0,
            manifest_verification_elapsed.as_secs_f64() * 1000.0,
        );
        assert!(verification.can_reproduce_exact_backend);
        assert!(verification
            .items
            .iter()
            .filter(|item| item.category
                == crate::render_manifest::DifferenceCategory::InputContent
                && item.affects_semantics)
            .all(|item| item.status == crate::render_manifest::VerificationStatus::Match));
        let reproduced_output = fixture.path().join("manifest-reproduction.mp4");
        let reproduced_config = manifest
            .build_reproduction_config(&Default::default(), &reproduced_output)
            .unwrap();
        assert_eq!(reproduced_config.duration, vm_profile_config.duration);
        let reproduction_job_id = manager
            .enqueue_with_metadata(
                reproduced_config,
                None,
                manifest
                    .provenance
                    .profile_id
                    .clone()
                    .zip(manifest.provenance.profile_name.clone()),
                crate::job_manager::RenderJobMetadata {
                    original_job_id: manifest.provenance.job_id.clone(),
                    rerendered_from_history_id: manifest.provenance.history_id.clone(),
                    reproduced_from_manifest_sha256: Some(manifest.manifest_sha256.clone()),
                    ..Default::default()
                },
            )
            .unwrap();
        manager.wait_until_idle().unwrap();
        let reproduced = manager.inspect(&reproduction_job_id).unwrap();
        assert_eq!(reproduced.state, crate::job_manager::JobState::Completed);
        assert!(reproduced_output.is_file());
        assert_eq!(
            reproduced.reproduced_from_manifest_sha256.as_deref(),
            Some(manifest.manifest_sha256.as_str())
        );
        let reproduced_history = history_store
            .get(&crate::render_history::history_id(&reproduction_job_id, 1))
            .unwrap();
        assert_eq!(
            reproduced_history
                .reproduced_from_manifest_sha256
                .as_deref(),
            Some(manifest.manifest_sha256.as_str())
        );
        assert_eq!(
            reproduced_history.rgb_sequence_sha1,
            vm_history.rgb_sequence_sha1
        );
        assert_eq!(reproduced_history.sfx_event_sha1, vm_history.sfx_event_sha1);

        // Restore the missing input and retry the exact saved configuration.
        // This exercises a real failed attempt followed by a successful retry.
        fs::copy(&engine, &broken_engine).unwrap();
        manager.retry(&failed_id).unwrap();
        manager.wait_until_idle().unwrap();
        let retried = manager.inspect(&failed_id).unwrap();
        assert_eq!(retried.state, crate::job_manager::JobState::Completed);
        assert_eq!(retried.attempt, 2);
        assert_eq!(retried.previous_attempt_diagnostics.len(), 1);
        assert!(fixture.path().join("should-not-exist.mp4").is_file());
        let retry_history = history_store
            .get(&crate::render_history::history_id(&failed_id, 2))
            .unwrap();
        assert_eq!(
            retry_history.status,
            crate::render_history::HistoryStatus::Completed
        );
        assert_eq!(
            retry_history.retried_from_history_id.as_deref(),
            Some(crate::render_history::history_id(&failed_id, 1).as_str())
        );

        // Exercise the actual benchmark runner and its opt-in detailed-profile
        // overhead estimate on this short real-render fixture. The assertion
        // checks record shape only; wall-time thresholds would be machine-noise
        // sensitive and do not belong in a correctness integration test.
        let mut telemetry_config = make_job_config(
            engine.clone(),
            fixture.path().join("telemetry-benchmark.mp4"),
        );
        telemetry_config.duration = 0.25;
        telemetry_config.frame_pipeline = false;
        let telemetry_benchmark =
            crate::performance::run_benchmark(telemetry_config, 0, 1, false, true).unwrap();
        let overhead = telemetry_benchmark.telemetry_overhead.as_ref().unwrap();
        assert_eq!(overhead.detailed_samples.len(), 1);
        assert_eq!(telemetry_benchmark.backends[0].samples.len(), 1);
        eprintln!(
            "PERF_LAB_OVERHEAD lightweight={:.3}ms detailed={:.3}ms delta={:+.3}ms ({})",
            overhead.lightweight_median_ms,
            overhead.detailed_median_ms,
            overhead.overhead_ms,
            overhead.classification
        );

        // Cancel a live long render through the job manager. The final path
        // must remain absent and the partial staging file must be cleaned up.
        let cancelled_output = fixture.path().join("job-manager-cancelled.mp4");
        let mut cancellable_config = make_job_config(engine.clone(), cancelled_output.clone());
        cancellable_config.duration = 30.0;
        let cancelled_id = manager.enqueue(cancellable_config, None).unwrap();
        let activation_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let state = manager.inspect(&cancelled_id).unwrap().state;
            if state.is_active() {
                break;
            }
            assert_eq!(state, crate::job_manager::JobState::Queued);
            assert!(
                std::time::Instant::now() < activation_deadline,
                "cancel fixture never became active"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        manager.cancel(&cancelled_id).unwrap();
        manager.wait_until_idle().unwrap();
        let cancelled = manager.inspect(&cancelled_id).unwrap();
        assert_eq!(cancelled.state, crate::job_manager::JobState::Cancelled);
        assert!(!cancelled_output.exists());
        assert!(!fixture
            .path()
            .join(format!(
                ".job-manager-cancelled.{}.partial.mp4",
                cancelled.id
            ))
            .exists());
        drop(manager);

        // Keep the short, non-divisor frame-rate case covered end to end. The
        // default MP4 track timescale rounded this 27-frame 239 FPS clip to
        // 240 FPS and correctly failed the strict FFprobe validation.
        let short_239_output = fixture.path().join("short-239-fps.mp4");
        let short_239_report = export_using_tools(
            ExportRequest {
                engine: &engine,
                resources: &resources,
                level: &level_path,
                music: &music,
                mv: None,
                mv_background: 100.0,
                apply_engine_background_rotation: false,
                resource_overrides: &crate::render::ResourceOverrides::default(),
                output: &short_239_output,
                start_time: 0.0,
                duration: 0.11,
                whole_chart: false,
                fps: 239,
                width: 16,
                height: 24,
                // Exercise non-default shared encoder settings through the
                // actual FFmpeg invocation on this small output.
                video_crf: 22,
                video_preset: crate::render::VideoPreset::Fast,
                trace_entity_id: None,
                level_option_overrides: &[],
                skin_name: None,
                particles_enabled: false,
                sfx_enabled: false,
                sfx_volume: 1.0,
                bgm_enabled: false,
                bgm_volume: 1.0,
                playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                direct_gpu_encode: false,
                hw_mv_decode: true,
                hw_video_encode: false,
                ffmpeg_filter_threads: true,
                ui: &ui,
                presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
                backend: crate::render::RenderBackend::Cpu,
                execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::Permissive,
                watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                parallel_watch_updates: true,
                watch_workers: None,
                compile_sono_gcc_on_demand: true,
                profile: false,
                profile_frames: false,
                validate_determinism: false,
                concurrent_sfx_prepass: false,
                frame_pipeline: true,
            },
            Box::new(|_| {}),
            || Ok(tools.clone()),
        )
        .unwrap();
        assert_eq!(short_239_report.submitted_frames, 27);
        assert!(short_239_output.is_file());

        for phase in [
            crate::export_progress::ExportPhase::Rendering,
            crate::export_progress::ExportPhase::AudioEncoding,
            crate::export_progress::ExportPhase::Finalizing,
        ] {
            let output = fixture.path().join("cancelled.mp4");
            fs::write(&output, b"prior output").unwrap();
            let control = crate::export_control::ExportControl::default();
            let cancel = control.clone();
            let result = export_using_tools_controlled(
                ExportRequest {
                    engine: &engine,
                    resources: &resources,
                    level: &level_path,
                    music: &music,
                    mv: Some(&mv),
                    mv_background: 40.0,
                    apply_engine_background_rotation: false,
                    resource_overrides: &Default::default(),
                    output: &output,
                    start_time: 0.0,
                    duration: 0.5,
                    whole_chart: false,
                    fps: 12,
                    width: 64,
                    height: 36,
                    video_crf: 18,
                    video_preset: crate::render::VideoPreset::Medium,
                    trace_entity_id: None,
                    level_option_overrides: &[],
                    skin_name: None,
                    particles_enabled: false,
                    sfx_enabled: true,
                    sfx_volume: 1.0,
                    bgm_enabled: true,
                    bgm_volume: 1.0,
                    playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                    audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                    direct_gpu_encode: false,
                    hw_mv_decode: true,
                    hw_video_encode: false,
                    ffmpeg_filter_threads: true,
                    ui: &ui,
                    presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
                    backend: crate::render::RenderBackend::Cpu,
                    execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                    watch_compatibility_policy:
                        crate::runtime::WatchCompatibilityPolicy::Permissive,
                    watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                    parallel_watch_updates: true,
                    watch_workers: None,
                    compile_sono_gcc_on_demand: true,
                    profile: false,
                    profile_frames: false,
                    validate_determinism: false,
                    concurrent_sfx_prepass: false,
                    frame_pipeline: true,
                },
                Box::new(move |event| {
                    if event.phase == phase {
                        cancel.cancel();
                    }
                }),
                || Ok(tools.clone()),
                control,
            );
            assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
            assert_eq!(fs::read(&output).unwrap(), b"prior output");
            assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("sono-")));
        }
        // Failure after video+audio construction (probe) must preserve a prior
        // output and clean every staged media file, never publish partial data.
        let output = fixture.path().join("preserved.mp4");
        fs::write(&output, b"prior output").unwrap();
        let mut broken_tools = tools.clone();
        broken_tools.ffprobe = fixture.path().join("missing-ffprobe");
        let result = export_using_tools(
            ExportRequest {
                engine: &engine,
                resources: &resources,
                level: &level_path,
                music: &music,
                mv: None,
                mv_background: 100.0,
                apply_engine_background_rotation: false,
                resource_overrides: &crate::render::ResourceOverrides::default(),
                output: &output,
                start_time: 0.0,
                duration: 0.25,
                whole_chart: false,
                fps: 12,
                width: 64,
                height: 36,
                video_crf: 18,
                video_preset: crate::render::VideoPreset::Medium,
                trace_entity_id: None,
                level_option_overrides: &[],
                skin_name: None,
                particles_enabled: false,
                sfx_enabled: true,
                sfx_volume: 1.0,
                bgm_enabled: false,
                bgm_volume: 1.0,
                playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                direct_gpu_encode: false,
                hw_mv_decode: true,
                hw_video_encode: false,
                ffmpeg_filter_threads: true,
                ui: &ui,
                presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
                backend: crate::render::RenderBackend::Cpu,
                execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::Permissive,
                watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                parallel_watch_updates: true,
                watch_workers: None,
                compile_sono_gcc_on_demand: true,
                profile: false,
                profile_frames: false,
                validate_determinism: false,
                concurrent_sfx_prepass: false,
                frame_pipeline: true,
            },
            Box::new(|_| {}),
            || Ok(broken_tools),
        );
        assert!(result.unwrap_err().to_string().contains("FFprobe"));
        assert_eq!(fs::read(&output).unwrap(), b"prior output");
        assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("sono-")));
    }

    #[test]
    fn no_sfx_production_export_has_no_prepass() {
        assert_eq!(prepass_plan(false, false), PrepassPlan::None);
        assert_eq!(prepass_plan(true, false), PrepassPlan::None);
        assert_eq!(prepass_plan(false, true), PrepassPlan::FullValidation);
        assert_eq!(prepass_plan(true, true), PrepassPlan::FullValidation);
    }

    #[test]
    fn explicit_determinism_validation_compares_draw_and_rgb_hashes() {
        let diagnostic = |draw: &str, rgb: &str| FrameDiagnostic {
            mv_media_pts: None,
            output_local_frame_index: 0,
            global_frame_index: 0,
            requested_timeline_time: 0.0,
            runtime_timeline: None,
            runtime_update: [0.0; 4],
            runtime_update_after_callbacks: [0.0; 4],
            timescale: 1.0,
            callback_count: 0,
            vm_evaluations: 0,
            sono_gcc_regions_executed: 0,
            sono_gcc_vm_to_native_cut_calls: 0,
            runtime_frame_count: 0,
            runtime_entity_count: 0,
            active_entity_count: 0,
            draw_count: 0,
            raw_draw_sha1: draw.to_owned(),
            rgb_sha1: rgb.to_owned(),
            target_entity_draws: Vec::new(),
            audio_events: Vec::new(),
            scheduled_effects: Vec::new(),
            scheduled_looped_effects: Vec::new(),
            scheduled_looped_effect_stops: Vec::new(),
        };
        let first = [diagnostic("draw-a", "rgb-a")];
        assert!(compare_frame_diagnostics(
            &first,
            &[diagnostic("draw-a", "rgb-a")]
        ));
        assert!(!compare_frame_diagnostics(
            &first,
            &[diagnostic("draw-b", "rgb-a")]
        ));
        assert!(!compare_frame_diagnostics(
            &first,
            &[diagnostic("draw-a", "rgb-b")]
        ));
        assert!(!compare_frame_diagnostics(&first, &[]));
    }

    #[test]
    fn streaming_without_preflight_matches_sequential_baumkuchen_frame() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping streaming_without_preflight_matches_sequential_baumkuchen_frame: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let make_session = || {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                defaults.get("skins").unwrap(),
                defaults.get("backgrounds").map(String::as_str),
                defaults.get("effects").map(String::as_str),
                defaults.get("particles").map(String::as_str),
                320,
                180,
                12,
                &[(1, 10.8), (22, 1.0)],
                false,
                crate::render_ui::RendererUiConfig::default(),
                0.0,
                0.25,
                crate::render::RenderBackend::Wgpu,
                true,
                false,
            )
            .unwrap()
        };
        let expected_frame = make_session().render_global_frame(0).unwrap();
        let session = make_session();
        let range = FrameRange {
            first_index: 0,
            frame_count: 1,
            fps: 12,
        };
        let mut output = Vec::new();
        let frames = stream_frames(
            session,
            range,
            &mut output,
            None,
            &package.watch,
            None,
            None,
            "FFmpeg handoff",
            "FFmpeg final input flush/close",
            None,
            true,
        )
        .unwrap();
        assert_eq!(frames.len(), 1);
        assert_eq!(
            frames[0].rgb_sha1,
            crate::offline::hash_rgb(&expected_frame.rgb)
        );
        assert_eq!(output.len(), 320 * 180 * 3);
    }

    #[test]
    fn mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let Some(tools) = crate::export_mv::tests::tools() else {
            return;
        };
        let fixture = crate::export_mv::tests::fixture_yuv420p_smooth(&tools, false);
        let mv = fixture.path().join("timestamped.mkv");
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let range = FrameRange::new(0.0, 1.5, 8).unwrap();
        let timeline = crate::export_timeline::ExportTimeline::new(0.0, range, -0.125).unwrap();
        let make = |backend, mv_enabled| {
            let mut session = FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                defaults.get("skins").unwrap(),
                defaults.get("backgrounds").map(String::as_str),
                defaults.get("effects").map(String::as_str),
                defaults.get("particles").map(String::as_str),
                64,
                36,
                8,
                &[(1, 10.8), (22, 1.0)],
                true,
                crate::render_ui::RendererUiConfig::default(),
                0.0,
                1.5,
                backend,
                false,
                false,
            )
            .unwrap();
            if mv_enabled {
                session.configure_mv(&tools, &mv, timeline).unwrap();
            }
            session
        };
        let mut backend_rgbs = Vec::new();
        for backend in [
            crate::render::RenderBackend::Cpu,
            crate::render::RenderBackend::Wgpu,
        ] {
            let mut sequential_rgb = Vec::new();
            let expected = stream_frames(
                make(backend, true),
                range,
                &mut sequential_rgb,
                None,
                &package.watch,
                None,
                None,
                "test handoff",
                "test close",
                None,
                true,
            )
            .unwrap();
            assert_eq!(
                expected.iter().map(|f| f.mv_media_pts).collect::<Vec<_>>(),
                vec![
                    None,
                    Some(0.0),
                    Some(0.0),
                    Some(0.25),
                    Some(0.25),
                    Some(0.5),
                    Some(0.5),
                    Some(0.75),
                    Some(0.75),
                    None,
                    None,
                    None
                ]
            );
            let mut pipeline_rgb = Vec::new();
            let output = stream_frames_pipelined(
                make(backend, true),
                range,
                &mut pipeline_rgb,
                Some(&expected),
                &package.watch,
                None,
                false,
                true,
            )
            .unwrap();
            assert_eq!(
                hash_audio_requests(&output.audio_requests).unwrap(),
                hash_audio_requests(&collect_audio_requests(&expected)).unwrap()
            );
            assert_eq!(pipeline_rgb, sequential_rgb);
            assert!(compare_frame_diagnostics(&expected, &output.diagnostics));
            let mut without_mv = Vec::new();
            stream_frames(
                make(backend, false),
                range,
                &mut without_mv,
                None,
                &package.watch,
                None,
                None,
                "test handoff",
                "test close",
                None,
                false,
            )
            .unwrap();
            let bytes = 64 * 36 * 3;
            // MV Background Policy: when MV is enabled without a decoded frame
            // (frames 0, 9, 10, 11), the SCP static background defaults to black
            // rather than showing underneath the MV, so those frames differ from
            // `without_mv`. CPU/WGPU parity is still strictly asserted below.
            for n in [0, 9, 10, 11] {
                assert_ne!(
                    sequential_rgb[n * bytes..(n + 1) * bytes],
                    without_mv[n * bytes..(n + 1) * bytes]
                );
            }
            assert_ne!(
                sequential_rgb[bytes..9 * bytes],
                without_mv[bytes..9 * bytes]
            );
            backend_rgbs.push(sequential_rgb);
        }
        let max_error = backend_rgbs[0]
            .iter()
            .zip(&backend_rgbs[1])
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            max_error <= 2,
            "CPU/WGPU MV composition max channel difference: {max_error}"
        );
        // A closed output must cancel the bounded pipeline and release its
        // decoder, even with prepared MV snapshots still in the queue.
        let error = stream_frames_pipelined(
            make(crate::render::RenderBackend::Cpu, true),
            range,
            BrokenSink,
            None,
            &package.watch,
            None,
            false,
            false,
        )
        .err()
        .unwrap();
        assert!(error
            .chain()
            .any(|e| e.to_string().contains("simulated FFmpeg stdin closure")));
    }

    #[test]
    fn wgpu_pipeline_matches_sequential_rgb_with_determinism_validation() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping wgpu_pipeline_matches_sequential_rgb_with_determinism_validation: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let make_session = || {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                defaults.get("skins").unwrap(),
                defaults.get("backgrounds").map(String::as_str),
                defaults.get("effects").map(String::as_str),
                defaults.get("particles").map(String::as_str),
                64,
                36,
                12,
                &[(1, 10.8), (22, 1.0)],
                true,
                crate::render_ui::RendererUiConfig::default(),
                0.0,
                2.0,
                crate::render::RenderBackend::Wgpu,
                false,
                false,
            )
            .unwrap()
        };
        let range = FrameRange {
            first_index: 0,
            frame_count: 24,
            fps: 12,
        };
        let mut sequential_rgb = Vec::new();
        let expected = stream_frames(
            make_session(),
            range,
            &mut sequential_rgb,
            None,
            &package.watch,
            None,
            None,
            "FFmpeg handoff",
            "FFmpeg final input flush/close",
            None,
            true,
        )
        .unwrap();
        let mut pipeline_rgb = Vec::new();
        let output = stream_frames_pipelined(
            make_session(),
            range,
            &mut pipeline_rgb,
            Some(&expected),
            &package.watch,
            None,
            false,
            true,
        )
        .unwrap();
        assert_eq!(pipeline_rgb, sequential_rgb);
        assert!(compare_frame_diagnostics(&expected, &output.diagnostics));
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|frame| frame.global_frame_index)
                .collect::<Vec<_>>(),
            (0..range.frame_count).collect::<Vec<_>>(),
        );
    }

    #[test]
    fn bounded_pipeline_matches_sequential_hashes_and_preserves_fifo() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping bounded_pipeline_matches_sequential_hashes_and_preserves_fifo: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let skin = defaults.get("skins").unwrap();
        let background = defaults.get("backgrounds").map(String::as_str);
        let effects = defaults.get("effects").map(String::as_str);
        let particles = defaults.get("particles").map(String::as_str);
        let options = [(1, 10.8), (22, 1.0)];
        let make_session = |ui| {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                skin,
                background,
                effects,
                particles,
                64,
                36,
                12,
                &options,
                true,
                ui,
                0.0,
                10.0,
                crate::render::RenderBackend::Cpu,
                false,
                false,
            )
            .unwrap()
        };
        let range = FrameRange {
            first_index: 0,
            frame_count: 24,
            fps: 12,
        };
        let mut sequential = make_session(crate::render_ui::RendererUiConfig::default());
        let sequential_frames: Vec<_> = (0..range.frame_count)
            .map(|local| {
                let global = range.index(local).unwrap();
                let frame = sequential.render_global_frame(global).unwrap();
                (global, hash_rgb(&frame.rgb), frame.report.vm_evaluations)
            })
            .collect();
        let mut output = Vec::new();
        let pipelined = stream_frames_pipelined(
            make_session(crate::render_ui::RendererUiConfig::default()),
            range,
            &mut output,
            None,
            &package.watch,
            None,
            false,
            true,
        )
        .unwrap();
        let pipelined_frames: Vec<_> = pipelined
            .diagnostics
            .iter()
            .map(|frame| {
                (
                    frame.global_frame_index,
                    frame.rgb_sha1.clone(),
                    frame.vm_evaluations,
                )
            })
            .collect();
        assert_eq!(sequential_frames, pipelined_frames);
        assert_eq!(
            pipelined
                .diagnostics
                .iter()
                .map(|frame| frame.output_local_frame_index)
                .collect::<Vec<_>>(),
            (0..range.frame_count).collect::<Vec<_>>()
        );
        assert!(pipelined.stats.queue_high_water > 0);
        assert!(pipelined.stats.queue_high_water <= pipelined.stats.queue_capacity);
        assert_eq!(output.len(), 64 * 36 * 3 * range.frame_count as usize);

        let short_range = FrameRange {
            frame_count: 8,
            ..range
        };
        let slowed = stream_frames_pipelined(
            make_session(crate::render_ui::RendererUiConfig::default()),
            short_range,
            // The consumer must be slower than debug Watch evaluation for
            // this control to exercise backpressure rather than just FIFO.
            SlowSink(Duration::from_millis(200)),
            None,
            &package.watch,
            None,
            false,
            false,
        )
        .unwrap();
        assert_eq!(slowed.stats.queue_high_water, FRAME_QUEUE_CAPACITY);
        assert!(slowed.stats.producer_blocked_ms > 0.0);

        let broken = stream_frames_pipelined(
            make_session(crate::render_ui::RendererUiConfig::default()),
            short_range,
            BrokenSink,
            None,
            &package.watch,
            None,
            false,
            false,
        );
        assert!(format!("{:#}", broken.err().unwrap()).contains("simulated FFmpeg stdin closure"));

        let panicked = stream_frames_pipelined(
            make_session(crate::render_ui::RendererUiConfig::default()),
            short_range,
            PanickingSink,
            None,
            &package.watch,
            None,
            false,
            false,
        );
        assert!(panicked
            .err()
            .unwrap()
            .to_string()
            .contains("worker panicked"));

        let mut failing_ui = crate::render_ui::RendererUiConfig::default();
        failing_ui.mode = crate::render_ui::GameplayUiMode::Legacy;
        failing_ui.enabled = true;
        failing_ui.primary_metric.provider = crate::render_ui::UiValueProvider::EngineMetric {
            key: "missing".to_owned(),
        };
        let producer_failure = stream_frames_pipelined(
            make_session(failing_ui),
            FrameRange {
                frame_count: 1,
                ..range
            },
            Vec::new(),
            None,
            &package.watch,
            None,
            false,
            false,
        );
        assert!(format!("{:#}", producer_failure.err().unwrap())
            .contains("no authoritative Watch source"));
    }

    #[test]
    fn baumkuchen_1080p_pipeline_matches_sequential_rgb_and_known_sfx_workload() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping baumkuchen_1080p_pipeline_matches_sequential_rgb_and_known_sfx_workload: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let skin = defaults.get("skins").unwrap();
        let background = defaults.get("backgrounds").map(String::as_str);
        let effects = defaults.get("effects").map(String::as_str);
        let particles = defaults.get("particles").map(String::as_str);
        let options = [(1, 10.8), (22, 1.0)];
        let range = FrameRange {
            first_index: 0,
            frame_count: 120,
            fps: 60,
        };
        let make_session = || {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                skin,
                background,
                effects,
                particles,
                1920,
                1080,
                60,
                &options,
                true,
                crate::render_ui::RendererUiConfig::default(),
                0.0,
                2.0,
                crate::render::RenderBackend::Wgpu,
                true,
                false,
            )
            .unwrap()
        };
        let mut sequential = make_session();
        let sequential_hashes: Vec<_> = (0..range.frame_count)
            .map(|local| {
                let global = range.index(local).unwrap();
                let frame = sequential.render_global_frame(global).unwrap();
                (global, crate::offline::hash_rgb(&frame.rgb))
            })
            .collect();
        let session = make_session();
        let output = stream_frames_pipelined(
            session,
            range,
            DiscardSink,
            None,
            &package.watch,
            None,
            false,
            true,
        )
        .unwrap();
        let pipelined_hashes: Vec<_> = output
            .diagnostics
            .iter()
            .map(|frame| (frame.global_frame_index, frame.rgb_sha1.clone()))
            .collect();
        assert_eq!(pipelined_hashes, sequential_hashes);
        // Re-pinned after correcting Sonolus Pre/Post return semantics: the
        // compiled scheduler now preserves one additional loop interval.
        // Independent sequential and pipelined traversals must still agree.
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|frame| frame.runtime_frame_count)
                .sum::<u64>(),
            120
        );
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|frame| frame.callback_count as u64)
                .sum::<u64>(),
            10_890
        );
        // The earlier 12,871,006 pin predates the shared binary32 Watch
        // semantics. Keep the current interpreter count pinned and compare it
        // with the independently constructed event-only session below.
        assert_eq!(
            output
                .diagnostics
                .iter()
                .map(|frame| frame.vm_evaluations)
                .sum::<u64>(),
            12_871_108
        );

        let event_session = EventSession::new_configured(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &resources,
            skin,
            background,
            effects,
            particles,
            1920,
            1080,
            60,
            &options,
            true,
            true,
            false,
        )
        .unwrap();
        let events =
            collect_event_only_requests(event_session, range, true, &AtomicU8::new(0)).unwrap();
        // The pre-binary32 event hash (2d8c…) is retained in the conformance
        // evidence; binary32 Watch arithmetic changes derived event times.
        // This current hash is checked against the independently produced
        // frame-session audio requests below.
        assert_eq!(
            hash_audio_requests(&events.requests).unwrap(),
            "f4249ef11d7daa67f0b96213d09f81c847f4b14a"
        );
        assert_eq!(
            count_audio_requests(&events.requests),
            SfxEventCounts {
                audio_events: 0,
                scheduled_effects: 615,
                loop_starts: 90,
                loop_stops: 90,
            }
        );
        // The authoritative serial Watch producer supplies exactly this timeline.
        assert_eq!(
            hash_audio_requests(&output.audio_requests).unwrap(),
            hash_audio_requests(&events.requests).unwrap()
        );
        assert_eq!(
            hash_audio_requests(&collect_audio_requests(&output.diagnostics)).unwrap(),
            hash_audio_requests(&output.audio_requests).unwrap()
        );
        assert_eq!(events.runtime_frames, 120);
        assert_eq!(events.callbacks, 10_890);
        assert_eq!(events.evaluations, 12_871_108);
        assert_eq!(events.checkpoints.len(), 1);
        let checkpoint = &events.checkpoints[0];
        assert_eq!((checkpoint.watch_start, checkpoint.watch_end), (0.0, 2.0));
        assert_eq!(checkpoint.runtime_frames, 120);
        assert_eq!(checkpoint.callbacks, events.callbacks);
        assert_eq!(checkpoint.evaluations, events.evaluations);
        assert_eq!(checkpoint.sfx_events, [0, 615, 90, 90]);
        assert_eq!(
            checkpoint.callback_stages.values().sum::<u64>(),
            events.callbacks
        );
        assert!(checkpoint.draw_commands > 0);
        assert!(checkpoint.global_memory_entries > 0);
    }

    #[test]
    fn authoritative_pipeline_baumkuchen_events_match_reference_and_sequential_frames() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping authoritative_pipeline_baumkuchen_events_match_reference_and_sequential_frames: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = crate::formats::load_engine(&engine_path).unwrap();
        let level = crate::formats::load_level(&level_path).unwrap();
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let skin = defaults.get("skins").unwrap();
        let background = defaults.get("backgrounds").map(String::as_str);
        let effects = defaults.get("effects").map(String::as_str);
        let particles = defaults.get("particles").map(String::as_str);
        let options = [(1, 10.8), (22, 1.0)];
        let make_event_session = || {
            EventSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                skin,
                background,
                effects,
                particles,
                64,
                36,
                12,
                &options,
                true,
                false,
                false,
            )
            .unwrap()
        };
        let make_frame_session = || {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                skin,
                background,
                effects,
                particles,
                64,
                36,
                12,
                &options,
                true,
                crate::render_ui::RendererUiConfig::default(),
                0.0,
                10.0,
                crate::render::RenderBackend::Cpu,
                false,
                false,
            )
            .unwrap()
        };
        let range = FrameRange {
            first_index: 0,
            frame_count: 120,
            fps: 12,
        };
        let sequential_events =
            collect_event_only_requests(make_event_session(), range, false, &AtomicU8::new(0))
                .unwrap();
        let mut sequential_session = make_frame_session();
        let sequential_hashes: Vec<_> = (0..range.frame_count)
            .map(|index| {
                let frame = sequential_session
                    .render_global_frame(range.index(index).unwrap())
                    .unwrap();
                hash_rgb(&frame.rgb)
            })
            .collect();

        let mut rgb = Vec::new();
        let concurrent = stream_frames_pipelined(
            make_frame_session(),
            range,
            &mut rgb,
            None,
            &package.watch,
            None,
            false,
            true,
        )
        .unwrap();
        assert_eq!(
            hash_audio_requests(&sequential_events.requests).unwrap(),
            hash_audio_requests(&concurrent.audio_requests).unwrap()
        );
        assert_eq!(
            count_audio_requests(&sequential_events.requests),
            count_audio_requests(&concurrent.audio_requests)
        );
        assert!(
            count_audio_requests(&concurrent.audio_requests).audio_events
                + count_audio_requests(&concurrent.audio_requests).scheduled_effects
                + count_audio_requests(&concurrent.audio_requests).loop_starts
                + count_audio_requests(&concurrent.audio_requests).loop_stops
                > 0
        );
        assert_eq!(
            sequential_events.runtime_frames,
            concurrent
                .diagnostics
                .iter()
                .map(|f| f.runtime_frame_count)
                .sum::<u64>()
        );
        assert_eq!(
            sequential_events.callbacks,
            concurrent
                .diagnostics
                .iter()
                .map(|f| f.callback_count as u64)
                .sum::<u64>()
        );
        assert_eq!(
            sequential_events.evaluations,
            concurrent
                .diagnostics
                .iter()
                .map(|f| f.vm_evaluations)
                .sum::<u64>()
        );
        let concurrent_hashes: Vec<_> = concurrent
            .diagnostics
            .iter()
            .map(|frame| frame.rgb_sha1.clone())
            .collect();
        assert_eq!(sequential_hashes, concurrent_hashes);
        assert_eq!(
            hash_sequence(&sequential_hashes),
            hash_sequence(&concurrent_hashes)
        );
        assert_eq!(rgb.len(), 64 * 36 * 3 * 120);
    }

    #[test]
    fn bgm_preparation_inserts_samples_instead_of_shifting_timestamps() {
        let timeline = crate::export_timeline::ExportTimeline::new(
            0.0,
            FrameRange::new(0.0, 1.0, 12).unwrap(),
            -0.05,
        )
        .unwrap();
        let filter = timeline.bgm_filter();
        assert!(filter.contains("adelay=2205S:all=1"));
        assert!(filter.contains("apad=whole_len=44100,atrim=end_sample=44100"));
        assert!(filter.ends_with("asetpts=N/SR/TB"));
    }

    #[test]
    fn bgm_is_mapped_alone_without_sfx_and_mixed_when_sfx_exists() {
        let without_sfx = audio_map_args(true, false).join(" ");
        assert!(without_sfx.contains("1:a:0"));
        assert!(!without_sfx.contains("atrim")); // BGM is already zero-based PCM.

        let with_sfx = audio_map_args(true, true).join(" ");
        assert!(with_sfx.contains("[1:a]"));
        assert!(with_sfx.contains("[2:a]"));
        assert!(with_sfx.contains("amix=inputs=2"));
        assert!(with_sfx.contains("normalize=0"));

        let sfx_only = audio_map_args(false, true).join(" ");
        assert!(sfx_only.contains("1:a:0"));
        assert!(!sfx_only.contains("atrim"));
        assert_eq!(audio_map_args(false, false), ["-map", "0:v:0"]);
    }

    #[test]
    fn validate_probe_allows_bounded_aac_padding_and_rejects_truncation_or_overrun() {
        let make_probe = |format_dur: &str, video_dur: &str, audio_dur: Option<&str>| {
            let mut streams = vec![serde_json::json!({
                "codec_type": "video",
                "codec_name": "h264",
                "pix_fmt": "yuv420p",
                "width": 1920,
                "height": 1080,
                "nb_frames": "120",
                "avg_frame_rate": "60/1",
                "duration": video_dur,
                "start_time": "0.000000"
            })];
            if let Some(adur) = audio_dur {
                streams.push(serde_json::json!({
                    "codec_type": "audio",
                    "codec_name": "aac",
                    "duration": adur,
                    "start_time": "0.000000"
                }));
            }
            serde_json::json!({
                "streams": streams,
                "format": { "duration": format_dur }
            })
        };

        // 87 AAC frames @ 44.1 kHz = 89088 / 44100 = 2.020136 s (+20.14 ms > 1/60 = 16.67 ms).
        let with_aac_pad = make_probe("2.020136", "2.000000", Some("2.020136"));
        validate_probe(&with_aac_pad, 120, 1920, 1080, 60, 2.0, true).unwrap();

        // Video-only export stays strict at 1/fps.
        let video_only_over = make_probe("2.020136", "2.000000", None);
        assert!(validate_probe(&video_only_over, 120, 1920, 1080, 60, 2.0, false).is_err());

        // Truncation and gross overrun are still rejected.
        let truncated = make_probe("1.900000", "2.000000", Some("1.900000"));
        assert!(validate_probe(&truncated, 120, 1920, 1080, 60, 2.0, true).is_err());
        let gross_overrun = make_probe("2.500000", "2.000000", Some("2.500000"));
        assert!(validate_probe(&gross_overrun, 120, 1920, 1080, 60, 2.0, true).is_err());
    }

    #[test]
    #[ignore = "real 4:3 1440x1080 Intro -> Chart -> Ending MP4 export; requires local TestingSuite fixtures"]
    fn real_chart_presentation_4_3_1440x1080_export() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        let level = repo.join(
            "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
        );
        if !engine.is_file() || !resources.is_file() || !level.is_file() {
            eprintln!(
                "skipping real_chart_presentation_4_3_1440x1080_export: fixtures unavailable"
            );
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("presentation_4_3_1440x1080.mp4");
        let mut config: crate::render::RenderConfig = serde_json::from_value(serde_json::json!({
            "engine": engine,
            "resources": resources,
            "level": level,
            "output": out,
            "start_time": 0.0,
            "duration": 1.0,
            "fps": 30,
            "width": 1440,
            "height": 1080,
            "layers": { "particles": false, "sfx": false, "bgm": false },
            "backend": "wgpu",
            "presentation": {
                "enabled": true,
                "intro_enabled": true,
                "results_enabled": true,
                "only_on_full_chart": false,
                "aspect_mode": "4:3",
                "intro": { "duration_seconds": 1.0, "transition_seconds": 0.25 },
                "results": { "duration_seconds": 1.0, "transition_seconds": 0.25 }
            }
        }))
        .unwrap();
        config.presentation.aspect_mode = crate::chart_presentation::AspectMode::FourThree;
        let report = export_config_with_progress(&config, Box::new(|_| {})).unwrap();
        let probe = &report.probe;
        let vstream = probe["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["codec_type"] == "video")
            .expect("video stream missing");
        let nb_frames: u64 = vstream["nb_frames"].as_str().unwrap().parse().unwrap();
        let duration: f64 = probe["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(vstream["width"].as_u64(), Some(1440));
        assert_eq!(vstream["height"].as_u64(), Some(1080));
        assert_eq!(nb_frames, 90, "expected 30 intro + 30 chart + 30 results");
        assert!(
            (duration - 3.0).abs() <= 0.05,
            "expected ~3.0s duration, got {duration}s (output={})",
            out.display()
        );
    }

    #[test]
    #[ignore = "real SIGNAL live-MV combo glow frame capture; requires local SIGNAL fixture"]
    fn real_signal_mv_export_combo_glow_capture() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        let level = repo.join("TestingSuite/Next Sekai Engine/levels/Signal/signal.json.gz");
        let mv = repo
            .join("TestingSuite/Next Sekai Engine/levels/Signal/SIGNAL_213beda49383667f_CFR60.mp4");
        if !engine.is_file() || !resources.is_file() || !level.is_file() || !mv.is_file() {
            eprintln!(
                "skipping real_signal_mv_export_combo_glow_capture: SIGNAL fixtures unavailable"
            );
            return;
        }
        let out_dir = repo.join("target/signal-glow-check");
        std::fs::create_dir_all(&out_dir).unwrap();
        let mp4_out = out_dir.join("signal_mv_t15.mp4");
        let png_out = out_dir.join("signal_live_mv_t15.png");
        let config: crate::render::RenderConfig = serde_json::from_value(serde_json::json!({
            "engine": engine,
            "resources": resources,
            "level": level,
            "mv": mv,
            "mv_enabled": true,
            "output": mp4_out,
            "start_time": 14.5,
            "duration": 1.0,
            "fps": 30,
            "width": 1280,
            "height": 720,
            "layers": { "particles": false, "sfx": false, "bgm": false },
            "backend": "wgpu"
        }))
        .unwrap();
        export_config_with_progress(&config, Box::new(|_| {})).unwrap();
        let tools = crate::export_mv::tests::tools().expect("managed FFmpeg tools");
        let status = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-y", "-ss", "0.5", "-i"])
            .arg(&mp4_out)
            .args(["-frames:v", "1"])
            .arg(&png_out)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg frame extraction failed");
        assert!(
            png_out.is_file(),
            "expected captured frame at {}",
            png_out.display()
        );
    }

    #[test]
    #[ignore = "full-duration AP ending audio, fade-to-black, and hold verification; requires local TestingSuite fixtures"]
    fn real_chart_presentation_full_ap_ending_audio_fade_hold() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        let level_dir = repo
            .join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now");
        let level = level_dir.join("Baumkuchen x Retry Now.json.gz");
        let music = level_dir.join(
            "ANIMATION_VIDIO_Baumkuchen_and_Credits_X_Retry_Now_Sub_English_and_jangan_NAKISO_amaamala_1789700599.mp3",
        );
        if !engine.is_file() || !resources.is_file() || !level.is_file() || !music.is_file() {
            eprintln!("skipping real_chart_presentation_full_ap_ending_audio_fade_hold: fixtures unavailable");
            return;
        }
        let tools = crate::export_mv::tests::tools()
            .expect("managed FFmpeg 8.1 pair for full AP ending acceptance test");
        let out_dir = repo.join("target/acceptance-output");
        std::fs::create_dir_all(&out_dir).unwrap();
        let output_path = out_dir.join("chart-presentation-full-ap-ending.mp4");
        let mid_png = out_dir.join("ap-ending-mid.png");
        let tail_png = out_dir.join("ap-ending-final-black.png");

        let fps = 30u32;
        let chart_duration = 1.0_f64;
        let results_duration = crate::chart_presentation::DEFAULT_AP_VIDEO_DURATION_SECONDS;
        let expected_chart_frames = (chart_duration * f64::from(fps)).round() as u64;
        let expected_results_frames = (results_duration * f64::from(fps)).round() as u64;
        let expected_total_frames = expected_chart_frames + expected_results_frames;
        let expected_total_duration = expected_total_frames as f64 / f64::from(fps);

        let mut config = RenderConfig::default();
        config.engine = engine;
        config.resources = resources;
        config.level = level;
        config.music = Some(music.clone());
        config.output = Some(output_path.clone());
        config.start_time = 0.0;
        config.duration = chart_duration;
        config.fps = fps;
        config.width = 640;
        config.height = 360;
        config.backend = crate::render::RenderBackend::Cpu;
        config.layers.particles = false;
        config.layers.sfx = false;
        config.layers.bgm = true;
        config.presentation.enabled = true;
        config.presentation.intro_enabled = false;
        config.presentation.results_enabled = true;
        config.presentation.only_on_full_chart = false;
        config.presentation.results.duration_seconds = results_duration;
        config.presentation.results.transition_seconds = 0.3;
        config.presentation.results_source = crate::chart_presentation::ResultDataMode::Manual;
        config.presentation.manual_results = Some(crate::chart_presentation::ChartResultsSummary {
            source: crate::chart_presentation::ResultDataSource::ManualOverride,
            score: 1_000_000,
            perfect: 1200,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 1200,
            is_all_perfect: true,
            is_full_combo: true,
            potentially_incomplete: false,
        });

        let tools_for_export = tools.clone();
        let report = export_using_tools(
            ExportRequest {
                engine: &config.engine,
                resources: &config.resources,
                level: &config.level,
                music: &music,
                mv: None,
                mv_background: 0.0,
                apply_engine_background_rotation: false,
                resource_overrides: &config.resource_overrides,
                output: &output_path,
                start_time: config.start_time,
                duration: config.duration,
                whole_chart: false,
                fps: config.fps,
                width: config.width,
                height: config.height,
                video_crf: config.video_crf,
                video_preset: config.video_preset,
                trace_entity_id: None,
                level_option_overrides: &[],
                skin_name: None,
                particles_enabled: false,
                sfx_enabled: false,
                sfx_volume: 0.0,
                bgm_enabled: true,
                bgm_volume: 1.0,
                playback_speed: 1.0,
                audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                direct_gpu_encode: false,
                hw_mv_decode: false,
                hw_video_encode: false,
                ffmpeg_filter_threads: false,
                ui: &config.ui,
                presentation: &config.presentation,
                backend: crate::render::RenderBackend::Cpu,
                execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                watch_compatibility_policy: config.watch_compatibility_policy,
                watch_random_seed: config.watch_random_seed,
                parallel_watch_updates: false,
                watch_workers: None,
                compile_sono_gcc_on_demand: false,
                profile: false,
                profile_frames: false,
                validate_determinism: false,
                concurrent_sfx_prepass: false,
                frame_pipeline: false,
            },
            Box::new(|_| {}),
            move || Ok(tools_for_export),
        )
        .unwrap();

        let streams = report.probe["streams"].as_array().expect("streams array");
        let video = streams
            .iter()
            .find(|s| s["codec_type"] == "video")
            .expect("video stream missing");
        let audio = streams
            .iter()
            .find(|s| s["codec_type"] == "audio")
            .expect("audio stream missing");

        let nb_frames: u64 = video["nb_frames"].as_str().unwrap().parse().unwrap();
        let video_duration: f64 = video["duration"].as_str().unwrap().parse().unwrap();
        let audio_duration: f64 = audio["duration"].as_str().unwrap().parse().unwrap();
        let format_duration: f64 = report.probe["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();

        println!(
            "VIDEO: {}x{} nb_frames={} (expected {}) video_dur={:.4}s audio_dur={:.4}s format_dur={:.4}s",
            video["width"], video["height"], nb_frames, expected_total_frames, video_duration, audio_duration, format_duration
        );
        assert_eq!(nb_frames, expected_total_frames);
        assert!(
            (video_duration - expected_total_duration).abs() <= 0.1,
            "video duration {video_duration:.4}s vs expected {expected_total_duration:.4}s"
        );
        assert!(
            audio_duration + 0.1 >= expected_total_duration,
            "audio truncated early: audio_dur={audio_duration:.4}s < expected {expected_total_duration:.4}s"
        );

        // Decode AP ending audio segment (t >= 1.5s) as s16le PCM and measure RMS/peak.
        let pcm_out = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-ss", "1.5", "-i"])
            .arg(&output_path)
            .args(["-vn", "-f", "s16le", "-ac", "2", "-ar", "48000", "pipe:1"])
            .output()
            .unwrap();
        assert!(pcm_out.status.success(), "ffmpeg PCM decode failed");
        assert!(!pcm_out.stdout.is_empty(), "decoded AP ending PCM is empty");
        let mut sum_sq = 0.0_f64;
        let mut peak = 0.0_f64;
        let mut sample_count = 0_u64;
        for chunk in pcm_out.stdout.chunks_exact(2) {
            let sample = f64::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0;
            sum_sq += sample * sample;
            peak = peak.max(sample.abs());
            sample_count += 1;
        }
        let rms = (sum_sq / sample_count as f64).sqrt();
        println!("AP_AUDIO: samples={sample_count} rms={rms:.6} peak={peak:.6}");
        assert!(
            rms > 0.001 && peak > 0.01,
            "AP ending audio appears silent (rms={rms:.6}, peak={peak:.6})"
        );

        // Extract representative PNGs (mid-AP animation & final tail).
        let mid_time = format!("{:.3}", chart_duration + 3.0);
        let tail_time = format!("{:.3}", (video_duration - 0.15).max(0.0));
        for (time, path) in [(&mid_time, &mid_png), (&tail_time, &tail_png)] {
            let status = std::process::Command::new(&tools.ffmpeg)
                .args(["-v", "error", "-y", "-ss", time, "-i"])
                .arg(&output_path)
                .args(["-frames:v", "1"])
                .arg(path)
                .status()
                .unwrap();
            assert!(status.success(), "ffmpeg extract failed at {time}s");
            assert!(path.is_file(), "missing PNG at {}", path.display());
        }

        // Measure average luma of mid-AP frame and final tail frames (fade-to-black + hold).
        let avg_luma_at = |t_sec: f64| -> f64 {
            let t_str = format!("{t_sec:.3}");
            let out = std::process::Command::new(&tools.ffmpeg)
                .args(["-v", "error", "-ss", &t_str, "-i"])
                .arg(&output_path)
                .args([
                    "-frames:v",
                    "1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "rgb24",
                    "pipe:1",
                ])
                .output()
                .unwrap();
            assert!(out.status.success(), "ffmpeg raw decode failed at {t_str}s");
            assert!(!out.stdout.is_empty(), "empty frame at {t_str}s");
            let total_luma: f64 = out
                .stdout
                .chunks_exact(3)
                .map(|px| {
                    0.2126 * f64::from(px[0])
                        + 0.7152 * f64::from(px[1])
                        + 0.0722 * f64::from(px[2])
                })
                .sum();
            total_luma / (out.stdout.len() / 3) as f64
        };
        let mid_luma = avg_luma_at(chart_duration + 3.0);
        let tail_early_luma = avg_luma_at((video_duration - 0.35).max(0.0));
        let tail_final_luma = avg_luma_at((video_duration - 0.08).max(0.0));
        println!(
            "LUMA: mid={mid_luma:.2} tail_early={tail_early_luma:.2} tail_final={tail_final_luma:.2}"
        );
        println!(
            "PNGS: mid={} tail={}",
            mid_png.display(),
            tail_png.display()
        );
        assert!(
            mid_luma > 5.0,
            "mid-AP frame unexpectedly dark: {mid_luma:.2}"
        );
        assert!(
            tail_final_luma < 5.0,
            "final tail frame did not fade/hold to black: {tail_final_luma:.2}"
        );
        assert!(
            tail_early_luma < 15.0,
            "tail-early frame did not approach black: {tail_early_luma:.2}"
        );
    }
}
