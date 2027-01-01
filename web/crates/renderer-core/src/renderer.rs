use crate::{
    browser_formats::{self, BrowserAssets},
    formats::{BackgroundAssets, EnginePackage, LevelData, SkinAssets},
    runtime::{
        AudioEffectEvent, DisplayList, ScheduledEffect, ScheduledLoopedEffect,
        ScheduledLoopedEffectStop,
    },
    skin_render_mode::SkinRenderMode,
    watch_runtime::{
        checkpoint::{
            WatchCheckpointStore, DEFAULT_CHECKPOINT_INTERVAL_FRAMES, DEFAULT_CHECKPOINT_MAX_BYTES,
            DEFAULT_CHECKPOINT_MAX_ENTRIES,
        },
        FrameReport, WatchRuntime, WatchRuntimeCheckpoint,
    },
};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const MAX_FRAME_INDEX: u32 = 1_000_000;
const MAX_DIMENSION: u32 = 4096;
const MAX_PIXELS: u64 = 16_777_216;
const WATERMARK_TEXTURE_ID: u32 = 1_000_001;
/// AUTO-PLAY badge texture (NF-06); below the watermark range so ids never collide.
const AUTO_PLAY_BADGE_TEXTURE_ID: u32 = 1_000_000;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UnsupportedFeature {
    WatchAudioEffectPlaybackAndMixing,
    RuntimeUiComposition,
    WebGpu,
}

/// Backend-independent output from one authoritative Watch evaluation.
/// Draw commands, ordered layers, texture references, and runtime transforms
/// are shared inputs for the current CPU rasterizer and a future GPU backend.
#[derive(Debug, Clone)]
pub struct FramePacket {
    pub frame_index: u32,
    pub time_seconds: f64,
    pub display_list: DisplayList,
    pub particle_draws: Vec<crate::particles::ParticleSpriteDraw>,
    pub layers: Vec<FrameLayer>,
    pub runtime_skin_transform: [f64; 16],
    pub runtime_particle_transform: [f64; 16],
    pub runtime_background_quad: [f64; 8],
    pub report: FrameReport,
    pub ui_state: Option<crate::render_ui::UiFrameState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameLayerKind {
    Background,
    Skin,
    Particles,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameTextureRef {
    Background,
    SkinAtlas,
    ParticleAtlas,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct FrameLayer {
    pub kind: FrameLayerKind,
    pub texture: FrameTextureRef,
}

#[derive(Debug, Clone)]
pub struct RenderedFrame {
    pub width: u32,
    pub height: u32,
    pub rgb: Vec<u8>,
    pub packet: FramePacket,
    pub unsupported: Vec<UnsupportedFeature>,
}

/// The bundled Next SEKAI defaults archive plus the bundled engine's default item names.
struct BundledDefaultsState {
    archive: Vec<u8>,
    engine_names: Vec<(String, String)>,
}

struct ResumePoint {
    frame_index: u32,
    time_seconds: f64,
    runtime: WatchRuntimeCheckpoint,
    report: FrameReport,
}

pub struct BrowserRenderer {
    engine: Option<EnginePackage>,
    level: Option<LevelData>,
    assets: Option<BrowserAssets>,
    bundled_nse_skin: Option<std::sync::Arc<SkinAssets>>,
    /// The Next SEKAI defaults archive and the item names the bundled Next SEKAI engine declares,
    /// kept so a category can be loaded from them by a "Next SEKAI default" choice.
    bundled_defaults: Option<BundledDefaultsState>,
    runtime: Option<WatchRuntime<'static>>,
    runtime_fps: Option<u32>,
    runtime_aspect_ratio: Option<f64>,
    runtime_last_frame: Option<u32>,
    runtime_last_time: Option<f64>,
    /// Exact-frame checkpoints for backward seeks. Valid only while
    /// `runtime_exact_history` holds (see `evaluate_frame_inner`).
    checkpoints: WatchCheckpointStore,
    checkpoint_restores: u64,
    /// Report of `runtime_last_frame`, so asking for that frame again steps nothing.
    last_report: Option<FrameReport>,
    /// Where playback stopped, kept apart from the seek checkpoints so that it is never
    /// thinned out and survives a background pass moving the runtime elsewhere.
    resume_point: Option<ResumePoint>,
    /// The runtime before its first frame. A seek to before every checkpoint restores
    /// it, which keeps the runtime instance and therefore the checkpoints.
    origin: Option<WatchRuntimeCheckpoint>,
    /// True while every Watch step since the runtime was created came from
    /// exact frame stepping, so each checkpoint equals a fresh replay prefix.
    runtime_exact_history: bool,
    option_overrides: Vec<(usize, f64)>,
    last_summary: Option<FrameSummary>,
    last_audio_events: Vec<FrameAudioEvents>,
    presentation: Option<crate::browser_presentation::BrowserPresentation>,
    presentation_revision: u64,
    chart_presentation: crate::chart_presentation::ChartPresentationConfig,
    mv_background: Option<BackgroundAssets>,
    mv_background_revision: u64,
    mv_enabled: bool,
    mv_follow_runtime_background: bool,
    has_explicit_background_override: bool,
    diagnostics_enabled: bool,
    watermark: crate::watermark::WatermarkConfig,
    /// Browser-inserted watermark images (`insert_watermark_asset`), keyed by asset id.
    watermark_assets: BTreeMap<String, std::sync::Arc<crate::render_ui::UiBitmap>>,
    /// Bumped whenever watermark textures change, so the GPU re-uploads them.
    watermark_revision: u32,
    skin_rgba_sha1: Option<String>,
    background_rgba_sha1: Option<String>,
    particle_rgba_sha1: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchCheckpointStats {
    pub entries: usize,
    pub bytes: usize,
    pub restores: u64,
    /// Frame indices of retained checkpoints, ascending.
    pub frames: Vec<u32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameSummary {
    pub frame_index: u32,
    pub time_seconds: f64,
    pub entities: usize,
    pub active_entities: usize,
    pub skin_draws: usize,
    pub draw_sha1: String,
    pub skin_rgba_sha1: String,
    pub background_rgba_sha1: Option<String>,
    pub runtime_skin_transform: [f64; 16],
    pub runtime_background_quad: [f64; 8],
    pub particle_instances: usize,
    pub particle_instance_sha1: String,
    pub particle_draws: usize,
    pub particle_draw_sha1: String,
    pub particle_draw_corners_sha1: String,
    pub particle_draw_alpha_sha1: String,
    pub particle_draw_sprite_color_sha1: String,
    pub particle_draw_order_sha1: String,
    pub particle_rgba_sha1: Option<String>,
    pub runtime_particle_transform: [f64; 16],
    pub audio_effect_events: usize,
    pub vm_evaluations: u64,
    pub unsupported: Vec<UnsupportedFeature>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FrameAudioEvents {
    pub frame_index: u32,
    pub time_seconds: f64,
    pub events: Vec<AudioEffectEvent>,
    pub scheduled: Vec<ScheduledEffect>,
    pub loop_starts: Vec<ScheduledLoopedEffect>,
    pub loop_stops: Vec<ScheduledLoopedEffectStop>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EffectClipBinding {
    pub id: i64,
    pub name: String,
    pub available: bool,
}

impl Default for BrowserRenderer {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserRenderer {
    pub fn chart_end_evidence(&self, width: u32, height: u32) -> Result<serde_json::Value> {
        ensure!(
            width > 0 && height > 0,
            "invalid chart discovery dimensions"
        );
        let engine = self.engine.as_ref().context("load engine first")?;
        let level = self.level.as_ref().context("load level first")?;
        let assets = self.assets.as_ref().context("load resources first")?;
        let mut runtime = create_runtime(
            engine,
            level,
            assets,
            width as f64 / height as f64,
            &self.option_overrides,
            self.diagnostics_enabled,
        )?;
        crate::browser_export_end::evidence(&mut runtime, &engine.watch)
    }
    pub fn new() -> Self {
        Self {
            engine: None,
            level: None,
            assets: None,
            bundled_nse_skin: None,
            bundled_defaults: None,
            runtime: None,
            runtime_fps: None,
            runtime_aspect_ratio: None,
            runtime_last_frame: None,
            runtime_last_time: None,
            checkpoints: WatchCheckpointStore::new(
                DEFAULT_CHECKPOINT_INTERVAL_FRAMES,
                DEFAULT_CHECKPOINT_MAX_ENTRIES,
                DEFAULT_CHECKPOINT_MAX_BYTES,
            ),
            checkpoint_restores: 0,
            last_report: None,
            resume_point: None,
            origin: None,
            runtime_exact_history: false,
            option_overrides: Vec::new(),
            last_summary: None,
            last_audio_events: Vec::new(),
            presentation: None,
            presentation_revision: 0,
            chart_presentation: Default::default(),
            mv_background: None,
            mv_background_revision: 0,
            mv_enabled: false,
            mv_follow_runtime_background: false,
            has_explicit_background_override: false,
            diagnostics_enabled: false,
            watermark: crate::watermark::WatermarkConfig::default(),
            watermark_assets: BTreeMap::new(),
            watermark_revision: 0,
            skin_rgba_sha1: None,
            background_rgba_sha1: None,
            particle_rgba_sha1: None,
        }
    }

    /// Replace the selected MV texture with one timestamped RGBA frame.
    /// Only the current decoded frame is retained; gameplay and HUD layers are
    /// rasterized afterward by the same CPU or WebGPU scene path.
    pub fn set_mv_frame_rgba(
        &mut self,
        width: u32,
        height: u32,
        rgba: &[u8],
        brightness_percent: f64,
    ) -> Result<()> {
        ensure!(
            width > 0 && height > 0 && width <= MAX_DIMENSION && height <= MAX_DIMENSION,
            "MV frame dimensions must be between 1 and {MAX_DIMENSION}"
        );
        ensure!(
            u64::from(width) * u64::from(height) <= MAX_PIXELS,
            "MV frame exceeds the browser pixel limit"
        );
        let expected = usize::try_from(u64::from(width) * u64::from(height) * 4)?;
        ensure!(
            rgba.len() == expected,
            "MV frame RGBA length does not match its dimensions"
        );
        ensure!(
            brightness_percent.is_finite() && (0.0..=200.0).contains(&brightness_percent),
            "MV brightness must be between 0 and 200 percent"
        );

        let mut pixels = rgba.to_vec();
        for pixel in pixels.chunks_exact_mut(4) {
            for channel in &mut pixel[..3] {
                *channel = (f64::from(*channel) * brightness_percent / 100.0)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            // MV is an opaque background. Source alpha must not blend with
            // notes or make the gameplay layer translucent.
            pixel[3] = 255;
        }
        self.mv_enabled = true;
        self.mv_background = Some(BackgroundAssets {
            width,
            height,
            rgba: pixels,
            data: crate::formats::BackgroundData {
                aspect_ratio: None,
                fit: "contain".to_owned(),
                color: "#000".to_owned(),
                scale_x: None,
                scale_y: None,
            },
            configuration: crate::formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".to_owned(),
            },
        });
        self.mv_background_revision = self.mv_background_revision.wrapping_add(1);
        Ok(())
    }

    /// Register GPU-resident MV dimensions without allocating a CPU RGBA buffer.
    /// The external texture is uploaded directly by WebGPU, while `texture_info`
    /// and `background_for_packet` continue to report exact MV geometry.
    pub fn set_mv_frame_metadata(&mut self, width: u32, height: u32) -> Result<()> {
        ensure!(
            width > 0 && height > 0 && width <= MAX_DIMENSION && height <= MAX_DIMENSION,
            "MV frame dimensions must be between 1 and {MAX_DIMENSION}"
        );
        ensure!(
            u64::from(width) * u64::from(height) <= MAX_PIXELS,
            "MV frame exceeds the browser pixel limit"
        );
        if matches!(
            self.mv_background.as_ref(),
            Some(bg) if bg.width == width && bg.height == height && bg.rgba.is_empty()
        ) {
            return Ok(());
        }
        let dims_changed = !matches!(
            self.mv_background.as_ref(),
            Some(bg) if bg.width == width && bg.height == height
        );
        self.mv_enabled = true;
        self.mv_background = Some(BackgroundAssets {
            width,
            height,
            rgba: Vec::new(),
            data: crate::formats::BackgroundData {
                aspect_ratio: None,
                fit: "contain".to_owned(),
                color: "#000".to_owned(),
                scale_x: None,
                scale_y: None,
            },
            configuration: crate::formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".to_owned(),
            },
        });
        if dims_changed {
            self.mv_background_revision = self.mv_background_revision.wrapping_add(1);
        }
        Ok(())
    }

    pub fn clear_mv_frame(&mut self) {
        self.mv_background = None;
        self.mv_background_revision = self.mv_background_revision.wrapping_add(1);
    }

    /// Turn the MV layer off, so the resource background draws again. `clear_mv_frame`
    /// keeps the layer on: a chart time outside the video stays black.
    pub fn disable_mv(&mut self) {
        if self.mv_enabled || self.mv_background.is_some() {
            self.clear_mv_frame();
            self.mv_enabled = false;
        }
    }

    #[cfg(test)]
    pub(crate) fn set_mv_enabled(&mut self, enabled: bool) {
        self.mv_enabled = enabled;
    }

    #[cfg(test)]
    pub(crate) fn set_explicit_background_override(&mut self, enabled: bool) {
        self.has_explicit_background_override = enabled;
    }

    pub fn set_mv_follow_runtime_background(&mut self, enabled: bool) -> Result<()> {
        if enabled {
            ensure!(
                self.assets
                    .as_ref()
                    .and_then(|assets| assets.background.as_ref())
                    .is_some(),
                "Runtime Background following requires a selected Sonolus background"
            );
        }
        self.mv_follow_runtime_background = enabled;
        Ok(())
    }

    /// Experimental: the loaded engine's callbacks as a WebAssembly module,
    /// exporting one `cb_<entry node>` function per compiled callback.
    #[cfg(target_arch = "wasm32")]
    pub fn jit_module(&self) -> Option<Vec<u8>> {
        use crate::watch_wasm_jit::{compile_watch_callbacks_with_mode, CompileMode};
        let watch = &self.engine.as_ref()?.watch;
        Some(compile_watch_callbacks_with_mode(watch, CompileMode::WithHostImports).wasm_bytes)
    }

    pub fn load_engine(&mut self, bytes: &[u8]) -> Result<()> {
        #[cfg(target_arch = "wasm32")]
        crate::runtime::jit_bridge::reset();
        self.engine = Some(browser_formats::load_engine(bytes)?);
        self.assets = None;
        self.option_overrides.clear();
        self.reset_runtime();
        self.last_summary = None;
        Ok(())
    }

    /// Decode and retain the pinned NxSk atlas once for NSE default-skin use.
    /// The same Arc is reused across resource loads without copying its pixels.
    pub fn load_next_sekai_skin(&mut self, bytes: &[u8]) -> Result<()> {
        let skin = browser_formats::load_skin_archive(bytes, crate::formats::NEXT_SEKAI_SKIN_NAME)?;
        self.bundled_nse_skin = Some(skin);
        Ok(())
    }

    /// Retain the bundled Next SEKAI defaults archive and the item names of the bundled Next SEKAI engine
    /// (`engine_bytes`), for categories chosen as "Next SEKAI default". Names never come from the selected engine.
    pub fn load_next_sekai_defaults(&mut self, bytes: &[u8], engine_bytes: &[u8]) -> Result<()> {
        browser_formats::validate_bundled_defaults(bytes)?;
        let engine = browser_formats::load_engine(engine_bytes)
            .context("the bundled Next SEKAI engine could not be read for its default names")?;
        if !engine.metadata.is_next_sekai() {
            anyhow::bail!("the bundled engine is not the Next SEKAI engine, so its default names are unknown");
        }
        self.bundled_defaults = Some(BundledDefaultsState {
            archive: bytes.to_vec(),
            engine_names: engine.metadata.resource_defaults(),
        });
        Ok(())
    }

    pub fn load_level(&mut self, bytes: &[u8]) -> Result<()> {
        self.level = Some(browser_formats::load_level(bytes)?);
        if let Some(presentation) = &mut self.presentation {
            presentation
                .config
                .prepare_scoring_for_level(self.level.as_ref().unwrap());
        }
        self.reset_runtime();
        self.last_summary = None;
        Ok(())
    }

    pub fn load_resources(&mut self, bytes: &[u8]) -> Result<()> {
        self.load_resources_with_skin_name(bytes, None)
    }

    pub fn load_resources_with_skin_name(
        &mut self,
        bytes: &[u8],
        skin_name_override: Option<&str>,
    ) -> Result<()> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine before its resources")?;
        let assets = browser_formats::load_resources_with_nse_skin(
            engine,
            bytes,
            skin_name_override,
            self.bundled_nse_skin.as_ref(),
        )?;
        self.install_resource_assets(assets);
        Ok(())
    }

    /// Load a custom archive with an explicit choice per category. Each value
    /// is "" (engine default), "none" (load nothing; the skin rejects it), or an
    /// item name. Explicit names always come from `bytes`, never the bundled skin.
    pub fn load_resources_with_selection(
        &mut self,
        bytes: &[u8],
        skin: &str,
        background: &str,
        effect: &str,
        particle: &str,
    ) -> Result<()> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine before its resources")?;
        let selection =
            browser_formats::ResourceSelection::from_wire(skin, background, effect, particle);
        let bundled = self.bundled_defaults.as_ref().map(|state| browser_formats::BundledDefaults {
            archive: &state.archive,
            engine_names: &state.engine_names,
        });
        let assets = browser_formats::load_resources_selected_with_defaults(
            engine,
            bytes,
            selection,
            self.bundled_nse_skin.as_ref(),
            bundled,
        )?;
        self.install_resource_assets(assets);
        Ok(())
    }

    /// Generate the opt-in jacket background from a square PNG or JPEG and use it as
    /// the background image of the loaded resources. The asset bytes are the four
    /// bundled PNGs (base, side mask, blend mask, frame). The caller re-applies it after
    /// each resource load; a reload without it restores the selected background.
    #[cfg(feature = "pjsekai-background")]
    pub fn set_pjsekai_background(
        &mut self,
        assets: crate::background_gen::BackgroundAssetBytes<'_>,
        jacket: &[u8],
    ) -> Result<()> {
        let generated = crate::background_gen::generate(&assets, jacket)?;
        self.install_generated_background(crate::background_gen::BackgroundStyle::V1, &generated);
        Ok(())
    }

    /// Generate the v3 (new UI) jacket background from the seven bundled v3 PNG layers and a
    /// square PNG or JPEG jacket, then use it as the background image. Same caller contract
    /// as [`Self::set_pjsekai_background`].
    #[cfg(feature = "pjsekai-background")]
    pub fn set_pjsekai_background_v3(
        &mut self,
        assets: crate::background_gen::BackgroundV3AssetBytes<'_>,
        jacket: &[u8],
    ) -> Result<()> {
        let generated = crate::background_gen::generate_v3(&assets, jacket)?;
        self.install_generated_background(crate::background_gen::BackgroundStyle::V3, &generated);
        Ok(())
    }

    /// Put a generated image in place of the loaded background, then reset the runtime.
    #[cfg(feature = "pjsekai-background")]
    fn install_generated_background(
        &mut self,
        style: crate::background_gen::BackgroundStyle,
        generated: &crate::background_gen::GeneratedBackground,
    ) {
        if let Some(loaded) = self.assets.as_mut() {
            apply_generated_background(&mut loaded.background, style, generated);
        }
        if self.diagnostics_enabled {
            self.background_rgba_sha1 = self
                .assets
                .as_ref()
                .and_then(|loaded| loaded.background.as_ref())
                .map(|background| sha1_hex(&background.rgba));
        }
        self.reset_runtime();
        self.last_summary = None;
    }

    /// Engine metadata default names per category, as a JSON object. Absent
    /// categories are omitted.
    pub fn engine_resource_defaults_json(&self) -> Result<String> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine before reading its resource defaults")?;
        let defaults: std::collections::BTreeMap<String, String> =
            engine.metadata.resource_defaults().into_iter().collect();
        serde_json::to_string(&defaults).context("encoding engine resource defaults")
    }

    fn install_resource_assets(&mut self, assets: BrowserAssets) {
        self.skin_rgba_sha1 = self
            .diagnostics_enabled
            .then(|| sha1_hex(&assets.skin.rgba));
        self.background_rgba_sha1 = self
            .diagnostics_enabled
            .then(|| {
                assets
                    .background
                    .as_ref()
                    .map(|background| sha1_hex(&background.rgba))
            })
            .flatten();
        self.particle_rgba_sha1 = self
            .diagnostics_enabled
            .then(|| {
                assets
                    .particles
                    .as_ref()
                    .map(|particles| sha1_hex(&particles.rgba))
            })
            .flatten();
        self.assets = Some(assets);
        self.reset_runtime();
        self.last_summary = None;
    }

    /// Diagnostic view of the seek checkpoint store for the current runtime.
    pub fn checkpoint_stats(&self) -> WatchCheckpointStats {
        WatchCheckpointStats {
            entries: self.checkpoints.len(),
            bytes: self.checkpoints.total_bytes(),
            restores: self.checkpoint_restores,
            frames: self.checkpoints.frame_indices(),
        }
    }

    pub fn last_summary(&self) -> Option<&FrameSummary> {
        self.last_summary.as_ref()
    }

    pub fn set_diagnostics_enabled(&mut self, enabled: bool) {
        self.diagnostics_enabled = enabled;
        if let Some(runtime) = &mut self.runtime {
            runtime.set_vm_accounting(enabled);
        }
    }

    pub fn set_watermark_enabled(&mut self, enabled: bool) -> Result<()> {
        let mut next = self.watermark.clone();
        next.enabled = enabled;
        self.install_watermark(next)
    }

    pub fn set_watermark_config(
        &mut self,
        config: crate::watermark::WatermarkConfig,
    ) -> Result<()> {
        self.install_watermark(config)
    }

    /// Store a PNG watermark image under `id` (1..=4096 px, at most 8 MiB). Replacing an id
    /// drops the previous bitmap; the GPU picks up the new one through the texture revision.
    pub fn insert_watermark_asset(&mut self, id: &str, bytes: &[u8]) -> Result<()> {
        let bitmap = crate::watermark::decode_watermark_asset(id, bytes)?;
        let mut next = self.watermark.clone();
        next.assets.insert(id.to_owned(), std::path::PathBuf::from(id));
        self.watermark_assets
            .insert(id.to_owned(), std::sync::Arc::new(bitmap));
        self.watermark = next;
        self.sync_watermark_assets();
        Ok(())
    }

    /// Drop a watermark image. Refused while the moving watermark draws it.
    pub fn remove_watermark_asset(&mut self, id: &str) -> Result<()> {
        if let crate::watermark::WatermarkContent::Image { asset, .. } = &self.watermark.moving.content {
            anyhow::ensure!(
                !(self.watermark.moving.enabled && asset == id),
                "watermark image {id:?} is used by the moving watermark; choose another image or text first"
            );
        }
        self.watermark_assets.remove(id);
        self.watermark.assets.remove(id);
        self.sync_watermark_assets();
        Ok(())
    }

    /// Validate `next`, then make it the active configuration. Browser-held images are carried
    /// over, because a `WatermarkConfig` JSON document never contains their bitmaps.
    fn install_watermark(&mut self, mut next: crate::watermark::WatermarkConfig) -> Result<()> {
        for id in self.watermark_assets.keys() {
            next.assets
                .entry(id.clone())
                .or_insert_with(|| std::path::PathBuf::from(id));
        }
        next.validate()?;
        if next.effective_moving_enabled() {
            if let crate::watermark::WatermarkContent::Image { asset, .. } = &next.moving.content {
                anyhow::ensure!(
                    self.watermark_assets.contains_key(asset),
                    "watermark image {asset:?} is not loaded; choose the image file first"
                );
            }
        }
        self.watermark = next;
        self.sync_watermark_assets();
        Ok(())
    }

    /// Rebuild the watermark bitmap table: browser images plus the Noto moving-text bitmap
    /// when that text is drawn. Every change bumps the texture revision.
    fn sync_watermark_assets(&mut self) {
        self.watermark_revision = self.watermark_revision.wrapping_add(1);
        let mut loaded: BTreeMap<String, std::sync::Arc<crate::render_ui::UiBitmap>> = self
            .watermark_assets
            .iter()
            .map(|(id, bitmap)| (id.clone(), std::sync::Arc::clone(bitmap)))
            .collect();
        if self.watermark.effective_moving_enabled()
            && self.watermark.moving.font.is_none()
            && crate::watermark::noto_moving_text_available()
        {
            if let crate::watermark::WatermarkContent::Text { text } = &self.watermark.moving.content {
                let size = self.watermark.moving.font_size;
                if let Some(bitmap) = crate::watermark::default_watermark_text_bitmap(text, size) {
                    loaded.insert(crate::watermark::moving_text_asset_key(text, size), bitmap);
                }
            }
        }
        self.watermark.loaded_assets = loaded;
    }

    /// Select one of the four shared watermark modes (`default`, `custom_with_default`,
    /// `custom_only`, `none`). Only visibility switches change; custom content is kept.
    pub fn set_watermark_mode(&mut self, mode: &str) -> Result<()> {
        let mode = crate::watermark::WatermarkMode::parse(mode)
            .with_context(|| format!("unknown watermark mode {mode:?}"))?;
        let mut next = self.watermark.clone();
        next.set_mode(mode);
        self.install_watermark(next)
    }

    pub fn set_watermark_config_json(&mut self, json: &str) -> Result<()> {
        let config: crate::watermark::WatermarkConfig =
            serde_json::from_str(json).context("parsing watermark config JSON")?;
        self.set_watermark_config(config)
    }

    pub fn watermark_config(&self) -> &crate::watermark::WatermarkConfig {
        &self.watermark
    }

    pub fn load_presentation(&mut self, bytes: &[u8]) -> Result<()> {
        let level = self
            .level
            .as_ref()
            .context("load a level before presentation assets")?;
        let mut presentation =
            crate::browser_presentation::BrowserPresentation::load(bytes, level)?;
        presentation.prepare(1920, 1080)?;
        crate::presentation_assets::set_chart_members(
            crate::browser_chart_stage::chart_members_from_package(bytes)?,
        );
        self.presentation = Some(presentation);
        self.presentation_revision = self.presentation_revision.wrapping_add(1);
        Ok(())
    }

    pub fn set_presentation_options(
        &mut self,
        enabled: bool,
        animate_score: bool,
        duration: f64,
    ) -> Result<()> {
        ensure!(
            duration.is_finite() && duration > 0.0,
            "presentation timeline duration must be positive"
        );
        if let Some(presentation) = &mut self.presentation {
            presentation.config.enabled = enabled;
            presentation.config.animate_score_count = animate_score;
            presentation.duration = duration;
        } else {
            ensure!(!enabled, "load a local presentation package first");
        }
        Ok(())
    }

    /// Install the chart presentation font. `wasm32` builds need it before any
    /// stage renders; desktop builds embed the font, so the call is a no-op there.
    pub fn set_chart_font(&mut self, bytes: Vec<u8>) -> Result<()> {
        #[cfg(target_arch = "wasm32")]
        {
            crate::chart_presentation::typography::install_runtime_font(bytes)
                .map_err(anyhow::Error::msg)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = bytes;
            Ok(())
        }
    }

    /// Replace the chart intro/results configuration. Defaults are disabled, so
    /// gameplay output is unchanged until a caller opts in and renders a stage.
    pub fn set_chart_presentation_json(&mut self, json: &str) -> Result<()> {
        let config: crate::chart_presentation::ChartPresentationConfig =
            serde_json::from_str(json).context("parsing chart presentation config JSON")?;
        config.validate()?;
        self.chart_presentation = config;
        Ok(())
    }

    pub fn chart_presentation(&self) -> &crate::chart_presentation::ChartPresentationConfig {
        &self.chart_presentation
    }

    /// Render an intro or results stage frame (RGB24). `base` is the frozen
    /// gameplay frame the stage is drawn over; `None` draws over black.
    pub fn render_chart_stage_rgb(
        &self,
        stage: &str,
        width: u32,
        height: u32,
        local_seconds: f64,
        total_seconds: f64,
        base: Option<&[u8]>,
    ) -> Result<Vec<u8>> {
        crate::browser_chart_stage::render_stage_rgb(
            &self.chart_presentation,
            self.level.as_ref(),
            crate::browser_chart_stage::ChartStage::parse(stage)?,
            width,
            height,
            local_seconds,
            total_seconds,
            base,
        )
    }

    pub fn last_audio_events(&self) -> &[FrameAudioEvents] {
        &self.last_audio_events
    }

    pub fn effect_clip_bindings(&self) -> Result<Vec<EffectClipBinding>> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine package first")?;
        let bindings = effect_clip_bindings(&engine.watch.effect)?;
        let clips = self
            .assets
            .as_ref()
            .and_then(|assets| assets.effects.as_ref());
        Ok(bindings
            .into_iter()
            .map(|(id, name)| EffectClipBinding {
                id,
                available: clips
                    .and_then(|assets| assets.clips.get(&name))
                    .and_then(Option::as_ref)
                    .is_some_and(|bytes| !bytes.is_empty()),
                name,
            })
            .collect())
    }

    pub fn effect_clip_bytes(&self, name: &str) -> Result<Option<&[u8]>> {
        let assets = self
            .assets
            .as_ref()
            .context("load the engine resources first")?;
        Ok(assets
            .effects
            .as_ref()
            .and_then(|effects| effects.clips.get(name))
            .and_then(Option::as_deref))
    }

    pub fn bgm_offset(&self) -> f64 {
        self.level
            .as_ref()
            .and_then(|level| level.bgm_offset)
            .unwrap_or(0.0)
    }

    pub fn engine_configuration_json(&self) -> Result<String> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine package first")?;
        serde_json::to_string(&engine.configuration).context("serializing EngineConfiguration")
    }

    pub fn set_engine_option_overrides(&mut self, overrides: Vec<(usize, f64)>) -> Result<()> {
        let engine = self
            .engine
            .as_ref()
            .context("load an engine package first")?;
        let option_count = engine
            .configuration
            .get("options")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        let mut indices = BTreeSet::new();
        for &(index, value) in &overrides {
            ensure!(
                index < option_count,
                "engine option index {index} is outside {option_count} configured options"
            );
            ensure!(value.is_finite(), "engine option {index} must be finite");
            ensure!(
                indices.insert(index),
                "engine option {index} is specified more than once"
            );
        }
        self.option_overrides = overrides;
        self.reset_runtime();
        self.last_summary = None;
        Ok(())
    }

    pub fn reset(&mut self) {
        self.reset_runtime();
        self.last_summary = None;
    }

    /// Keep the frame now held as the place to come back to. Returns whether one was saved.
    pub fn save_resume_point(&mut self) -> Result<bool> {
        let (Some(runtime), Some(frame_index), Some(time_seconds), Some(report)) = (
            self.runtime.as_ref(),
            self.runtime_last_frame,
            self.runtime_last_time,
            self.last_report.as_ref(),
        ) else {
            return Ok(false);
        };
        if !self.runtime_exact_history {
            return Ok(false);
        }
        self.resume_point = Some(ResumePoint {
            frame_index,
            time_seconds,
            runtime: runtime.capture_checkpoint()?,
            report: report.clone(),
        });
        Ok(true)
    }

    pub fn evaluate_frame(
        &mut self,
        frame_index: u32,
        fps: u32,
        width: u32,
        height: u32,
    ) -> Result<FramePacket> {
        ensure!((1..=240).contains(&fps), "FPS must be between 1 and 240");
        let time_seconds = f64::from(frame_index) / f64::from(fps);
        self.evaluate_frame_inner(frame_index, time_seconds, Some(fps), width, height, true)
    }

    pub fn evaluate_frame_at_time(
        &mut self,
        frame_index: u32,
        time_seconds: f64,
        width: u32,
        height: u32,
    ) -> Result<FramePacket> {
        ensure!(
            time_seconds.is_finite() && time_seconds >= 0.0,
            "time_seconds must be finite and non-negative"
        );
        self.evaluate_frame_inner(frame_index, time_seconds, None, width, height, false)
    }

    fn evaluate_frame_inner(
        &mut self,
        frame_index: u32,
        time_seconds: f64,
        fps_override: Option<u32>,
        width: u32,
        height: u32,
        exact_frame_stepping: bool,
    ) -> Result<FramePacket> {
        self.last_audio_events.clear();
        ensure!(
            frame_index <= MAX_FRAME_INDEX,
            "frame index exceeds {MAX_FRAME_INDEX}"
        );
        ensure!(
            width > 0 && height > 0 && width <= MAX_DIMENSION && height <= MAX_DIMENSION,
            "frame dimensions must be between 1 and {MAX_DIMENSION}"
        );
        ensure!(
            u64::from(width) * u64::from(height) <= MAX_PIXELS,
            "frame exceeds the browser pixel limit"
        );
        if let Some(presentation) = &mut self.presentation {
            presentation.prepare(width, height)?;
        }

        let engine = self
            .engine
            .as_ref()
            .context("load an engine package first")?;
        let level = self.level.as_ref().context("load LevelData first")?;
        let assets = self
            .assets
            .as_ref()
            .context("load the engine resources first")?;
        let effective_fps = fps_override.or(self.runtime_fps).unwrap_or(60);
        let aspect_ratio = f64::from(width) / f64::from(height);
        let time_non_monotonic = self
            .runtime_last_time
            .is_some_and(|last| time_seconds < last);
        let exact_backward = exact_frame_stepping
            && self
                .runtime_last_frame
                .is_some_and(|last| frame_index <= last);
        let config_changed = self.runtime.is_none()
            || (fps_override.is_some() && self.runtime_fps != fps_override)
            || self.runtime_aspect_ratio != Some(aspect_ratio);
        let mut must_reset = config_changed || time_non_monotonic || exact_backward;
        // Exact stepping on an unchanged runtime may start from any state of this same
        // history: the frame already held, the resume point or a seek checkpoint.
        let same_history = exact_frame_stepping && !config_changed && self.runtime_exact_history;
        let mut reused: Option<FrameReport> = None;
        let mut resumed = false;
        if same_history {
            if self.runtime_last_frame == Some(frame_index) && self.last_report.is_some() {
                reused = self.last_report.clone();
                must_reset = false;
            } else if let Some(point) = self
                .resume_point
                .as_ref()
                .filter(|point| point.frame_index == frame_index)
            {
                let runtime = self
                    .runtime
                    .as_mut()
                    .context("Watch runtime is unavailable")?;
                if runtime.restore_seek_checkpoint(&point.runtime).is_ok() {
                    reused = Some(point.report.clone());
                    self.runtime_last_frame = Some(frame_index);
                    self.runtime_last_time = Some(point.time_seconds);
                    must_reset = false;
                    resumed = true;
                }
            }
        }
        // Backward exact seek: restore the nearest earlier checkpoint from the
        // same runtime history instead of replaying from frame zero. Replay
        // from zero remains the fallback whenever no checkpoint applies.
        let mut restored_from: Option<u32> = None;
        // For exact stepping, `time_non_monotonic` is implied by the backward
        // frame index, so it does not block restoration here.
        // Forward or backward, restore whichever checkpoint leaves the fewest frames to step.
        let held = self.runtime_last_frame.filter(|&last| last < frame_index);
        if same_history && reused.is_none() {
            if let Some(entry) = self
                .checkpoints
                .nearest_before(frame_index)
                .filter(|entry| held.is_none_or(|last| entry.frame_index() > last))
            {
                let runtime = self
                    .runtime
                    .as_mut()
                    .context("Watch runtime is unavailable")?;
                if runtime.restore_seek_checkpoint(entry.runtime()).is_ok() {
                    restored_from = Some(entry.frame_index());
                    self.runtime_last_frame = Some(entry.frame_index());
                    self.runtime_last_time = Some(entry.time_seconds());
                    self.checkpoint_restores += 1;
                    must_reset = false;
                }
            }
        }
        let mut rewound = false;
        if must_reset && same_history && exact_backward {
            if let (Some(runtime), Some(origin)) = (self.runtime.as_mut(), self.origin.as_ref()) {
                if runtime.restore_seek_checkpoint(origin).is_ok() {
                    self.runtime_last_frame = None;
                    self.runtime_last_time = None;
                    must_reset = false;
                    rewound = true;
                }
            }
        }
        if must_reset {
            let runtime = create_runtime(
                engine,
                level,
                assets,
                aspect_ratio,
                &self.option_overrides,
                self.diagnostics_enabled,
            )?;
            self.origin = if exact_frame_stepping {
                Some(runtime.capture_checkpoint()?)
            } else {
                None
            };
            self.runtime = Some(runtime);
            self.runtime_fps = Some(effective_fps);
            self.runtime_aspect_ratio = Some(aspect_ratio);
            self.runtime_last_frame = None;
            self.runtime_last_time = None;
            self.checkpoints.clear();
            self.last_report = None;
            self.resume_point = None;
            self.runtime_exact_history = exact_frame_stepping;
        }
        if !exact_frame_stepping {
            // Time-based stepping changes the replay history that checkpoints
            // describe, so stop using and capturing them for this runtime.
            self.runtime_exact_history = false;
            self.checkpoints.clear();
            self.last_report = None;
            self.resume_point = None;
        }
        // The audio report keeps only the target frame whenever the replay
        // does not start from a clean runtime frame, matching a fresh replay.
        let target_only_audio = must_reset || restored_from.is_some() || resumed || rewound;

        let evaluation = (|| {
            let mut report = None;
            let mut audio_events = Vec::new();
            let runtime = self
                .runtime
                .as_mut()
                .context("Watch runtime is unavailable")?;
            if let Some(frame_report) = reused {
                audio_events.push(FrameAudioEvents {
                    frame_index,
                    time_seconds,
                    events: frame_report.audio_events.clone(),
                    scheduled: frame_report.scheduled_effects.clone(),
                    loop_starts: frame_report.scheduled_looped_effects.clone(),
                    loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                });
                report = Some(frame_report);
            } else if exact_frame_stepping {
                let first_frame = self.runtime_last_frame.map_or(0, |last| last + 1);
                for index in first_frame..=frame_index {
                    let step_time = f64::from(index) / f64::from(effective_fps);
                    let frame_report = runtime.frame(step_time)?;
                    if self.runtime_exact_history && self.checkpoints.should_capture(index) {
                        let checkpoint = runtime.capture_checkpoint()?;
                        self.checkpoints.insert(index, step_time, checkpoint);
                    }
                    if !target_only_audio || index == frame_index {
                        audio_events.push(FrameAudioEvents {
                            frame_index: index,
                            time_seconds: step_time,
                            events: frame_report.audio_events.clone(),
                            scheduled: frame_report.scheduled_effects.clone(),
                            loop_starts: frame_report.scheduled_looped_effects.clone(),
                            loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                        });
                    }
                    report = Some(frame_report);
                }
            } else {
                const MAX_SIM_DT: f64 = 1.0 / 60.0;
                if let Some(prev_time) = self.runtime_last_time {
                    let delta = time_seconds - prev_time;
                    if delta > MAX_SIM_DT {
                        let steps = (delta / MAX_SIM_DT).ceil() as usize;
                        for step in 1..=steps {
                            let step_time = if step == steps {
                                time_seconds
                            } else {
                                prev_time + delta * (step as f64 / steps as f64)
                            };
                            let frame_report = runtime.frame(step_time)?;
                            audio_events.push(FrameAudioEvents {
                                frame_index,
                                time_seconds: step_time,
                                events: frame_report.audio_events.clone(),
                                scheduled: frame_report.scheduled_effects.clone(),
                                loop_starts: frame_report.scheduled_looped_effects.clone(),
                                loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                            });
                            report = Some(frame_report);
                        }
                    } else {
                        let frame_report = runtime.frame(time_seconds)?;
                        audio_events.push(FrameAudioEvents {
                            frame_index,
                            time_seconds,
                            events: frame_report.audio_events.clone(),
                            scheduled: frame_report.scheduled_effects.clone(),
                            loop_starts: frame_report.scheduled_looped_effects.clone(),
                            loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                        });
                        report = Some(frame_report);
                    }
                } else if time_seconds > MAX_SIM_DT {
                    let steps = (time_seconds / MAX_SIM_DT).ceil() as usize;
                    for step in 0..=steps {
                        let step_time = if step == steps {
                            time_seconds
                        } else {
                            time_seconds * (step as f64 / steps as f64)
                        };
                        let frame_report = runtime.frame(step_time)?;
                        if step == steps {
                            audio_events.push(FrameAudioEvents {
                                frame_index,
                                time_seconds: step_time,
                                events: frame_report.audio_events.clone(),
                                scheduled: frame_report.scheduled_effects.clone(),
                                loop_starts: frame_report.scheduled_looped_effects.clone(),
                                loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                            });
                        }
                        report = Some(frame_report);
                    }
                } else {
                    let frame_report = runtime.frame(time_seconds)?;
                    audio_events.push(FrameAudioEvents {
                        frame_index,
                        time_seconds,
                        events: frame_report.audio_events.clone(),
                        scheduled: frame_report.scheduled_effects.clone(),
                        loop_starts: frame_report.scheduled_looped_effects.clone(),
                        loop_stops: frame_report.scheduled_looped_effect_stops.clone(),
                    });
                    report = Some(frame_report);
                }
            }
            Ok::<_, anyhow::Error>((report, audio_events))
        })();
        let (report, audio_events) = match evaluation {
            Ok(result) => result,
            Err(error) => {
                self.reset_runtime();
                return Err(error);
            }
        };
        self.runtime_last_frame = Some(frame_index);
        self.runtime_last_time = Some(time_seconds);
        let mut report = report.context("Watch runtime returned no frame")?;
        self.last_report = exact_frame_stepping.then(|| report.clone());
        let background_quad = report.runtime_background_quad;
        let runtime_skin_transform = report.runtime_skin_transform;
        let runtime_particle_transform = report.runtime_particle_transform;
        let display_list = std::mem::take(&mut report.display_list);
        let particle_bindings = assets
            .particles
            .as_ref()
            .map(|_| particle_effect_bindings(&engine.watch.particle))
            .transpose()?
            .unwrap_or_default();
        let particle_instances = self
            .runtime
            .as_ref()
            .context("Watch runtime is unavailable")?
            .context
            .particle_instances
            .read()
            .map_err(|_| anyhow::anyhow!("particle instance lock was poisoned"))?
            .instances()
            .values()
            .cloned()
            .collect::<Vec<_>>();
        let particle_draws = if let Some(particles) = assets.particles.as_ref() {
            crate::particles::render_instances(
                particles,
                &particle_bindings,
                &particle_instances,
                time_seconds,
            )?
        } else {
            Vec::new()
        };
        let mut layers = Vec::with_capacity(3);
        if assets.background.is_some() || self.mv_background.is_some() {
            layers.push(FrameLayer {
                kind: FrameLayerKind::Background,
                texture: FrameTextureRef::Background,
            });
        }
        layers.push(FrameLayer {
            kind: FrameLayerKind::Skin,
            texture: FrameTextureRef::SkinAtlas,
        });
        if assets.particles.is_some() {
            layers.push(FrameLayer {
                kind: FrameLayerKind::Particles,
                texture: FrameTextureRef::ParticleAtlas,
            });
        }
        let mut packet = FramePacket {
            frame_index,
            time_seconds,
            display_list,
            particle_draws,
            layers,
            runtime_skin_transform,
            runtime_particle_transform,
            runtime_background_quad: background_quad,
            report,
            ui_state: None,
        };
        if let Some(presentation) = &self.presentation {
            packet.ui_state = Some(presentation.state(
                &packet,
                effective_fps,
                self.runtime.as_ref().unwrap().global_memory.clone(),
            )?);
        }
        self.last_audio_events = audio_events;
        let unsupported = unsupported_features()
            .into_iter()
            .filter(|feature| {
                !matches!(feature, UnsupportedFeature::RuntimeUiComposition)
                    || self.presentation.is_none()
            })
            .collect::<Vec<_>>();
        let particle_draw_components = self
            .diagnostics_enabled
            .then(|| crate::particles::hash_particle_draw_components(&packet.particle_draws));
        self.last_summary = Some(FrameSummary {
            frame_index,
            time_seconds: packet.time_seconds,
            entities: packet.report.runtime_entity_count,
            active_entities: packet.report.active_entity_count,
            skin_draws: packet.display_list.sprites.len(),
            draw_sha1: self
                .diagnostics_enabled
                .then(|| packet.display_list.draw_sha1())
                .unwrap_or_default(),
            skin_rgba_sha1: self.skin_rgba_sha1.clone().unwrap_or_default(),
            background_rgba_sha1: self.background_rgba_sha1.clone(),
            runtime_skin_transform: packet.runtime_skin_transform,
            runtime_background_quad: packet.runtime_background_quad,
            particle_instances: particle_instances.len(),
            particle_instance_sha1: if self.diagnostics_enabled {
                crate::runtime::hash_particle_instances(&particle_instances)
            } else {
                String::new()
            },
            particle_draws: packet.particle_draws.len(),
            particle_draw_sha1: if self.diagnostics_enabled {
                crate::particles::hash_particle_draws(&packet.particle_draws)
            } else {
                String::new()
            },
            particle_draw_corners_sha1: particle_draw_components
                .as_ref()
                .map(|hashes| hashes.corners_sha1.clone())
                .unwrap_or_default(),
            particle_draw_alpha_sha1: particle_draw_components
                .as_ref()
                .map(|hashes| hashes.alpha_sha1.clone())
                .unwrap_or_default(),
            particle_draw_sprite_color_sha1: particle_draw_components
                .as_ref()
                .map(|hashes| hashes.sprite_color_sha1.clone())
                .unwrap_or_default(),
            particle_draw_order_sha1: particle_draw_components
                .as_ref()
                .map(|hashes| hashes.order_sha1.clone())
                .unwrap_or_default(),
            particle_rgba_sha1: self.particle_rgba_sha1.clone(),
            runtime_particle_transform: packet.runtime_particle_transform,
            audio_effect_events: packet.report.audio_events.len()
                + packet.report.scheduled_effects.len()
                + packet.report.scheduled_looped_effects.len()
                + packet.report.scheduled_looped_effect_stops.len(),
            vm_evaluations: packet.report.vm_evaluations,
            unsupported: unsupported.clone(),
        });
        Ok(packet)
    }

    pub fn render_frame(
        &mut self,
        frame_index: u32,
        fps: u32,
        width: u32,
        height: u32,
    ) -> Result<RenderedFrame> {
        let packet = self.evaluate_frame(frame_index, fps, width, height)?;
        let rgb = self.rasterize_packet(&packet, width, height)?;
        let unsupported = self.last_summary.as_ref().unwrap().unsupported.clone();
        Ok(RenderedFrame {
            width,
            height,
            rgb,
            packet,
            unsupported,
        })
    }

    /// Rasterize an already evaluated frame; GPU fallback must not execute Watch twice.
    pub fn rasterize_packet(
        &self,
        packet: &FramePacket,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>> {
        ensure!(
            width > 0 && height > 0 && width <= MAX_DIMENSION && height <= MAX_DIMENSION,
            "invalid raster size"
        );
        let engine = self.engine.as_ref().context("load an engine first")?;
        let assets = self.assets.as_ref().context("load resources first")?;
        let aspect = f64::from(width) / f64::from(height);
        let bindings = skin_bindings(&engine.watch.skin)?;
        let background = self.background_for_packet(packet, width, height)?;
        let mode = engine
            .watch
            .skin_render_mode()?
            .resolve(SkinRenderMode::Standard);
        let mut rgb = render_cpu(
            packet,
            width,
            height,
            aspect,
            &assets.skin,
            &bindings,
            background,
            mode,
            &self.watermark,
        )?;
        if let Some(particles) = assets.particles.as_ref() {
            DisplayList::composite_particle_sprites(
                &mut rgb,
                width,
                height,
                aspect,
                particles,
                &packet.particle_draws,
                &packet.runtime_particle_transform,
            )?;
        }
        self.composite_presentation(packet, width, height, &mut rgb)?;
        Ok(rgb)
    }

    pub fn composite_presentation(
        &self,
        packet: &FramePacket,
        width: u32,
        height: u32,
        rgb: &mut [u8],
    ) -> Result<()> {
        crate::watermark::render_before_gameplay_ui(
            rgb,
            width,
            height,
            &self.watermark,
            packet.time_seconds,
        )?;
        if let (Some(presentation), Some(state)) = (&self.presentation, &packet.ui_state) {
            crate::render_ui::render_gameplay_ui_validated(
                rgb,
                width,
                height,
                &presentation.config,
                state,
            )?;
        }
        let badge = &self.chart_presentation;
        if badge.auto_play_badge {
            crate::chart_presentation::auto_play_badge::render_auto_play_badge(
                rgb,
                width,
                height,
                badge.aspect_mode,
                packet.time_seconds,
            );
        }
        crate::watermark::render_after_gameplay_ui(
            rgb,
            width,
            height,
            &self.watermark,
            packet.time_seconds,
        )?;
        Ok(())
    }

    pub fn prepare_gpu(
        &self,
        packet: &FramePacket,
        width: u32,
        height: u32,
    ) -> Result<crate::PreparedGpuFrame> {
        let engine = self.engine.as_ref().context("load an engine first")?;
        let assets = self.assets.as_ref().context("load resources first")?;
        let bindings = skin_bindings(&engine.watch.skin)?;
        let background = self.background_for_packet(packet, width, height)?;
        let mut frame = crate::browser_gpu::prepare(
            packet,
            assets,
            &bindings,
            engine
                .watch
                .skin_render_mode()?
                .resolve(SkinRenderMode::Standard),
            width,
            height,
            background,
        )?;
        let mut after_bg_plan = crate::render_ui::UiGpuPlan::new(width, height);
        crate::watermark::append_after_background_gpu_plan(
            &mut after_bg_plan,
            &self.watermark,
            packet.time_seconds,
        )?;
        if !after_bg_plan.is_empty() {
            let texture_ids = self.map_ui_plan_textures(&after_bg_plan, None)?;
            frame.after_background_ui = Some(crate::browser_gpu::PreparedGpuUi {
                texture_ids,
                plan: after_bg_plan,
            });
        }

        let hud_ui = self.build_hud_gpu_ui(packet, width, height)?;
        if self.watermark.enabled {
            let (mut plan, mut texture_ids) = match hud_ui {
                Some(hud) => (hud.plan, hud.texture_ids),
                None => (crate::render_ui::UiGpuPlan::new(width, height), Vec::new()),
            };
            let existing_len = texture_ids.len();
            // Build BeforeGameplayUi watermark plan if needed (prepended before HUD)
            let mut before_plan = crate::render_ui::UiGpuPlan::new(width, height);
            crate::watermark::append_before_gameplay_ui_gpu_plan(
                &mut before_plan,
                &self.watermark,
                packet.time_seconds,
            )?;
            let mut final_plan = if before_plan.is_empty() {
                plan
            } else {
                // Combine before_plan commands ahead of HUD commands
                let before_ids = self.map_ui_plan_textures(&before_plan, None)?;
                let mut combined = before_plan;
                let tex_offset = combined.textures.len() as u32;
                combined.textures.extend(plan.textures.drain(..));
                for mut cmd in plan.commands.drain(..) {
                    if let crate::render_ui::UiGpuCommand::Quad(quad) = &mut cmd {
                        if quad.texture_index != u32::MAX {
                            quad.texture_index += tex_offset;
                        }
                        if quad.mask_index != u32::MAX {
                            quad.mask_index += tex_offset;
                        }
                    }
                    combined.commands.push(cmd);
                }
                let mut combined_ids = before_ids;
                combined_ids.extend(texture_ids.drain(..));
                texture_ids = combined_ids;
                combined
            };
            let prev_len = final_plan.textures.len();
            crate::watermark::append_after_gameplay_ui_gpu_plan(
                &mut final_plan,
                &self.watermark,
                packet.time_seconds,
            )?;
            let _ = existing_len;
            let badge_plan_start = final_plan.textures.len();
            if self.chart_presentation.auto_play_badge {
                crate::chart_presentation::auto_play_badge::append_auto_play_badge_gpu_plan(
                    &mut final_plan,
                    self.chart_presentation.aspect_mode,
                    packet.time_seconds,
                );
                let badge_rgba = crate::chart_presentation::auto_play_badge::badge_bitmap();
                for tex in final_plan.textures.iter().skip(badge_plan_start) {
                    if let Some(bitmap) = badge_rgba.as_ref() {
                        if std::sync::Arc::ptr_eq(&bitmap.rgba, &tex.rgba) {
                            texture_ids.push(AUTO_PLAY_BADGE_TEXTURE_ID);
                        }
                    }
                }
            }
            if final_plan.textures.len() > prev_len {
                let badge = crate::watermark::attribution_badge_bitmap();
                for tex in final_plan.textures.iter().skip(prev_len) {
                    if std::sync::Arc::ptr_eq(&badge.rgba, &tex.rgba) {
                        texture_ids.push(WATERMARK_TEXTURE_ID);
                    } else if let Some(id) = self.find_loaded_watermark_texture_id(tex) {
                        texture_ids.push(id);
                    }
                }
            }
            if !final_plan.is_empty() {
                frame.ui = Some(crate::browser_gpu::PreparedGpuUi {
                    texture_ids,
                    plan: final_plan,
                });
            }
        } else if let Some(hud) = hud_ui {
            frame.ui = Some(hud);
        }
        Ok(frame)
    }

    fn build_hud_gpu_ui(
        &self,
        packet: &FramePacket,
        width: u32,
        height: u32,
    ) -> Result<Option<crate::browser_gpu::PreparedGpuUi>> {
        let (Some(presentation), Some(state)) = (&self.presentation, &packet.ui_state) else {
            return Ok(None);
        };
        let Some(plan) = crate::render_ui::build_gameplay_ui_gpu_plan(
            width,
            height,
            &presentation.config,
            state,
        )?
        else {
            return Ok(None);
        };
        let mut texture_ids = Vec::with_capacity(plan.textures.len());
        for tex in &plan.textures {
            let found = presentation
                .config
                .loaded_assets
                .values()
                .enumerate()
                .find(|(_, bitmap)| {
                    bitmap.width == tex.width
                        && bitmap.height == tex.height
                        && std::sync::Arc::ptr_eq(&bitmap.rgba, &tex.rgba)
                })
                .map(|(i, _)| 100 + i as u32);
            if let Some(id) = found {
                texture_ids.push(id);
            } else {
                return Ok(None);
            }
        }
        Ok(Some(crate::browser_gpu::PreparedGpuUi {
            texture_ids,
            plan,
        }))
    }

    fn find_loaded_watermark_texture_id(
        &self,
        tex: &crate::render_ui::UiGpuTexture,
    ) -> Option<u32> {
        let badge = crate::watermark::attribution_badge_bitmap();
        if std::sync::Arc::ptr_eq(&badge.rgba, &tex.rgba) {
            return Some(WATERMARK_TEXTURE_ID);
        }
        self.watermark
            .loaded_assets
            .values()
            .enumerate()
            .find(|(_, bitmap)| {
                bitmap.width == tex.width
                    && bitmap.height == tex.height
                    && std::sync::Arc::ptr_eq(&bitmap.rgba, &tex.rgba)
            })
            .map(|(i, _)| WATERMARK_TEXTURE_ID + 1 + i as u32)
    }

    fn map_ui_plan_textures(
        &self,
        plan: &crate::render_ui::UiGpuPlan,
        presentation_ids: Option<&[u32]>,
    ) -> Result<Vec<u32>> {
        let mut ids = Vec::with_capacity(plan.textures.len());
        if let Some(existing) = presentation_ids {
            ids.extend_from_slice(existing);
        }
        for tex in plan.textures.iter().skip(ids.len()) {
            if let Some(id) = self.find_loaded_watermark_texture_id(tex) {
                ids.push(id);
            } else {
                anyhow::bail!("watermark GPU texture could not be mapped to a texture ID");
            }
        }
        Ok(ids)
    }

    pub fn texture_info(&self) -> Result<Vec<crate::TextureInfo>> {
        let assets = self.assets.as_ref().context("load resources first")?;
        let mut info = vec![crate::TextureInfo {
            id: 0,
            width: assets.skin.width,
            height: assets.skin.height,
            revision: 0,
        }];
        if let Some(bg) = self.mv_background.as_ref().or(assets.background.as_ref()) {
            info.push(crate::TextureInfo {
                id: 1,
                width: bg.width,
                height: bg.height,
                revision: if self.mv_background.is_some() {
                    self.mv_background_revision
                } else {
                    0
                },
            });
        }
        if let Some(p) = &assets.particles {
            info.push(crate::TextureInfo {
                id: 2,
                width: p.width,
                height: p.height,
                revision: 0,
            });
        }
        if let Some(presentation) = &self.presentation {
            if presentation.config.enabled {
                for (i, bitmap) in presentation.config.loaded_assets.values().enumerate() {
                    info.push(crate::TextureInfo {
                        id: 100 + i as u32,
                        width: bitmap.width,
                        height: bitmap.height,
                        revision: self.presentation_revision,
                    });
                }
            }
        }
        if self.chart_presentation.auto_play_badge {
            if let Some(bitmap) = crate::chart_presentation::auto_play_badge::badge_bitmap() {
                info.push(crate::TextureInfo {
                    id: AUTO_PLAY_BADGE_TEXTURE_ID,
                    width: bitmap.width,
                    height: bitmap.height,
                    revision: 0,
                });
            }
        }
        if self.watermark.enabled {
            let badge = crate::watermark::attribution_badge_bitmap();
            info.push(crate::TextureInfo {
                id: WATERMARK_TEXTURE_ID,
                width: badge.width,
                height: badge.height,
                revision: 0,
            });
            for (i, bitmap) in self.watermark.loaded_assets.values().enumerate() {
                info.push(crate::TextureInfo {
                    id: WATERMARK_TEXTURE_ID + 1 + i as u32,
                    width: bitmap.width,
                    height: bitmap.height,
                    revision: u64::from(self.watermark_revision),
                });
            }
        }
        Ok(info)
    }

    pub fn texture_bytes(&self, id: u32) -> Result<&[u8]> {
        if id == AUTO_PLAY_BADGE_TEXTURE_ID {
            return crate::chart_presentation::auto_play_badge::badge_bitmap()
                .map(|bitmap| bitmap.rgba.as_slice())
                .context("AUTO-PLAY badge texture is unavailable");
        }
        if id == WATERMARK_TEXTURE_ID {
            return Ok(crate::watermark::attribution_badge_bitmap().rgba.as_slice());
        }
        if id > WATERMARK_TEXTURE_ID {
            let idx = (id - WATERMARK_TEXTURE_ID - 1) as usize;
            return self
                .watermark
                .loaded_assets
                .values()
                .nth(idx)
                .map(|b| b.rgba.as_slice())
                .context("unknown watermark texture ID");
        }
        let assets = self.assets.as_ref().context("load resources first")?;
        match id {
            0 => Ok(&assets.skin.rgba),
            1 => {
                let bg = self
                    .mv_background
                    .as_ref()
                    .or(assets.background.as_ref())
                    .context("no background texture")?;
                if self.mv_background.is_some() && bg.rgba.is_empty() {
                    anyhow::bail!("GPU-resident MV frame has no CPU RGBA buffer");
                }
                Ok(bg.rgba.as_slice())
            }
            2 => assets
                .particles
                .as_ref()
                .map(|a| a.rgba.as_slice())
                .context("no particle texture"),
            n if n >= 100 => {
                let presentation = self
                    .presentation
                    .as_ref()
                    .context("no presentation assets loaded")?;
                let idx = (n - 100) as usize;
                presentation
                    .config
                    .loaded_assets
                    .values()
                    .nth(idx)
                    .map(|b| b.rgba.as_slice())
                    .context("unknown presentation texture ID")
            }
            _ => anyhow::bail!("unknown texture ID"),
        }
    }

    fn reset_runtime(&mut self) {
        self.runtime = None;
        self.runtime_fps = None;
        self.runtime_aspect_ratio = None;
        self.runtime_last_frame = None;
        self.runtime_last_time = None;
        self.checkpoints.clear();
        self.last_report = None;
        self.resume_point = None;
        self.origin = None;
        self.runtime_exact_history = false;
        self.last_audio_events.clear();
    }

    fn background_for_packet(
        &self,
        packet: &FramePacket,
        width: u32,
        height: u32,
    ) -> Result<Option<(&BackgroundAssets, [[f64; 2]; 4])>> {
        let assets = self.assets.as_ref().context("load resources first")?;
        if let Some(mv) = self.mv_background.as_ref() {
            let aspect = f64::from(width) / f64::from(height);
            let mv_quad = background_quad(mv, aspect)?;
            let quad = if self.mv_follow_runtime_background {
                let reference = assets.background.as_ref().context(
                    "Runtime Background following requires a selected Sonolus background",
                )?;
                let reference_quad = background_quad(reference, aspect)?;
                crate::runtime::transfer_runtime_background_transform(
                    reference_quad,
                    quad_from_flat(packet.runtime_background_quad),
                    mv_quad,
                )?
            } else {
                mv_quad
            };
            Ok(Some((mv, quad)))
        } else if self.mv_enabled && !self.has_explicit_background_override {
            // Default to pure black when MV is enabled without a decoded frame or explicit override.
            Ok(None)
        } else {
            Ok(assets
                .background
                .as_ref()
                .map(|bg| (bg, quad_from_flat(packet.runtime_background_quad))))
        }
    }
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest;
    hex::encode(sha1::Sha1::digest(bytes))
}

fn create_runtime(
    engine: &EnginePackage,
    level: &LevelData,
    assets: &BrowserAssets,
    aspect_ratio: f64,
    option_overrides: &[(usize, f64)],
    diagnostics_enabled: bool,
) -> Result<WatchRuntime<'static>> {
    let mut runtime = WatchRuntime::new_owned(engine.watch.clone(), level)?;
    runtime.set_parallel_updates(false, None)?;
    runtime.set_vm_accounting(diagnostics_enabled);
    runtime.set_screen_aspect_ratio(aspect_ratio)?;
    runtime.bind_engine_rom(&engine.rom)?;
    if engine.configuration.get("options").is_some() {
        runtime.bind_engine_option_defaults(&engine.configuration)?;
    }
    if !option_overrides.is_empty() {
        runtime.bind_engine_option_overrides(&engine.configuration, option_overrides)?;
    }
    runtime.bind_engine_ui_configuration(&engine.configuration)?;
    runtime.hide_engine_drawn_ui();

    let skin_names = assets.skin.sprites.keys().cloned().collect::<BTreeSet<_>>();
    runtime.bind_skin_sprite_names(&skin_names)?;
    let effect_names = assets
        .effects
        .as_ref()
        .map(|effects| effects.clips.keys().cloned().collect())
        .unwrap_or_default();
    runtime.bind_effect_clip_names(&effect_names)?;
    let particle_names = assets
        .particles
        .as_ref()
        .map(|particles| particles.effects.keys().cloned().collect())
        .unwrap_or_default();
    runtime.bind_particle_effect_names(&particle_names)?;
    if let Some(background) = assets.background.as_ref() {
        let quad = background_quad(background, aspect_ratio)?;
        runtime.set_runtime_background_quad(quad)?;
    }
    Ok(runtime)
}

fn render_cpu(
    packet: &FramePacket,
    width: u32,
    height: u32,
    aspect_ratio: f64,
    skin: &SkinAssets,
    bindings: &BTreeMap<u32, String>,
    background: Option<(&BackgroundAssets, [[f64; 2]; 4])>,
    mode: SkinRenderMode,
    watermark: &crate::watermark::WatermarkConfig,
) -> Result<Vec<u8>> {
    packet
        .display_list
        .render_skin_rgb_with_mode_and_after_background(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            &packet.runtime_skin_transform,
            background,
            mode,
            Some(|buf: &mut [u8]| {
                crate::watermark::render_after_background(
                    buf,
                    width,
                    height,
                    watermark,
                    packet.time_seconds,
                )
            }),
        )
}

fn skin_bindings(skin_config: &serde_json::Value) -> Result<BTreeMap<u32, String>> {
    let values = skin_config
        .get("sprites")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData skin binding has no sprites array")?;
    let mut bindings = BTreeMap::new();
    for value in values {
        let name = value
            .get("name")
            .and_then(serde_json::Value::as_str)
            .context("EngineWatchData skin binding has no string name")?;
        let id = value
            .get("id")
            .and_then(serde_json::Value::as_u64)
            .context("EngineWatchData skin binding has no nonnegative ID")?;
        let id = u32::try_from(id).context("skin sprite ID exceeds u32")?;
        ensure!(
            bindings.insert(id, name.to_owned()).is_none(),
            "duplicate EngineWatchData skin sprite ID {id}"
        );
    }
    Ok(bindings)
}

#[cfg(test)]
mod skin_binding_tests {
    use super::skin_bindings;

    #[test]
    fn keeps_engine_sprite_ids_even_when_selected_skin_may_not_have_the_name() {
        let config = serde_json::json!({
            "sprites": [{ "id": 7, "name": "Absent From Selected Skin" }]
        });
        let bindings = skin_bindings(&config).unwrap();
        assert_eq!(
            bindings.get(&7).map(String::as_str),
            Some("Absent From Selected Skin")
        );
    }
}

fn particle_effect_bindings(particle_config: &serde_json::Value) -> Result<BTreeMap<i64, String>> {
    let values = particle_config
        .get("effects")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData particle bindings have no effects array")?;
    values
        .iter()
        .map(|binding| {
            let id = binding
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .context("particle effect binding has invalid ID")?;
            let name = binding
                .get("name")
                .and_then(serde_json::Value::as_str)
                .context("particle effect binding has no name")?;
            Ok((id, name.to_owned()))
        })
        .collect()
}

fn effect_clip_bindings(effect_config: &serde_json::Value) -> Result<BTreeMap<i64, String>> {
    let values = effect_config
        .get("clips")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData effect bindings have no clips array")?;
    values
        .iter()
        .map(|binding| {
            let id = binding
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .context("effect clip binding has invalid ID")?;
            let name = binding
                .get("name")
                .and_then(serde_json::Value::as_str)
                .context("effect clip binding has no name")?;
            Ok((id, name.to_owned()))
        })
        .collect()
}

fn background_quad(background: &BackgroundAssets, aspect_ratio: f64) -> Result<[[f64; 2]; 4]> {
    background.data.runtime_quad(
        aspect_ratio,
        f64::from(background.width) / f64::from(background.height),
    )
}

fn quad_from_flat(values: [f64; 8]) -> [[f64; 2]; 4] {
    std::array::from_fn(|index| [values[index * 2], values[index * 2 + 1]])
}

fn unsupported_features() -> Vec<UnsupportedFeature> {
    vec![
        UnsupportedFeature::RuntimeUiComposition,
        UnsupportedFeature::WebGpu,
    ]
}

#[cfg(test)]
mod mv_browser_tests {
    use super::BrowserRenderer;

    #[test]
    fn watermark_renders_by_default_and_can_be_disabled() {
        let badge = crate::watermark::attribution_badge_bitmap();
        assert_eq!((badge.width, badge.height), (1434, 98));

        let width = 640u32;
        let height = 180u32;
        let packet = super::FramePacket {
            frame_index: 0,
            time_seconds: 0.0,
            display_list: crate::runtime::DisplayList::default(),
            particle_draws: Vec::new(),
            layers: Vec::new(),
            runtime_skin_transform: [0.0; 16],
            runtime_particle_transform: [0.0; 16],
            runtime_background_quad: [0.0; 8],
            report: crate::watch_runtime::FrameReport::default(),
            ui_state: None,
        };

        let mut renderer = BrowserRenderer::new();
        assert!(renderer.watermark.enabled);

        let mut with_watermark = vec![0u8; (width * height * 3) as usize];
        renderer
            .composite_presentation(&packet, width, height, &mut with_watermark)
            .unwrap();
        assert!(
            with_watermark.iter().any(|&v| v > 0),
            "expected attribution watermark badge pixels to be drawn by default"
        );

        renderer.set_watermark_enabled(false).unwrap();
        let mut without_watermark = vec![0u8; (width * height * 3) as usize];
        renderer
            .composite_presentation(&packet, width, height, &mut without_watermark)
            .unwrap();
        assert!(
            without_watermark.iter().all(|&v| v == 0),
            "expected watermark badge to be suppressed when disabled"
        );
    }

    #[test]
    fn watermark_renders_when_hud_mapping_is_incomplete() {
        // Regression test: previously prepare_gpu dropped the watermark whenever
        // HUD texture mapping returned all_mapped == false.
        let mut renderer = BrowserRenderer::new();
        renderer.engine = Some(crate::formats::EnginePackage {
            root: std::path::PathBuf::new(),
            metadata: serde_json::from_value(serde_json::json!({})).unwrap(),
            configuration: serde_json::json!({}),
            play: None,
            watch: serde_json::from_value(serde_json::json!({
                "skin": { "sprites": [] },
                "effect": { "clips": [] },
                "particle": { "effects": [] },
                "archetypes": [],
                "buckets": [],
                "nodes": []
            }))
            .unwrap(),
            rom: Vec::new(),
        });
        renderer.assets = Some(crate::browser_formats::BrowserAssets {
            skin: std::sync::Arc::new(crate::formats::SkinAssets {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
                sprites: Default::default(),
                interpolation: false,
            }),
            background: None,
            effects: None,
            particles: None,
        });
        // Even with custom watermark disabled/enabled and a presentation HUD
        // whose textures cannot be mapped (all_mapped == false), prepare_gpu
        // must still emit the attribution watermark.
        let mut custom = crate::watermark::WatermarkConfig::default();
        custom.enabled = true;
        custom.moving.enabled = true;
        custom.moving.layer = crate::watermark::WatermarkLayer::AfterBackground;
        custom.moving.content = crate::watermark::WatermarkContent::Text {
            text: "CUSTOM-BG".into(),
        };
        custom.moving.movement = crate::watermark::WatermarkMovement::Static;
        renderer.set_watermark_config(custom).unwrap();

        let packet = super::FramePacket {
            frame_index: 0,
            time_seconds: 1.0,
            display_list: crate::runtime::DisplayList::default(),
            particle_draws: Vec::new(),
            layers: Vec::new(),
            runtime_skin_transform: [0.0; 16],
            runtime_particle_transform: [0.0; 16],
            runtime_background_quad: [0.0; 8],
            report: crate::watch_runtime::FrameReport::default(),
            ui_state: Some(crate::render_ui::UiFrameState::default()),
        };

        // 1. Verify attribution ON + custom ON (AfterBackground) emits both layers.
        let gpu_frame = renderer.prepare_gpu(&packet, 640, 360).unwrap();
        assert!(
            gpu_frame.after_background_ui.is_some(),
            "AfterBackground custom watermark must be emitted"
        );
        let ui = gpu_frame
            .ui
            .expect("attribution watermark must be present regardless of HUD state");
        assert!(!ui.plan.is_empty());
        assert!(ui.texture_ids.contains(&super::WATERMARK_TEXTURE_ID));

        // 2. Verify disabling master switch suppresses ALL watermarks while
        // preserving custom watermark settings.
        renderer.set_watermark_enabled(false).unwrap();
        assert!(renderer.watermark_config().moving.enabled);
        let gpu_off = renderer.prepare_gpu(&packet, 640, 360).unwrap();
        assert!(gpu_off.after_background_ui.is_none());
        assert!(gpu_off.ui.is_none());
        let mut rgb_off = vec![0u8; 640 * 360 * 3];
        renderer
            .composite_presentation(&packet, 640, 360, &mut rgb_off)
            .unwrap();
        assert!(rgb_off.iter().all(|&v| v == 0));

        // 3. Re-enabling master switch restores both attribution & preserved custom mark.
        renderer.set_watermark_enabled(true).unwrap();
        let gpu_re = renderer.prepare_gpu(&packet, 640, 360).unwrap();
        assert!(gpu_re.after_background_ui.is_some());
        assert!(gpu_re.ui.is_some());
    }

    #[test]
    fn mv_brightness_only_scales_rgb_and_forces_an_opaque_background() {
        for (brightness, expected) in [
            (0.0, [0, 0, 0, 255]),
            (50.0, [64, 32, 100, 255]),
            (100.0, [128, 64, 200, 255]),
            (150.0, [192, 96, 255, 255]),
            (200.0, [255, 128, 255, 255]),
        ] {
            let mut renderer = BrowserRenderer::new();
            renderer
                .set_mv_frame_rgba(1, 1, &[128, 64, 200, 0], brightness)
                .unwrap();
            assert_eq!(renderer.mv_background.as_ref().unwrap().rgba, expected);
        }
    }

    #[test]
    fn mv_frame_rejects_invalid_sizes_and_brightness() {
        let mut renderer = BrowserRenderer::new();
        assert!(renderer.set_mv_frame_rgba(1, 1, &[0, 0, 0], 100.0).is_err());
        assert!(renderer
            .set_mv_frame_rgba(1, 1, &[0, 0, 0, 255], 201.0)
            .is_err());
    }

    #[test]
    fn mv_frame_metadata_sets_texture_info_and_quad_without_rgba_allocation() {
        let mut renderer = BrowserRenderer::new();
        renderer.assets = Some(crate::browser_formats::BrowserAssets {
            skin: std::sync::Arc::new(crate::formats::SkinAssets {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
                sprites: Default::default(),
                interpolation: false,
            }),
            background: None,
            effects: None,
            particles: None,
        });
        assert!(renderer.set_mv_frame_metadata(0, 720).is_err());
        assert!(renderer.set_mv_frame_metadata(5000, 720).is_err());

        let initial_rev = renderer.mv_background_revision;
        renderer.set_mv_frame_metadata(1280, 720).unwrap();
        let rev_after_first = renderer.mv_background_revision;
        assert_eq!(rev_after_first, initial_rev + 1);
        assert!(renderer.mv_background.as_ref().unwrap().rgba.is_empty());

        // Same dimensions must not bump revision.
        renderer.set_mv_frame_metadata(1280, 720).unwrap();
        assert_eq!(renderer.mv_background_revision, rev_after_first);

        // Changing dimensions bumps revision.
        renderer.set_mv_frame_metadata(1920, 1080).unwrap();
        assert_eq!(renderer.mv_background_revision, rev_after_first + 1);

        let info = renderer.texture_info().unwrap();
        let mv_info = info
            .iter()
            .find(|t| t.id == 1)
            .expect("texture id 1 present");
        assert_eq!(mv_info.width, 1920);
        assert_eq!(mv_info.height, 1080);
        assert_eq!(mv_info.revision, rev_after_first + 1);

        // CPU bytes lookup fails cleanly for GPU-resident MV metadata.
        assert!(renderer.texture_bytes(1).is_err());

        let packet = super::FramePacket {
            frame_index: 0,
            time_seconds: 0.0,
            display_list: crate::runtime::DisplayList::default(),
            particle_draws: Vec::new(),
            layers: Vec::new(),
            runtime_skin_transform: [0.0; 16],
            runtime_particle_transform: [0.0; 16],
            runtime_background_quad: [0.0; 8],
            report: crate::watch_runtime::FrameReport::default(),
            ui_state: None,
        };
        let (bg, quad) = renderer
            .background_for_packet(&packet, 1920, 1080)
            .unwrap()
            .expect("mv background quad present");
        assert_eq!((bg.width, bg.height), (1920, 1080));
        assert!(bg.rgba.is_empty());
        assert!(quad.iter().flat_map(|p| p.iter()).all(|v| v.is_finite()));
    }

    #[test]
    fn disabling_the_mv_turns_its_layer_off_but_clearing_a_frame_does_not() {
        let mut renderer = BrowserRenderer::default();
        renderer.set_mv_enabled(true);
        renderer.clear_mv_frame();
        assert!(renderer.mv_enabled);
        renderer.disable_mv();
        assert!(!renderer.mv_enabled);
    }

    #[test]
    fn mv_enabled_defaults_to_black_when_no_frame_and_no_override() {
        let mut renderer = BrowserRenderer::new();
        renderer.assets = Some(crate::browser_formats::BrowserAssets {
            skin: std::sync::Arc::new(crate::formats::SkinAssets {
                width: 1,
                height: 1,
                rgba: vec![0, 0, 0, 255],
                sprites: Default::default(),
                interpolation: false,
            }),
            background: Some(crate::formats::BackgroundAssets {
                width: 1,
                height: 1,
                rgba: vec![10, 20, 30, 255],
                data: crate::formats::BackgroundData {
                    aspect_ratio: None,
                    fit: "contain".into(),
                    color: "#000".into(),
                    scale_x: None,
                    scale_y: None,
                },
                configuration: crate::formats::BackgroundConfiguration {
                    blur: 0.0,
                    mask: "#0000".into(),
                },
            }),
            effects: None,
            particles: None,
        });
        let packet = super::FramePacket {
            frame_index: 0,
            time_seconds: 0.0,
            display_list: crate::runtime::DisplayList::default(),
            particle_draws: Vec::new(),
            layers: Vec::new(),
            runtime_skin_transform: [0.0; 16],
            runtime_particle_transform: [0.0; 16],
            runtime_background_quad: [0.0; 8],
            report: crate::watch_runtime::FrameReport::default(),
            ui_state: None,
        };

        // MV disabled keeps SCP background.
        assert!(renderer
            .background_for_packet(&packet, 1920, 1080)
            .unwrap()
            .is_some());

        // MV enabled without decoded frame or explicit override defaults to black (None).
        renderer.set_mv_enabled(true);
        assert!(renderer
            .background_for_packet(&packet, 1920, 1080)
            .unwrap()
            .is_none());

        // Explicit background override stays intact even when MV is enabled.
        renderer.set_explicit_background_override(true);
        assert!(renderer
            .background_for_packet(&packet, 1920, 1080)
            .unwrap()
            .is_some());
    }
}

/// Replace a background image with the generated one. The selected background's
/// configuration is kept, but its aspect ratio comes from the generated image.
fn apply_generated_background(
    background: &mut Option<BackgroundAssets>,
    style: crate::background_gen::BackgroundStyle,
    generated: &crate::background_gen::GeneratedBackground,
) {
    let Some(background) = background.as_mut() else {
        return;
    };
    background.width = generated.width;
    background.height = generated.height;
    background.rgba = generated.rgba.clone();
    // The layout comes from the style, as in the desktop `background_jacket` module: v1
    // covers the screen unscaled, v3 uses the Next SEKAI layout.
    let layout = style.layout();
    background.data.aspect_ratio = layout.aspect_ratio;
    background.data.fit = layout.fit.to_owned();
    background.data.scale_x = layout.scale_x;
    background.data.scale_y = layout.scale_y;
}
