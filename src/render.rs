//! Shared configuration and entry points for CLI, preview, and video rendering.

use crate::{
    formats, offline::FrameSession, offline::RenderedFrame, render_ui::RendererUiConfig,
    video_export,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CONFIG_FILE_FORMAT: &str = "sono-renderer-config";
const CONFIG_FILE_SCHEMA_VERSION: u32 = 1;
/// Marks configurations saved since the default watermark became 42 px. Sizes
/// in older saved configurations are replaced by the default once.
const WATERMARK_SIZE_REVISION_KEY: &str = "watermark_size_revision";
const WATERMARK_SIZE_REVISION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LevelOptionValue {
    pub index: usize,
    pub value: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RenderLayers {
    pub particles: bool,
    pub sfx: bool,
    pub bgm: bool,
}

impl Default for RenderLayers {
    fn default() -> Self {
        Self {
            particles: true,
            sfx: true,
            bgm: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RenderConfig {
    pub engine: PathBuf,
    pub resources: PathBuf,
    pub level: PathBuf,
    #[serde(default)]
    pub skin: Option<String>,
    #[serde(default)]
    pub music: Option<PathBuf>,
    /// Explicit video background, sampled on the canonical media timeline.
    #[serde(default)]
    pub mv: Option<PathBuf>,
    #[serde(default = "default_mv_enabled")]
    pub mv_enabled: bool,
    /// Sono-Renderer presentation brightness; does not change media timing.
    #[serde(default = "default_mv_background")]
    pub mv_background: f64,
    /// Apply the Watch-produced Runtime Background transform to custom MV
    /// footage. Native Sonolus backgrounds already consume this quad.
    #[serde(default)]
    pub apply_engine_background_rotation: bool,
    #[serde(default)]
    pub resource_overrides: ResourceOverrides,
    #[serde(default)]
    pub output: Option<PathBuf>,
    #[serde(default)]
    pub start_time: f64,
    #[serde(default = "default_duration")]
    pub duration: f64,
    /// Infer an end from evaluated Watch schedules and audio bounds.
    #[serde(default)]
    pub whole_chart: bool,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_width")]
    pub width: u32,
    #[serde(default = "default_height")]
    pub height: u32,
    /// x264 constant-rate-factor quality (0 is lossless, 51 lowest quality).
    #[serde(default = "default_video_crf")]
    pub video_crf: u8,
    #[serde(default)]
    pub video_preset: VideoPreset,
    #[serde(default)]
    pub level_options: Vec<LevelOptionValue>,
    #[serde(default)]
    pub trace_entity_id: Option<usize>,
    #[serde(default)]
    pub layers: RenderLayers,
    #[serde(default = "default_sfx_volume")]
    pub sfx_volume: f64,
    #[serde(default = "default_bgm_volume")]
    pub bgm_volume: f64,
    /// Playback speed multiplier (`1/128` to `128`, default `1.0`).
    #[serde(default = "default_playback_speed")]
    pub playback_speed: f64,
    /// Audio speed processing mode when `playback_speed != 1.0`.
    #[serde(default)]
    pub audio_speed_mode: crate::export_timeline::AudioSpeedMode,
    pub ui: RendererUiConfig,
    /// Renderer-owned watermark configuration/profile. The master switch
    /// controls both fixed attribution and the subordinate moving mark.
    #[serde(default)]
    pub watermark: crate::watermark::WatermarkConfig,
    /// Optional desktop and Discord lifecycle notifications.
    #[serde(
        default,
        deserialize_with = "crate::notifications::deserialize_tolerant"
    )]
    pub notifications: crate::notifications::NotificationConfig,
    /// Shared CLI/desktop render-job scheduler configuration.
    #[serde(default)]
    pub job_manager: crate::job_config::JobManagerConfig,
    #[serde(default)]
    pub backend: RenderBackend,
    #[serde(default)]
    pub execution_mode: crate::sono_gcc::WatchExecutionMode,
    /// How Watch handles operations with intentionally approximate client
    /// compatibility semantics. Older configs deserialize as permissive.
    #[serde(default)]
    pub watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy,
    /// Stable seed for the renderer's deterministic Random approximation.
    #[serde(default = "default_watch_random_seed")]
    pub watch_random_seed: u64,
    /// Run independent Watch UpdateParallel callbacks on persistent workers.
    #[serde(default = "default_parallel_watch_updates")]
    pub parallel_watch_updates: bool,
    /// Explicit worker limit; None uses available machine parallelism.
    #[serde(default)]
    pub watch_workers: Option<usize>,
    /// Allow direct GPU-resident video encoding on Windows (DX12 NVENC on NVIDIA).
    /// Defaults to `true`; opt out via GUI or `SONO_EXPERIMENTAL_DIRECT_NVENC=0`.
    #[serde(default = "default_true")]
    pub direct_gpu_encode: bool,
    /// Prefer automatic CUDA/NVDEC MV decoding with fallback to Gate 0 software NV12.
    /// Defaults to `true`; opt out via config/GUI or `SONO_HW_MV_DECODE=0/false/off/no`.
    #[serde(default = "default_true")]
    pub hw_mv_decode: bool,
    /// Prefer automatic Direct NVENC video encoding on Windows/NVIDIA with fallback to FFmpeg.
    /// Defaults to `true`; opt out via config/GUI or `SONO_DIRECT_NVENC=0/false/off/no`
    /// (legacy `SONO_EXPERIMENTAL_DIRECT_NVENC=0/false/off/no` is also respected).
    #[serde(default = "default_true")]
    pub hw_video_encode: bool,
    /// Allow packed GPU RGB readback on the FFmpeg fallback path (NVIDIA Vulkan).
    /// Defaults to `true`; opt out via GUI or `SONO_WGPU_EXPERIMENTAL_PACKED_READBACK=0`.
    #[serde(default = "default_true")]
    pub packed_gpu_readback: bool,
    /// Enable multithreaded FFmpeg filter graphs on the FFmpeg fallback path.
    /// Defaults to `true`; opt out via GUI or `SONO_EXPERIMENTAL_FILTER_THREADS=0`.
    #[serde(default = "default_true")]
    pub ffmpeg_filter_threads: bool,
    /// Allow render setup to compile on a cache miss. The GUI disables this
    /// because its engine-selection worker owns background precompilation.
    #[serde(default = "default_compile_sono_gcc_on_demand")]
    pub compile_sono_gcc_on_demand: bool,
    /// Opt in to experimental VM functionality (interpreter-only). Official
    /// instructions always take precedence; Sono-GCC/WASM JIT stay strict-only,
    /// and full overrides additionally require `SONO_EXTENDED_OVERRIDES=1`.
    #[serde(default)]
    pub experimental_vm_enabled: bool,
    #[serde(default)]
    pub profile: bool,
    #[serde(default)]
    pub profile_frames: bool,
    /// Run a full rendered preflight and compare draw/RGB hashes against the
    /// streaming render. Disabled for ordinary exports.
    #[serde(default)]
    pub validate_determinism: bool,
    /// Legacy configuration field, accepted but ignored: SFX now comes from rendering.
    #[serde(default = "default_concurrent_sfx_prepass")]
    pub concurrent_sfx_prepass: bool,
    /// Overlap serial Watch preparation with ordered render/output work.
    #[serde(default = "default_frame_pipeline")]
    pub frame_pipeline: bool,
    /// Optional unified pre-chart intro and post-chart results presentation (default disabled).
    #[serde(default)]
    pub presentation: crate::chart_presentation::ChartPresentationConfig,
    /// Optional native replay touch ring overlay (default disabled).
    #[serde(default)]
    pub replay_touch: crate::replay_touch::ReplayTouchOverlayConfig,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RenderBackend {
    Cpu,
    #[default]
    Wgpu,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum VideoPreset {
    Ultrafast,
    Superfast,
    Veryfast,
    Faster,
    Fast,
    #[default]
    Medium,
    Slow,
    Slower,
    Veryslow,
}

impl VideoPreset {
    pub const fn ffmpeg_name(self) -> &'static str {
        match self {
            Self::Ultrafast => "ultrafast",
            Self::Superfast => "superfast",
            Self::Veryfast => "veryfast",
            Self::Faster => "faster",
            Self::Fast => "fast",
            Self::Medium => "medium",
            Self::Slow => "slow",
            Self::Slower => "slower",
            Self::Veryslow => "veryslow",
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ResourceOverrides {
    /// Archive the skin loads from when it is a bundled Next SEKAI skin. Absent keeps `resources`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skin: Option<PathBuf>,
    pub particles: Option<PathBuf>,
    pub effects: Option<PathBuf>,
    pub background: Option<PathBuf>,
    pub particle_name: Option<String>,
    pub effect_name: Option<String>,
    pub background_name: Option<String>,
    /// Square PNG or JPEG the generated background is made from (`pjsekai-background`). It
    /// replaces the image of the selected background. Absent (the default) leaves it unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pjsekai_jacket: Option<PathBuf>,
    /// Look of the generated background: v3 (new UI, the default) or v1 (old UI). Whenever a
    /// jacket is set, saves write it. When it is absent, a set jacket means v1, because files
    /// saved before v3 existed were made with v1; with no jacket it does not matter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pjsekai_background_style: Option<crate::background_gen::BackgroundStyle>,
}

impl ResourceOverrides {
    /// The look the generated background uses, following the rules on the field.
    pub fn effective_background_style(&self) -> crate::background_gen::BackgroundStyle {
        match (self.pjsekai_background_style, self.pjsekai_jacket.is_some()) {
            (Some(style), _) => style,
            (None, true) => crate::background_gen::BackgroundStyle::V1,
            (None, false) => crate::background_gen::BackgroundStyle::default(),
        }
    }
}

pub(crate) fn validate_mv_background(value: f64) -> Result<()> {
    if !value.is_finite() || !(0.0..=100.0).contains(&value) {
        bail!("MV background percentage must be in 0..=100");
    }
    Ok(())
}

fn default_mv_enabled() -> bool {
    true
}
fn default_mv_background() -> f64 {
    100.0
}
fn default_duration() -> f64 {
    2.0
}
fn default_compile_sono_gcc_on_demand() -> bool {
    true
}

fn default_watch_random_seed() -> u64 {
    crate::runtime::DEFAULT_WATCH_RANDOM_SEED
}
fn default_fps() -> u32 {
    12
}
fn default_width() -> u32 {
    640
}
fn default_height() -> u32 {
    360
}
fn default_video_crf() -> u8 {
    18
}

fn default_concurrent_sfx_prepass() -> bool {
    false
}

fn default_frame_pipeline() -> bool {
    true
}

fn default_parallel_watch_updates() -> bool {
    true
}

fn default_sfx_volume() -> f64 {
    1.0
}

fn default_true() -> bool {
    true
}

fn default_bgm_volume() -> f64 {
    1.0
}

fn default_playback_speed() -> f64 {
    crate::export_timeline::DEFAULT_PLAYBACK_SPEED
}

impl RenderConfig {
    /// Load a renderer-owned gameplay UI profile and attach it to this render.
    /// Relative image/font atlas and event-log paths resolve beside the profile.
    pub fn set_ui_profile(&mut self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let path = path.as_ref();
        self.ui = RendererUiConfig::load_profile(path)?;
        self.ui.resolve_profile_resources(path);
        Ok(())
    }

    /// Load a renderer-owned watermark profile. Asset paths resolve beside it.
    pub fn set_watermark_profile(&mut self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let path = path.as_ref();
        self.watermark = crate::watermark::WatermarkConfig::load_profile(path)?;
        self.watermark.resolve_profile_resources(path);
        Ok(())
    }

    /// Load the shared CLI/GUI JSON configuration. Relative paths in the
    /// config, including UI and watermark assets, resolve beside this file.
    pub fn load_config(path: impl AsRef<std::path::Path>) -> Result<Self> {
        let path = path.as_ref();
        let bytes = std::fs::read(path)
            .with_context(|| format!("reading renderer configuration {}", path.display()))?;
        let mut config = decode_config_file(&bytes)
            .with_context(|| format!("parsing renderer configuration {}", path.display()))?;
        config.ui.migrate_legacy_empty_default();
        let base = path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .canonicalize()
            .unwrap_or_else(|_| {
                path.parent()
                    .unwrap_or_else(|| std::path::Path::new("."))
                    .to_path_buf()
            });
        config.resolve_config_paths(&base);
        config.validate()?;
        if config.ui.mode == crate::render_ui::GameplayUiMode::Custom {
            config.ui.load_external_data()?;
        }
        if config.watermark.enabled {
            config.watermark.load_external_data()?;
        }
        Ok(config)
    }

    /// Save a complete shared renderer configuration as readable JSON.
    pub fn save_config(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        self.validate()?;
        let path = path.as_ref();
        let mut document =
            serde_json::to_value(self).context("serializing renderer configuration")?;
        let object = document
            .as_object_mut()
            .context("renderer configuration must serialize as a JSON object")?;
        object.insert(
            "format".into(),
            serde_json::Value::String(CONFIG_FILE_FORMAT.into()),
        );
        object.insert(
            "schema_version".into(),
            serde_json::Value::from(CONFIG_FILE_SCHEMA_VERSION),
        );
        object.insert(
            WATERMARK_SIZE_REVISION_KEY.into(),
            serde_json::Value::from(WATERMARK_SIZE_REVISION),
        );
        let bytes = serde_json::to_vec_pretty(&document)
            .context("serializing versioned renderer configuration")?;
        write_config_atomic(path, &bytes).with_context(|| {
            format!(
                "atomically saving renderer configuration {}",
                path.display()
            )
        })
    }

    pub(crate) fn resolve_config_paths(&mut self, base: &std::path::Path) {
        fn resolve(path: &mut PathBuf, base: &std::path::Path) {
            if path.as_os_str().is_empty() || path.is_absolute() {
                return;
            }
            *path = base.join(&*path);
        }
        fn resolve_optional(path: &mut Option<PathBuf>, base: &std::path::Path) {
            if let Some(path) = path {
                resolve(path, base);
            }
        }

        resolve(&mut self.engine, base);
        resolve(&mut self.resources, base);
        resolve(&mut self.level, base);
        resolve_optional(&mut self.music, base);
        resolve_optional(&mut self.mv, base);
        resolve_optional(&mut self.output, base);
        resolve_optional(&mut self.resource_overrides.particles, base);
        resolve_optional(&mut self.resource_overrides.effects, base);
        resolve_optional(&mut self.resource_overrides.background, base);
        resolve_optional(&mut self.replay_touch.replay_path, base);
        self.ui.resolve_config_resources(base);
        self.watermark.resolve_config_resources(base);
    }

    pub(crate) fn relativize_config_paths(&mut self, base: &std::path::Path) {
        for path in [&mut self.engine, &mut self.resources, &mut self.level] {
            relativize_path(path, base);
        }
        for path in [
            &mut self.music,
            &mut self.mv,
            &mut self.output,
            &mut self.resource_overrides.particles,
            &mut self.resource_overrides.effects,
            &mut self.resource_overrides.background,
        ]
        .into_iter()
        .flatten()
        {
            relativize_path(path, base);
        }
        if let Some(path) = self.replay_touch.replay_path.as_mut() {
            relativize_path(path, base);
        }
        self.ui.relativize_config_resources(base);
        self.watermark.relativize_config_resources(base);
    }

    /// Load the engine through the same archive/directory loader used by the
    /// existing inspection and video-export paths.
    pub fn load_engine_package(&self) -> Result<formats::EnginePackage> {
        formats::load_engine(&self.engine)
    }

    pub fn validate(&self) -> Result<()> {
        self.check_fields().map_err(|error| {
            crate::render_diagnostics::tag_failure(
                crate::render_diagnostics::FailurePhase::InputValidation,
                error,
            )
        })
    }

    fn check_fields(&self) -> Result<()> {
        if self.width == 0 || self.height == 0 || self.width > 8192 || self.height > 8192 {
            bail!("render dimensions must be in 1..=8192");
        }
        if self.fps == 0 || self.fps > 240 {
            bail!("FPS must be in 1..=240");
        }
        if self.video_crf > 51 {
            bail!("H.264 video CRF must be in 0..=51");
        }
        if self
            .watch_workers
            .is_some_and(|count| !(1..=256).contains(&count))
        {
            bail!("Watch worker count must be in 1..=256");
        }
        if !self.start_time.is_finite() || self.start_time < 0.0 {
            bail!("start time must be finite and nonnegative");
        }
        if !self.duration.is_finite() || self.duration <= 0.0 {
            bail!("duration must be finite and positive");
        }
        for option in &self.level_options {
            if !option.value.is_finite() {
                bail!("Level Option {} must be finite", option.index);
            }
        }
        validate_mv_background(self.mv_background)?;
        if !self.sfx_volume.is_finite() || !(0.0..=1.0).contains(&self.sfx_volume) {
            bail!("SFX volume must be finite and in 0.0..=1.0");
        }
        if !self.bgm_volume.is_finite() || !(0.0..=1.0).contains(&self.bgm_volume) {
            bail!("BGM volume must be finite and in 0.0..=1.0");
        }
        crate::export_timeline::validate_playback_speed(self.playback_speed)?;
        self.ui.validate()?;
        self.watermark.validate()?;
        self.job_manager.validate()?;
        self.presentation.validate()?;
        self.replay_touch.validate()?;
        Ok(())
    }

    /// Compute the default MP4 output path beside a level file (`<level_dir>/<level_stem>.mp4`).
    /// Strips compound `.json.gz` suffixes so `song.json.gz` becomes `song.mp4`.
    pub fn auto_output_path_for_level(level: &std::path::Path) -> Option<PathBuf> {
        if level.as_os_str().is_empty() {
            return None;
        }
        let file_name = level.file_name()?.to_str()?;
        let stem = file_name
            .strip_suffix(".json.gz")
            .or_else(|| file_name.strip_suffix(".data.gz"))
            .or_else(|| level.file_stem().and_then(|s| s.to_str()))?;
        if stem.is_empty() {
            return None;
        }
        let parent = level
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or_else(|| std::path::Path::new("."));
        Some(parent.join(format!("{stem}.mp4")))
    }

    /// Fill empty `engine`, `resources` (when `engine` was left empty),
    /// `resource_overrides.{effects,particles,background}` (when using the
    /// active Next SEKAI skin archive and overrides were not supplied), and
    /// `output` (when `level` is set) using the active Next SEKAI Engine, Skin,
    /// and Defaults fallback and `<level_dir>/<level_stem>.mp4`. Explicit user
    /// overrides always win.
    pub fn apply_zero_setup_defaults(&mut self) -> Result<()> {
        let engine_was_empty = self.engine.as_os_str().is_empty();
        if engine_was_empty {
            if let Some(engine) = crate::nse_updater::resolve_active_nse_engine_path() {
                self.engine = engine;
            }
        }
        if self.resources.as_os_str().is_empty() && engine_was_empty {
            if let Some(skin) = crate::nse_updater::resolve_active_nse_skin_path() {
                self.resources = skin;
            }
        }
        let using_active_nse_skin = !self.resources.as_os_str().is_empty()
            && crate::nse_updater::is_active_nse_skin_path(&self.resources);
        if using_active_nse_skin {
            let needs_defaults = self.resource_overrides.effects.is_none()
                || self.resource_overrides.particles.is_none()
                || self.resource_overrides.background.is_none();
            if needs_defaults {
                if let Some(defaults) = crate::nse_updater::resolve_active_nse_defaults_path() {
                    if self.resource_overrides.effects.is_none() {
                        self.resource_overrides.effects = Some(defaults.clone());
                    }
                    if self.resource_overrides.particles.is_none() {
                        self.resource_overrides.particles = Some(defaults.clone());
                    }
                    if self.resource_overrides.background.is_none() {
                        self.resource_overrides.background = Some(defaults);
                    }
                }
            }
        }
        if self
            .output
            .as_ref()
            .is_none_or(|path| path.as_os_str().is_empty())
        {
            if let Some(output) = Self::auto_output_path_for_level(&self.level) {
                self.output = Some(output);
            }
        }
        Ok(())
    }

    /// Confirms that the engine and resources inputs exist and can be opened.
    /// Used by resource preflight, which loads only Watch resources.
    pub(crate) fn check_resource_inputs(&self) -> Result<()> {
        tag_input_failure(check_readable_inputs(&[
            ("engine", self.engine.as_path()),
            ("resources", self.resources.as_path()),
        ]))?;
        self.check_jacket_input()
    }

    /// The generated-background image, when one is chosen, must pass preflight.
    fn check_jacket_input(&self) -> Result<()> {
        match self.resource_overrides.pjsekai_jacket.as_deref() {
            Some(path) => tag_input_failure(crate::background_jacket::preflight(path)),
            None => Ok(()),
        }
    }

    /// Confirms that every export input exists and can be opened: engine,
    /// resources, level and (when BGM is enabled) music. Runs before any
    /// archive is read, so a missing or unreadable file reports the
    /// input-validation phase.
    pub(crate) fn check_input_files(&self) -> Result<()> {
        tag_input_failure(self.check_export_input_files())
    }

    fn check_export_input_files(&self) -> Result<()> {
        check_readable_inputs(&[
            ("engine", self.engine.as_path()),
            ("resources", self.resources.as_path()),
            ("level", self.level.as_path()),
        ])?;
        self.check_jacket_input()?;
        if self.layers.bgm {
            let music = self
                .music
                .as_deref()
                .context("BGM is enabled but no music file is selected")?;
            check_readable_inputs(&[("music", music)])?;
        }
        Ok(())
    }

    /// Validate the filesystem and media requirements for an MP4 export.
    /// This is intended for config-file preflight before loading an engine or
    /// starting other expensive render work.
    pub fn validate_export_inputs(&self) -> Result<()> {
        self.check_export_inputs().map_err(|error| {
            crate::render_diagnostics::tag_failure(
                crate::render_diagnostics::FailurePhase::InputValidation,
                error,
            )
        })
    }

    fn check_export_inputs(&self) -> Result<()> {
        self.validate()?;
        for (name, path) in [
            ("engine", &self.engine),
            ("resources", &self.resources),
            ("level", &self.level),
        ] {
            if path.as_os_str().is_empty() {
                bail!("{name} input is not set; choose a file for it");
            }
            if !path.is_file() {
                bail!("{name} input is missing or not a file: {}", path.display());
            }
        }
        if self.layers.bgm && self.music.as_ref().is_none_or(|path| !path.is_file()) {
            bail!("BGM is enabled: select an accessible music file or disable BGM");
        }
        self.check_jacket_input()?;
        if self
            .output
            .as_ref()
            .is_none_or(|path| path.as_os_str().is_empty())
        {
            bail!("video output path is required");
        }
        if let Some(output) = self.output.as_deref() {
            crate::output_path::reject_reserved_device_name(output)?;
        }
        if self.width % 2 != 0 || self.height % 2 != 0 {
            bail!("MP4 requires even width and height");
        }
        for (name, path) in [
            ("MV", self.mv.as_ref().filter(|_| self.mv_enabled)),
            (
                "particle resources",
                self.resource_overrides.particles.as_ref(),
            ),
            ("effect resources", self.resource_overrides.effects.as_ref()),
            (
                "background resources",
                self.resource_overrides.background.as_ref(),
            ),
        ] {
            if let Some(path) = path.filter(|path| !path.is_file()) {
                bail!("{name} input is missing or not a file: {}", path.display());
            }
        }
        Ok(())
    }

    pub(crate) fn materialized_config(&self) -> Result<Self> {
        let mut config = self.clone();
        config.ui.prepare_for_render()?;
        if config.watermark.enabled
            && config.watermark.loaded_assets.is_empty()
            && !config.watermark.assets.is_empty()
        {
            config.watermark.load_external_data()?;
        }
        config.validate()?;
        Ok(config)
    }

    /// Run the actual Watch/skin/background/particle/UI pipeline for one time.
    /// Time is aligned upward to the next frame at the configured FPS, matching
    /// the video export's global frame mapping.
    pub fn render_frame(&self, time: f64) -> Result<RenderedFrame> {
        self.render_frames(&[time])?
            .into_iter()
            .next()
            .context("single-frame renderer returned no frame")
    }

    /// Render several ordered checkpoints through one real Watch session.
    /// This avoids replaying the chart from time zero for every visual
    /// checkpoint while preserving the same global-frame and compositor path.
    pub(crate) fn render_frames(&self, times: &[f64]) -> Result<Vec<RenderedFrame>> {
        if times.is_empty() {
            bail!("at least one preview checkpoint is required");
        }
        if times.iter().any(|time| !time.is_finite() || *time < 0.0) {
            bail!("preview timestamps must be finite and nonnegative");
        }
        let config = self.materialized_config()?;
        let mut indexed_times = times
            .iter()
            .copied()
            .enumerate()
            .map(|(input_index, time)| {
                let index = (time * f64::from(config.fps)).ceil();
                if !index.is_finite() || index > crate::offline::MAX_EXPORT_FRAMES as f64 {
                    bail!("preview checkpoint exceeds the 1,000,000-frame renderer limit");
                }
                Ok((index as u64, input_index))
            })
            .collect::<Result<Vec<_>>>()?;
        indexed_times.sort_by_key(|(index, _)| *index);
        if indexed_times.windows(2).any(|pair| pair[0].0 == pair[1].0) {
            bail!("preview checkpoint times must resolve to unique global frames");
        }
        let package = config.load_engine_package()?;
        let level = formats::load_level(&config.level)?;
        let defaults: std::collections::BTreeMap<_, _> =
            package.metadata.resource_defaults().into_iter().collect();
        let selected_skin_override = config.skin.as_deref().filter(|name| !name.is_empty());
        let skin = selected_skin_override
            .or_else(|| defaults.get("skins").map(String::as_str))
            .or(package.metadata.skin_name.as_deref())
            .context("engine has no skin selection")?;
        let bundled_skin_path = if package.metadata.is_next_sekai()
            && selected_skin_override.is_none()
            && skin == formats::NEXT_SEKAI_SKIN_NAME
        {
            Some(
                formats::bundled_next_sekai_skin_path(&config.engine)
                    .context("the pinned official Next SEKAI skin bundle is missing")?,
            )
        } else {
            None
        };
        let background = defaults
            .get("backgrounds")
            .map(String::as_str)
            .or(package.metadata.background_name.as_deref());
        let effects = defaults
            .get("effects")
            .map(String::as_str)
            .or(package.metadata.effect_name.as_deref());
        let particles = defaults
            .get("particles")
            .map(String::as_str)
            .or(package.metadata.particle_name.as_deref());
        let options: Vec<_> = config
            .level_options
            .iter()
            .map(|item| (item.index, item.value))
            .collect();
        let mut session = FrameSession::new_configured_with_sources_and_watermark(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &config.resources,
            skin,
            config
                .resource_overrides
                .background_name
                .as_deref()
                .or(background),
            config.resource_overrides.effect_name.as_deref().or(effects),
            config
                .resource_overrides
                .particle_name
                .as_deref()
                .or(particles),
            config.width,
            config.height,
            config.fps,
            &options,
            config.layers.particles,
            config.ui.clone(),
            config.start_time,
            config.duration,
            config.backend,
            config.profile,
            config.trace_entity_id.is_some(),
            &config.resource_overrides,
            config.watermark.clone(),
            bundled_skin_path.as_deref(),
        )?;
        session.set_apply_engine_background_rotation(config.apply_engine_background_rotation);
        session.set_auto_play_badge(
            config
                .presentation
                .auto_play_badge
                .then_some(config.presentation.aspect_mode),
        );
        session.set_execution_mode_with_compile_policy(
            config.execution_mode,
            config.compile_sono_gcc_on_demand,
        );
        if config.experimental_vm_enabled {
            session.set_experimental_mode_enabled(true);
        }
        session
            .set_watch_compatibility(config.watch_compatibility_policy, config.watch_random_seed)?;
        session.set_parallel_updates(config.parallel_watch_updates, config.watch_workers)?;
        if config.replay_touch.enabled {
            let track = crate::replay_touch::load_replay_touch_track(&config.replay_touch)?;
            session.set_replay_touch(track, config.replay_touch.clone())?;
        }
        if let Some(path) = config.mv.as_deref().filter(|_| config.mv_enabled) {
            let first_index = indexed_times.first().unwrap().0;
            let last_index = indexed_times.last().unwrap().0;
            let start = times[indexed_times.first().unwrap().1];
            let duration = (last_index - first_index + 1) as f64 / f64::from(config.fps);
            let range = crate::offline::FrameRange::new(start, duration, config.fps)?;
            let timeline = crate::export_timeline::ExportTimeline::new(
                start,
                range,
                level.bgm_offset.unwrap_or(0.0),
            )?;
            crate::export_mv::with_hw_mv_decode_setting(config.hw_mv_decode, || {
                session.configure_mv(
                    &crate::ffmpeg::resolve()?,
                    path,
                    timeline,
                    &Default::default(),
                )
            })?;
            session.set_mv_background(config.mv_background);
        }
        let mut rendered = std::iter::repeat_with(|| None)
            .take(times.len())
            .collect::<Vec<Option<RenderedFrame>>>();
        for (frame_index, input_index) in indexed_times {
            rendered[input_index] = Some(session.render_global_frame(frame_index)?);
        }
        rendered
            .into_iter()
            .map(|frame| frame.context("renderer omitted a requested checkpoint"))
            .collect()
    }

    pub fn render_video(&self) -> Result<video_export::ExportReport> {
        self.render_video_lifecycle(Box::new(|_| {}), true, |config, sink| {
            video_export::export_config_with_progress(config, sink)
        })
    }

    pub fn render_video_controlled(
        &self,
        sink: crate::export_progress::ProgressSink,
        control: crate::export_control::ExportControl,
    ) -> Result<video_export::ExportReport> {
        self.render_video_lifecycle(sink, true, move |config, sink| {
            video_export::export_config_controlled(config, sink, control)
        })
    }

    pub(crate) fn render_video_controlled_unrecorded(
        &self,
        sink: crate::export_progress::ProgressSink,
        control: crate::export_control::ExportControl,
    ) -> Result<video_export::ExportReport> {
        self.render_video_lifecycle(sink, false, move |config, sink| {
            video_export::export_config_controlled(config, sink, control)
        })
    }

    pub fn render_video_with_progress(
        &self,
        sink: crate::export_progress::ProgressSink,
    ) -> Result<video_export::ExportReport> {
        self.render_video_lifecycle(sink, true, |config, sink| {
            video_export::export_config_with_progress(config, sink)
        })
    }

    fn render_video_lifecycle(
        &self,
        mut caller_sink: crate::export_progress::ProgressSink,
        persist_performance: bool,
        export: impl FnOnce(
            &Self,
            crate::export_progress::ProgressSink,
        ) -> Result<video_export::ExportReport>,
    ) -> Result<video_export::ExportReport> {
        use crate::notifications::RendererEventKind;

        let start = Instant::now();
        let notifications_enabled = self.notifications.has_active_route();
        let notification_config = notifications_enabled.then(|| self.notifications.clone());
        if notifications_enabled {
            crate::notifications::emit(
                &self.notifications,
                self.notification_event(RendererEventKind::RenderStarted),
            );
        }
        let progress_event_values = (notifications_enabled
            && self
                .notifications
                .routes_event(RendererEventKind::RenderProgress)
            && self.notifications.progress_mode != crate::notifications::ProgressMode::Disabled)
            .then(|| {
                self.notification_event(RendererEventKind::RenderProgress)
                    .values
            });
        let progress_start = start;
        let latest_phase = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
        let phase_state = latest_phase.clone();
        let mut last_progress = 0_u8;
        let mut last_progress_time = Duration::ZERO;
        let sink = Box::new(move |progress: crate::export_progress::ExportProgress| {
            if let Ok(mut phase) = phase_state.lock() {
                *phase = Some(format!("{:?}", progress.phase));
            }
            caller_sink(progress.clone());
            let Some(notification_config) = notification_config.as_ref() else {
                return;
            };
            if progress_event_values.is_none() {
                return;
            }
            if progress.phase != crate::export_progress::ExportPhase::Rendering {
                return;
            }
            let Some(percentage) = progress.percentage else {
                return;
            };
            let percent = percentage.round().clamp(0.0, 100.0) as u8;
            let elapsed = progress_start.elapsed();
            if !notification_config.progress_due(
                percent,
                elapsed,
                last_progress,
                last_progress_time,
            ) {
                return;
            }
            last_progress = percent;
            last_progress_time = elapsed;
            let mut event = crate::notifications::RendererEvent {
                kind: RendererEventKind::RenderProgress,
                values: progress_event_values.clone().unwrap_or_default(),
            };
            event.values.insert("progress".into(), percent.to_string());
            event.values.insert(
                "completed_frames".into(),
                progress.completed_frames.to_string(),
            );
            if let Some(total) = progress.total_frames {
                event.values.insert("frame_count".into(), total.to_string());
            }
            event.values.insert(
                "render_time".into(),
                format!("{:.2}", progress.elapsed_seconds),
            );
            crate::notifications::emit(notification_config, event);
        });

        let mut result = self
            .materialized_config()
            .and_then(|config| export(&config, sink));
        if persist_performance {
            if let Ok(report) = result.as_mut() {
                if let Err(error) = crate::performance::PerformanceStore::open_default()
                    .and_then(|store| store.save(&report.performance))
                {
                    eprintln!("warning: could not persist performance history: {error:#}");
                }
                if let Err(error) = crate::render_diagnostics::RenderDiagnosticStore::open_default()
                    .and_then(|store| store.save(&report.diagnostics))
                {
                    eprintln!("warning: could not persist render diagnostic: {error:#}");
                }
            } else if let Err(error) = &result {
                let error_chain = error.chain().map(ToString::to_string).collect::<Vec<_>>();
                let cancelled = error.is::<crate::export_control::Cancelled>();
                let phase = crate::render_diagnostics::failure_phase_label(
                    error,
                    latest_phase.lock().ok().and_then(|phase| phase.clone()),
                );
                let diagnostic = crate::render_diagnostics::RenderDiagnosticRecord::from_failure(
                    format!(
                        "diagnostic-failure-{}",
                        std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_nanos()
                    ),
                    None,
                    self,
                    phase,
                    Some(if cancelled { "cancelled" } else { "renderer" }.into()),
                    &error_chain,
                    if cancelled {
                        crate::render_diagnostics::DiagnosticOutcome::Cancelled
                    } else {
                        crate::render_diagnostics::DiagnosticOutcome::Failed
                    },
                );
                if let Err(persist_error) =
                    crate::render_diagnostics::RenderDiagnosticStore::open_default()
                        .and_then(|store| store.save(&diagnostic))
                {
                    eprintln!(
                        "warning: could not persist failed render diagnostic: {persist_error:#}"
                    );
                }
            }
        }
        let elapsed = format!("{:.2}", start.elapsed().as_secs_f64());
        if notifications_enabled {
            match &result {
                Ok(report) => {
                    let mut event = self.notification_event(RendererEventKind::RenderCompleted);
                    event.values.insert("render_time".into(), elapsed.clone());
                    event.values.insert("total_time".into(), elapsed);
                    event.values.insert(
                        "duration".into(),
                        format!("{:.3}", report.timeline.duration),
                    );
                    event
                        .values
                        .insert("frame_count".into(), report.submitted_frames.to_string());
                    event.values.insert(
                        "completed_frames".into(),
                        report.submitted_frames.to_string(),
                    );
                    crate::notifications::emit(&self.notifications, event);
                }
                Err(error) => {
                    let event = self
                        .notification_event(RendererEventKind::RenderFailed)
                        .with("error", format!("{error:#}"))
                        .with("render_time", elapsed.clone())
                        .with("total_time", elapsed);
                    crate::notifications::emit(&self.notifications, event);
                }
            }
        }
        result
    }

    pub(crate) fn render_video_unrecorded(&self) -> Result<video_export::ExportReport> {
        self.render_video_lifecycle(Box::new(|_| {}), false, |config, sink| {
            video_export::export_config_with_progress(config, sink)
        })
    }

    fn notification_event(
        &self,
        kind: crate::notifications::RendererEventKind,
    ) -> crate::notifications::RendererEvent {
        use crate::notifications::RendererEvent;
        let file_label = |path: &std::path::Path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| path.to_str().unwrap_or_default())
                .to_owned()
        };
        let execution_mode = match self.execution_mode {
            crate::sono_gcc::WatchExecutionMode::Interpreter => "Sono VM / Interpreter",
            crate::sono_gcc::WatchExecutionMode::SonoGcc => "Sono-GCC",
        };
        let mut event = RendererEvent::new(kind)
            .with("engine", file_label(&self.engine))
            .with("chart", file_label(&self.level))
            .with(
                "output",
                self.output
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default(),
            )
            .with(
                "output_path",
                self.output
                    .as_deref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_default(),
            )
            .with("execution_mode", execution_mode)
            .with("width", self.width)
            .with("height", self.height)
            .with("FPS", self.fps)
            .with("resolution", format!("{}x{}", self.width, self.height))
            .with("duration", format!("{:.3}", self.duration));
        if self.whole_chart {
            event.values.insert("duration".into(), "whole chart".into());
        }
        event
    }
}

fn decode_config_file(bytes: &[u8]) -> Result<RenderConfig> {
    let mut document: serde_json::Value = serde_json::from_slice(bytes)?;
    let version = strip_optional_flat_schema(
        &mut document,
        CONFIG_FILE_FORMAT,
        CONFIG_FILE_SCHEMA_VERSION,
        "renderer configuration",
    )?;
    let current_size = document
        .as_object_mut()
        .and_then(|object| object.remove(WATERMARK_SIZE_REVISION_KEY))
        .is_some();
    let mut config: RenderConfig = serde_json::from_value(document)?;
    // Only files the application saved (they carry the schema marker); a size
    // written by hand in an unmarked file is kept.
    if version > 0 && !current_size {
        config.watermark.attribution.font_size =
            crate::watermark::AttributionConfig::default().font_size;
    }
    Ok(config)
}

/// Remove a flat JSON document's optional format/version markers and validate
/// them. Markerless files are the legacy schema zero representation.
pub(crate) fn strip_optional_flat_schema(
    document: &mut serde_json::Value,
    expected_format: &str,
    current_version: u32,
    label: &str,
) -> Result<u32> {
    let object = document
        .as_object_mut()
        .with_context(|| format!("{label} must be a JSON object"))?;
    let format = object.remove("format");
    let version = object.remove("schema_version");
    match (format, version) {
        (None, None) => Ok(0),
        (Some(format), Some(version)) => {
            let format = format
                .as_str()
                .with_context(|| format!("{label} format marker must be a string"))?;
            if format != expected_format {
                bail!("unsupported {label} format {format:?}");
            }
            let version = version
                .as_u64()
                .and_then(|version| u32::try_from(version).ok())
                .with_context(|| format!("{label} schema_version must be a nonnegative integer"))?;
            if version > current_version {
                bail!("{label} schema {version} is newer than supported schema {current_version}");
            }
            Ok(version)
        }
        (Some(_), None) | (None, Some(_)) => {
            bail!("{label} has an incomplete format/schema marker")
        }
    }
}

pub(crate) fn write_config_atomic(path: &std::path::Path, bytes: &[u8]) -> Result<()> {
    use std::io::Write;

    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    std::fs::create_dir_all(parent)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".renderer-config-")
        .suffix(".tmp")
        .tempfile_in(parent)?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    temp.persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("atomically replacing {}", path.display()))?;
    #[cfg(unix)]
    std::fs::File::open(parent)?.sync_all()?;
    Ok(())
}

pub(crate) fn relativize_path(path: &mut std::path::PathBuf, base: &std::path::Path) {
    if !path.is_absolute() {
        return;
    }
    let resolved_base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    let resolved_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    if let Ok(relative) = resolved_path.strip_prefix(&resolved_base) {
        *path = relative.to_path_buf();
    }
}

impl Default for RenderConfig {
    fn default() -> Self {
        Self {
            engine: PathBuf::new(),
            resources: PathBuf::new(),
            level: PathBuf::new(),
            skin: None,
            music: None,
            mv: None,
            mv_enabled: default_mv_enabled(),
            mv_background: default_mv_background(),
            apply_engine_background_rotation: false,
            resource_overrides: ResourceOverrides::default(),
            output: None,
            start_time: 0.0,
            duration: default_duration(),
            whole_chart: false,
            fps: default_fps(),
            width: default_width(),
            height: default_height(),
            video_crf: default_video_crf(),
            video_preset: VideoPreset::default(),
            level_options: Vec::new(),
            trace_entity_id: None,
            layers: RenderLayers::default(),
            sfx_volume: default_sfx_volume(),
            bgm_volume: default_bgm_volume(),
            playback_speed: default_playback_speed(),
            audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
            direct_gpu_encode: true,
            hw_mv_decode: true,
            hw_video_encode: true,
            packed_gpu_readback: true,
            ffmpeg_filter_threads: true,
            ui: RendererUiConfig::reference_default(),
            watermark: crate::watermark::WatermarkConfig::default(),
            notifications: crate::notifications::NotificationConfig::default(),
            job_manager: crate::job_config::JobManagerConfig::default(),
            backend: RenderBackend::default(),
            execution_mode: crate::sono_gcc::WatchExecutionMode::default(),
            watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::default(),
            watch_random_seed: default_watch_random_seed(),
            parallel_watch_updates: default_parallel_watch_updates(),
            watch_workers: None,
            compile_sono_gcc_on_demand: default_compile_sono_gcc_on_demand(),
            experimental_vm_enabled: false,
            profile: false,
            profile_frames: false,
            validate_determinism: false,
            concurrent_sfx_prepass: default_concurrent_sfx_prepass(),
            frame_pipeline: default_frame_pipeline(),
            presentation: crate::chart_presentation::ChartPresentationConfig::default(),
            replay_touch: crate::replay_touch::ReplayTouchOverlayConfig::default(),
        }
    }
}

#[cfg(test)]
#[path = "render/tests.rs"]
mod tests;

fn tag_input_failure(result: Result<()>) -> Result<()> {
    result.map_err(|error| {
        crate::render_diagnostics::tag_failure(
            crate::render_diagnostics::FailurePhase::InputValidation,
            error,
        )
    })
}

/// Each named input must be set, a regular file, and openable for reading.
fn check_readable_inputs(inputs: &[(&str, &std::path::Path)]) -> Result<()> {
    for (name, path) in inputs {
        if path.as_os_str().is_empty() {
            bail!("{name} input is not set; choose a file for it");
        }
        if !path.is_file() {
            bail!("{name} input is missing or not a file: {}", path.display());
        }
        std::fs::File::open(path)
            .with_context(|| format!("{name} input is not readable: {}", path.display()))?;
    }
    Ok(())
}
