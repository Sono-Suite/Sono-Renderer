//! Deterministic, renderer-owned gameplay output watermarks.
//!
//! The fixed renderer attribution and the optional moving protection mark are
//! separate presentations controlled by one master switch. Movement is a pure
//! function of configuration, seed, output dimensions, and renderer time.

use crate::render_ui::{UiBitmap, UiBitmapFont};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

pub const ATTRIBUTION_TEXT: &str = "\u{203b}Made with\u{300c}Sono-Renderer\u{300d}by Nexint.";
const ATTRIBUTION_BADGE_PNG: &[u8] = include_bytes!("../assets/watermark-attribution.png");
const WATERMARK_PROFILE_FORMAT: &str = "sono-renderer-watermark-profile";
const WATERMARK_PROFILE_SCHEMA_VERSION: u32 = 1;

pub(crate) fn attribution_badge_bitmap() -> &'static Arc<UiBitmap> {
    static BADGE: OnceLock<Arc<UiBitmap>> = OnceLock::new();
    BADGE.get_or_init(|| {
        let image =
            image::load_from_memory_with_format(ATTRIBUTION_BADGE_PNG, image::ImageFormat::Png)
                .expect("embedded attribution watermark PNG must decode")
                .to_rgba8();
        let (width, height) = image.dimensions();
        Arc::new(UiBitmap {
            width,
            height,
            rgba: Arc::new(image.into_raw()),
        })
    })
}

/// The attribution's size and margin are pixels at a 1080 px short edge; this
/// scales them to the output so the mark covers the same share of every frame.
fn attribution_output_scale(width: u32, height: u32) -> f64 {
    f64::from(width.min(height)) / 1080.0
}

fn attribution_badge_layout(
    width: u32,
    height: u32,
    config: &WatermarkConfig,
) -> ([f64; 2], [f64; 2], [u32; 4]) {
    let bitmap = attribution_badge_bitmap();
    let [width_f, height_f] = [f64::from(width), f64::from(height)];
    let output_scale = attribution_output_scale(width, height);
    let margin = (config.attribution.margin * output_scale)
        .min(width_f * 0.25)
        .min(height_f * 0.25);
    let available_width = (width_f - margin * 2.0).max(0.1);
    let available_height = (height_f - margin * 2.0).max(0.1);
    let aspect = f64::from(bitmap.width) / f64::from(bitmap.height.max(1));
    let target_h = config.attribution.font_size * output_scale;
    let target_w = target_h * aspect;
    let scale = 1.0_f64
        .min(available_width / target_w.max(0.1))
        .min(available_height / target_h.max(0.1));
    let draw_w = target_w * scale;
    let draw_h = target_h * scale;
    let center = [margin + draw_w * 0.5, height_f - margin - draw_h * 0.5];
    let source = [0, 0, bitmap.width, bitmap.height];
    (center, [draw_w, draw_h], source)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WatermarkConfig {
    /// Master switch for attribution and moving protection marks.
    pub enabled: bool,
    pub attribution: AttributionConfig,
    pub moving: MovingWatermarkConfig,
    /// Bitmap image ids and font atlases/glyphs, resolved relative to the
    /// watermark profile when loaded from a profile file.
    pub assets: BTreeMap<String, PathBuf>,
    pub fonts: BTreeMap<String, UiBitmapFont>,
    #[serde(skip, default)]
    pub(crate) loaded_assets: BTreeMap<String, Arc<UiBitmap>>,
    #[serde(skip, default)]
    profile_directory: Option<PathBuf>,
}

impl Default for WatermarkConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            attribution: AttributionConfig::default(),
            moving: MovingWatermarkConfig::default(),
            assets: BTreeMap::new(),
            fonts: BTreeMap::new(),
            loaded_assets: BTreeMap::new(),
            profile_directory: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AttributionConfig {
    /// Whether the fixed attribution is drawn. Serde-defaults to true, so saved
    /// configurations written before this field existed keep their behavior.
    pub enabled: bool,
    /// Optional bitmap-font name from `fonts`; None uses the built-in font.
    pub font: Option<String>,
    pub font_size: f64,
    pub opacity: f64,
    pub margin: f64,
}

impl Default for AttributionConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            font: None,
            font_size: 42.0,
            opacity: 0.72,
            margin: 10.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MovingWatermarkConfig {
    pub enabled: bool,
    pub content: WatermarkContent,
    pub font: Option<String>,
    pub font_size: f64,
    /// Target pixel height for image/sprite content before `scale`.
    pub image_height: f64,
    pub opacity: f64,
    pub scale: f64,
    pub rotation_degrees: f64,
    pub color: [u8; 4],
    /// Normalized frame coordinates for the selected anchor.
    pub start: [f64; 2],
    pub anchor: WatermarkAnchor,
    /// Normalized `[left, top, width, height]` safe movement rectangle.
    pub bounds: [f64; 4],
    pub movement: WatermarkMovement,
    pub timing: WatermarkTiming,
    pub animation: Option<WatermarkAnimation>,
    pub layer: WatermarkLayer,
    pub seed: u64,
}

impl Default for MovingWatermarkConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            content: WatermarkContent::Text {
                text: "Sono-Renderer".into(),
            },
            font: None,
            font_size: 42.0,
            image_height: 128.0,
            opacity: 0.16,
            scale: 1.0,
            rotation_degrees: -18.0,
            color: [255, 255, 255, 255],
            start: [0.5, 0.5],
            anchor: WatermarkAnchor::Center,
            bounds: [0.05, 0.05, 0.90, 0.90],
            movement: WatermarkMovement::default(),
            timing: WatermarkTiming::default(),
            animation: None,
            layer: WatermarkLayer::AfterGameplayUi,
            seed: 0x534f_4e4f_5252_0007,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WatermarkContent {
    Text {
        text: String,
    },
    /// The source rectangle is normalized `[x, y, width, height]` and allows
    /// the same PNG to serve as a sprite sheet or a standalone texture.
    Image {
        asset: String,
        #[serde(default = "full_source")]
        source: [f64; 4],
    },
}

impl Default for WatermarkContent {
    fn default() -> Self {
        Self::Text {
            text: "Sono-Renderer".into(),
        }
    }
}

fn full_source() -> [f64; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WatermarkAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    CenterLeft,
    #[default]
    Center,
    CenterRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl WatermarkAnchor {
    pub(crate) fn fractions(self) -> [f64; 2] {
        match self {
            Self::TopLeft => [0.0, 0.0],
            Self::TopCenter => [0.5, 0.0],
            Self::TopRight => [1.0, 0.0],
            Self::CenterLeft => [0.0, 0.5],
            Self::Center => [0.5, 0.5],
            Self::CenterRight => [1.0, 0.5],
            Self::BottomLeft => [0.0, 1.0],
            Self::BottomCenter => [0.5, 1.0],
            Self::BottomRight => [1.0, 1.0],
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WatermarkInterpolation {
    #[default]
    Linear,
    SmoothStep,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum LinearBoundary {
    #[default]
    Bounce,
    Wrap,
    Clamp,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum WatermarkMovement {
    Static,
    /// Velocity is normalized screen widths/heights per second.
    Linear {
        velocity: [f64; 2],
        #[serde(default)]
        boundary: LinearBoundary,
    },
    Waypoints {
        points: Vec<[f64; 2]>,
        #[serde(default = "default_segment_seconds")]
        segment_seconds: f64,
        #[serde(default)]
        interpolation: WatermarkInterpolation,
        #[serde(default = "default_true")]
        repeat: bool,
    },
    /// Absolute-time deterministic random waypoints derived from `seed` and
    /// segment index. Rendering frames out of order cannot alter the path.
    RandomWaypoints {
        #[serde(default = "default_segment_seconds")]
        segment_seconds: f64,
        #[serde(default)]
        interpolation: WatermarkInterpolation,
    },
}

impl Default for WatermarkMovement {
    fn default() -> Self {
        Self::Static
    }
}

fn default_segment_seconds() -> f64 {
    2.0
}
fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum WatermarkLayer {
    AfterBackground,
    BeforeGameplayUi,
    #[default]
    AfterGameplayUi,
    Topmost,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WatermarkTiming {
    pub start_time: f64,
    /// None means visible indefinitely. A finite duration can be repeated.
    pub duration: Option<f64>,
    pub repeat: bool,
}

impl Default for WatermarkTiming {
    fn default() -> Self {
        Self {
            start_time: 0.0,
            duration: None,
            repeat: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WatermarkAnimation {
    pub period_seconds: f64,
    pub scale_amplitude: f64,
    pub rotation_amplitude_degrees: f64,
    /// Additive opacity variation, clamped to `[0, 1]`.
    pub opacity_amplitude: f64,
    pub phase_radians: f64,
}

impl Default for WatermarkAnimation {
    fn default() -> Self {
        Self {
            period_seconds: 4.0,
            scale_amplitude: 0.0,
            rotation_amplitude_degrees: 0.0,
            opacity_amplitude: 0.0,
            phase_radians: 0.0,
        }
    }
}

impl WatermarkConfig {
    /// Convert profile-relative assets into explicit paths before embedding a
    /// watermark profile in the shared renderer configuration.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resolve_profile_resources(&mut self, profile_path: &Path) {
        let base = profile_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .canonicalize()
            .unwrap_or_else(|_| {
                profile_path
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .to_path_buf()
            });
        self.resolve_config_resources(&base);
    }

    /// Resolve assets in an embedded config relative to its containing file.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn resolve_config_resources(&mut self, base: &Path) {
        for path in self.assets.values_mut() {
            if !path.as_os_str().is_empty() && !path.is_absolute() {
                *path = base.join(&*path);
            }
        }
        self.profile_directory = None;
        self.loaded_assets.clear();
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    pub(crate) fn relativize_config_resources(&mut self, base: &Path) {
        for path in self.assets.values_mut() {
            crate::render::relativize_path(path, base);
        }
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    pub fn load_profile(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        let data = std::fs::read(path)
            .with_context(|| format!("reading watermark profile {}", path.display()))?;
        let mut document: serde_json::Value = serde_json::from_slice(&data)
            .with_context(|| format!("parsing watermark profile {}", path.display()))?;
        crate::render::strip_optional_flat_schema(
            &mut document,
            WATERMARK_PROFILE_FORMAT,
            WATERMARK_PROFILE_SCHEMA_VERSION,
            "watermark profile",
        )?;
        let mut config: Self = serde_json::from_value(document)
            .with_context(|| format!("parsing watermark profile {}", path.display()))?;
        config.profile_directory = path
            .parent()
            .map(Path::to_path_buf)
            .map(|parent| parent.canonicalize().unwrap_or(parent));
        config.load_external_data()?;
        config.validate()?;
        Ok(config)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_external_data(&mut self) -> Result<()> {
        self.loaded_assets.clear();
        for (id, path) in &self.assets {
            if id.trim().is_empty() {
                bail!("watermark asset id cannot be empty");
            }
            let resolved = if path.is_absolute() {
                path.clone()
            } else {
                self.profile_directory
                    .as_ref()
                    .map_or_else(|| path.clone(), |root| root.join(path))
            };
            let image = image::ImageReader::open(&resolved)
                .with_context(|| format!("opening watermark image {}", resolved.display()))?
                .with_guessed_format()
                .with_context(|| format!("identifying watermark image {}", resolved.display()))?
                .decode()
                .with_context(|| format!("decoding watermark image {}", resolved.display()))?
                .to_rgba8();
            let (width, height) = image.dimensions();
            if width == 0 || height == 0 || width.max(height) > 4096 {
                bail!("watermark image {id:?} has invalid dimensions {width}x{height}");
            }
            self.loaded_assets.insert(
                id.clone(),
                Arc::new(UiBitmap {
                    width,
                    height,
                    rgba: Arc::new(image.into_raw()),
                }),
            );
        }
        self.validate_fonts()?;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        validate_visual(self.attribution.font_size, self.attribution.opacity)?;
        if !self.attribution.margin.is_finite() || self.attribution.margin < 0.0 {
            bail!("watermark attribution margin must be finite and nonnegative");
        }
        if self
            .attribution
            .font
            .as_ref()
            .is_some_and(|name| !self.fonts.contains_key(name))
        {
            bail!("watermark attribution refers to an unknown font");
        }
        let moving = &self.moving;
        validate_visual(moving.font_size, moving.opacity)?;
        if !moving.image_height.is_finite() || !(0.1..=8192.0).contains(&moving.image_height) {
            bail!("moving watermark image height must be finite and in 0.1..=8192");
        }
        if !moving.scale.is_finite() || !(0.001..=1000.0).contains(&moving.scale) {
            bail!("moving watermark scale must be finite and in 0.001..=1000");
        }
        if !moving.rotation_degrees.is_finite() || moving.rotation_degrees.abs() > 1.0e6 {
            bail!("moving watermark rotation must be finite and bounded");
        }
        if moving.color[3] == 0 && moving.opacity > 0.0 {
            // Fully transparent source is legal, but called out through the
            // regular opacity handling rather than rejecting author intent.
        }
        if moving
            .start
            .iter()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
        {
            bail!("moving watermark start coordinates must be within 0..=1");
        }
        let [x, y, w, h] = moving.bounds;
        if [x, y, w, h].iter().any(|v| !v.is_finite())
            || x < 0.0
            || y < 0.0
            || w <= 0.0
            || h <= 0.0
            || x + w > 1.0 + f64::EPSILON
            || y + h > 1.0 + f64::EPSILON
        {
            bail!("moving watermark bounds must be an in-frame normalized rectangle");
        }
        if moving
            .font
            .as_ref()
            .is_some_and(|name| !self.fonts.contains_key(name))
        {
            bail!("moving watermark refers to an unknown font");
        }
        match &moving.content {
            WatermarkContent::Text { text } if text.is_empty() || text.chars().count() > 1024 => {
                bail!("moving watermark text must contain 1..=1024 characters");
            }
            WatermarkContent::Image { asset, source } => {
                if !self.assets.contains_key(asset) {
                    bail!("moving watermark refers to unknown image asset {asset:?}");
                }
                if source.iter().any(|v| !v.is_finite())
                    || source[0] < 0.0
                    || source[1] < 0.0
                    || source[2] <= 0.0
                    || source[3] <= 0.0
                    || source[0] + source[2] > 1.0 + f64::EPSILON
                    || source[1] + source[3] > 1.0 + f64::EPSILON
                {
                    bail!("moving watermark image source must be an in-image normalized rectangle");
                }
            }
            _ => {}
        }
        match &moving.movement {
            WatermarkMovement::Static => {}
            WatermarkMovement::Linear { velocity, .. } => {
                if velocity.iter().any(|v| !v.is_finite() || v.abs() > 10.0) {
                    bail!("moving watermark velocity must be finite and bounded");
                }
            }
            WatermarkMovement::Waypoints {
                points,
                segment_seconds,
                ..
            } => {
                validate_waypoints(points, *segment_seconds)?;
            }
            WatermarkMovement::RandomWaypoints {
                segment_seconds, ..
            } => {
                validate_waypoints(&[], *segment_seconds)?;
            }
        }
        if !moving.timing.start_time.is_finite()
            || moving.timing.start_time < 0.0
            || moving
                .timing
                .duration
                .is_some_and(|v| !v.is_finite() || v <= 0.0)
        {
            bail!("moving watermark timing is invalid");
        }
        if let Some(animation) = &moving.animation {
            if !animation.period_seconds.is_finite()
                || animation.period_seconds <= 0.0
                || !animation.scale_amplitude.is_finite()
                || animation.scale_amplitude.abs() > 10.0
                || !animation.rotation_amplitude_degrees.is_finite()
                || animation.rotation_amplitude_degrees.abs() > 36000.0
                || !animation.opacity_amplitude.is_finite()
                || animation.opacity_amplitude.abs() > 1.0
                || !animation.phase_radians.is_finite()
            {
                bail!("moving watermark animation is invalid");
            }
        }
        self.validate_fonts()?;
        Ok(())
    }

    fn validate_fonts(&self) -> Result<()> {
        for (name, font) in &self.fonts {
            if name.trim().is_empty()
                || font.glyph_width == 0
                || font.glyph_height == 0
                || font.columns == 0
                || !font.advance.is_finite()
                || font.advance <= 0.0
                || (font.asset.is_empty() && font.glyph_assets.is_empty())
            {
                bail!("watermark font {name:?} has invalid bitmap-font settings");
            }
            if !font.asset.is_empty() {
                let Some(bitmap) = self.loaded_assets.get(&font.asset) else {
                    if self.assets.contains_key(&font.asset) {
                        continue;
                    }
                    bail!(
                        "watermark font {name:?} refers to missing atlas {:?}",
                        font.asset
                    );
                };
                if font.glyph_width > bitmap.width
                    || font.glyph_height > bitmap.height
                    || font.columns > bitmap.width / font.glyph_width
                {
                    bail!("watermark font {name:?} does not fit its image atlas");
                }
            }
            for asset in font.glyph_assets.values() {
                if !self.assets.contains_key(asset) {
                    bail!("watermark font {name:?} refers to missing glyph asset {asset:?}");
                }
            }
        }
        Ok(())
    }

    pub(crate) fn effective_moving_enabled(&self) -> bool {
        self.enabled && self.moving.enabled
    }

    /// True when the fixed attribution is drawn (master switch and attribution switch).
    pub(crate) fn effective_attribution_enabled(&self) -> bool {
        self.enabled && self.attribution.enabled
    }

    /// The presentation mode this configuration renders. Configurations with
    /// neither attribution nor a moving mark, and configurations with the master
    /// switch off, are both `WatermarkMode::None`.
    pub fn mode(&self) -> WatermarkMode {
        match (self.enabled, self.attribution.enabled, self.moving.enabled) {
            (true, true, false) => WatermarkMode::Default,
            (true, true, true) => WatermarkMode::CustomWithDefault,
            (true, false, true) => WatermarkMode::CustomOnly,
            _ => WatermarkMode::None,
        }
    }

    /// Set the presentation mode. Only the three visibility switches change;
    /// the attribution literal, moving content, layout, and assets are kept, so
    /// switching modes never discards a customized configuration.
    pub fn set_mode(&mut self, mode: WatermarkMode) {
        let (enabled, attribution, moving) = mode.switches();
        self.enabled = enabled;
        self.attribution.enabled = attribution;
        self.moving.enabled = moving;
    }
}

/// Asset id the desktop GUI gives an image it picks for the moving watermark.
pub const GUI_MOVING_IMAGE_ASSET: &str = "gui-moving-image";

impl WatermarkConfig {
    /// The image asset the moving mark draws, when its content is an image.
    pub fn moving_image_asset(&self) -> Option<&str> {
        match &self.moving.content {
            WatermarkContent::Image { asset, .. } => Some(asset.as_str()),
            WatermarkContent::Text { .. } => None,
        }
    }

    /// Installs a decoded image as the moving watermark content.
    ///
    /// `path` is the stored copy that reloads the image from a saved project; `bitmap` is what
    /// renders now. The visibility switches are not changed, so the mode decides whether the
    /// image is shown. The image it replaces is dropped unless a font still uses it. The first
    /// image also gets sensible defaults: half opacity, and bounce movement when the mark was
    /// static.
    pub fn install_moving_image(
        &mut self,
        id: &str,
        path: PathBuf,
        bitmap: UiBitmap,
    ) -> Result<()> {
        validate_watermark_asset_id(id)?;
        ensure!(
            bitmap.width > 0
                && bitmap.height > 0
                && bitmap.width.max(bitmap.height) <= MAX_WATERMARK_ASSET_DIMENSION,
            "watermark image {id:?} has invalid dimensions {}x{}",
            bitmap.width,
            bitmap.height
        );
        let previous = self.moving_image_asset().map(str::to_owned);
        let first_image = previous.is_none();
        self.assets.insert(id.to_owned(), path);
        self.loaded_assets.insert(id.to_owned(), Arc::new(bitmap));
        self.moving.content = WatermarkContent::Image {
            asset: id.to_owned(),
            source: full_source(),
        };
        if let Some(previous) = previous.filter(|previous| previous != id) {
            self.forget_unused_asset(&previous);
        }
        if first_image {
            self.moving.opacity = 0.5;
            if matches!(self.moving.movement, WatermarkMovement::Static) {
                self.moving.movement = WatermarkMovement::Linear {
                    velocity: [0.08, 0.06],
                    boundary: LinearBoundary::Bounce,
                };
            }
        }
        Ok(())
    }

    /// Removes the moving image and returns the moving mark to its default text. Returns the
    /// removed asset id, or `None` when the moving mark was not drawing an image.
    pub fn remove_moving_image(&mut self) -> Option<String> {
        let asset = self.moving_image_asset()?.to_owned();
        self.moving.content = WatermarkContent::default();
        self.forget_unused_asset(&asset);
        Some(asset)
    }

    /// Drops an image asset and its decoded bitmap, unless a bitmap font still names it.
    fn forget_unused_asset(&mut self, id: &str) {
        let used_by_font = self
            .fonts
            .values()
            .any(|font| font.asset == id || font.glyph_assets.values().any(|asset| asset == id));
        if !used_by_font {
            self.assets.remove(id);
            self.loaded_assets.remove(id);
        }
    }
}

/// The four independent watermark presentations supported by the renderer.
///
/// This is the single mapping between mode identifiers and the
/// `enabled` / `attribution.enabled` / `moving.enabled` switches. Every
/// frontend (CLI, headless JSON, Svelte shell, browser WASM) selects modes
/// through this type rather than setting the switches itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WatermarkMode {
    /// Default Sono-Renderer attribution only.
    Default,
    /// Custom moving watermark alongside the default attribution.
    CustomWithDefault,
    /// Custom moving watermark only; the default attribution is hidden.
    CustomOnly,
    /// No watermark.
    None,
}

impl WatermarkMode {
    /// Every mode, in the order documented for users.
    pub const ALL: [Self; 4] = [
        Self::Default,
        Self::CustomWithDefault,
        Self::CustomOnly,
        Self::None,
    ];

    /// The modes the official graphical applications offer as choices (desktop
    /// egui, Svelte desktop panel and browser). Custom-only is offered so users
    /// are not forced to show the project attribution; it is never the default.
    pub const GUI_CHOICES: [Self; 4] = [
        Self::Default,
        Self::CustomWithDefault,
        Self::CustomOnly,
        Self::None,
    ];

    /// Stable identifier used by CLI flags, capabilities, and the JSON/IPC protocols.
    pub const fn id(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::CustomWithDefault => "custom_with_default",
            Self::CustomOnly => "custom_only",
            Self::None => "none",
        }
    }

    /// Parse a mode identifier. Hyphens are accepted for `-`/`_`, and the two
    /// pre-v1.2.0 shell identifiers are accepted as aliases so older callers keep working.
    pub fn parse(value: &str) -> Option<Self> {
        let normalized = value.trim().to_ascii_lowercase().replace('-', "_");
        Some(match normalized.as_str() {
            "default" | "stationary_bottom_left" => Self::Default,
            "custom_with_default" | "custom_default" | "moving_background" => {
                Self::CustomWithDefault
            }
            "custom_only" => Self::CustomOnly,
            "none" | "off" => Self::None,
            _ => return None,
        })
    }

    /// Returns `(enabled, attribution.enabled, moving.enabled)` for this mode.
    const fn switches(self) -> (bool, bool, bool) {
        match self {
            Self::Default => (true, true, false),
            Self::CustomWithDefault => (true, true, true),
            Self::CustomOnly => (true, false, true),
            Self::None => (false, true, false),
        }
    }
}

impl std::str::FromStr for WatermarkMode {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        Self::parse(value).with_context(|| {
            format!(
                "unknown watermark mode {value:?}; expected one of default, custom_with_default, custom_only, none"
            )
        })
    }
}

/// Largest accepted watermark PNG, in bytes, for in-memory (browser) insertion.
pub const MAX_WATERMARK_ASSET_BYTES: usize = 8 * 1024 * 1024;
/// Largest accepted watermark image side, in pixels (same rule as `load_external_data`).
pub const MAX_WATERMARK_ASSET_DIMENSION: u32 = 4096;

/// Reject ids that cannot name a watermark image file or profile entry.
pub fn validate_watermark_asset_id(id: &str) -> Result<()> {
    let trimmed = id.trim();
    if trimmed.is_empty() || trimmed != id {
        bail!("watermark asset id must be non-empty and have no surrounding spaces");
    }
    if id.len() > 128 || id.chars().any(|c| c.is_control() || c == '/' || c == '\\') {
        bail!("watermark asset id {id:?} must be at most 128 bytes with no control characters or path separators");
    }
    Ok(())
}

/// Decode one watermark PNG from memory. Applies the same dimension rule as
/// `WatermarkConfig::load_external_data` and the [`MAX_WATERMARK_ASSET_BYTES`] cap.
pub fn decode_watermark_asset(id: &str, bytes: &[u8]) -> Result<UiBitmap> {
    validate_watermark_asset_id(id)?;
    ensure!(
        bytes.len() <= MAX_WATERMARK_ASSET_BYTES,
        "watermark image {id:?} is {} bytes; the limit is {MAX_WATERMARK_ASSET_BYTES}",
        bytes.len()
    );
    let image = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .with_context(|| format!("identifying watermark image {id:?}"))?
        .decode()
        .with_context(|| format!("decoding watermark image {id:?}"))?
        .to_rgba8();
    let (width, height) = image.dimensions();
    if width == 0 || height == 0 || width.max(height) > MAX_WATERMARK_ASSET_DIMENSION {
        bail!("watermark image {id:?} has invalid dimensions {width}x{height}");
    }
    Ok(UiBitmap {
        width,
        height,
        rgba: Arc::new(image.into_raw()),
    })
}

/// Profile markers: both `format` and `schema_version` must match, or both be absent (legacy).
fn check_watermark_profile_markers(document: &mut serde_json::Value) -> Result<()> {
    let object = document
        .as_object_mut()
        .context("watermark profile must be a JSON object")?;
    match (object.remove("format"), object.remove("schema_version")) {
        (None, None) => Ok(()),
        (Some(format), Some(version)) => {
            ensure!(
                format.as_str() == Some(WATERMARK_PROFILE_FORMAT),
                "watermark profile format must be {WATERMARK_PROFILE_FORMAT:?}"
            );
            ensure!(
                version.as_u64() == Some(u64::from(WATERMARK_PROFILE_SCHEMA_VERSION)),
                "unsupported watermark profile schema_version {version}; this build reads {WATERMARK_PROFILE_SCHEMA_VERSION}"
            );
            Ok(())
        }
        _ => bail!("watermark profile must state both format and schema_version, or neither"),
    }
}

impl WatermarkConfig {
    /// Parse a profile document from memory (browser import). Image files are not read here:
    /// each asset id the profile names must be supplied by the user before it can be drawn.
    pub fn from_profile_json(data: &[u8]) -> Result<Self> {
        let mut document: serde_json::Value =
            serde_json::from_slice(data).context("parsing watermark profile JSON")?;
        check_watermark_profile_markers(&mut document)?;
        let config: Self = serde_json::from_value(document).context("parsing watermark profile")?;
        config.validate()?;
        Ok(config)
    }

    /// Serialize as a profile document with the same format and schema markers the desktop reads.
    pub fn to_profile_json(&self) -> Result<String> {
        let mut value = serde_json::to_value(self).context("serializing watermark profile")?;
        let object = value
            .as_object_mut()
            .context("watermark profile must serialize as an object")?;
        object.insert(
            "format".into(),
            serde_json::Value::String(WATERMARK_PROFILE_FORMAT.into()),
        );
        object.insert(
            "schema_version".into(),
            serde_json::Value::from(WATERMARK_PROFILE_SCHEMA_VERSION),
        );
        serde_json::to_string_pretty(&value).context("writing watermark profile")
    }

    /// The bitmap for default-font moving text: the prepared copy when present, otherwise generated.
    pub(crate) fn moving_text_bitmap(&self, text: &str, font_size: f64) -> Option<Arc<UiBitmap>> {
        self.loaded_assets
            .get(&moving_text_asset_key(text, font_size))
            .cloned()
            .or_else(|| default_watermark_text_bitmap(text, font_size))
    }
}

/// Browser helper: a `WatermarkConfig` JSON document as a profile document (validated first).
pub fn profile_json_from_config_json(json: &str) -> Result<String> {
    let config: WatermarkConfig =
        serde_json::from_str(json).context("parsing watermark config JSON")?;
    config.validate()?;
    config.to_profile_json()
}

/// Browser helper: a profile document as a `WatermarkConfig` JSON document. Image files named by
/// the profile are listed in `assets` but not read; the user must supply each one.
pub fn config_json_from_profile_json(data: &[u8]) -> Result<String> {
    let config = WatermarkConfig::from_profile_json(data)?;
    serde_json::to_string(&config).context("serializing watermark config")
}

/// Golden FNV-1a hash of the moving Japanese text fixture. The desktop crate and renderer-core
/// compile this same source, so both must produce this value; see `moving_text_parity_hash`.
#[cfg(test)]
pub(crate) const MOVING_TEXT_PARITY_GOLDEN: u64 = 17_956_867_182_239_709_884;

/// Render one fixed frame with Japanese moving text (Noto Sans JP path) and hash its pixels.
#[cfg(test)]
pub(crate) fn moving_text_parity_hash() -> u64 {
    let mut config = WatermarkConfig::default();
    config.attribution.enabled = false;
    config.moving.enabled = true;
    config.moving.font_size = 48.0;
    config.moving.opacity = 1.0;
    config.moving.rotation_degrees = 0.0;
    config.moving.color = [255, 255, 255, 255];
    config.moving.content = WatermarkContent::Text {
        text: "Sono-Renderer 日本語テキスト※「透かし」".into(),
    };
    config.loaded_assets.insert(
        moving_text_asset_key(
            "Sono-Renderer 日本語テキスト※「透かし」",
            config.moving.font_size,
        ),
        default_watermark_text_bitmap(
            "Sono-Renderer 日本語テキスト※「透かし」",
            config.moving.font_size,
        )
        .expect("Noto Sans JP is available for the parity fixture"),
    );
    let (width, height) = (640_u32, 360_u32);
    let mut rgb = vec![0u8; (width * height * 3) as usize];
    render_after_gameplay_ui(&mut rgb, width, height, &config, 0.0)
        .expect("moving text renders in the parity fixture");
    assert!(
        rgb.iter().any(|&v| v != 0),
        "the parity fixture drew no moving text"
    );
    rgb.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

/// Draw a configured moving mark immediately after the background and mask,
/// beneath gameplay skin sprites, particles, and UI.
pub(crate) fn render_after_background(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::AfterBackground {
        render_moving(rgb, width, height, config, time)?;
    }
    Ok(())
}

/// Draw a configured moving mark beneath the custom gameplay UI layer.
pub(crate) fn render_before_gameplay_ui(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::BeforeGameplayUi
    {
        render_moving(rgb, width, height, config, time)?;
    }
    Ok(())
}

/// Draw gameplay UI and attribution in the normal order, followed by marks
/// explicitly assigned to the topmost layer.
pub(crate) fn render_after_gameplay_ui(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if !config.enabled {
        return Ok(());
    }
    render_attribution(rgb, width, height, config)?;
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::AfterGameplayUi {
        render_moving(rgb, width, height, config, time)?;
    }
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::Topmost {
        render_moving(rgb, width, height, config, time)?;
    }
    Ok(())
}

/// Append a moving watermark immediately after the background and mask to a GPU UI draw plan.
pub(crate) fn append_after_background_gpu_plan(
    plan: &mut crate::render_ui::UiGpuPlan,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::AfterBackground {
        append_moving_gpu_plan(plan, config, time)?;
    }
    Ok(())
}

/// Append a moving watermark beneath gameplay UI to a GPU UI draw plan.
pub(crate) fn append_before_gameplay_ui_gpu_plan(
    plan: &mut crate::render_ui::UiGpuPlan,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::BeforeGameplayUi
    {
        append_moving_gpu_plan(plan, config, time)?;
    }
    Ok(())
}

/// Append attribution and above-UI moving watermarks to a GPU UI draw plan.
pub(crate) fn append_after_gameplay_ui_gpu_plan(
    plan: &mut crate::render_ui::UiGpuPlan,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    if !config.enabled {
        return Ok(());
    }
    append_attribution_gpu_plan(plan, config)?;
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::AfterGameplayUi {
        append_moving_gpu_plan(plan, config, time)?;
    }
    if config.effective_moving_enabled() && config.moving.layer == WatermarkLayer::Topmost {
        append_moving_gpu_plan(plan, config, time)?;
    }
    Ok(())
}

fn append_attribution_gpu_plan(
    plan: &mut crate::render_ui::UiGpuPlan,
    config: &WatermarkConfig,
) -> Result<()> {
    if !config.effective_attribution_enabled() {
        return Ok(());
    }
    if config.attribution.font.is_none() {
        let bitmap = attribution_badge_bitmap();
        let (center, draw_size, source) = attribution_badge_layout(plan.width, plan.height, config);
        plan.append_watermark_image(
            bitmap,
            source,
            [255; 4],
            center,
            draw_size,
            0.0,
            config.attribution.opacity,
        );
        return Ok(());
    }
    let [width_f, height_f] = [f64::from(plan.width), f64::from(plan.height)];
    let output_scale = attribution_output_scale(plan.width, plan.height);
    let margin = (config.attribution.margin * output_scale)
        .min(width_f * 0.25)
        .min(height_f * 0.25);
    let available_width = (width_f - margin * 2.0).max(0.1);
    let available_height = (height_f - margin * 2.0).max(0.1);
    let measured = crate::render_ui::measure_watermark_text(
        ATTRIBUTION_TEXT,
        config.attribution.font_size,
        config.attribution.font.as_deref(),
        &config.fonts,
        &config.loaded_assets,
    );
    let scale = output_scale
        .min(available_width / measured[0].max(0.1))
        .min(available_height / measured[1].max(0.1));
    let center = [
        margin + measured[0] * scale * 0.5,
        height_f - margin - measured[1] * scale * 0.5,
    ];
    plan.append_watermark_text(
        ATTRIBUTION_TEXT,
        [255; 4],
        config.attribution.font_size,
        config.attribution.font.as_deref(),
        &config.fonts,
        &config.loaded_assets,
        measured,
        center,
        scale,
        0.0,
        config.attribution.opacity,
    );
    Ok(())
}

fn append_moving_gpu_plan(
    plan: &mut crate::render_ui::UiGpuPlan,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    let moving = &config.moving;
    let (size, image) = match &moving.content {
        WatermarkContent::Text { text } => (
            measure_moving_watermark_text(
                text,
                moving.font_size,
                moving.font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
            ),
            None,
        ),
        WatermarkContent::Image { asset, source } => {
            let bitmap = config
                .loaded_assets
                .get(asset)
                .with_context(|| format!("watermark image asset {asset:?} was not loaded"))?;
            let source_px = normalized_source(*source, bitmap.width, bitmap.height);
            let aspect = f64::from(source_px[2]) / f64::from(source_px[3].max(1));
            (
                [moving.image_height * aspect, moving.image_height],
                Some((bitmap, source_px)),
            )
        }
    };
    let Some(pose) = pose_at(config, time, plan.width, plan.height, size) else {
        return Ok(());
    };
    let center = [
        pose.anchor_x * f64::from(plan.width),
        pose.anchor_y * f64::from(plan.height),
    ];
    match &moving.content {
        WatermarkContent::Text { text } => {
            if moving.font.is_none() && noto_moving_text_available() {
                if let Some(bitmap) = config.moving_text_bitmap(text, moving.font_size) {
                    plan.append_watermark_image(
                        &bitmap,
                        [0, 0, bitmap.width, bitmap.height],
                        moving.color,
                        center,
                        [
                            f64::from(bitmap.width) * pose.scale,
                            f64::from(bitmap.height) * pose.scale,
                        ],
                        pose.rotation_degrees,
                        pose.opacity,
                    );
                }
                return Ok(());
            }
            plan.append_watermark_text(
                text,
                moving.color,
                moving.font_size,
                moving.font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                size,
                center,
                pose.scale,
                pose.rotation_degrees,
                pose.opacity,
            );
        }
        WatermarkContent::Image { .. } => {
            let (bitmap, source) = image.expect("image dimensions came from image content");
            plan.append_watermark_image(
                bitmap,
                source,
                moving.color,
                center,
                [size[0] * pose.scale, size[1] * pose.scale],
                pose.rotation_degrees,
                pose.opacity,
            );
        }
    }
    Ok(())
}

fn render_attribution(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &WatermarkConfig,
) -> Result<()> {
    if !config.effective_attribution_enabled() {
        return Ok(());
    }
    if config.attribution.font.is_none() {
        let bitmap = attribution_badge_bitmap();
        let (center, draw_size, source) = attribution_badge_layout(width, height, config);
        crate::render_ui::render_watermark_image(
            rgb,
            width,
            height,
            bitmap,
            source,
            [255; 4],
            center,
            draw_size,
            0.0,
            config.attribution.opacity,
        );
        return Ok(());
    }
    let [width_f, height_f] = [f64::from(width), f64::from(height)];
    let output_scale = attribution_output_scale(width, height);
    let margin = (config.attribution.margin * output_scale)
        .min(width_f * 0.25)
        .min(height_f * 0.25);
    let available_width = (width_f - margin * 2.0).max(0.1);
    let available_height = (height_f - margin * 2.0).max(0.1);
    let measured = crate::render_ui::measure_watermark_text(
        ATTRIBUTION_TEXT,
        config.attribution.font_size,
        config.attribution.font.as_deref(),
        &config.fonts,
        &config.loaded_assets,
    );
    let scale = output_scale
        .min(available_width / measured[0].max(0.1))
        .min(available_height / measured[1].max(0.1));
    let center = [
        margin + measured[0] * scale * 0.5,
        height_f - margin - measured[1] * scale * 0.5,
    ];
    crate::render_ui::render_watermark_text(
        rgb,
        width,
        height,
        ATTRIBUTION_TEXT,
        [255; 4],
        config.attribution.font_size,
        config.attribution.font.as_deref(),
        &config.fonts,
        &config.loaded_assets,
        measured,
        center,
        scale,
        0.0,
        config.attribution.opacity,
    );
    Ok(())
}

const DEFAULT_WATERMARK_LINE_HEIGHT: f64 = 1.2;

fn default_watermark_text_lines(text: &str) -> Vec<&str> {
    text.split('\n').take(16).collect()
}

/// Default moving text is drawn with Noto Sans JP (ExtraBold) whenever that font is
/// available: always on desktop, and on wasm once the browser has installed it.
pub(crate) fn noto_moving_text_available() -> bool {
    crate::chart_presentation::typography::font_available()
}

/// `loaded_assets` key of the generated default-font moving text bitmap. The text and size are
/// part of the key, so a stale bitmap is never used after an edit.
pub(crate) fn moving_text_asset_key(text: &str, font_size: f64) -> String {
    let size_tenths = (font_size.max(0.1) * 10.0).round() as u32;
    format!("\u{0}moving-text:{size_tenths}:{text}")
}

fn measure_default_watermark_text(text: &str, font_size: f64) -> [f64; 2] {
    use crate::chart_presentation::typography::{measure_text, FontWeight};
    let lines = default_watermark_text_lines(text);
    if lines.is_empty() {
        return [0.0, 0.0];
    }
    let text_w = lines
        .iter()
        .map(|line| measure_text(line, font_size, FontWeight::ExtraBold))
        .fold(0.0, f64::max);
    if text_w <= 0.0 {
        return [0.0, 0.0];
    }
    let pad = (font_size * 0.25).ceil().max(2.0);
    let line_h = font_size * DEFAULT_WATERMARK_LINE_HEIGHT;
    [
        (text_w + pad * 2.0).ceil(),
        (line_h * lines.len() as f64 + pad * 2.0).ceil(),
    ]
}

pub(crate) fn default_watermark_text_bitmap(
    text: &str,
    font_size: f64,
) -> Option<std::sync::Arc<UiBitmap>> {
    use crate::chart_presentation::typography::{draw_text_centered, FontWeight};
    use std::sync::{Arc, Mutex, OnceLock};
    // wasm builds have no Noto Sans JP until the browser installs it; the caller then uses the bitmap font.
    if !crate::chart_presentation::typography::font_available() {
        return None;
    }

    const MAX_CACHE_ENTRIES: usize = 64;
    type CacheMap = std::collections::HashMap<(String, u32), Arc<UiBitmap>>;
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();

    let size_tenths = (font_size.max(0.1) * 10.0).round() as u32;
    let key = (text.to_owned(), size_tenths);
    if let Some(hit) = CACHE
        .get_or_init(|| Mutex::new(CacheMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return Some(hit);
    }

    let [w_f, h_f] = measure_default_watermark_text(text, font_size);
    if w_f <= 0.0 || h_f <= 0.0 {
        return None;
    }
    let w = w_f.clamp(1.0, 4096.0) as u32;
    let h = h_f.clamp(1.0, 4096.0) as u32;
    let lines = default_watermark_text_lines(text);
    let pad = (font_size * 0.25).ceil().max(2.0);
    let line_h = font_size * DEFAULT_WATERMARK_LINE_HEIGHT;

    let mut mask_rgb = vec![0u8; (w as usize) * (h as usize) * 3];
    for (idx, line) in lines.iter().enumerate() {
        let y_center = pad + (idx as f64 + 0.5) * line_h;
        draw_text_centered(
            &mut mask_rgb,
            w,
            h,
            line,
            [255, 255, 255, 255],
            font_size,
            FontWeight::ExtraBold,
            f64::from(w) * 0.5,
            y_center,
            f64::from(w),
            1.0,
        );
    }

    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in mask_rgb.chunks_exact(3) {
        rgba.extend_from_slice(&[255, 255, 255, px[0]]);
    }
    let bitmap = Arc::new(UiBitmap {
        width: w,
        height: h,
        rgba: Arc::new(rgba),
    });

    let mut guard = CACHE
        .get_or_init(|| Mutex::new(CacheMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.len() >= MAX_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(key, Arc::clone(&bitmap));
    Some(bitmap)
}

fn measure_moving_watermark_text(
    text: &str,
    font_size: f64,
    font_name: Option<&str>,
    fonts: &BTreeMap<String, UiBitmapFont>,
    assets: &BTreeMap<String, std::sync::Arc<UiBitmap>>,
) -> [f64; 2] {
    if font_name.is_none() && noto_moving_text_available() {
        return measure_default_watermark_text(text, font_size);
    }
    crate::render_ui::measure_watermark_text(text, font_size, font_name, fonts, assets)
}

fn render_moving(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &WatermarkConfig,
    time: f64,
) -> Result<()> {
    let moving = &config.moving;
    let (size, image) = match &moving.content {
        WatermarkContent::Text { text } => (
            measure_moving_watermark_text(
                text,
                moving.font_size,
                moving.font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
            ),
            None,
        ),
        WatermarkContent::Image { asset, source } => {
            let bitmap = config
                .loaded_assets
                .get(asset)
                .with_context(|| format!("watermark image asset {asset:?} was not loaded"))?;
            let source_px = normalized_source(*source, bitmap.width, bitmap.height);
            let aspect = f64::from(source_px[2]) / f64::from(source_px[3].max(1));
            (
                [moving.image_height * aspect, moving.image_height],
                Some((bitmap, source_px)),
            )
        }
    };
    let Some(pose) = pose_at(config, time, width, height, size) else {
        return Ok(());
    };
    let center = [
        pose.anchor_x * f64::from(width),
        pose.anchor_y * f64::from(height),
    ];
    match &moving.content {
        WatermarkContent::Text { text } => {
            if moving.font.is_none() && noto_moving_text_available() {
                if let Some(bitmap) = config.moving_text_bitmap(text, moving.font_size) {
                    crate::render_ui::render_watermark_image(
                        rgb,
                        width,
                        height,
                        &bitmap,
                        [0, 0, bitmap.width, bitmap.height],
                        moving.color,
                        center,
                        [
                            f64::from(bitmap.width) * pose.scale,
                            f64::from(bitmap.height) * pose.scale,
                        ],
                        pose.rotation_degrees,
                        pose.opacity,
                    );
                }
                return Ok(());
            }
            crate::render_ui::render_watermark_text(
                rgb,
                width,
                height,
                text,
                moving.color,
                moving.font_size,
                moving.font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                size,
                center,
                pose.scale,
                pose.rotation_degrees,
                pose.opacity,
            );
        }
        WatermarkContent::Image { .. } => {
            let (bitmap, source) = image.expect("image dimensions came from image content");
            crate::render_ui::render_watermark_image(
                rgb,
                width,
                height,
                bitmap,
                source,
                moving.color,
                center,
                [size[0] * pose.scale, size[1] * pose.scale],
                pose.rotation_degrees,
                pose.opacity,
            );
        }
    }
    Ok(())
}

fn normalized_source(source: [f64; 4], width: u32, height: u32) -> [u32; 4] {
    let x = (source[0] * f64::from(width)).round() as u32;
    let y = (source[1] * f64::from(height)).round() as u32;
    let right = ((source[0] + source[2]) * f64::from(width)).round() as u32;
    let bottom = ((source[1] + source[3]) * f64::from(height)).round() as u32;
    [
        x,
        y,
        right.saturating_sub(x).max(1),
        bottom.saturating_sub(y).max(1),
    ]
}

fn validate_waypoints(points: &[[f64; 2]], segment_seconds: f64) -> Result<()> {
    if !segment_seconds.is_finite() || segment_seconds <= 0.0 || segment_seconds > 1.0e6 {
        bail!("watermark movement segment duration must be finite and positive");
    }
    if points.len() > 4096
        || points
            .iter()
            .flatten()
            .any(|v| !v.is_finite() || !(0.0..=1.0).contains(v))
    {
        bail!("watermark waypoints must be at most 4096 normalized coordinates");
    }
    Ok(())
}

fn validate_visual(size: f64, opacity: f64) -> Result<()> {
    if !size.is_finite() || !(0.1..=8192.0).contains(&size) {
        bail!("watermark font size must be finite and in 0.1..=8192");
    }
    if !opacity.is_finite() || !(0.0..=1.0).contains(&opacity) {
        bail!("watermark opacity must be within 0..=1");
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WatermarkPose {
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub scale: f64,
    pub rotation_degrees: f64,
    pub opacity: f64,
}

/// Return the deterministic moving-watermark pose that the renderer uses at
/// an absolute frame time. This is a logical placement observation for
/// diagnostics; it does not draw or mutate the watermark configuration.
pub fn sample_pose(
    config: &WatermarkConfig,
    time: f64,
    width: u32,
    height: u32,
) -> Result<Option<WatermarkPose>> {
    if !config.effective_moving_enabled() {
        return Ok(None);
    }
    let moving = &config.moving;
    let size = match &moving.content {
        WatermarkContent::Text { text } => measure_moving_watermark_text(
            text,
            moving.font_size,
            moving.font.as_deref(),
            &config.fonts,
            &config.loaded_assets,
        ),
        WatermarkContent::Image { asset, source } => {
            let bitmap = config
                .loaded_assets
                .get(asset)
                .with_context(|| format!("watermark image asset {asset:?} was not loaded"))?;
            let source_px = normalized_source(*source, bitmap.width, bitmap.height);
            let aspect = f64::from(source_px[2]) / f64::from(source_px[3].max(1));
            [moving.image_height * aspect, moving.image_height]
        }
    };
    Ok(pose_at(config, time, width, height, size))
}

/// `f64::clamp` panics when the bounds are reversed, which happens when a mark
/// fills the whole area and rounding leaves the lower bound just above the upper
/// one. Such a mark has only one sensible position: the middle.
fn clamp_or_center(value: f64, minimum: f64, maximum: f64) -> f64 {
    if minimum > maximum {
        (minimum + maximum) * 0.5
    } else {
        value.clamp(minimum, maximum)
    }
}

/// Return None when the optional mark is disabled/outside its timing window.
fn pose_at(
    config: &WatermarkConfig,
    time: f64,
    width: u32,
    height: u32,
    unscaled_size: [f64; 2],
) -> Option<WatermarkPose> {
    let moving = &config.moving;
    if !config.effective_moving_enabled() || !time.is_finite() {
        return None;
    }
    let local = time - moving.timing.start_time;
    if local < 0.0 {
        return None;
    }
    let local = if let Some(duration) = moving.timing.duration {
        if moving.timing.repeat {
            local.rem_euclid(duration)
        } else if local > duration {
            return None;
        } else {
            local
        }
    } else {
        local
    };

    let animation_phase = moving.animation.as_ref().map_or(0.0, |a| {
        (std::f64::consts::TAU * local / a.period_seconds + a.phase_radians).sin()
    });
    let animation = moving.animation.as_ref();
    let mut scale =
        moving.scale * (1.0 + animation.map_or(0.0, |a| a.scale_amplitude * animation_phase));
    let rotation = moving.rotation_degrees
        + animation.map_or(0.0, |a| a.rotation_amplitude_degrees * animation_phase);
    let opacity = (moving.opacity
        + animation.map_or(0.0, |a| a.opacity_amplitude * animation_phase))
    .clamp(0.0, 1.0);
    if !scale.is_finite() || scale <= 0.0 || !rotation.is_finite() {
        return None;
    }

    let width = f64::from(width.max(1));
    let height = f64::from(height.max(1));
    let mut box_width = unscaled_size[0].max(1.0) * scale;
    let mut box_height = unscaled_size[1].max(1.0) * scale;
    let angle = rotation.to_radians();
    let [left, top, bound_w, bound_h] = moving.bounds;
    let bx0 = left * width;
    let by0 = top * height;
    let bx1 = (left + bound_w) * width;
    let by1 = (top + bound_h) * height;
    let rotated_dimensions = |w: f64, h: f64| {
        [
            angle.cos().abs() * w + angle.sin().abs() * h,
            angle.sin().abs() * w + angle.cos().abs() * h,
        ]
    };
    let initial_extents = rotated_dimensions(box_width, box_height);
    let fit_scale = ((bx1 - bx0) / initial_extents[0].max(1.0))
        .min((by1 - by0) / initial_extents[1].max(1.0))
        .min(1.0);
    scale *= fit_scale;
    box_width *= fit_scale;
    box_height *= fit_scale;
    let [rotated_width, rotated_height] = rotated_dimensions(box_width, box_height);
    let half_w = rotated_width * 0.5;
    let half_h = rotated_height * 0.5;
    let min_cx = (bx0 + half_w) / width;
    let max_cx = (bx1 - half_w) / width;
    let min_cy = (by0 + half_h) / height;
    let max_cy = (by1 - half_h) / height;
    let safe_bounds = [
        min_cx,
        min_cy,
        (max_cx - min_cx).max(0.0),
        (max_cy - min_cy).max(0.0),
    ];
    let anchor = moving.anchor.fractions();
    let start_center = [
        moving.start[0] + (0.5 - anchor[0]) * (rotated_width / width),
        moving.start[1] + (0.5 - anchor[1]) * (rotated_height / height),
    ];
    let requested = match &moving.movement {
        WatermarkMovement::Static => start_center,
        WatermarkMovement::Linear { velocity, boundary } => [
            linear_coordinate(
                start_center[0],
                velocity[0],
                local,
                safe_bounds[0],
                safe_bounds[0] + safe_bounds[2],
                *boundary,
            ),
            linear_coordinate(
                start_center[1],
                velocity[1],
                local,
                safe_bounds[1],
                safe_bounds[1] + safe_bounds[3],
                *boundary,
            ),
        ],
        WatermarkMovement::Waypoints {
            points,
            segment_seconds,
            interpolation,
            repeat,
        } => {
            let mut nodes = Vec::with_capacity(points.len() + 1);
            nodes.push(moving.start);
            nodes.extend(points.iter().copied());
            let p = follow_waypoints(&nodes, local, *segment_seconds, *interpolation, *repeat);
            [
                p[0] + (0.5 - anchor[0]) * (rotated_width / width),
                p[1] + (0.5 - anchor[1]) * (rotated_height / height),
            ]
        }
        WatermarkMovement::RandomWaypoints {
            segment_seconds,
            interpolation,
        } => {
            let segment = (local / segment_seconds).floor().max(0.0) as u64;
            let phase = (local / segment_seconds - segment as f64).clamp(0.0, 1.0);
            let a = if segment == 0 {
                start_center
            } else {
                random_point(moving.seed, segment, safe_bounds)
            };
            let b = random_point(moving.seed, segment.saturating_add(1), safe_bounds);
            lerp_point(a, b, interpolate(phase, *interpolation))
        }
    };
    let clamped_center_x = clamp_or_center(requested[0] * width, bx0 + half_w, bx1 - half_w);
    let clamped_center_y = clamp_or_center(requested[1] * height, by0 + half_h, by1 - half_h);

    Some(WatermarkPose {
        anchor_x: clamped_center_x / width,
        anchor_y: clamped_center_y / height,
        scale,
        rotation_degrees: rotation,
        opacity,
    })
}

fn follow_waypoints(
    points: &[[f64; 2]],
    elapsed: f64,
    segment_seconds: f64,
    interpolation: WatermarkInterpolation,
    repeat: bool,
) -> [f64; 2] {
    if points.len() <= 1 {
        return points.first().copied().unwrap_or([0.5, 0.5]);
    }
    let close_loop = repeat && points.last() != points.first();
    let segments = if close_loop {
        points.len()
    } else {
        points.len() - 1
    };
    let mut step = (elapsed / segment_seconds).max(0.0);
    if repeat {
        step = step.rem_euclid(segments as f64);
    } else {
        step = step.min(segments as f64);
    }
    let index = (step.floor() as usize).min(segments - 1);
    let phase = if !repeat && step >= segments as f64 {
        1.0
    } else {
        step.fract()
    };
    let next = if close_loop && index + 1 == points.len() {
        points[0]
    } else {
        points[index + 1]
    };
    lerp_point(points[index], next, interpolate(phase, interpolation))
}

fn interpolate(value: f64, interpolation: WatermarkInterpolation) -> f64 {
    match interpolation {
        WatermarkInterpolation::Linear => value,
        WatermarkInterpolation::SmoothStep => value * value * (3.0 - 2.0 * value),
    }
}

fn lerp_point(a: [f64; 2], b: [f64; 2], t: f64) -> [f64; 2] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn linear_coordinate(
    start: f64,
    velocity: f64,
    time: f64,
    minimum: f64,
    maximum: f64,
    boundary: LinearBoundary,
) -> f64 {
    let span = maximum - minimum;
    if span <= f64::EPSILON {
        return (minimum + maximum) * 0.5;
    }
    let offset = start.clamp(minimum, maximum) - minimum + velocity * time;
    match boundary {
        LinearBoundary::Clamp => minimum + offset.clamp(0.0, span),
        LinearBoundary::Wrap => minimum + offset.rem_euclid(span),
        LinearBoundary::Bounce => {
            let phase = offset.rem_euclid(span * 2.0);
            minimum
                + if phase <= span {
                    phase
                } else {
                    span * 2.0 - phase
                }
        }
    }
}

fn random_point(seed: u64, index: u64, bounds: [f64; 4]) -> [f64; 2] {
    let first = mix64(seed ^ index.wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let second = mix64(first ^ 0xd1b5_4a32_d192_ed03);
    [
        bounds[0] + unit_f64(first) * bounds[2],
        bounds[1] + unit_f64(second) * bounds[3],
    ]
}

fn mix64(mut value: u64) -> u64 {
    value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}

fn unit_f64(value: u64) -> f64 {
    (value >> 11) as f64 / ((1u64 << 53) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    #[test]
    fn standalone_profile_rejects_an_unsupported_future_schema() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("future-watermark.json");
        std::fs::write(
            &path,
            br#"{"format":"sono-renderer-watermark-profile","schema_version":2}"#,
        )
        .unwrap();
        assert!(WatermarkConfig::load_profile(path)
            .unwrap_err()
            .to_string()
            .contains("newer than supported"));
    }

    #[test]
    fn master_switch_subordinates_moving_watermark() {
        let mut config = WatermarkConfig::default();
        config.moving.enabled = true;
        assert!(config.effective_moving_enabled());
        config.enabled = false;
        assert!(!config.effective_moving_enabled());
        assert!(pose_at(&config, 1.0, 1280, 720, [240.0, 42.0]).is_none());
    }

    #[test]
    fn random_waypoint_is_seekable_seeded_and_worker_independent() {
        let mut config = WatermarkConfig::default();
        config.moving.enabled = true;
        config.moving.movement = WatermarkMovement::RandomWaypoints {
            segment_seconds: 1.25,
            interpolation: WatermarkInterpolation::SmoothStep,
        };
        let a = pose_at(&config, 8.375, 1280, 720, [300.0, 48.0]).unwrap();
        let _ = pose_at(&config, 2.0, 1280, 720, [300.0, 48.0]).unwrap();
        let b = pose_at(&config, 8.375, 1280, 720, [300.0, 48.0]).unwrap();
        assert_eq!(a, b);
        config.moving.seed += 1;
        let changed = pose_at(&config, 8.375, 1280, 720, [300.0, 48.0]).unwrap();
        assert_ne!(
            [a.anchor_x, a.anchor_y],
            [changed.anchor_x, changed.anchor_y]
        );
    }

    #[test]
    fn linear_boundaries_and_waypoint_interpolation_are_configurable() {
        assert_eq!(
            linear_coordinate(0.5, 0.75, 1.0, 0.0, 1.0, LinearBoundary::Bounce),
            0.75
        );
        assert_eq!(
            linear_coordinate(0.5, 0.75, 1.0, 0.0, 1.0, LinearBoundary::Wrap),
            0.25
        );
        assert_eq!(
            linear_coordinate(0.5, 0.75, 1.0, 0.0, 1.0, LinearBoundary::Clamp),
            1.0
        );
        let nodes = [[0.2, 0.2], [0.8, 0.6]];
        assert_eq!(
            follow_waypoints(&nodes, 0.5, 1.0, WatermarkInterpolation::Linear, false),
            [0.5, 0.4]
        );
        let smooth = follow_waypoints(&nodes, 0.25, 1.0, WatermarkInterpolation::SmoothStep, false);
        assert!((smooth[0] - 0.29375).abs() < f64::EPSILON * 4.0);
        assert!((smooth[1] - 0.2625).abs() < f64::EPSILON * 4.0);
        assert_eq!(
            follow_waypoints(&nodes, 1.5, 1.0, WatermarkInterpolation::Linear, true),
            [0.5, 0.4]
        );
    }

    #[test]
    fn image_geometry_respects_bounds_on_portrait_and_landscape_frames() {
        let mut config = WatermarkConfig::default();
        config.moving.enabled = true;
        config.moving.start = [1.0, 1.0];
        config.moving.rotation_degrees = 31.0;
        for (width, height) in [(1280, 720), (768, 1024), (160, 90)] {
            let pose = pose_at(&config, 0.0, width, height, [420.0, 80.0]).unwrap();
            let angle = pose.rotation_degrees.to_radians();
            let w = 420.0 * pose.scale;
            let h = 80.0 * pose.scale;
            let extent_x = angle.cos().abs() * w + angle.sin().abs() * h;
            let extent_y = angle.sin().abs() * w + angle.cos().abs() * h;
            let left = pose.anchor_x * f64::from(width) - extent_x * 0.5;
            let top = pose.anchor_y * f64::from(height) - extent_y * 0.5;
            assert!(left >= 0.05 * f64::from(width) - 1.0);
            assert!(top >= 0.05 * f64::from(height) - 1.0);
            assert!(left + extent_x <= 0.95 * f64::from(width) + 1.0);
            assert!(top + extent_y <= 0.95 * f64::from(height) + 1.0);
        }
    }

    #[test]
    fn timing_and_animation_are_renderer_time_driven() {
        let mut config = WatermarkConfig::default();
        config.moving.enabled = true;
        config.moving.timing = WatermarkTiming {
            start_time: 2.0,
            duration: Some(3.0),
            repeat: false,
        };
        assert!(pose_at(&config, 1.99, 1280, 720, [200.0, 40.0]).is_none());
        assert!(pose_at(&config, 5.01, 1280, 720, [200.0, 40.0]).is_none());
        assert!(pose_at(&config, 2.0, 1280, 720, [200.0, 40.0]).is_some());
    }

    #[test]
    fn validation_rejects_invalid_asset_and_bounds_references() {
        let mut config = WatermarkConfig::default();
        config.moving.content = WatermarkContent::Image {
            asset: "missing".into(),
            source: full_source(),
        };
        assert!(config.validate().is_err());
        config.moving.content = WatermarkContent::default();
        config.moving.bounds = [0.8, 0.1, 0.4, 0.5];
        assert!(config.validate().is_err());
    }

    #[test]
    fn attribution_literal_is_not_a_configurable_field() {
        let config = WatermarkConfig::default();
        let encoded = serde_json::to_value(config).unwrap();
        assert!(encoded["attribution"].get("text").is_none());
        assert!(encoded["attribution"].get("position").is_none());
        assert_eq!(
            ATTRIBUTION_TEXT,
            "\u{203b}Made with\u{300c}Sono-Renderer\u{300d}by Nexint."
        );
    }

    #[test]
    fn attribution_renders_inside_small_landscape_and_4_3_outputs() {
        for (width, height) in [(1280, 720), (1024, 768), (320, 180), (160, 90)] {
            let mut pixels = vec![32; width as usize * height as usize * 3];
            let config = WatermarkConfig::default();
            config.validate().unwrap();
            render_after_gameplay_ui(&mut pixels, width, height, &config, 0.0).unwrap();
            let changed: Vec<_> = pixels
                .chunks_exact(3)
                .enumerate()
                .filter_map(|(index, pixel)| (pixel != [32, 32, 32]).then_some(index))
                .collect();
            assert!(
                !changed.is_empty(),
                "attribution vanished at {width}x{height}"
            );
            assert_eq!(pixels.len(), width as usize * height as usize * 3);
            let coordinates: Vec<_> = changed
                .iter()
                .map(|index| (*index as u32 % width, *index as u32 / width))
                .collect();
            let margin = (10.0 * attribution_output_scale(width, height))
                .min(f64::from(width) * 0.25)
                .min(f64::from(height) * 0.25);
            let min_x = coordinates.iter().map(|(x, _)| *x).min().unwrap();
            let max_x = coordinates.iter().map(|(x, _)| *x).max().unwrap();
            let min_y = coordinates.iter().map(|(_, y)| *y).min().unwrap();
            let max_y = coordinates.iter().map(|(_, y)| *y).max().unwrap();
            assert!(f64::from(min_x) >= margin - 1.0);
            assert!(f64::from(max_x) < f64::from(width) - margin + 1.0);
            assert!(f64::from(max_y) < f64::from(height) - margin + 1.0);
            assert!(
                min_y > height * 3 / 4,
                "attribution was not bottom-anchored"
            );
        }
    }

    #[test]
    fn master_off_leaves_both_compositor_stages_pixel_identical() {
        let mut config = WatermarkConfig::default();
        config.enabled = false;
        config.moving.enabled = true;
        config.moving.movement = WatermarkMovement::RandomWaypoints {
            segment_seconds: 1.0,
            interpolation: WatermarkInterpolation::Linear,
        };
        let mut pixels = vec![12; 320 * 180 * 3];
        let before = pixels.clone();
        render_before_gameplay_ui(&mut pixels, 320, 180, &config, 10.0).unwrap();
        render_after_gameplay_ui(&mut pixels, 320, 180, &config, 10.0).unwrap();
        assert_eq!(pixels, before);
    }

    #[test]
    fn moving_image_asset_is_tinted_rotated_and_composited() {
        let mut config = WatermarkConfig::default();
        config
            .assets
            .insert("fixture".into(), PathBuf::from("fixture.png"));
        config.loaded_assets.insert(
            "fixture".into(),
            Arc::new(UiBitmap {
                width: 8,
                height: 4,
                rgba: Arc::new(vec![255; 8 * 4 * 4]),
            }),
        );
        config.moving.enabled = true;
        config.moving.content = WatermarkContent::Image {
            asset: "fixture".into(),
            source: [0.0, 0.0, 1.0, 1.0],
        };
        config.moving.image_height = 28.0;
        config.moving.color = [255, 40, 20, 255];
        config.moving.opacity = 0.5;
        config.moving.rotation_degrees = 17.0;
        let mut pixels = vec![0; 160 * 90 * 3];
        render_after_gameplay_ui(&mut pixels, 160, 90, &config, 0.0).unwrap();
        assert!(pixels.chunks_exact(3).any(|p| p[0] > p[1] && p[0] > 0));
    }

    #[test]
    fn configured_sparse_bitmap_font_uses_custom_and_fallback_glyphs() {
        let mut config = WatermarkConfig::default();
        config
            .assets
            .insert("one-pixel".into(), PathBuf::from("one.png"));
        config.loaded_assets.insert(
            "one-pixel".into(),
            Arc::new(UiBitmap {
                width: 1,
                height: 1,
                rgba: Arc::new(vec![255; 4]),
            }),
        );
        config.fonts.insert(
            "custom-sparse".into(),
            UiBitmapFont {
                asset: "one-pixel".into(),
                glyph_width: 1,
                glyph_height: 1,
                columns: 1,
                first_codepoint: 32,
                advance: 0.9,
                glyph_map: BTreeMap::from([("M".into(), 0)]),
                glyph_assets: BTreeMap::new(),
                glyph_scales: BTreeMap::new(),
                glyph_advances: BTreeMap::new(),
                center_spacing: None,
                glyph_max_dimension: None,
            },
        );
        config.attribution.font = Some("custom-sparse".into());
        for (font_size, width, height) in [(14.0, 640, 360), (24.0, 1024, 768), (9.0, 320, 180)] {
            config.attribution.font_size = font_size;
            let mut pixels = vec![0; width as usize * height as usize * 3];
            render_after_gameplay_ui(&mut pixels, width, height, &config, 0.0).unwrap();
            assert!(pixels.chunks_exact(3).any(|p| *p != [0, 0, 0]));
        }
    }

    #[test]
    fn default_attribution_badge_scales_with_the_output() {
        let config = WatermarkConfig::default();
        assert_eq!(config.attribution.font_size, 42.0);
        assert_eq!(config.attribution.opacity, 0.72);
        assert_eq!(config.attribution.margin, 10.0);
        let bitmap = attribution_badge_bitmap();
        let aspect = f64::from(bitmap.width) / f64::from(bitmap.height.max(1));
        for (width, height) in [
            (1280, 720),
            (1920, 1080),
            (2560, 1440),
            (3840, 2160),
            (1080, 1920),
            (320, 180),
        ] {
            let (center, size, source) = attribution_badge_layout(width, height, &config);
            let [w, h] = [f64::from(width), f64::from(height)];
            let output_scale = w.min(h) / 1080.0;
            let margin = (10.0 * output_scale).min(w * 0.25).min(h * 0.25);
            let target_h = 42.0 * output_scale;
            let target_w = target_h * aspect;
            let scale = 1.0_f64
                .min((w - margin * 2.0).max(0.1) / target_w.max(0.1))
                .min((h - margin * 2.0).max(0.1) / target_h.max(0.1));
            let expected_size = [target_w * scale, target_h * scale];
            let expected_center = [
                margin + expected_size[0] * 0.5,
                h - margin - expected_size[1] * 0.5,
            ];
            assert!((size[0] - expected_size[0]).abs() < 1e-9);
            assert!((size[1] - expected_size[1]).abs() < 1e-9);
            assert!((center[0] - expected_center[0]).abs() < 1e-9);
            assert!((center[1] - expected_center[1]).abs() < 1e-9);
            assert_eq!(source, [0, 0, bitmap.width, bitmap.height]);
        }
    }

    #[test]
    fn all_three_attribution_states_and_after_background_layer_work() {
        let width = 320u32;
        let height = 180u32;
        let bg_pixel = [20u8, 20, 20];

        // State 1: Attribution OFF (even with custom enabled) -> zero pixels changed anywhere.
        let mut off = WatermarkConfig::default();
        off.enabled = false;
        off.moving.enabled = true;
        off.moving.layer = WatermarkLayer::AfterBackground;
        off.moving.content = WatermarkContent::Text {
            text: "CUSTOM".into(),
        };
        let mut pixels_off = vec![bg_pixel[0]; width as usize * height as usize * 3];
        render_after_background(&mut pixels_off, width, height, &off, 0.0).unwrap();
        render_before_gameplay_ui(&mut pixels_off, width, height, &off, 0.0).unwrap();
        render_after_gameplay_ui(&mut pixels_off, width, height, &off, 0.0).unwrap();
        assert!(pixels_off.chunks_exact(3).all(|p| p == bg_pixel));

        // State 2: Attribution ON + custom OFF -> attribution only, after_background is no-op.
        let mut attr_only = WatermarkConfig::default();
        attr_only.enabled = true;
        attr_only.moving.enabled = false;
        attr_only.moving.layer = WatermarkLayer::AfterBackground;
        let mut pixels_attr_only = vec![bg_pixel[0]; width as usize * height as usize * 3];
        render_after_background(&mut pixels_attr_only, width, height, &attr_only, 0.0).unwrap();
        assert!(pixels_attr_only.chunks_exact(3).all(|p| p == bg_pixel));
        render_after_gameplay_ui(&mut pixels_attr_only, width, height, &attr_only, 0.0).unwrap();
        assert!(pixels_attr_only.chunks_exact(3).any(|p| p != bg_pixel));

        // State 3: Attribution ON + custom ON (AfterBackground) -> custom renders in after_background,
        // attribution renders in after_gameplay_ui without overwriting after_background-only region.
        let mut both = WatermarkConfig::default();
        both.enabled = true;
        both.moving.enabled = true;
        both.moving.layer = WatermarkLayer::AfterBackground;
        both.moving.movement = WatermarkMovement::Static;
        both.moving.start = [0.5, 0.25];
        both.moving.opacity = 0.8;
        both.moving.content = WatermarkContent::Text {
            text: "BG-MARK".into(),
        };
        let mut pixels_after_bg = vec![bg_pixel[0]; width as usize * height as usize * 3];
        render_after_background(&mut pixels_after_bg, width, height, &both, 0.0).unwrap();
        assert!(pixels_after_bg.chunks_exact(3).any(|p| p != bg_pixel));
        let mut pixels_both = pixels_after_bg.clone();
        render_after_gameplay_ui(&mut pixels_both, width, height, &both, 0.0).unwrap();
        assert_ne!(pixels_both, pixels_attr_only);
        assert_ne!(pixels_both, pixels_after_bg);
    }

    #[test]
    fn stationary_above_attribution_and_deterministic_bounce_wrap_clamp_poses() {
        let mut stationary = WatermarkConfig::default();
        stationary.enabled = true;
        stationary.moving.enabled = true;
        stationary.moving.movement = WatermarkMovement::Static;
        stationary.moving.start = [0.2, 0.72];
        let pose_t0 = pose_at(&stationary, 0.0, 1280, 720, [200.0, 36.0]).unwrap();
        let pose_t5 = pose_at(&stationary, 5.0, 1280, 720, [200.0, 36.0]).unwrap();
        assert_eq!(pose_t0, pose_t5);
        assert!(
            pose_t0.anchor_y < 0.85,
            "stationary mark sits above bottom attribution"
        );

        for boundary in [
            LinearBoundary::Bounce,
            LinearBoundary::Wrap,
            LinearBoundary::Clamp,
        ] {
            let mut moving = WatermarkConfig::default();
            moving.enabled = true;
            moving.moving.enabled = true;
            moving.moving.start = [0.5, 0.5];
            moving.moving.movement = WatermarkMovement::Linear {
                velocity: [0.4, 0.3],
                boundary,
            };
            let p1 = pose_at(&moving, 2.5, 1280, 720, [160.0, 32.0]).unwrap();
            let _ = pose_at(&moving, 9.0, 1280, 720, [160.0, 32.0]).unwrap();
            let p2 = pose_at(&moving, 2.5, 1280, 720, [160.0, 32.0]).unwrap();
            assert_eq!(p1, p2, "pose_at must be deterministic for {boundary:?}");
            assert!((0.05..=0.95).contains(&p1.anchor_x));
            assert!((0.05..=0.95).contains(&p1.anchor_y));
        }
    }

    #[test]
    fn unicode_and_long_text_stay_clamped_within_bounds() {
        let mut config = WatermarkConfig::default();
        config.enabled = true;
        config.moving.enabled = true;
        config.moving.content = WatermarkContent::Text {
            text: "※日本語テストWatermark🎵".repeat(12),
        };
        config.moving.font_size = 64.0;
        config.moving.rotation_degrees = 25.0;
        config.validate().unwrap();
        let size = crate::render_ui::measure_watermark_text(
            match &config.moving.content {
                WatermarkContent::Text { text } => text,
                _ => unreachable!(),
            },
            config.moving.font_size,
            None,
            &config.fonts,
            &config.loaded_assets,
        );
        let pose = pose_at(&config, 0.0, 640, 360, size).unwrap();
        assert!(pose.scale > 0.0 && pose.scale <= 1.0);
        let angle = pose.rotation_degrees.to_radians();
        let w = size[0] * pose.scale;
        let h = size[1] * pose.scale;
        let extent_x = angle.cos().abs() * w + angle.sin().abs() * h;
        let extent_y = angle.sin().abs() * w + angle.cos().abs() * h;
        assert!(extent_x <= 640.0 * 0.90 + 1.0);
        assert!(extent_y <= 360.0 * 0.90 + 1.0);
    }

    #[test]
    fn serde_backward_compat_for_existing_and_after_background_layers() {
        let legacy: WatermarkConfig = serde_json::from_str(
            r#"{"enabled":true,"moving":{"enabled":true,"content":{"kind":"text","text":"Legacy"}}}"#,
        )
        .unwrap();
        assert_eq!(legacy.moving.layer, WatermarkLayer::AfterGameplayUi);

        for (raw, expected) in [
            ("after-background", WatermarkLayer::AfterBackground),
            ("before-gameplay-ui", WatermarkLayer::BeforeGameplayUi),
            ("after-gameplay-ui", WatermarkLayer::AfterGameplayUi),
            ("topmost", WatermarkLayer::Topmost),
        ] {
            let decoded: WatermarkLayer = serde_json::from_str(&format!("\"{raw}\"")).unwrap();
            assert_eq!(decoded, expected);
            assert_eq!(
                serde_json::to_string(&expected).unwrap(),
                format!("\"{raw}\"")
            );
        }
    }

    #[test]
    fn linear_bounce_reverses_at_safe_edge_without_stalling() {
        let mut config = WatermarkConfig::default();
        config.moving.enabled = true;
        config.moving.rotation_degrees = 0.0;
        config.moving.scale = 1.0;
        config.moving.bounds = [0.1, 0.1, 0.8, 0.8];
        config.moving.start = [0.5, 0.5];
        config.moving.movement = WatermarkMovement::Linear {
            velocity: [0.4, 0.0],
            boundary: LinearBoundary::Bounce,
        };
        config.moving.content = WatermarkContent::Image {
            asset: "box".into(),
            source: [0.0, 0.0, 1.0, 1.0],
        };
        config.moving.image_height = 100.0;
        config.loaded_assets.insert(
            "box".into(),
            Arc::new(UiBitmap {
                width: 200,
                height: 100,
                rgba: Arc::new(vec![255; 200 * 100 * 4]),
            }),
        );
        // 1000px wide: box width 200px (0.2), safe center x is [0.2, 0.8].
        // From 0.5 at +0.4/s, it hits 0.8 at t=0.75 and must immediately reverse.
        let before = sample_pose(&config, 0.70, 1000, 1000).unwrap().unwrap();
        let edge = sample_pose(&config, 0.75, 1000, 1000).unwrap().unwrap();
        let after = sample_pose(&config, 0.80, 1000, 1000).unwrap().unwrap();
        assert!((edge.anchor_x - 0.8).abs() < 1e-9);
        assert!(before.anchor_x < edge.anchor_x);
        assert!(after.anchor_x < edge.anchor_x);
        assert!((before.anchor_x - after.anchor_x).abs() < 1e-9);
    }

    #[test]
    fn repeating_waypoints_close_loop_smoothly() {
        let points = [[0.2, 0.5], [0.8, 0.5]];
        // Closed loop has 2 segments: [0.2 -> 0.8] (t=0..1) and [0.8 -> 0.2] (t=1..2).
        let mid_return = follow_waypoints(&points, 1.5, 1.0, WatermarkInterpolation::Linear, true);
        let loop_end = follow_waypoints(&points, 2.0, 1.0, WatermarkInterpolation::Linear, true);
        assert!((mid_return[0] - 0.5).abs() < 1e-9);
        assert!((loop_end[0] - 0.2).abs() < 1e-9);
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    #[test]
    fn default_watermark_uses_noto_sans_jp_extrabold_and_caches_bitmap() {
        let first = default_watermark_text_bitmap("Sono-Renderer テスト", 36.0)
            .expect("bitmap should rasterize");
        let second = default_watermark_text_bitmap("Sono-Renderer テスト", 36.0)
            .expect("cached bitmap should hit");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(first
            .rgba
            .chunks_exact(4)
            .any(|px| px[3] > 0 && px[3] < 255));
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    #[test]
    fn default_watermark_measures_multilingual_text_without_clipping() {
        let en = measure_default_watermark_text("Sono-Renderer", 36.0);
        let jp = measure_default_watermark_text("日本語ウォーターマーク", 36.0);
        let mixed = measure_default_watermark_text("Sono-Renderer / テスト\nLine 2", 36.0);
        assert!(en[0] > 40.0 && en[1] > 36.0);
        assert!(jp[0] > en[0]);
        assert!(mixed[1] > en[1] * 1.5);
        assert_eq!(measure_default_watermark_text("   ", 36.0), [0.0, 0.0]);
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    #[test]
    fn default_watermark_rotated_pose_stays_within_safe_bounds() {
        let mut config = WatermarkConfig::default();
        config.enabled = true;
        config.moving.enabled = true;
        config.moving.content = WatermarkContent::Text {
            text: "Rotated テスト".into(),
        };
        config.moving.font_size = 32.0;
        config.moving.opacity = 0.85;
        config.moving.rotation_degrees = 35.0;
        config.moving.start = [0.5, 0.5];
        config.moving.movement = WatermarkMovement::Linear {
            velocity: [0.6, 0.5],
            boundary: LinearBoundary::Bounce,
        };
        let pose = sample_pose(&config, 1.25, 640, 360).unwrap().unwrap();
        assert!(pose.anchor_x > 0.0 && pose.anchor_x < 1.0);
        assert!(pose.anchor_y > 0.0 && pose.anchor_y < 1.0);
        let mut rgb = vec![0u8; 640 * 360 * 3];
        render_moving(&mut rgb, 640, 360, &config, 1.25).unwrap();
        assert!(rgb.iter().any(|&v| v > 0));
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;

    #[test]
    fn moving_japanese_text_pixels_match_the_golden_hash() {
        // Desktop and browser-core compile this same source; renderer-core asserts the same golden.
        assert_eq!(moving_text_parity_hash(), MOVING_TEXT_PARITY_GOLDEN);
    }
}

#[cfg(test)]
mod mode_tests {
    use super::*;

    #[test]
    fn gui_choices_offer_custom_only_and_each_choice_is_reachable() {
        assert_eq!(
            WatermarkMode::GUI_CHOICES,
            [
                WatermarkMode::Default,
                WatermarkMode::CustomWithDefault,
                WatermarkMode::CustomOnly,
                WatermarkMode::None
            ]
        );
        assert_ne!(WatermarkConfig::default().mode(), WatermarkMode::CustomOnly);
        for choice in WatermarkMode::GUI_CHOICES {
            // Starting from every mode, a GUI choice yields exactly that choice.
            for start in WatermarkMode::ALL {
                let mut config = WatermarkConfig::default();
                config.set_mode(start);
                config.set_mode(choice);
                assert_eq!(config.mode(), choice);
            }
        }
    }

    #[test]
    fn custom_only_is_kept_until_another_mode_is_chosen() {
        let mut config = WatermarkConfig::default();
        config.set_mode(WatermarkMode::CustomOnly);
        config.moving.content = WatermarkContent::Text {
            text: "EXTERNAL".into(),
        };
        let loaded = config.clone();
        // Display and re-saving never change the configuration.
        assert_eq!(config.mode(), WatermarkMode::CustomOnly);
        let saved = serde_json::to_string(&config).unwrap();
        let reloaded: WatermarkConfig = serde_json::from_str(&saved).unwrap();
        assert_eq!(reloaded, loaded);
        // Only an explicit mode choice replaces it.
        config.set_mode(WatermarkMode::CustomWithDefault);
        assert_eq!(config.mode(), WatermarkMode::CustomWithDefault);
        assert!(
            matches!(&config.moving.content, WatermarkContent::Text { text } if text == "EXTERNAL")
        );
    }

    #[test]
    fn gui_moving_switch_cannot_create_custom_only_from_a_none_state() {
        // A configuration with neither attribution nor a moving mark shows as None.
        // The GUI has no moving checkbox, so only a mode choice can switch it on.
        let mut config = WatermarkConfig::default();
        config.attribution.enabled = false;
        config.moving.enabled = false;
        assert_eq!(config.mode(), WatermarkMode::None);
        config.set_mode(WatermarkMode::Default);
        assert_eq!(config.mode(), WatermarkMode::Default);
    }

    const W: u32 = 320;
    const H: u32 = 180;

    fn render_mode(mode: WatermarkMode, width: u32, height: u32) -> Vec<u8> {
        let mut config = WatermarkConfig::default();
        config.set_mode(mode);
        config.moving.content = WatermarkContent::Text {
            text: "CUSTOM".into(),
        };
        // Keep the test mark in the upper right so it cannot overlap the bottom-left attribution.
        config.moving.start = [0.8, 0.2];
        config.validate().unwrap();
        let mut pixels = vec![32; width as usize * height as usize * 3];
        render_after_gameplay_ui(&mut pixels, width, height, &config, 0.0).unwrap();
        pixels
    }

    fn changed_indices(pixels: &[u8]) -> Vec<usize> {
        pixels
            .chunks_exact(3)
            .enumerate()
            .filter_map(|(index, pixel)| (pixel != [32, 32, 32]).then_some(index))
            .collect()
    }

    /// Bottom band where the fixed attribution is drawn (it spans the frame width).
    fn in_attribution_region(index: usize, width: u32, height: u32) -> bool {
        let y = index as u32 / width;
        let _ = width;
        y >= height * 3 / 4
    }

    #[test]
    fn four_modes_map_to_switches_and_round_trip() {
        for mode in WatermarkMode::ALL {
            let mut config = WatermarkConfig::default();
            config.set_mode(mode);
            assert_eq!(config.mode(), mode, "round trip for {mode:?}");
            let parsed: WatermarkMode = mode.id().parse().unwrap();
            assert_eq!(parsed, mode);
        }
        assert_eq!(WatermarkConfig::default().mode(), WatermarkMode::Default);
        assert_eq!(
            WatermarkMode::parse("custom-only"),
            Some(WatermarkMode::CustomOnly)
        );
        assert_eq!(
            WatermarkMode::parse("stationary_bottom_left"),
            Some(WatermarkMode::Default)
        );
        assert_eq!(
            WatermarkMode::parse("moving_background"),
            Some(WatermarkMode::CustomWithDefault)
        );
        assert!(WatermarkMode::parse("bogus").is_none());
        assert!("bogus".parse::<WatermarkMode>().is_err());
    }

    #[test]
    fn set_mode_preserves_customized_content_and_layout() {
        let mut config = WatermarkConfig::default();
        config.attribution.font_size = 40.0;
        config.moving.content = WatermarkContent::Text {
            text: "KEEP".into(),
        };
        config.set_mode(WatermarkMode::None);
        config.set_mode(WatermarkMode::Default);
        assert_eq!(config.attribution.font_size, 40.0);
        assert!(
            matches!(&config.moving.content, WatermarkContent::Text { text } if text == "KEEP")
        );
    }

    #[test]
    fn default_config_is_default_mode_and_serde_defaults_keep_attribution() {
        let legacy: WatermarkConfig =
            serde_json::from_str(r#"{"enabled":true,"attribution":{"font_size":27.0}}"#).unwrap();
        assert!(legacy.attribution.enabled);
        assert_eq!(legacy.mode(), WatermarkMode::Default);
        let legacy_moving: WatermarkConfig =
            serde_json::from_str(r#"{"enabled":true,"moving":{"enabled":true}}"#).unwrap();
        assert_eq!(legacy_moving.mode(), WatermarkMode::CustomWithDefault);
        let disabled: WatermarkConfig = serde_json::from_str(r#"{"enabled":false}"#).unwrap();
        assert_eq!(disabled.mode(), WatermarkMode::None);
    }

    #[test]
    fn none_mode_renders_nothing() {
        let pixels = render_mode(WatermarkMode::None, W, H);
        assert!(changed_indices(&pixels).is_empty());
    }

    #[test]
    fn default_mode_draws_only_the_attribution() {
        let pixels = render_mode(WatermarkMode::Default, W, H);
        let changed = changed_indices(&pixels);
        assert!(!changed.is_empty());
        assert!(changed.iter().all(|&i| in_attribution_region(i, W, H)));
    }

    #[test]
    fn custom_with_default_draws_attribution_and_custom_mark() {
        let default = changed_indices(&render_mode(WatermarkMode::Default, W, H));
        let both = changed_indices(&render_mode(WatermarkMode::CustomWithDefault, W, H));
        assert!(default.iter().all(|i| both.contains(i)));
        assert!(both.iter().any(|&i| !in_attribution_region(i, W, H)));
    }

    #[test]
    fn custom_only_draws_custom_mark_without_attribution() {
        let custom_only = changed_indices(&render_mode(WatermarkMode::CustomOnly, W, H));
        assert!(!custom_only.is_empty());
        assert!(
            custom_only.iter().all(|&i| !in_attribution_region(i, W, H)),
            "custom-only must not draw the fixed attribution"
        );
    }

    #[test]
    fn a_mark_that_fills_its_bounds_is_centred_instead_of_panicking() {
        assert_eq!(
            super::clamp_or_center(10.0, 80.00000000000001, 79.99999999999999),
            80.0
        );
        assert_eq!(super::clamp_or_center(500.0, 120.0, 40.0), 80.0);
        assert_eq!(super::clamp_or_center(10.0, 20.0, 40.0), 20.0);
        assert_eq!(super::clamp_or_center(30.0, 20.0, 40.0), 30.0);
    }

    #[test]
    fn modes_hold_across_sizes() {
        for (width, height) in [(1280, 720), (1024, 768), (320, 180), (160, 90)] {
            assert!(changed_indices(&render_mode(WatermarkMode::None, width, height)).is_empty());
            let default = changed_indices(&render_mode(WatermarkMode::Default, width, height));
            assert!(!default.is_empty(), "default vanished at {width}x{height}");
            let custom = changed_indices(&render_mode(WatermarkMode::CustomOnly, width, height));
            assert!(
                !custom.is_empty(),
                "custom-only vanished at {width}x{height}"
            );
            // The no-attribution property is asserted at 320x180 above; at tiny
            // sizes the custom mark can legitimately reach the bottom band.
            let default_footprint =
                changed_indices(&render_mode(WatermarkMode::Default, width, height));
            assert!(default_footprint.len() > 0);
        }
    }
}

#[cfg(test)]
mod moving_image_gui_tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> UiBitmap {
        UiBitmap {
            width,
            height,
            rgba: Arc::new(rgba.repeat((width * height) as usize)),
        }
    }

    fn frame(config: &WatermarkConfig) -> Vec<u8> {
        let mut pixels = vec![0; 160 * 90 * 3];
        render_after_gameplay_ui(&mut pixels, 160, 90, config, 0.0).unwrap();
        pixels
    }

    fn has_red_mark(pixels: &[u8]) -> bool {
        pixels
            .chunks_exact(3)
            .any(|p| p[0] > 60 && p[0] > p[1] + 40 && p[0] > p[2] + 40)
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    /// A directory for one test, removed when it goes out of scope. Written without a helper
    /// crate, because the browser core compiles this file and its tests too.
    struct Scratch(PathBuf);

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    impl Scratch {
        fn path(&self) -> &Path {
            &self.0
        }
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    fn scratch() -> Scratch {
        let dir = std::env::temp_dir().join(format!("sono-watermark-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Scratch(dir)
    }

    #[cfg(not(any(target_arch = "wasm32", feature = "browser-core")))]
    #[test]
    fn picked_image_builds_a_valid_profile_that_reloads_from_disk() {
        let dir = scratch();
        let stored = dir.path().join("mark.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([200, 30, 30, 255]))
            .save(&stored)
            .unwrap();
        let mut config = WatermarkConfig::default();
        config
            .install_moving_image(
                GUI_MOVING_IMAGE_ASSET,
                stored.clone(),
                solid(8, 4, [200, 30, 30, 255]),
            )
            .unwrap();
        config.validate().unwrap();
        assert_eq!(config.moving_image_asset(), Some(GUI_MOVING_IMAGE_ASSET));
        assert_eq!(config.assets.get(GUI_MOVING_IMAGE_ASSET), Some(&stored));
        assert!(config.moving.opacity > 0.0 && config.moving.opacity <= 1.0);
        assert!(!matches!(config.moving.movement, WatermarkMovement::Static));

        let profile = dir.path().join("profile.json");
        std::fs::write(&profile, config.to_profile_json().unwrap()).unwrap();
        let reloaded = WatermarkConfig::load_profile(&profile).unwrap();
        assert_eq!(reloaded.moving_image_asset(), Some(GUI_MOVING_IMAGE_ASSET));
        let bitmap = reloaded
            .loaded_assets
            .get(GUI_MOVING_IMAGE_ASSET)
            .expect("the saved image reloads from its stored copy");
        assert_eq!((bitmap.width, bitmap.height), (8, 4));
    }

    #[test]
    fn the_mode_decides_whether_the_picked_image_is_drawn() {
        let mut config = WatermarkConfig::default();
        config.set_mode(WatermarkMode::Default);
        let baseline = frame(&config);
        config.set_mode(WatermarkMode::None);
        let none_baseline = frame(&config);
        config.set_mode(WatermarkMode::Default);
        config
            .install_moving_image(
                GUI_MOVING_IMAGE_ASSET,
                PathBuf::from("mark.png"),
                solid(8, 8, [255, 0, 0, 255]),
            )
            .unwrap();
        assert_eq!(
            config.mode(),
            WatermarkMode::Default,
            "picking never changes the mode"
        );
        assert_eq!(
            frame(&config),
            baseline,
            "default mode must not draw the image"
        );

        config.set_mode(WatermarkMode::None);
        assert_eq!(
            frame(&config),
            none_baseline,
            "no-watermark mode must not draw the image"
        );

        config.set_mode(WatermarkMode::CustomOnly);
        let custom_only = frame(&config);
        assert_ne!(custom_only, baseline);
        assert!(
            has_red_mark(&custom_only),
            "custom-only frame must contain the image"
        );

        config.set_mode(WatermarkMode::CustomWithDefault);
        assert!(
            has_red_mark(&frame(&config)),
            "custom-with-default frame must contain the image"
        );
    }

    #[test]
    fn removing_the_image_restores_text_and_keeps_the_mode() {
        let mut config = WatermarkConfig::default();
        config.set_mode(WatermarkMode::CustomOnly);
        config
            .install_moving_image(
                GUI_MOVING_IMAGE_ASSET,
                PathBuf::from("mark.png"),
                solid(8, 8, [255, 0, 0, 255]),
            )
            .unwrap();
        assert_eq!(
            config.remove_moving_image().as_deref(),
            Some(GUI_MOVING_IMAGE_ASSET)
        );
        assert_eq!(config.moving_image_asset(), None);
        assert!(!config.assets.contains_key(GUI_MOVING_IMAGE_ASSET));
        assert!(!config.loaded_assets.contains_key(GUI_MOVING_IMAGE_ASSET));
        assert_eq!(config.mode(), WatermarkMode::CustomOnly);
        config.validate().unwrap();
        assert_eq!(config.remove_moving_image(), None, "nothing left to remove");
    }

    #[test]
    fn replacing_the_image_drops_the_previous_asset() {
        let mut config = WatermarkConfig::default();
        config
            .install_moving_image(
                "first",
                PathBuf::from("first.png"),
                solid(4, 4, [255, 0, 0, 255]),
            )
            .unwrap();
        config
            .install_moving_image(
                "second",
                PathBuf::from("second.png"),
                solid(4, 4, [0, 255, 0, 255]),
            )
            .unwrap();
        assert_eq!(config.moving_image_asset(), Some("second"));
        assert!(!config.assets.contains_key("first"));
        assert!(!config.loaded_assets.contains_key("first"));
        config.validate().unwrap();
    }
}
