// Copied from Sono-Renderer src/render_ui.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md). Browser loading adaptations described in UPSTREAM.md.
//! Renderer-owned, deliberately generic HUD overlays.
//!
//! This module does not reproduce Sonolus Runtime UI behavior. Values are
//! supplied by explicit providers and drawn with a small built-in bitmap font.

use anyhow::{bail, Result};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

#[allow(dead_code)]
const UI_PROFILE_FORMAT: &str = "sono-renderer-gameplay-ui-profile";
#[allow(dead_code)]
const UI_PROFILE_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GameplayUiMode {
    #[default]
    Custom,
    Legacy,
    Off,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiFitMode {
    #[default]
    Contain,
    Cover,
    Stretch,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiAnchor {
    #[default]
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiFlowDirection {
    #[default]
    Row,
    Column,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiLayout {
    /// Position and size are fractions of the parent content box.
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub anchor: UiAnchor,
    pub rotation: f64,
    pub scale: [f64; 2],
    /// Left, top, right, bottom fractions of the parent box.
    pub margin: [f64; 4],
    /// Left, top, right, bottom fractions reserved for children.
    pub padding: [f64; 4],
    pub flow: Option<UiFlow>,
}

impl Default for UiLayout {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 1.0,
            height: 1.0,
            anchor: UiAnchor::TopLeft,
            rotation: 0.0,
            scale: [1.0, 1.0],
            margin: [0.0; 4],
            padding: [0.0; 4],
            flow: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiFlow {
    pub direction: UiFlowDirection,
    pub gap: f64,
}

impl Default for UiFlow {
    fn default() -> Self {
        Self {
            direction: UiFlowDirection::Row,
            gap: 0.0,
        }
    }
}

/// Safe expression tree used by text, gauges, and visibility rules.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiExpression {
    Constant {
        value: f64,
    },
    Source {
        source: UiStateSource,
    },
    Variable {
        name: String,
    },
    Add {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Subtract {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Multiply {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Divide {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Min {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Max {
        left: Box<UiExpression>,
        right: Box<UiExpression>,
    },
    Clamp {
        value: Box<UiExpression>,
        minimum: f64,
        maximum: f64,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiStateSource {
    Time,
    DeltaTime,
    Progress,
    RuntimeEntities,
    ActiveEntities,
    CallbackCount,
    DrawCount,
    ScheduledEventCount,
    Score,
    /// Sono-Overlay's rank-bar progress for simulated gameplay state.
    ScoreProgress,
    Combo,
    Life,
    /// Timeline timestamp of the latest accepted gameplay event.
    LatestEventTime,
    /// Timeline timestamp of the most recent state event with a judgement.
    JudgmentTime,
    GameplayVariable {
        name: String,
    },
    /// Renderer-authored numeric value evaluated from the profile timeline.
    /// It is separate from the immutable Watch/runtime value sources above.
    PresentationValue {
        name: String,
    },
    Memory {
        block_id: i64,
        index: usize,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiCondition {
    Truthy {
        value: UiExpression,
    },
    Greater {
        left: UiExpression,
        right: UiExpression,
    },
    GreaterOrEqual {
        left: UiExpression,
        right: UiExpression,
    },
    Less {
        left: UiExpression,
        right: UiExpression,
    },
    LessOrEqual {
        left: UiExpression,
        right: UiExpression,
    },
    Equal {
        left: UiExpression,
        right: UiExpression,
    },
    NotEqual {
        left: UiExpression,
        right: UiExpression,
    },
    StringEquals {
        source: UiStringSource,
        value: String,
    },
    All {
        conditions: Vec<UiCondition>,
    },
    Any {
        conditions: Vec<UiCondition>,
    },
    Not {
        condition: Box<UiCondition>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiStringSource {
    Event,
    NoteType,
    Judgment,
    PresentationCategory { name: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum UiAnimationProperty {
    Opacity,
    OffsetX,
    OffsetY,
    ScaleX,
    ScaleY,
    Rotation,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum UiEasing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Cubic Bezier control points, quantized to 1/10000 for stable JSON
    /// equality and compact profile diffs. x coordinates must be monotonic.
    CubicBezier {
        x1: u16,
        y1: u16,
        x2: u16,
        y2: u16,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiTimeline {
    pub tracks: Vec<UiTimelineTrack>,
}

impl Default for UiTimeline {
    fn default() -> Self {
        Self { tracks: Vec::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiTimelineTrack {
    pub id: String,
    #[serde(flatten)]
    pub kind: UiTimelineTrackKind,
}

impl Default for UiTimelineTrack {
    fn default() -> Self {
        Self {
            id: String::new(),
            kind: UiTimelineTrackKind::Numeric {
                keyframes: Vec::new(),
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "track", rename_all = "kebab-case")]
pub enum UiTimelineTrackKind {
    Numeric {
        keyframes: Vec<UiNumericKeyframe>,
    },
    Categorical {
        keyframes: Vec<UiCategoricalKeyframe>,
    },
}

impl Default for UiTimelineTrackKind {
    fn default() -> Self {
        Self::Numeric {
            keyframes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiNumericKeyframe {
    pub time: f64,
    pub value: f64,
    /// Easing on this keyframe controls the segment leading to the next key.
    pub easing: UiEasing,
}

impl Default for UiNumericKeyframe {
    fn default() -> Self {
        Self {
            time: 0.0,
            value: 0.0,
            easing: UiEasing::Linear,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiCategoricalKeyframe {
    pub time: f64,
    pub value: String,
}

impl Default for UiCategoricalKeyframe {
    fn default() -> Self {
        Self {
            time: 0.0,
            value: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiAnimation {
    pub property: UiAnimationProperty,
    pub from: f64,
    pub to: f64,
    pub start: f64,
    /// Optional timeline source for event-anchored animations.
    pub start_from: Option<UiStateSource>,
    pub duration: f64,
    pub repeat: bool,
    pub easing: UiEasing,
    pub when: Option<UiCondition>,
    /// Optional deterministic state value. This lets domain adapters expose
    /// timestamp-derived animation curves without adding a second animator.
    pub value_from_state: Option<UiExpression>,
}

impl Default for UiAnimation {
    fn default() -> Self {
        Self {
            property: UiAnimationProperty::Opacity,
            from: 0.0,
            to: 1.0,
            start: 0.0,
            start_from: None,
            duration: 1.0,
            repeat: false,
            easing: UiEasing::Linear,
            when: None,
            value_from_state: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiElementKind {
    Group,
    Container,
    Overlay {
        color: [u8; 4],
    },
    Rectangle {
        color: [u8; 4],
        #[serde(default)]
        border: Option<[u8; 4]>,
        #[serde(default)]
        radius: f64,
    },
    Text {
        text: String,
        #[serde(default)]
        value: Option<UiExpression>,
        #[serde(default = "default_ui_text_color")]
        color: [u8; 4],
        #[serde(default = "default_ui_font_size")]
        font_size: f64,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        align: UiTextAlign,
    },
    Counter {
        value: UiExpression,
        #[serde(default)]
        prefix: String,
        #[serde(default)]
        suffix: String,
        #[serde(default)]
        digits: usize,
        /// Optional right-side digit limit, matching displays such as the
        /// Sono-Overlay combo's configurable `last_digit` setting.
        #[serde(default)]
        max_digits: Option<usize>,
        #[serde(default = "default_ui_text_color")]
        color: [u8; 4],
        #[serde(default = "default_ui_font_size")]
        font_size: f64,
        #[serde(default)]
        font: Option<String>,
        #[serde(default)]
        align: UiTextAlign,
    },
    Gauge {
        value: UiExpression,
        #[serde(default = "default_one_expression")]
        maximum: UiExpression,
        #[serde(default)]
        orientation: UiGaugeOrientation,
        #[serde(default = "default_ui_accent")]
        fill: [u8; 4],
        #[serde(default = "default_ui_track")]
        track: [u8; 4],
        /// Optional profile asset used for the filled region instead of a flat color.
        #[serde(default)]
        fill_asset: Option<String>,
        /// Normalized source rectangle inside `fill_asset`; useful for layered HUD textures.
        #[serde(default)]
        fill_source: Option<[f64; 4]>,
        /// Optional alpha mask in the same source coordinate space as `fill_asset`.
        #[serde(default)]
        mask_asset: Option<String>,
    },
    ProgressBar {
        value: UiExpression,
        #[serde(default = "default_one_expression")]
        maximum: UiExpression,
        #[serde(default)]
        orientation: UiGaugeOrientation,
        #[serde(default = "default_ui_accent")]
        fill: [u8; 4],
        #[serde(default = "default_ui_track")]
        track: [u8; 4],
        #[serde(default)]
        fill_asset: Option<String>,
        #[serde(default)]
        fill_source: Option<[f64; 4]>,
        #[serde(default)]
        mask_asset: Option<String>,
    },
    Image {
        asset: String,
        #[serde(default)]
        tint: Option<[u8; 4]>,
    },
    Sprite {
        asset: String,
        source: [u32; 4],
        #[serde(default)]
        tint: Option<[u8; 4]>,
    },
    Icon {
        asset: String,
        #[serde(default)]
        tint: Option<[u8; 4]>,
    },
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiGaugeOrientation {
    #[default]
    LeftToRight,
    RightToLeft,
    BottomToTop,
    TopToBottom,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiTextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Blend operation for a UI element's output. This currently keeps the
/// normal alpha path and an optional additive path. The reference AP combo
/// explicitly selects normal blending inside its transient loop.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UiBlendMode {
    #[default]
    Normal,
    Add,
}

/// Ordered state-driven overrides. Later matching rules replace earlier values.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiStyleRule {
    pub when: UiCondition,
    #[serde(default)]
    pub color: Option<[u8; 4]>,
    #[serde(default)]
    pub border: Option<[u8; 4]>,
    #[serde(default)]
    pub tint: Option<[u8; 4]>,
    #[serde(default)]
    pub asset: Option<String>,
    #[serde(default)]
    pub opacity: Option<f64>,
}

/// Small, bounded raster effects used by profile-backed HUD layers. The
/// strength expressions are evaluated from the same resolved frame state as
/// transforms and opacity, so seeking and MP4 export use identical values.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiRasterEffect {
    Glow {
        strength: UiExpression,
        blur: f64,
    },
    Light {
        strength: UiExpression,
        #[serde(default)]
        backlight: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiElement {
    pub id: String,
    pub enabled: bool,
    pub z_index: i32,
    pub opacity: f64,
    /// Optional compositing mode; normal alpha blending remains the default.
    #[serde(default)]
    pub blend_mode: UiBlendMode,
    /// Elements sharing a group are rendered into one transparent surface
    /// before that surface is composited onto the frame. This preserves local
    /// blend semantics without adding emission directly to the gameplay frame.
    #[serde(default)]
    pub isolation_group: Option<String>,
    pub layout: UiLayout,
    /// Optional reference-layout group used when a profile supplies responsive
    /// group positions (for example, distinct Sono-Overlay 16:9 and 4:3 layouts).
    #[serde(default)]
    pub responsive_group: Option<String>,
    pub visible_when: Option<UiCondition>,
    pub animations: Vec<UiAnimation>,
    pub style_rules: Vec<UiStyleRule>,
    /// Optional profile-authored pixel effects. Empty by default; normal HUD
    /// elements stay on the direct raster path.
    #[serde(default)]
    pub raster_effects: Vec<UiRasterEffect>,
    #[serde(flatten)]
    pub kind: UiElementKind,
    pub children: Vec<UiElement>,
}

impl Default for UiElement {
    fn default() -> Self {
        Self {
            id: String::new(),
            enabled: true,
            z_index: 0,
            opacity: 1.0,
            blend_mode: UiBlendMode::Normal,
            isolation_group: None,
            layout: UiLayout::default(),
            responsive_group: None,
            visible_when: None,
            animations: Vec::new(),
            style_rules: Vec::new(),
            raster_effects: Vec::new(),
            kind: UiElementKind::Group,
            children: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UiBitmapFont {
    #[serde(default)]
    pub asset: String,
    pub glyph_width: u32,
    pub glyph_height: u32,
    pub columns: u32,
    #[serde(default = "default_first_glyph")]
    pub first_codepoint: u32,
    #[serde(default = "default_ui_font_advance")]
    pub advance: f64,
    #[serde(default)]
    pub glyph_map: BTreeMap<String, u32>,
    /// Per-glyph image assets keyed by the exact character they render.
    #[serde(default)]
    pub glyph_assets: BTreeMap<String, String>,
    /// Optional relative scale for image-backed glyphs with intentionally
    /// different source canvas dimensions. Unspecified characters use 1.0.
    #[serde(default)]
    pub glyph_scales: BTreeMap<String, f64>,
    /// Optional per-glyph advance factors, expressed as a fraction of that
    /// glyph's measured width.
    #[serde(default)]
    pub glyph_advances: BTreeMap<String, f64>,
    /// Optional fixed distance between glyph centers, in reference-canvas
    /// pixels. This models image-based counters whose source layout positions
    /// each glyph around a shared center rather than flowing glyph advances.
    #[serde(default)]
    pub center_spacing: Option<f64>,
    /// Maximum decode dimension for image-backed glyphs. Most interface glyphs
    /// remain capped at 128 px; reference artwork can opt into its native
    /// source resolution when downsampling would change the rendered pixels.
    #[serde(default)]
    pub glyph_max_dimension: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GlyphFamilyImport {
    pub mapped_characters: Vec<String>,
    pub ambiguous_characters: Vec<String>,
    pub unassigned_assets: Vec<String>,
}

/// Human-readable outcome of converting an asset-pack manifest into the
/// existing gameplay UI profile model. It deliberately distinguishes asset
/// registration from configured/renderable elements.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetPackImportReport {
    pub pack_id: String,
    pub pack_name: String,
    pub manifest_path: PathBuf,
    pub asset_root: PathBuf,
    pub total_assets: usize,
    pub loaded_assets: Vec<String>,
    pub missing_assets: Vec<String>,
    pub invalid_assets: Vec<String>,
    pub unsupported_assets: Vec<String>,
    pub glyph_families: BTreeMap<String, GlyphFamilyImport>,
    pub unassigned_glyph_assets: Vec<String>,
    pub unresolved_glyph_assets: Vec<String>,
    pub unconfigured_element_families: Vec<String>,
    pub configured_elements: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct UiBitmap {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiGameplayEvent {
    pub time: f64,
    pub event: String,
    pub note_type: Option<String>,
    pub payload: BTreeMap<String, f64>,
}

impl Default for UiGameplayEvent {
    fn default() -> Self {
        Self {
            time: 0.0,
            event: String::new(),
            note_type: None,
            payload: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", content = "value", rename_all = "kebab-case")]
pub enum UiComboChange {
    Preserve,
    Increment,
    Reset,
    Set(i64),
}

impl Default for UiComboChange {
    fn default() -> Self {
        Self::Increment
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiScoreRule {
    pub event: String,
    pub note_type: Option<String>,
    pub score: f64,
    pub combo: UiComboChange,
    pub life: f64,
    pub judgement: String,
    pub variables: BTreeMap<String, f64>,
}

impl Default for UiScoreRule {
    fn default() -> Self {
        Self {
            event: String::new(),
            note_type: None,
            score: 0.0,
            combo: UiComboChange::Increment,
            life: 0.0,
            judgement: String::new(),
            variables: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiScoringConfig {
    /// `Automatic` preserves historical event-file behavior and otherwise
    /// selects the verified Sono-Overlay chart forecast.
    pub source: UiScoringSource,
    pub initial_score: f64,
    pub initial_combo: i64,
    pub initial_life: f64,
    pub minimum_life: f64,
    pub maximum_life: f64,
    pub rules: Vec<UiScoreRule>,
    pub forecast: crate::sono_overlay_scoring::ForecastConfig,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum UiScoringSource {
    #[default]
    Automatic,
    SonoOverlay,
    EventTrack,
    Disabled,
}

impl Default for UiScoringConfig {
    fn default() -> Self {
        Self {
            source: UiScoringSource::Automatic,
            initial_score: 0.0,
            initial_combo: 0,
            initial_life: 100.0,
            minimum_life: 0.0,
            maximum_life: 100.0,
            rules: Vec::new(),
            forecast: crate::sono_overlay_scoring::ForecastConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiGameplayState {
    pub score: f64,
    pub combo: i64,
    pub life: f64,
    pub judgment: Option<String>,
    /// Time of the most recent accepted gameplay event.
    pub latest_event_time: Option<f64>,
    /// Event time associated with `judgment`, when supplied by the adapter.
    pub judgment_time: Option<f64>,
    pub event: Option<String>,
    pub note_type: Option<String>,
    pub variables: BTreeMap<String, f64>,
}

impl UiGameplayState {
    pub fn from_config(config: &UiScoringConfig) -> Self {
        Self {
            score: config.initial_score,
            combo: config.initial_combo,
            life: config
                .initial_life
                .clamp(config.minimum_life, config.maximum_life),
            judgment: None,
            latest_event_time: None,
            judgment_time: None,
            event: None,
            note_type: None,
            variables: BTreeMap::new(),
        }
    }

    pub fn apply(&mut self, config: &UiScoringConfig, event: &UiGameplayEvent) -> Result<bool> {
        if !event.time.is_finite() || event.time < 0.0 {
            bail!("gameplay event has an invalid timestamp: {}", event.time);
        }
        let rule = config
            .rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.event == event.event)
            .filter(|(_, rule)| {
                rule.note_type
                    .as_ref()
                    .is_none_or(|note_type| event.note_type.as_ref() == Some(note_type))
            })
            .max_by_key(|(index, rule)| (rule.note_type.is_some(), std::cmp::Reverse(*index)))
            .map(|(_, rule)| rule);
        let Some(rule) = rule else {
            return Ok(false);
        };
        let previous_score = self.score;
        self.score += rule.score;
        self.combo = match rule.combo {
            UiComboChange::Preserve => self.combo,
            UiComboChange::Increment => self.combo.saturating_add(1),
            UiComboChange::Reset => 0,
            UiComboChange::Set(value) => value,
        };
        self.life = (self.life + rule.life).clamp(config.minimum_life, config.maximum_life);
        self.judgment = (!rule.judgement.is_empty()).then(|| rule.judgement.clone());
        self.latest_event_time = Some(event.time);
        self.judgment_time = self.judgment.as_ref().map(|_| event.time);
        self.event = Some(event.event.clone());
        self.note_type = event.note_type.clone();
        let score_delta = self.score - previous_score;
        self.variables.insert("score_delta".into(), score_delta);
        let has_score_bonus_override =
            rule.variables.contains_key("score_bonus") || event.payload.contains_key("score_bonus");
        if !has_score_bonus_override {
            self.variables.insert("score_bonus".into(), score_delta);
        }
        for (name, value) in &rule.variables {
            *self.variables.entry(name.clone()).or_default() += value;
        }
        for (name, value) in &event.payload {
            if value.is_finite() {
                self.variables.insert(name.clone(), *value);
            }
        }
        if !self.score.is_finite() || self.variables.values().any(|value| !value.is_finite()) {
            bail!("gameplay scoring event produced a non-finite state value");
        }
        Ok(true)
    }
}

#[derive(Debug, Clone, Default)]
pub struct UiFrameState {
    pub time: f64,
    /// Output frame rate used by frame-based reference animations.
    pub frame_rate: f64,
    pub delta_time: f64,
    pub progress: f64,
    pub runtime_entities: usize,
    pub active_entities: usize,
    pub callbacks: usize,
    pub draws: usize,
    pub scheduled_events: usize,
    pub memory: Option<crate::runtime::Memory>,
    pub gameplay: Option<UiGameplayState>,
    /// User-readable status from the selected score provider. This is not
    /// inferred from Watch state and is omitted when no provider was selected.
    pub scoring_status: Option<String>,
    /// Expanded, deduplicated scoring warnings; kept separate from the compact
    /// status so a single unknown archetype cannot flood the preview.
    pub scoring_details: Vec<String>,
    /// Resolved renderer-authored values; these never write back to Watch.
    pub presentation_values: BTreeMap<String, f64>,
    pub presentation_categories: BTreeMap<String, String>,
}

fn default_ui_text_color() -> [u8; 4] {
    [245, 249, 255, 255]
}
fn default_ui_accent() -> [u8; 4] {
    [35, 220, 172, 255]
}
fn default_ui_track() -> [u8; 4] {
    [25, 36, 54, 230]
}
fn default_ui_font_size() -> f64 {
    28.0
}
fn default_ui_font_advance() -> f64 {
    1.0
}
fn default_first_glyph() -> u32 {
    32
}

fn recommended_glyph_family(fonts: &BTreeMap<String, UiBitmapFont>, role: &str) -> Option<String> {
    let candidates: Vec<_> = fonts
        .iter()
        .filter(|(name, font)| {
            let tokens: Vec<_> = name
                .split(['.', '-', '_'])
                .map(str::to_ascii_lowercase)
                .collect();
            tokens.first().is_some_and(|token| token == role)
                && tokens.iter().any(|token| token.contains("glyph"))
                && font.glyph_assets.keys().any(|character| {
                    character.chars().count() == 1
                        && character.chars().all(|ch| ch.is_ascii_digit())
                })
        })
        .map(|(name, _)| name.clone())
        .collect();
    (candidates.len() == 1).then(|| candidates[0].clone())
}

#[allow(dead_code)]
fn apply_reference_glyph_import_report(
    report: &mut AssetPackImportReport,
    config: &RendererUiConfig,
    pack: &crate::presentation_assets::PresentationAssetPack,
) {
    let mut mapped_ids = BTreeSet::new();
    for (family_name, font_name) in [
        ("score.glyphs", "score"),
        ("score.glyphs", "score-shadow"),
        ("life.glyphs", "life"),
        ("life.glyphs", "life-shadow"),
        ("combo.glyph-family.p", "combo"),
        ("combo.glyph-family.b", "combo-burst"),
        // The reference object also selects `n0..n9` when AP Combo is off.
        // Keep that source-verified alternate family editable in an imported
        // profile without changing the AP layout's active `p`/`b` layers.
        ("combo.glyph-family.n", "combo.glyph-family.n"),
    ] {
        let Some(font) = config.fonts.get(font_name) else {
            continue;
        };
        let mut characters = BTreeSet::new();
        for (character, alias) in &font.glyph_assets {
            let Some(reference) = config.assets.get(alias) else {
                continue;
            };
            let Some(id) = reference
                .to_string_lossy()
                .strip_prefix("pack://")
                .map(str::to_owned)
            else {
                continue;
            };
            if pack
                .assets
                .iter()
                .any(|entry| entry.id == id && entry.family.as_deref() == Some(family_name))
            {
                characters.insert(character.clone());
                mapped_ids.insert(id);
            }
        }
        if let Some(family) = report.glyph_families.get_mut(family_name) {
            family.mapped_characters.extend(characters);
            family.mapped_characters.sort();
            family.mapped_characters.dedup();
            family.unassigned_assets.retain(|asset| {
                !mapped_ids
                    .iter()
                    .any(|id| asset == id || asset.starts_with(&format!("{id} (")))
            });
        }
    }
    report.unresolved_glyph_assets.retain(|asset| {
        !mapped_ids
            .iter()
            .any(|id| asset == id || asset.starts_with(&format!("{id} (")))
    });
    report.unconfigured_element_families.retain(|family| {
        report
            .glyph_families
            .get(family)
            .is_none_or(|mapping| mapping.mapped_characters.is_empty())
    });
}

pub(crate) fn collect_ui_element_assets(elements: &[UiElement], assets: &mut BTreeSet<String>) {
    for element in elements {
        match &element.kind {
            UiElementKind::Image { asset, .. }
            | UiElementKind::Sprite { asset, .. }
            | UiElementKind::Icon { asset, .. } => {
                assets.insert(asset.clone());
            }
            UiElementKind::Gauge {
                fill_asset,
                mask_asset,
                ..
            }
            | UiElementKind::ProgressBar {
                fill_asset,
                mask_asset,
                ..
            } => {
                assets.extend(fill_asset.iter().cloned());
                assets.extend(mask_asset.iter().cloned());
            }
            _ => {}
        }
        assets.extend(
            element
                .style_rules
                .iter()
                .filter_map(|rule| rule.asset.clone()),
        );
        collect_ui_element_assets(&element.children, assets);
    }
}

#[allow(dead_code)]
fn slugify_ui_id(value: &str) -> String {
    let mut result = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            result.push(character.to_ascii_lowercase());
        } else if !result.ends_with('-') {
            result.push('-');
        }
    }
    let result = result.trim_matches('-');
    if result.is_empty() {
        "item".into()
    } else {
        result.into()
    }
}

#[allow(dead_code)]
pub(crate) fn unique_ui_element_id(elements: &[UiElement], base: &str) -> String {
    let occupied: BTreeSet<&str> = elements.iter().map(|element| element.id.as_str()).collect();
    if !occupied.contains(base) {
        return base.to_owned();
    }
    (2..)
        .map(|index| format!("{base}-{index}"))
        .find(|candidate| !occupied.contains(candidate.as_str()))
        .unwrap_or_else(|| format!("{base}-extra"))
}

fn default_one_expression() -> UiExpression {
    UiExpression::Constant { value: 1.0 }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiValueProvider {
    Fixed {
        value: f64,
    },
    External {
        value: f64,
    },
    Memory {
        block_id: i64,
        index: usize,
    },
    Progress,
    /// Reserved until an authoritative engine metric source is available.
    EngineMetric {
        key: String,
    },
    /// Reserved until generic replay judgment aggregation is implemented.
    Accuracy,
    /// Reserved for a caller-defined judgment-to-value mapping.
    JudgmentDerived {
        mapping: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiMetric {
    pub enabled: bool,
    pub label: String,
    pub provider: UiValueProvider,
    pub maximum: Option<f64>,
}

impl Default for UiMetric {
    fn default() -> Self {
        Self {
            enabled: true,
            label: "METRIC".into(),
            provider: UiValueProvider::Fixed { value: 0.0 },
            maximum: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiValueComponent {
    pub enabled: bool,
    pub label: String,
    pub provider: UiValueProvider,
}

impl Default for UiValueComponent {
    fn default() -> Self {
        Self {
            enabled: false,
            label: String::new(),
            provider: UiValueProvider::Fixed { value: 0.0 },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RendererUiConfig {
    pub mode: GameplayUiMode,
    pub enabled: bool,
    pub profile_name: String,
    /// Opt-in Sono-Overlay count-up for direct score counters only.
    /// Authoritative score, rank, gauges and award popups remain unchanged.
    pub animate_score_count: bool,
    /// True only when the user deliberately chose an empty custom HUD.
    /// Unmarked legacy empty defaults recover to the built-in HUD.
    #[serde(default)]
    pub intentionally_empty: bool,
    pub design_size: [u32; 2],
    pub fit: UiFitMode,
    /// Source-derived alternate canvas layouts. Group centers are expressed
    /// in their respective reference pixel coordinates; `alternate_scale`
    /// is relative to the profile's primary reference group scale.
    #[serde(default)]
    pub responsive_layouts: BTreeMap<String, UiResponsiveLayout>,
    pub elements: Vec<UiElement>,
    pub variables: BTreeMap<String, UiExpression>,
    /// Generic deterministic profile timeline for numeric and categorical values.
    pub timeline: UiTimeline,
    /// Optional versioned asset pack used by `pack://logical-id` references.
    pub asset_pack: Option<PathBuf>,
    /// Optional user-selected root for pack-relative sources. Missing means
    /// the manifest's directory, preserving profiles written before this field.
    #[serde(default)]
    pub asset_root: Option<PathBuf>,
    /// Asset ids map to image files relative to the profile file.
    pub assets: BTreeMap<String, PathBuf>,
    /// Bitmap-font atlases use fixed-size cells; no platform font runtime is required.
    pub fonts: BTreeMap<String, UiBitmapFont>,
    pub scoring: Option<UiScoringConfig>,
    /// Optional JSON array of time-stamped GameplayEvent values supplied by a gameplay host.
    pub events_file: Option<PathBuf>,
    pub primary_metric: UiMetric,
    pub secondary_metric: UiMetric,
    pub combo: UiValueComponent,
    pub judgment: UiValueComponent,
    pub progress: bool,
    pub theme: UiTheme,
    #[serde(skip, default)]
    pub(crate) loaded_assets: BTreeMap<String, Arc<UiBitmap>>,
    #[serde(skip, default)]
    loaded_asset_paths: BTreeMap<String, PathBuf>,
    #[serde(skip, default)]
    pub(crate) loaded_events: Vec<UiGameplayEvent>,
    #[serde(skip, default)]
    loaded_forecast: Option<crate::sono_overlay_scoring::Forecast>,
    #[serde(skip, default)]
    scoring_status: Option<String>,
    #[serde(skip, default)]
    scoring_diagnostics: Vec<crate::sono_overlay_scoring::ScoringDiagnostic>,
    #[serde(skip, default)]
    profile_directory: Option<PathBuf>,
    #[serde(skip, default)]
    external_data_loaded: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiResponsiveLayout {
    pub reference_size: [u32; 2],
    pub alternate_size: [u32; 2],
    pub groups: BTreeMap<String, UiResponsiveGroup>,
}

impl Default for UiResponsiveLayout {
    fn default() -> Self {
        Self {
            reference_size: [1920, 1080],
            alternate_size: [1440, 1080],
            groups: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiResponsiveGroup {
    pub reference_center: [f64; 2],
    pub alternate_center: [f64; 2],
    pub alternate_scale: f64,
}

impl Default for UiResponsiveGroup {
    fn default() -> Self {
        Self {
            reference_center: [0.0; 2],
            alternate_center: [0.0; 2],
            alternate_scale: 1.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiTheme {
    pub panel: [u8; 3],
    pub panel_alpha: u8,
    pub text: [u8; 3],
    pub label: [u8; 3],
    pub accent: [u8; 3],
    pub progress_track: [u8; 3],
}

impl Default for UiTheme {
    fn default() -> Self {
        Self {
            panel: [12, 16, 26],
            panel_alpha: 205,
            text: [255, 255, 255],
            label: [210, 220, 235],
            accent: [70, 210, 220],
            progress_track: [25, 29, 40],
        }
    }
}

#[derive(Clone)]
struct BuiltInUiProfileSeed {
    profile_name: String,
    design_size: [u32; 2],
    fit: UiFitMode,
    responsive_layouts: BTreeMap<String, UiResponsiveLayout>,
    elements: Vec<UiElement>,
    variables: BTreeMap<String, UiExpression>,
    timeline: UiTimeline,
    assets: BTreeMap<String, PathBuf>,
    fonts: BTreeMap<String, UiBitmapFont>,
    scoring: Option<UiScoringConfig>,
    primary_metric: UiMetric,
    secondary_metric: UiMetric,
    combo: UiValueComponent,
    judgment: UiValueComponent,
    progress: bool,
    theme: UiTheme,
}

fn decode_builtin_ui_field<T: DeserializeOwned>(
    document: &serde_json::Value,
    name: &str,
    fallback: T,
) -> T {
    document
        .get(name)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or(fallback)
}

/// This checked-in profile is the executable reference implementation for
/// Sono-Overlay's 16:9 gameplay HUD. Keeping its existing profile schema as
/// the seed prevents a second hand-maintained Rust layout from drifting.
fn built_in_ui_profile_seed() -> &'static BuiltInUiProfileSeed {
    static SEED: OnceLock<BuiltInUiProfileSeed> = OnceLock::new();
    SEED.get_or_init(|| {
        let document: serde_json::Value =
            serde_json::from_str(include_str!("../../resources/default-ui.json"))
                .expect("the bundled gameplay UI reference profile must be valid JSON");
        BuiltInUiProfileSeed {
            profile_name: document
                .get("profile_name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("Asset-backed Gameplay HUD")
                .to_owned(),
            design_size: decode_builtin_ui_field(&document, "design_size", [1920, 1080]),
            fit: decode_builtin_ui_field(&document, "fit", UiFitMode::Contain),
            responsive_layouts: decode_builtin_ui_field(
                &document,
                "responsive_layouts",
                BTreeMap::new(),
            ),
            elements: decode_builtin_ui_field(&document, "elements", Vec::new()),
            variables: decode_builtin_ui_field(&document, "variables", BTreeMap::new()),
            timeline: decode_builtin_ui_field(&document, "timeline", UiTimeline::default()),
            assets: decode_builtin_ui_field(&document, "assets", BTreeMap::new()),
            fonts: decode_builtin_ui_field(&document, "fonts", BTreeMap::new()),
            scoring: decode_builtin_ui_field(&document, "scoring", None),
            primary_metric: decode_builtin_ui_field(
                &document,
                "primary_metric",
                UiMetric::default(),
            ),
            secondary_metric: decode_builtin_ui_field(
                &document,
                "secondary_metric",
                UiMetric {
                    enabled: false,
                    label: "SECONDARY".into(),
                    ..UiMetric::default()
                },
            ),
            combo: decode_builtin_ui_field(
                &document,
                "combo",
                UiValueComponent {
                    label: "COMBO".into(),
                    ..UiValueComponent::default()
                },
            ),
            judgment: decode_builtin_ui_field(
                &document,
                "judgment",
                UiValueComponent {
                    label: "JUDGMENT".into(),
                    ..UiValueComponent::default()
                },
            ),
            progress: decode_builtin_ui_field(&document, "progress", true),
            theme: decode_builtin_ui_field(&document, "theme", UiTheme::default()),
        }
    })
}

impl RendererUiConfig {
    /// Reference-based starter layout for application defaults and migration.
    /// `Default` remains an empty document so older partial profiles deserialize
    /// without acquiring new assets or presentation elements implicitly.
    pub fn reference_default() -> Self {
        let seed = built_in_ui_profile_seed();
        let resource_root = PathBuf::new();
        Self {
            mode: GameplayUiMode::Custom,
            enabled: true,
            profile_name: seed.profile_name.clone(),
            animate_score_count: false,
            intentionally_empty: false,
            design_size: seed.design_size,
            fit: seed.fit,
            responsive_layouts: seed.responsive_layouts.clone(),
            elements: seed.elements.clone(),
            variables: seed.variables.clone(),
            timeline: seed.timeline.clone(),
            asset_pack: Some(resource_root.join("assets/presentation-pack.json")),
            asset_root: None,
            assets: seed.assets.clone(),
            fonts: seed.fonts.clone(),
            scoring: seed.scoring.clone(),
            events_file: None,
            primary_metric: seed.primary_metric.clone(),
            secondary_metric: seed.secondary_metric.clone(),
            combo: seed.combo.clone(),
            judgment: seed.judgment.clone(),
            progress: seed.progress,
            theme: seed.theme.clone(),
            loaded_assets: BTreeMap::new(),
            loaded_asset_paths: BTreeMap::new(),
            loaded_events: Vec::new(),
            loaded_forecast: None,
            scoring_status: None,
            scoring_diagnostics: Vec::new(),
            profile_directory: Some(resource_root.join("ui-profiles")),
            external_data_loaded: false,
        }
    }
}

impl Default for RendererUiConfig {
    fn default() -> Self {
        Self {
            mode: GameplayUiMode::Custom,
            enabled: false,
            profile_name: "Custom".into(),
            animate_score_count: false,
            intentionally_empty: false,
            design_size: [1920, 1080],
            fit: UiFitMode::Contain,
            responsive_layouts: BTreeMap::new(),
            elements: Vec::new(),
            variables: BTreeMap::new(),
            timeline: UiTimeline::default(),
            asset_pack: None,
            asset_root: None,
            assets: BTreeMap::new(),
            fonts: BTreeMap::new(),
            scoring: None,
            events_file: None,
            primary_metric: UiMetric::default(),
            secondary_metric: UiMetric {
                enabled: false,
                label: "SECONDARY".into(),
                ..UiMetric::default()
            },
            combo: UiValueComponent {
                label: "COMBO".into(),
                ..UiValueComponent::default()
            },
            judgment: UiValueComponent {
                label: "JUDGMENT".into(),
                ..UiValueComponent::default()
            },
            progress: true,
            theme: UiTheme::default(),
            loaded_assets: BTreeMap::new(),
            loaded_asset_paths: BTreeMap::new(),
            loaded_events: Vec::new(),
            loaded_forecast: None,
            scoring_status: None,
            scoring_diagnostics: Vec::new(),
            profile_directory: None,
            external_data_loaded: false,
        }
    }
}

fn push_default_hud_text(
    elements: &mut Vec<UiElement>,
    id: &str,
    z_index: i32,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    text: String,
    color: [u8; 4],
    font_size: f64,
    align: UiTextAlign,
    visible_when: Option<UiCondition>,
) {
    elements.push(UiElement {
        id: id.into(),
        z_index,
        layout: UiLayout {
            x,
            y,
            width,
            height,
            ..UiLayout::default()
        },
        visible_when,
        kind: UiElementKind::Text {
            text,
            value: None,
            color,
            font_size,
            font: None,
            align,
        },
        ..UiElement::default()
    });
}

/// Create the built-in HUD using the existing generic UI primitives. Runtime
/// telemetry is always available; score/combo/life values are shown only when
/// an authoritative gameplay-state provider supplied them.
pub fn default_gameplay_ui_elements(
    width: u32,
    height: u32,
    score_font: Option<&str>,
    combo_font: Option<&str>,
    life_font: Option<&str>,
) -> Vec<UiElement> {
    let portrait = height > width.saturating_mul(6) / 5;
    let short_edge = f64::from(width.min(height).max(1));
    let font_size = (short_edge * if portrait { 0.027 } else { 0.035 }).clamp(14.0, 38.0);
    let small_font = (font_size * 0.52).clamp(10.0, 20.0);
    let panel = if portrait {
        UiLayout {
            x: 0.035,
            y: 0.018,
            width: 0.93,
            height: 0.145,
            ..UiLayout::default()
        }
    } else {
        UiLayout {
            x: 0.02,
            y: 0.025,
            width: 0.32,
            height: 0.31,
            ..UiLayout::default()
        }
    };
    let mut elements = vec![UiElement {
        id: "default-hud-panel".into(),
        z_index: 0,
        layout: panel,
        kind: UiElementKind::Rectangle {
            color: [7, 12, 22, 210],
            border: Some([91, 130, 166, 245]),
            radius: 16.0,
        },
        ..UiElement::default()
    }];

    if portrait {
        push_default_hud_text(
            &mut elements,
            "default-hud-title",
            2,
            0.055,
            0.024,
            0.45,
            0.033,
            "GAMEPLAY".into(),
            [255, 255, 255, 255],
            small_font,
            UiTextAlign::Left,
            None,
        );
    } else {
        push_default_hud_text(
            &mut elements,
            "default-hud-title",
            2,
            0.04,
            0.042,
            0.27,
            0.05,
            "GAMEPLAY HUD".into(),
            [255, 255, 255, 255],
            small_font,
            UiTextAlign::Left,
            None,
        );
    }

    let rows = if portrait {
        [
            ("score", "SCORE", UiStateSource::Score, score_font, 0.055),
            ("combo", "COMBO", UiStateSource::Combo, combo_font, 0.365),
            ("life", "LIFE", UiStateSource::Life, life_font, 0.675),
        ]
    } else {
        [
            ("score", "SCORE", UiStateSource::Score, score_font, 0.075),
            ("combo", "COMBO", UiStateSource::Combo, combo_font, 0.145),
            ("life", "LIFE", UiStateSource::Life, life_font, 0.215),
        ]
    };
    for (index, (id, label, source, font, position)) in rows.into_iter().enumerate() {
        let available = UiCondition::Equal {
            left: UiExpression::Source {
                source: source.clone(),
            },
            right: UiExpression::Source {
                source: source.clone(),
            },
        };
        let unavailable = UiCondition::Not {
            condition: Box::new(available.clone()),
        };
        if portrait {
            let column_width = 0.28;
            push_default_hud_text(
                &mut elements,
                &format!("default-hud-{id}-label"),
                3 + index as i32,
                position,
                0.068,
                column_width,
                0.026,
                label.into(),
                [170, 195, 220, 255],
                small_font,
                UiTextAlign::Left,
                None,
            );
            let x = position;
            let value_width = column_width;
            elements.push(UiElement {
                id: format!("default-hud-{id}-value"),
                z_index: 6 + index as i32,
                layout: UiLayout {
                    x,
                    y: 0.094,
                    width: value_width,
                    height: 0.045,
                    ..UiLayout::default()
                },
                visible_when: Some(available),
                kind: UiElementKind::Counter {
                    value: UiExpression::Source {
                        source: source.clone(),
                    },
                    prefix: String::new(),
                    suffix: String::new(),
                    digits: 0,
                    max_digits: None,
                    color: [255, 255, 255, 255],
                    font_size,
                    font: font.map(str::to_owned),
                    align: UiTextAlign::Left,
                },
                ..UiElement::default()
            });
            push_default_hud_text(
                &mut elements,
                &format!("default-hud-{id}-unavailable"),
                9 + index as i32,
                x,
                0.094,
                value_width,
                0.045,
                "N/A".into(),
                [185, 195, 210, 255],
                font_size,
                UiTextAlign::Left,
                Some(unavailable),
            );
        } else {
            let index = index as i32;
            let label_y = position;
            push_default_hud_text(
                &mut elements,
                &format!("default-hud-{id}-label"),
                3 + index,
                0.045,
                label_y,
                0.12,
                0.052,
                label.into(),
                [170, 195, 220, 255],
                small_font,
                UiTextAlign::Left,
                None,
            );
            elements.push(UiElement {
                id: format!("default-hud-{id}-value"),
                z_index: 6 + index,
                layout: UiLayout {
                    x: 0.17,
                    y: label_y,
                    width: 0.15,
                    height: 0.052,
                    ..UiLayout::default()
                },
                visible_when: Some(available),
                kind: UiElementKind::Counter {
                    value: UiExpression::Source {
                        source: source.clone(),
                    },
                    prefix: String::new(),
                    suffix: String::new(),
                    digits: 0,
                    max_digits: None,
                    color: [255, 255, 255, 255],
                    font_size,
                    font: font.map(str::to_owned),
                    align: UiTextAlign::Right,
                },
                ..UiElement::default()
            });
            push_default_hud_text(
                &mut elements,
                &format!("default-hud-{id}-unavailable"),
                9 + index,
                0.17,
                label_y,
                0.15,
                0.052,
                "N/A".into(),
                [185, 195, 210, 255],
                font_size,
                UiTextAlign::Right,
                Some(unavailable),
            );
        }
    }

    push_default_hud_text(
        &mut elements,
        "default-hud-runtime-status",
        20,
        if portrait { 0.055 } else { 0.045 },
        if portrait { 0.174 } else { 0.285 },
        if portrait { 0.89 } else { 0.27 },
        0.035,
        "TIME {time}s  ACTIVE {active_entities}  DRAWS {draws}".into(),
        [190, 210, 232, 255],
        small_font,
        UiTextAlign::Left,
        None,
    );

    let judgment_rect = if portrait {
        [0.15, 0.22, 0.70, 0.065]
    } else {
        [0.40, 0.035, 0.24, 0.085]
    };
    elements.push(UiElement {
        id: "default-hud-judgment-panel".into(),
        z_index: 30,
        layout: UiLayout {
            x: judgment_rect[0],
            y: judgment_rect[1],
            width: judgment_rect[2],
            height: judgment_rect[3],
            ..UiLayout::default()
        },
        kind: UiElementKind::Rectangle {
            color: [8, 12, 22, 205],
            border: Some([91, 130, 166, 245]),
            radius: 12.0,
        },
        ..UiElement::default()
    });
    push_default_hud_text(
        &mut elements,
        "default-hud-judgment",
        31,
        judgment_rect[0],
        judgment_rect[1],
        judgment_rect[2],
        judgment_rect[3],
        "{judgment}".into(),
        [255, 255, 255, 255],
        font_size,
        UiTextAlign::Center,
        None,
    );
    elements.push(UiElement {
        id: "default-hud-progress".into(),
        z_index: 40,
        layout: UiLayout {
            x: 0.02,
            y: 0.96,
            width: 0.96,
            height: 0.012,
            ..UiLayout::default()
        },
        kind: UiElementKind::ProgressBar {
            value: UiExpression::Source {
                source: UiStateSource::Progress,
            },
            maximum: UiExpression::Constant { value: 1.0 },
            orientation: UiGaugeOrientation::LeftToRight,
            fill: [35, 220, 172, 255],
            track: [25, 36, 54, 230],
            fill_asset: None,
            fill_source: None,
            mask_asset: None,
        },
        ..UiElement::default()
    });
    elements
}

impl RendererUiConfig {
    fn use_reference_hud(&mut self, keep_pack: bool) {
        let current_pack = self.asset_pack.clone();
        let current_root = self.asset_root.clone();
        let current_directory = self.profile_directory.clone();
        let current_assets = self.assets.clone();
        let profile = Self::reference_default();
        self.profile_name = profile.profile_name;
        self.mode = GameplayUiMode::Custom;
        self.enabled = true;
        self.intentionally_empty = false;
        self.design_size = profile.design_size;
        self.fit = profile.fit;
        self.responsive_layouts = profile.responsive_layouts;
        self.elements = profile.elements;
        self.variables = profile.variables;
        self.timeline = profile.timeline;
        self.scoring = profile.scoring;
        self.primary_metric = profile.primary_metric;
        self.secondary_metric = profile.secondary_metric;
        self.combo = profile.combo;
        self.judgment = profile.judgment;
        self.progress = profile.progress;
        self.theme = profile.theme;
        if keep_pack {
            self.asset_pack = current_pack;
            self.asset_root = current_root;
            self.profile_directory = current_directory;
            self.assets = profile.assets;
            self.assets.extend(current_assets);
            self.fonts = profile.fonts;
        } else {
            self.asset_pack = profile.asset_pack;
            self.asset_root = profile.asset_root;
            self.profile_directory = profile.profile_directory;
            self.assets = profile.assets;
            self.fonts = profile.fonts;
        }
        self.events_file = None;
        self.loaded_assets.clear();
        self.loaded_asset_paths.clear();
        self.loaded_events.clear();
        self.loaded_forecast = None;
        self.scoring_status = None;
        self.scoring_diagnostics.clear();
        self.external_data_loaded = false;
    }

    fn has_complete_reference_asset_set(&self) -> bool {
        let seed = built_in_ui_profile_seed();
        seed.assets.iter().all(|(alias, reference)| {
            let Some(id) = reference
                .to_string_lossy()
                .strip_prefix("pack://")
                .map(str::to_owned)
            else {
                return self.assets.contains_key(alias);
            };
            self.assets.contains_key(alias) || self.assets.contains_key(&id)
        })
    }

    /// Replace only an empty document with the normal starter HUD. Existing
    /// custom elements are never discarded by this operation.
    pub fn populate_with_default_hud(&mut self) -> bool {
        if !self.elements.is_empty() {
            return false;
        }
        if self.has_complete_reference_asset_set() {
            self.use_reference_hud(true);
        } else if Self::reference_default().has_complete_reference_asset_set() {
            // The current pack is unrelated or incomplete. Switch to the
            // bundled Sono-Overlay pack instead of pairing its layout with
            // whatever pack happened to be imported.
            self.use_reference_hud(false);
        } else {
            let score = recommended_glyph_family(&self.fonts, "score");
            let combo = recommended_glyph_family(&self.fonts, "combo");
            let life = recommended_glyph_family(&self.fonts, "life");
            self.elements = default_gameplay_ui_elements(
                self.design_size[0],
                self.design_size[1],
                score.as_deref(),
                combo.as_deref(),
                life.as_deref(),
            );
            self.profile_name = "Built-in Default HUD".into();
            self.mode = GameplayUiMode::Custom;
            self.enabled = true;
            self.intentionally_empty = false;
        }
        true
    }

    /// Upgrade the exact old, untouched empty default shape. A deliberately
    /// empty profile saved by current versions carries `intentionally_empty`.
    pub fn migrate_legacy_empty_default(&mut self) -> bool {
        let default_secondary = UiMetric {
            enabled: false,
            label: "SECONDARY".into(),
            ..UiMetric::default()
        };
        let default_combo = UiValueComponent {
            label: "COMBO".into(),
            ..UiValueComponent::default()
        };
        let default_judgment = UiValueComponent {
            label: "JUDGMENT".into(),
            ..UiValueComponent::default()
        };
        if self.mode != GameplayUiMode::Custom
            || self.profile_name != "Custom"
            || self.intentionally_empty
            || !self.elements.is_empty()
            || !self.variables.is_empty()
            || !self.timeline.tracks.is_empty()
            || self.asset_pack.is_some()
            || self.asset_root.is_some()
            || !self.assets.is_empty()
            || !self.fonts.is_empty()
            || self.scoring.is_some()
            || self.events_file.is_some()
            || self.primary_metric != UiMetric::default()
            || self.secondary_metric != default_secondary
            || self.combo != default_combo
            || self.judgment != default_judgment
            || !self.progress
            || self.theme != UiTheme::default()
        {
            return false;
        }
        self.use_reference_hud(false);
        true
    }

    /// Convert profile-relative resources into explicit paths before a profile
    /// is embedded in the shared renderer configuration.
    #[allow(dead_code)]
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

    /// Resolve resources in an embedded config relative to its containing
    /// renderer configuration file.
    #[allow(dead_code)]
    pub(crate) fn resolve_config_resources(&mut self, base: &Path) {
        fn resolve(path: &mut PathBuf, base: &Path) {
            if !path.as_os_str().is_empty() && !path.is_absolute() {
                *path = base.join(&*path);
            }
        }
        for path in self.assets.values_mut() {
            if !path.to_string_lossy().starts_with("pack://") {
                resolve(path, base);
            }
        }
        if let Some(path) = &mut self.asset_pack {
            resolve(path, base);
        }
        if let Some(path) = &mut self.asset_root {
            resolve(path, base);
        }
        if let Some(path) = &mut self.events_file {
            resolve(path, base);
        }
        self.profile_directory = None;
        self.loaded_assets.clear();
        self.loaded_events.clear();
        self.loaded_forecast = None;
        self.scoring_status = None;
        self.scoring_diagnostics.clear();
        self.external_data_loaded = false;
    }

    /// Return the decoded dimensions of an asset that has been loaded for this profile.
    pub fn loaded_asset_dimensions(&self, id: &str) -> Option<(u32, u32)> {
        self.loaded_assets
            .get(id)
            .map(|bitmap| (bitmap.width, bitmap.height))
    }

    /// Resolved source path for manifesting, diagnostics, and editor asset details.
    pub fn loaded_asset_path(&self, id: &str) -> Option<&Path> {
        self.loaded_asset_paths.get(id).map(PathBuf::as_path)
    }

    /// Resolve a configured asset without decoding it. History snapshots omit
    /// the runtime path cache, so manifests use this fallback to recover the
    /// same local file from the durable pack and asset-root settings.

    pub fn resolved_asset_pack_path(&self) -> Option<PathBuf> {
        self.asset_pack.as_ref().map(|path| {
            if path.is_absolute() {
                path.clone()
            } else {
                self.profile_directory
                    .as_ref()
                    .map_or_else(|| path.clone(), |root| root.join(path))
            }
        })
    }

    /// Parse and validate the profile's durable document without opening its
    /// external files. GUI editors use this only after strict loading fails so
    /// the user can inspect the saved layout and repair a moved asset root.

    /// Save this gameplay UI profile atomically in its versioned standalone
    /// profile format. External assets remain external; paths inside the
    /// profile directory are stored relatively for portability.

    /// Import a versioned presentation asset pack into this module's existing
    /// profile model. The manifest remains the source of identity and paths;
    /// only explicitly labeled glyph characters and visible-label tags are
    /// assigned automatically.

    /// Load profile-relative resources once; call `load_external_data` to force a reload.

    pub(crate) fn resolved_scoring_source(&self) -> UiScoringSource {
        match self
            .scoring
            .as_ref()
            .map(|scoring| scoring.source)
            // An omitted optional scoring block is the standard automatic
            // behavior for older and minimal profiles. Explicit Disabled
            // remains available as an opt-out.
            .unwrap_or(UiScoringSource::Automatic)
        {
            UiScoringSource::Automatic if self.events_file.is_some() => UiScoringSource::EventTrack,
            UiScoringSource::Automatic => UiScoringSource::SonoOverlay,
            source => source,
        }
    }

    /// Build the chart-derived score timeline once for this immutable render
    /// request. Unsupported chart schemas disable only simulated HUD data;
    /// normal Watch rendering remains available.
    pub fn prepare_scoring_for_level(&mut self, level: &crate::formats::LevelData) {
        self.loaded_forecast = None;
        self.scoring_status = None;
        self.scoring_diagnostics.clear();
        match self.resolved_scoring_source() {
            UiScoringSource::Disabled => {
                self.scoring_status = Some("Gameplay scoring is disabled.".into());
            }
            UiScoringSource::EventTrack => {
                self.scoring_status = Some(if self.events_file.is_some() {
                    format!(
                        "Gameplay values: Manually loaded event track ({} events loaded).",
                        self.loaded_events.len()
                    )
                } else {
                    "Gameplay values: Event track selected, but no event file is configured.".into()
                });
            }
            UiScoringSource::SonoOverlay => {
                // An absent scoring block uses the canonical default forecast;
                // explicit Disabled remains handled above.
                let default_forecast = crate::sono_overlay_scoring::ForecastConfig::default();
                let forecast_config = self
                    .scoring
                    .as_ref()
                    .map(|scoring| &scoring.forecast)
                    .unwrap_or(&default_forecast);
                match crate::sono_overlay_scoring::simulate(level, forecast_config) {
                    Ok(forecast) => {
                        let rating_source = match forecast.rating_source {
                            crate::sono_overlay_scoring::RatingSource::UserOverride => {
                                "user override"
                            }
                            crate::sono_overlay_scoring::RatingSource::LevelMetadata => {
                                "level metadata"
                            }
                            crate::sono_overlay_scoring::RatingSource::DefaultZero => "default",
                        };
                        let incomplete_count = forecast
                            .diagnostics
                            .iter()
                            .filter(|diagnostic| diagnostic.potentially_scoring)
                            .count();
                        self.scoring_status = Some(if incomplete_count > 0 {
                            format!(
                                "Gameplay values: Auto-generated All Perfect (best effort; {incomplete_count} unrecognized archetype{} skipped). Effective level rating {:.1} ({rating_source}); recognized notes remain active, but the forecast may be incomplete.",
                                if incomplete_count == 1 { "" } else { "s" },
                                forecast.level_rating,
                            )
                        } else {
                            format!(
                                "Gameplay values: Auto-generated All Perfect ({} recognized notes; {:.3} total weight). Effective level rating {:.1} ({rating_source}). This is not recorded player performance.",
                                forecast.supported_notes,
                                forecast.weighted_note_count,
                                forecast.level_rating,
                            )
                        });
                        self.scoring_diagnostics = forecast.diagnostics.clone();
                        self.loaded_forecast = Some(forecast);
                    }
                    Err(error) => {
                        self.scoring_status = Some(format!(
                            "Sono-Overlay forecast unavailable: {error:#}. Rendering will continue without simulated score state."
                        ));
                    }
                }
            }
            UiScoringSource::Automatic => unreachable!("automatic source is always resolved"),
        }
    }

    pub fn scoring_status(&self) -> Option<&str> {
        self.scoring_status.as_deref()
    }

    pub(crate) fn scoring_details(&self) -> Vec<String> {
        self.scoring_diagnostics
            .iter()
            .map(|diagnostic| {
                let examples = diagnostic
                    .entity_indices
                    .iter()
                    .take(8)
                    .map(usize::to_string)
                    .collect::<Vec<_>>()
                    .join(", ");
                let suffix = if diagnostic.entity_indices.len() > 8 {
                    format!(", … ({} entities total)", diagnostic.entity_indices.len())
                } else {
                    String::new()
                };
                format!(
                    "{}: skipped {} entit{}{}{}",
                    diagnostic.archetype,
                    examples,
                    if diagnostic.entity_indices.len() == 1 {
                        "y"
                    } else {
                        "ies"
                    },
                    suffix,
                    if diagnostic.potentially_scoring {
                        " — may affect the score forecast"
                    } else {
                        " — treated as non-scoring"
                    },
                )
            })
            .collect()
    }

    fn gameplay_state_from_forecast(
        forecast: &crate::sono_overlay_scoring::Forecast,
        time: f64,
    ) -> Option<UiGameplayState> {
        let frame = forecast.state_at(time)?;
        let mut variables = BTreeMap::from([
            ("score_progress".into(), frame.score_progress),
            ("rank_code".into(), frame.rank_code),
            ("score_delta".into(), frame.score_delta),
            // The reference HUD's transient score-award element is keyed by
            // the per-event score offset. Keep the profile's public name
            // while sourcing it from the forecast's authoritative delta.
            ("score_bonus".into(), frame.score_delta),
            ("note_weight".into(), frame.note_weight),
            (
                "skill_active".into(),
                if frame.skill_active { 1.0 } else { 0.0 },
            ),
        ]);
        if let Some(activation) = frame.skill_activation_time {
            variables.insert("skill_activation_time".into(), activation);
        }
        if let Some(source_entity) = frame.source_entity {
            variables.insert("source_entity".into(), source_entity as f64);
        }
        if let Some(event_time) = frame.combo_event_time {
            variables.insert("combo_event_time".into(), event_time);
        }
        if let Some(event_time) = frame.previous_combo_event_time {
            variables.insert("previous_combo_event_time".into(), event_time);
        }
        variables.insert("effective_level_rating".into(), forecast.level_rating);
        Some(UiGameplayState {
            score: frame.score,
            combo: frame.combo,
            life: frame.life,
            judgment: frame.judgment.clone(),
            latest_event_time: frame.source_entity.map(|_| frame.time),
            judgment_time: frame.judgment_time,
            event: frame.source_entity.map(|_| {
                if frame.skill_activation {
                    "skill-activation".into()
                } else {
                    "note".into()
                }
            }),
            note_type: frame.archetype.clone(),
            variables,
        })
    }

    pub fn gameplay_state_at(&self, time: f64) -> Result<Option<UiGameplayState>> {
        self.gameplay_state_at_with_frame_rate(time, 30.0)
    }

    pub fn gameplay_state_at_with_frame_rate(
        &self,
        time: f64,
        frame_rate: f64,
    ) -> Result<Option<UiGameplayState>> {
        if !time.is_finite() || time < 0.0 {
            bail!("gameplay state time must be finite and nonnegative");
        }
        let mut count_origin = None;
        let mut state = match self.resolved_scoring_source() {
            UiScoringSource::Disabled => None,
            UiScoringSource::SonoOverlay => {
                if self.animate_score_count {
                    if let Some(forecast) = &self.loaded_forecast {
                        if let Some(current) = forecast.state_at(time) {
                            // Lua @Data selects the last row at the active time,
                            // then the last row at a strictly earlier time.
                            let prior = forecast
                                .frames
                                .partition_point(|row| row.time < current.time);
                            let previous = prior
                                .checked_sub(1)
                                .map(|index| forecast.frames[index].score)
                                .unwrap_or(0.0);
                            count_origin = Some((current.time, previous));
                        }
                    }
                }
                self.loaded_forecast
                    .as_ref()
                    .and_then(|forecast| Self::gameplay_state_from_forecast(forecast, time))
            }
            UiScoringSource::EventTrack => {
                let (Some(scoring), Some(_events_path)) = (&self.scoring, &self.events_file) else {
                    return Ok(None);
                };
                let mut state = UiGameplayState::from_config(scoring);
                for event in self
                    .loaded_events
                    .iter()
                    .take_while(|event| event.time <= time)
                {
                    let previous = state.score;
                    if state.apply(scoring, event)?
                        && self.animate_score_count
                        && count_origin.is_none_or(|(event_time, _)| event_time != event.time)
                    {
                        count_origin = Some((event.time, previous));
                    }
                }
                Some(state)
            }
            UiScoringSource::Automatic => unreachable!("automatic source is always resolved"),
        };
        if let Some(state) = &mut state {
            apply_note_hud_animations(state, time, frame_rate);
            if self.animate_score_count {
                let value = count_origin
                    .map(|(event_time, previous)| {
                        animated_score_count(previous, state.score, time - event_time, frame_rate)
                    })
                    .unwrap_or(state.score);
                state.variables.insert("display_score_count".into(), value);
            }
        }
        Ok(state)
    }

    /// Resolve authored timeline tracks over an input frame without changing
    /// the runtime or gameplay state supplied by Watch/event adapters.
    pub fn resolve_presentation_state(&self, input: &UiFrameState) -> Result<UiFrameState> {
        if !input.time.is_finite() {
            bail!("presentation timeline time must be finite");
        }
        let mut resolved = input.clone();
        for track in &self.timeline.tracks {
            resolved.presentation_values.remove(&track.id);
            resolved.presentation_categories.remove(&track.id);
            match &track.kind {
                UiTimelineTrackKind::Numeric { keyframes } => {
                    if let Some(value) = evaluate_numeric_track(keyframes, input.time) {
                        resolved.presentation_values.insert(track.id.clone(), value);
                    }
                }
                UiTimelineTrackKind::Categorical { keyframes } => {
                    if let Some(value) = evaluate_categorical_track(keyframes, input.time) {
                        resolved
                            .presentation_categories
                            .insert(track.id.clone(), value.to_owned());
                    }
                }
            }
        }
        Ok(resolved)
    }

    pub fn validate(&self) -> Result<()> {
        if self.design_size[0] == 0 || self.design_size[1] == 0 {
            bail!("gameplay UI design size must be nonzero");
        }
        for (name, layout) in &self.responsive_layouts {
            if name.trim().is_empty()
                || layout.reference_size.contains(&0)
                || layout.alternate_size.contains(&0)
                || layout.groups.iter().any(|(group_name, group)| {
                    group_name.trim().is_empty()
                        || group
                            .reference_center
                            .iter()
                            .any(|value| !value.is_finite())
                        || group
                            .alternate_center
                            .iter()
                            .any(|value| !value.is_finite())
                        || !group.alternate_scale.is_finite()
                        || group.alternate_scale <= 0.0
                })
            {
                bail!("gameplay UI responsive layout {name:?} is invalid");
            }
        }
        if self.timeline.tracks.len() > 4096 {
            bail!("gameplay UI timeline exceeds the 4096-track limit");
        }
        let mut timeline_ids = BTreeSet::new();
        let mut keyframe_count = 0usize;
        for track in &self.timeline.tracks {
            if track.id.trim().is_empty() || !timeline_ids.insert(track.id.as_str()) {
                bail!(
                    "gameplay UI timeline track ids must be nonempty and unique: {:?}",
                    track.id
                );
            }
            let mut validate_time = |time: f64, previous: Option<f64>| -> Result<()> {
                keyframe_count = keyframe_count.saturating_add(1);
                if !time.is_finite()
                    || time < 0.0
                    || previous.is_some_and(|previous| time <= previous)
                {
                    bail!("timeline track {:?} keyframes must have finite, strictly increasing nonnegative times", track.id);
                }
                if keyframe_count > 100_000 {
                    bail!("gameplay UI timeline exceeds the 100000-keyframe limit");
                }
                Ok(())
            };
            match &track.kind {
                UiTimelineTrackKind::Numeric { keyframes } => {
                    if keyframes.is_empty() {
                        bail!("numeric timeline track {:?} has no keyframes", track.id);
                    }
                    let mut previous = None;
                    for keyframe in keyframes {
                        validate_time(keyframe.time, previous)?;
                        previous = Some(keyframe.time);
                        if !keyframe.value.is_finite() || keyframe.value.abs() > 1.0e12 {
                            bail!(
                                "timeline track {:?} has a non-finite or unsupported value",
                                track.id
                            );
                        }
                        validate_easing(&keyframe.easing)?;
                    }
                }
                UiTimelineTrackKind::Categorical { keyframes } => {
                    if keyframes.is_empty() {
                        bail!("categorical timeline track {:?} has no keyframes", track.id);
                    }
                    let mut previous = None;
                    for keyframe in keyframes {
                        validate_time(keyframe.time, previous)?;
                        previous = Some(keyframe.time);
                        if keyframe.value.len() > 256 {
                            bail!("timeline track {:?} category exceeds 256 bytes", track.id);
                        }
                    }
                }
            }
        }
        for (name, font) in &self.fonts {
            if name.trim().is_empty()
                || font.glyph_width == 0
                || font.glyph_height == 0
                || font.columns == 0
                || !font.advance.is_finite()
                || font.advance <= 0.0
                || font.glyph_scales.iter().any(|(glyph, scale)| {
                    glyph.chars().count() != 1 || !scale.is_finite() || *scale <= 0.0
                })
                || font.glyph_advances.iter().any(|(glyph, advance)| {
                    glyph.chars().count() != 1 || !advance.is_finite() || *advance <= 0.0
                })
                || font
                    .center_spacing
                    .is_some_and(|spacing| !spacing.is_finite() || spacing <= 0.0)
                || font
                    .glyph_max_dimension
                    .is_some_and(|dimension| !(1..=4096).contains(&dimension))
                || (font.asset.is_empty() && font.glyph_assets.is_empty())
                || (!font.asset.is_empty() && !self.assets.contains_key(&font.asset))
                || font.glyph_assets.iter().any(|(glyph, asset)| {
                    glyph.chars().count() != 1 || !self.assets.contains_key(asset)
                })
            {
                bail!("gameplay UI font {name:?} has invalid atlas settings");
            }
        }
        for (name, metric) in [
            ("primary metric", &self.primary_metric),
            ("secondary metric", &self.secondary_metric),
        ] {
            if let Some(maximum) = metric.maximum {
                if !maximum.is_finite() || maximum <= 0.0 {
                    bail!("{name} maximum must be finite and positive");
                }
            }
            validate_provider(name, &metric.provider)?;
        }
        validate_provider("combo", &self.combo.provider)?;
        validate_provider("judgment", &self.judgment.provider)?;
        let mut ids = BTreeSet::new();
        for element in &self.elements {
            validate_element(element, 0, &mut ids, &self)?;
        }
        for (name, expression) in &self.variables {
            if name.trim().is_empty() {
                bail!("gameplay UI variable name cannot be empty");
            }
            validate_expression(expression)?;
        }
        if let Some(scoring) = &self.scoring {
            if !scoring.initial_score.is_finite()
                || !scoring.initial_life.is_finite()
                || !scoring.minimum_life.is_finite()
                || !scoring.maximum_life.is_finite()
                || scoring.minimum_life > scoring.maximum_life
            {
                bail!("gameplay scoring has invalid initial values or life bounds");
            }
            let forecast = &scoring.forecast;
            if !forecast.team_power.is_finite()
                || forecast.team_power < 0.0
                || forecast
                    .level_rating
                    .is_some_and(|rating| !rating.is_finite())
                || !forecast.initial_life.is_finite()
                || !forecast.minimum_life.is_finite()
                || !forecast.maximum_life.is_finite()
                || forecast.minimum_life > forecast.maximum_life
                || forecast
                    .judgment
                    .as_deref()
                    .is_some_and(|judgment| judgment != "PERFECT")
            {
                bail!("Sono-Overlay forecast settings are invalid; supported forecast judgment is PERFECT or disabled");
            }
            for rule in &scoring.rules {
                if rule.event.trim().is_empty()
                    || !rule.score.is_finite()
                    || !rule.life.is_finite()
                    || rule.variables.values().any(|value| !value.is_finite())
                {
                    bail!("gameplay scoring rule has an empty event or non-finite value");
                }
            }
        }
        Ok(())
    }
}

fn validate_easing(easing: &UiEasing) -> Result<()> {
    if let UiEasing::CubicBezier { x1, y1, x2, y2 } = easing {
        if *x1 > *x2 || [*x1, *y1, *x2, *y2].into_iter().any(|value| value > 10_000) {
            bail!("cubic Bezier easing control points must be ordered and in 0..=10000");
        }
    }
    Ok(())
}

fn evaluate_numeric_track(keyframes: &[UiNumericKeyframe], time: f64) -> Option<f64> {
    let first = keyframes.first()?;
    if time < first.time {
        return None;
    }
    let next = keyframes.partition_point(|keyframe| keyframe.time <= time);
    let left = &keyframes[next.saturating_sub(1)];
    let Some(right) = keyframes.get(next) else {
        return Some(left.value);
    };
    let progress = (time - left.time) / (right.time - left.time);
    let progress = apply_easing(&left.easing, progress);
    Some(left.value + (right.value - left.value) * progress)
}

fn evaluate_categorical_track(keyframes: &[UiCategoricalKeyframe], time: f64) -> Option<&str> {
    let last = keyframes.partition_point(|keyframe| keyframe.time <= time);
    last.checked_sub(1)
        .and_then(|index| keyframes.get(index))
        .map(|keyframe| keyframe.value.as_str())
}

fn apply_easing(easing: &UiEasing, progress: f64) -> f64 {
    let t = progress.clamp(0.0, 1.0);
    match easing {
        UiEasing::Linear => t,
        UiEasing::EaseIn => t * t,
        UiEasing::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
        UiEasing::EaseInOut => t * t * (3.0 - 2.0 * t),
        UiEasing::CubicBezier { x1, y1, x2, y2 } => {
            let scale = 1.0 / 10_000.0;
            cubic_bezier_y_for_x(
                t,
                f64::from(*x1) * scale,
                f64::from(*y1) * scale,
                f64::from(*x2) * scale,
                f64::from(*y2) * scale,
            )
        }
    }
}

fn cubic_bezier_component(t: f64, p1: f64, p2: f64) -> f64 {
    let inverse = 1.0 - t;
    3.0 * inverse * inverse * t * p1 + 3.0 * inverse * t * t * p2 + t * t * t
}

fn cubic_bezier_derivative(t: f64, p1: f64, p2: f64) -> f64 {
    3.0 * (1.0 - t).powi(2) * p1 + 6.0 * (1.0 - t) * t * (p2 - p1) + 3.0 * t.powi(2) * (1.0 - p2)
}

fn cubic_bezier_y_for_x(x: f64, x1: f64, y1: f64, x2: f64, y2: f64) -> f64 {
    let mut low = 0.0;
    let mut high = 1.0;
    let mut t = x;
    for _ in 0..8 {
        let delta = cubic_bezier_component(t, x1, x2) - x;
        if delta.abs() < 1e-8 {
            break;
        }
        let derivative = cubic_bezier_derivative(t, x1, x2);
        if derivative.abs() < 1e-8 {
            break;
        }
        let candidate = t - delta / derivative;
        if !(low..=high).contains(&candidate) {
            break;
        }
        t = candidate;
    }
    for _ in 0..24 {
        let current = cubic_bezier_component(t, x1, x2);
        if (current - x).abs() < 1e-8 {
            break;
        }
        if current < x {
            low = t;
        } else {
            high = t;
        }
        t = (low + high) * 0.5;
    }
    cubic_bezier_component(t, y1, y2)
}

fn validate_element(
    element: &UiElement,
    depth: usize,
    ids: &mut BTreeSet<String>,
    config: &RendererUiConfig,
) -> Result<()> {
    if depth > 32 {
        bail!("gameplay UI element nesting exceeds 32 levels");
    }
    if element.id.trim().is_empty() || !ids.insert(element.id.clone()) {
        bail!(
            "gameplay UI element ids must be nonempty and unique: {:?}",
            element.id
        );
    }
    if element.responsive_group.as_ref().is_some_and(|group| {
        !config
            .responsive_layouts
            .values()
            .any(|layout| layout.groups.contains_key(group))
    }) {
        bail!(
            "gameplay UI element {:?} references a missing responsive layout group",
            element.id
        );
    }
    let layout = &element.layout;
    if [
        layout.x,
        layout.y,
        layout.width,
        layout.height,
        layout.rotation,
    ]
    .into_iter()
    .chain(layout.scale)
    .chain(layout.margin)
    .chain(layout.padding)
    .any(|value| !value.is_finite())
        || layout.width < 0.0
        || layout.height < 0.0
        || layout.scale.iter().any(|value| *value < 0.0)
        || [layout.x, layout.y, layout.width, layout.height]
            .iter()
            .any(|value| value.abs() > 1.0e6)
        || layout.scale.iter().any(|value| *value > 1.0e4)
        || layout
            .margin
            .iter()
            .chain(layout.padding.iter())
            .any(|value| value.abs() > 1.0e4)
        || !element.opacity.is_finite()
        || !(0.0..=1.0).contains(&element.opacity)
    {
        bail!(
            "gameplay UI element {:?} has invalid layout or opacity",
            element.id
        );
    }
    if let Some(flow) = &layout.flow {
        if !flow.gap.is_finite() || flow.gap < 0.0 {
            bail!("gameplay UI element {:?} has invalid flow gap", element.id);
        }
    }
    for effect in &element.raster_effects {
        match effect {
            UiRasterEffect::Glow { strength, blur } => {
                validate_expression(strength)?;
                if !blur.is_finite() || *blur <= 0.0 || *blur > 64.0 {
                    bail!("gameplay UI element {:?} has invalid glow blur", element.id);
                }
            }
            UiRasterEffect::Light { strength, .. } => validate_expression(strength)?,
        }
    }
    match &element.kind {
        UiElementKind::Text {
            value,
            font_size,
            font,
            ..
        } => {
            if !font_size.is_finite() || *font_size <= 0.0 {
                bail!("gameplay UI text {:?} has invalid font size", element.id);
            }
            if let Some(value) = value {
                validate_expression(value)?;
            }
            if font
                .as_ref()
                .is_some_and(|font| !config.fonts.contains_key(font))
            {
                bail!(
                    "gameplay UI text {:?} refers to an unknown font",
                    element.id
                );
            }
        }
        UiElementKind::Counter {
            value,
            font_size,
            font,
            ..
        } => {
            validate_expression(value)?;
            if !font_size.is_finite() || *font_size <= 0.0 {
                bail!("gameplay UI counter {:?} has invalid font size", element.id);
            }
            if font
                .as_ref()
                .is_some_and(|font| !config.fonts.contains_key(font))
            {
                bail!(
                    "gameplay UI counter {:?} refers to an unknown font",
                    element.id
                );
            }
        }
        UiElementKind::Gauge {
            value,
            maximum,
            fill_asset,
            fill_source,
            mask_asset,
            ..
        }
        | UiElementKind::ProgressBar {
            value,
            maximum,
            fill_asset,
            fill_source,
            mask_asset,
            ..
        } => {
            validate_expression(value)?;
            validate_expression(maximum)?;
            if fill_asset
                .as_ref()
                .is_some_and(|asset| !config.assets.contains_key(asset))
                || mask_asset
                    .as_ref()
                    .is_some_and(|asset| !config.assets.contains_key(asset))
                || (mask_asset.is_some() && fill_asset.is_none())
            {
                bail!(
                    "gameplay UI gauge {:?} refers to an unknown fill or mask asset",
                    element.id
                );
            }
            if fill_source.is_some_and(|source| {
                source
                    .iter()
                    .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
                    || source[2] <= 0.0
                    || source[3] <= 0.0
                    || source[0] + source[2] > 1.0 + f64::EPSILON
                    || source[1] + source[3] > 1.0 + f64::EPSILON
            }) {
                bail!(
                    "gameplay UI gauge {:?} has an invalid fill source region",
                    element.id
                );
            }
            if let (Some(fill), Some(mask)) = (
                fill_asset
                    .as_ref()
                    .and_then(|asset| config.loaded_assets.get(asset)),
                mask_asset
                    .as_ref()
                    .and_then(|asset| config.loaded_assets.get(asset)),
            ) {
                if fill.width != mask.width || fill.height != mask.height {
                    bail!(
                        "gameplay UI gauge {:?} fill and mask dimensions differ",
                        element.id
                    );
                }
            }
        }
        UiElementKind::Image { asset, .. } | UiElementKind::Icon { asset, .. } => {
            if !config.assets.contains_key(asset) {
                bail!(
                    "gameplay UI element {:?} refers to unknown asset {asset:?}",
                    element.id
                );
            }
        }
        UiElementKind::Sprite { asset, source, .. } => {
            if !config.assets.contains_key(asset) {
                bail!(
                    "gameplay UI element {:?} refers to unknown asset {asset:?}",
                    element.id
                );
            }
            if source[2] == 0
                || source[3] == 0
                || source[0].checked_add(source[2]).is_none()
                || source[1].checked_add(source[3]).is_none()
            {
                bail!(
                    "gameplay UI sprite {:?} has invalid source bounds",
                    element.id
                );
            }
            if let Some(bitmap) = config.loaded_assets.get(asset) {
                if source[0] + source[2] > bitmap.width || source[1] + source[3] > bitmap.height {
                    bail!(
                        "gameplay UI sprite {:?} exceeds its image atlas",
                        element.id
                    );
                }
            }
        }
        UiElementKind::Rectangle { radius, .. } if !radius.is_finite() || *radius < 0.0 => {
            bail!(
                "gameplay UI rectangle {:?} has invalid corner radius",
                element.id
            );
        }
        _ => {}
    }
    if let Some(condition) = &element.visible_when {
        validate_condition(condition)?;
    }
    for style in &element.style_rules {
        validate_condition(&style.when)?;
        if style
            .asset
            .as_ref()
            .is_some_and(|asset| !config.assets.contains_key(asset))
        {
            bail!(
                "gameplay UI element {:?} style refers to an unknown asset",
                element.id
            );
        }
        if style
            .opacity
            .is_some_and(|opacity| !opacity.is_finite() || !(0.0..=1.0).contains(&opacity))
        {
            bail!(
                "gameplay UI element {:?} has an invalid style opacity",
                element.id
            );
        }
        if style
            .asset
            .as_ref()
            .is_some_and(|asset| !config.assets.contains_key(asset))
        {
            bail!(
                "gameplay UI element {:?} style refers to an unknown asset",
                element.id
            );
        }
    }
    for animation in &element.animations {
        if !animation.from.is_finite()
            || !animation.to.is_finite()
            || !animation.start.is_finite()
            || !animation.duration.is_finite()
            || animation.duration <= 0.0
            || animation.from.abs() > 1.0e6
            || animation.to.abs() > 1.0e6
            || animation.start.abs() > 1.0e9
            || animation.duration > 1.0e9
        {
            bail!(
                "gameplay UI element {:?} has an invalid animation",
                element.id
            );
        }
        validate_easing(&animation.easing)?;
        if let Some(expression) = &animation.value_from_state {
            validate_expression(expression)?;
        }
        if let Some(condition) = &animation.when {
            validate_condition(condition)?;
        }
    }
    for style in &element.style_rules {
        validate_condition(&style.when)?;
        if style
            .opacity
            .is_some_and(|opacity| !opacity.is_finite() || !(0.0..=1.0).contains(&opacity))
        {
            bail!(
                "gameplay UI element {:?} has an invalid style opacity",
                element.id
            );
        }
        if style
            .asset
            .as_ref()
            .is_some_and(|asset| !config.assets.contains_key(asset))
        {
            bail!(
                "gameplay UI element {:?} style refers to an unknown asset",
                element.id
            );
        }
    }
    for child in &element.children {
        validate_element(child, depth + 1, ids, config)?;
    }
    Ok(())
}

fn validate_expression(expression: &UiExpression) -> Result<()> {
    match expression {
        UiExpression::Constant { value } if !value.is_finite() => {
            bail!("gameplay UI expression constant must be finite")
        }
        UiExpression::Variable { name } if name.trim().is_empty() => {
            bail!("gameplay UI expression variable name cannot be empty")
        }
        UiExpression::Source {
            source:
                UiStateSource::GameplayVariable { name } | UiStateSource::PresentationValue { name },
        } if name.trim().is_empty() => bail!("gameplay UI state variable name cannot be empty"),
        UiExpression::Add { left, right }
        | UiExpression::Subtract { left, right }
        | UiExpression::Multiply { left, right }
        | UiExpression::Divide { left, right }
        | UiExpression::Min { left, right }
        | UiExpression::Max { left, right } => {
            validate_expression(left)?;
            validate_expression(right)?;
        }
        UiExpression::Clamp {
            value,
            minimum,
            maximum,
        } => {
            if !minimum.is_finite() || !maximum.is_finite() || minimum > maximum {
                bail!("gameplay UI clamp has invalid bounds");
            }
            validate_expression(value)?;
        }
        _ => {}
    }
    Ok(())
}

fn validate_condition(condition: &UiCondition) -> Result<()> {
    match condition {
        UiCondition::Truthy { value } => validate_expression(value),
        UiCondition::Greater { left, right }
        | UiCondition::GreaterOrEqual { left, right }
        | UiCondition::Less { left, right }
        | UiCondition::LessOrEqual { left, right }
        | UiCondition::Equal { left, right }
        | UiCondition::NotEqual { left, right } => {
            validate_expression(left)?;
            validate_expression(right)
        }
        UiCondition::StringEquals { source, value } => {
            if value.len() > 256 {
                bail!("gameplay UI string condition exceeds 256 bytes");
            }
            if let UiStringSource::PresentationCategory { name } = source {
                if name.trim().is_empty() {
                    bail!("presentation category name cannot be empty");
                }
            }
            Ok(())
        }
        UiCondition::All { conditions } | UiCondition::Any { conditions } => {
            for condition in conditions {
                validate_condition(condition)?;
            }
            Ok(())
        }
        UiCondition::Not { condition } => validate_condition(condition),
    }
}

fn validate_provider(name: &str, provider: &UiValueProvider) -> Result<()> {
    match provider {
        UiValueProvider::Fixed { value } | UiValueProvider::External { value }
            if !value.is_finite() =>
        {
            bail!("{name} provider value must be finite")
        }
        UiValueProvider::EngineMetric { key } if key.trim().is_empty() => {
            bail!("{name} engine metric key cannot be empty")
        }
        UiValueProvider::JudgmentDerived { mapping } if mapping.trim().is_empty() => {
            bail!("{name} judgment mapping cannot be empty")
        }
        _ => {}
    }
    Ok(())
}

pub fn render_overlay(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    time: f64,
    segment_start: f64,
    segment_duration: f64,
    config: &RendererUiConfig,
    value: impl FnMut(&UiValueProvider) -> Result<f64>,
) -> Result<()> {
    config.validate()?;
    render_overlay_validated(
        rgb,
        width,
        height,
        time,
        segment_start,
        segment_duration,
        config,
        value,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_overlay_validated(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    time: f64,
    segment_start: f64,
    segment_duration: f64,
    config: &RendererUiConfig,
    mut value: impl FnMut(&UiValueProvider) -> Result<f64>,
) -> Result<()> {
    if !config.enabled {
        return Ok(());
    }
    if rgb.len() != width as usize * height as usize * 3 {
        bail!("UI overlay frame buffer dimensions do not match RGB data");
    }
    let w = width as i32;
    let h = height as i32;
    let margin = (w.min(h) / 40).clamp(6, 24);
    let panel_w = (w / 3).max(150).min(w - margin * 2);
    let row_h = 34;
    if config.primary_metric.enabled {
        draw_value_panel(
            rgb,
            w,
            h,
            margin,
            margin,
            panel_w,
            row_h,
            &config.primary_metric.label,
            value(&config.primary_metric.provider)?,
            config.primary_metric.maximum,
            &config.theme,
        );
    }
    if config.secondary_metric.enabled {
        draw_value_panel(
            rgb,
            w,
            h,
            margin,
            margin + row_h + 5,
            panel_w,
            row_h,
            &config.secondary_metric.label,
            value(&config.secondary_metric.provider)?,
            config.secondary_metric.maximum,
            &config.theme,
        );
    }
    if config.combo.enabled {
        let panel_x = w - panel_w - margin;
        draw_value_panel(
            rgb,
            w,
            h,
            panel_x,
            margin,
            panel_w,
            row_h,
            &config.combo.label,
            value(&config.combo.provider)?,
            None,
            &config.theme,
        );
    }
    if config.judgment.enabled {
        let panel_x = w - panel_w - margin;
        draw_value_panel(
            rgb,
            w,
            h,
            panel_x,
            margin + row_h + 5,
            panel_w,
            row_h,
            &config.judgment.label,
            value(&config.judgment.provider)?,
            None,
            &config.theme,
        );
    }
    if config.progress {
        let x = margin;
        let y = h - margin - 10;
        let track_w = w - margin * 2;
        blend_rect(
            rgb,
            w,
            h,
            x,
            y,
            track_w,
            8,
            config.theme.progress_track,
            220,
        );
        let progress = if segment_duration > 0.0 {
            ((time - segment_start) / segment_duration).clamp(0.0, 1.0)
        } else {
            0.0
        };
        blend_rect(
            rgb,
            w,
            h,
            x,
            y,
            (f64::from(track_w) * progress).round() as i32,
            8,
            config.theme.accent,
            255,
        );
    }
    Ok(())
}

pub fn render_gameplay_ui(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<()> {
    config.validate()?;
    render_gameplay_ui_validated(rgb, width, height, config, state)
}

/// Render gameplay UI using a config that has already passed `config.validate()`.
/// Callers must re-validate after mutating any config field.
pub(crate) fn render_gameplay_ui_validated(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<()> {
    match config.mode {
        GameplayUiMode::Off => Ok(()),
        GameplayUiMode::Legacy => {
            render_overlay_validated(
                rgb,
                width,
                height,
                state.time,
                0.0,
                1.0,
                config,
                |provider| match provider {
                    UiValueProvider::Fixed { value } | UiValueProvider::External { value } => {
                        Ok(*value)
                    }
                    UiValueProvider::Memory { block_id, index } => Ok(state
                        .memory
                        .as_ref()
                        .map_or(0.0, |memory| memory.get(*block_id, *index))),
                    UiValueProvider::Progress => Ok(state.progress),
                    UiValueProvider::EngineMetric { key } => {
                        bail!("engine metric provider {key:?} has no authoritative Watch source")
                    }
                    UiValueProvider::Accuracy => {
                        bail!("accuracy provider is unavailable without a verified gameplay event source")
                    }
                    UiValueProvider::JudgmentDerived { mapping } => {
                        bail!("judgment mapping {mapping:?} is not configured by the legacy UI")
                    }
                },
            )
        }
        GameplayUiMode::Custom => {
            if !config.enabled {
                return Ok(());
            }
            if config.elements.is_empty() && !config.intentionally_empty {
                // Old/partially initialized custom profiles must never turn an
                // enabled Gameplay UI into a silent no-op. Keep this runtime
                // recovery non-destructive: saving still preserves the source
                // document until the user explicitly populates it.
                let mut fallback = config.clone();
                fallback.design_size = [width.max(1), height.max(1)];
                fallback.fit = UiFitMode::Stretch;
                fallback.elements = default_gameplay_ui_elements(width, height, None, None, None);
                fallback.intentionally_empty = false;
                let resolved = fallback.resolve_presentation_state(state)?;
                return render_custom_ui(rgb, width, height, &fallback, &resolved);
            }
            let resolved = config.resolve_presentation_state(state)?;
            render_custom_ui(rgb, width, height, config, &resolved)
        }
    }
}

fn render_custom_ui(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<()> {
    if !config.enabled || config.elements.is_empty() {
        return Ok(());
    }
    if rgb.len() != width as usize * height as usize * 3 {
        bail!("gameplay UI frame buffer dimensions do not match RGB data");
    }
    let design_w = f64::from(config.design_size[0]);
    let design_h = f64::from(config.design_size[1]);
    let output_w = f64::from(width);
    let output_h = f64::from(height);
    let root = ui_root_matrix(output_w, output_h, config.design_size, config.fit);
    let screen = UiRect {
        x: 0.0,
        y: 0.0,
        width: design_w,
        height: design_h,
    };
    let mut ordered: Vec<&UiElement> = config.elements.iter().collect();
    ordered.sort_by_key(|element| element.z_index);
    // Index isolation groups in one linear pass over `ordered`, which is already
    // stably sorted by `z_index`. Tracking `(max_z, first_ordered_idx_at_max_z, members)`
    // with strict `>` preserves the exact trigger point (including z-index ties) and
    // member draw order of the original scan.
    let mut isolation_groups: std::collections::HashMap<&str, (i32, usize, Vec<&UiElement>)> =
        std::collections::HashMap::new();
    for (ordered_idx, element) in ordered.iter().enumerate() {
        if let Some(group_name) = element.isolation_group.as_deref() {
            let entry = isolation_groups
                .entry(group_name)
                .or_insert_with(|| (element.z_index, ordered_idx, Vec::new()));
            if element.z_index > entry.0 {
                entry.0 = element.z_index;
                entry.1 = ordered_idx;
            }
            entry.2.push(*element);
        }
    }
    for (ordered_idx, element) in ordered.into_iter().enumerate() {
        if let Some(group_name) = element.isolation_group.as_deref() {
            if let Some((_, trigger_idx, group)) = isolation_groups.get(group_name) {
                if ordered_idx == *trigger_idx {
                    render_isolated_ui_group(
                        rgb, width, height, config, state, group, screen, root,
                    )?;
                }
            }
            continue;
        }
        let element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, output_w, output_h, root)
        });
        render_element(
            rgb,
            width,
            height,
            config,
            state,
            element,
            screen,
            element_root,
            None,
            0,
        )?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn render_isolated_ui_group(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
    elements: &[&UiElement],
    screen: UiRect,
    root: UiMatrix,
) -> Result<()> {
    let mut bounds = None;
    for element in elements {
        let element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, f64::from(width), f64::from(height), root)
        });
        collect_element_output_bounds(
            element,
            screen,
            element_root,
            config,
            state,
            width,
            height,
            &mut bounds,
            0,
        );
    }
    let Some((left, top, right, bottom)) = bounds else {
        return Ok(());
    };
    let isolated_width = (right - left) as u32;
    let isolated_height = (bottom - top) as u32;
    let mut isolated_rgb = vec![0; isolated_width as usize * isolated_height as usize * 3];
    let mut isolated_alpha = vec![0; isolated_width as usize * isolated_height as usize];
    for element in elements {
        let mut element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, f64::from(width), f64::from(height), root)
        });
        element_root.tx -= f64::from(left);
        element_root.ty -= f64::from(top);
        render_element(
            &mut isolated_rgb,
            isolated_width,
            isolated_height,
            config,
            state,
            element,
            screen,
            element_root,
            Some(&mut isolated_alpha),
            0,
        )?;
    }
    let isolated_w = isolated_width as usize;
    let isolated_h = isolated_height as usize;
    let frame_w = width as usize;
    let left_u = left as usize;
    let top_u = top as usize;
    for local_y in 0..isolated_h {
        let src_row_start = local_y * isolated_w;
        let alpha_row = &isolated_alpha[src_row_start..src_row_start + isolated_w];
        let rgb_row = &isolated_rgb[src_row_start * 3..(src_row_start + isolated_w) * 3];
        let dst_row_start = ((top_u + local_y) * frame_w + left_u) * 3;
        let dst_row = &mut rgb[dst_row_start..dst_row_start + isolated_w * 3];
        for (local_x, &alpha) in alpha_row.iter().enumerate() {
            if alpha == 0 {
                continue;
            }
            let src_off = local_x * 3;
            let dst_off = local_x * 3;
            if alpha == 255 {
                dst_row[dst_off] = rgb_row[src_off];
                dst_row[dst_off + 1] = rgb_row[src_off + 1];
                dst_row[dst_off + 2] = rgb_row[src_off + 2];
                continue;
            }
            let inverse_alpha = 255_u16 - u16::from(alpha);
            dst_row[dst_off] = (u16::from(rgb_row[src_off])
                + (u16::from(dst_row[dst_off]) * inverse_alpha + 127) / 255)
                .min(255) as u8;
            dst_row[dst_off + 1] = (u16::from(rgb_row[src_off + 1])
                + (u16::from(dst_row[dst_off + 1]) * inverse_alpha + 127) / 255)
                .min(255) as u8;
            dst_row[dst_off + 2] = (u16::from(rgb_row[src_off + 2])
                + (u16::from(dst_row[dst_off + 2]) * inverse_alpha + 127) / 255)
                .min(255) as u8;
        }
    }
    Ok(())
}

fn element_raster_effect_padding(
    element: &UiElement,
    effect_world: UiMatrix,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> i32 {
    if element.raster_effects.is_empty() {
        return 0;
    }
    let glyph_scale = match &element.kind {
        UiElementKind::Counter {
            font_size,
            font: Some(font),
            ..
        }
        | UiElementKind::Text {
            font_size,
            font: Some(font),
            ..
        } => config
            .fonts
            .get(font)
            .map_or(1.0, |font| font_size / f64::from(font.glyph_height)),
        _ => 1.0,
    };
    let source_pixel_scale = glyph_scale
        * (effect_world.a * effect_world.d - effect_world.b * effect_world.c)
            .abs()
            .sqrt();
    element
        .raster_effects
        .iter()
        .filter_map(|effect| {
            let (strength, sigma) = match effect {
                UiRasterEffect::Glow { strength, blur } => {
                    (strength, blur * UI_GLOW_SIGMA_PER_BLUR)
                }
                UiRasterEffect::Light {
                    strength,
                    backlight: true,
                } => (strength, UI_BACKLIGHT_SIGMA),
                _ => return None,
            };
            (evaluate_expression(strength, config, state)
                .unwrap_or(0.0)
                .clamp(0.0, 100.0)
                > 0.0)
                .then_some(((sigma * source_pixel_scale).clamp(0.25, 64.0) * 4.0).ceil() as i32)
        })
        .sum()
}

#[allow(clippy::too_many_arguments)]
fn collect_element_output_bounds(
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    config: &RendererUiConfig,
    state: &UiFrameState,
    width: u32,
    height: u32,
    output_bounds: &mut Option<(i32, i32, i32, i32)>,
    depth: usize,
) {
    collect_element_output_bounds_inner(
        element,
        parent,
        parent_matrix,
        config,
        state,
        width,
        height,
        output_bounds,
        None,
        depth,
        true,
    );
}

#[allow(clippy::too_many_arguments)]
fn collect_element_output_bounds_inner(
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    config: &RendererUiConfig,
    state: &UiFrameState,
    width: u32,
    height: u32,
    output_bounds: &mut Option<(i32, i32, i32, i32)>,
    flow_pos: Option<(f64, f64)>,
    depth: usize,
    include_self_effects: bool,
) {
    if depth > 32
        || !element.enabled
        || element
            .visible_when
            .as_ref()
            .is_some_and(|condition| !evaluate_condition(condition, config, state))
    {
        return;
    }
    let style_opacity = element
        .style_rules
        .iter()
        .filter(|style| evaluate_condition(&style.when, config, state))
        .filter_map(|style| style.opacity)
        .next_back()
        .unwrap_or(1.0);
    let (rect, world) = element_geometry_with_flow(
        element,
        parent,
        parent_matrix,
        config,
        state,
        style_opacity,
        flow_pos,
    );
    // Text and counter glyphs are drawn from the element origin and can extend
    // past the layout box, so isolated surfaces must cover the real glyph extent.
    let draw_rect = element_text_draw_rect(element, rect, config, state);
    let mut subtree_bounds = transformed_bounds(world, draw_rect, width, height);
    if !element.children.is_empty() {
        let pad = element.layout.padding;
        let child_parent = UiRect {
            x: pad[0] * rect.width,
            y: pad[1] * rect.height,
            width: (1.0 - pad[0] - pad[2]).max(0.0) * rect.width,
            height: (1.0 - pad[1] - pad[3]).max(0.0) * rect.height,
        };
        let mut children: Vec<_> = element.children.iter().collect();
        children.sort_by_key(|child| child.z_index);
        let mut flow_cursor = 0.0;
        for child in children {
            let child_flow = element
                .layout
                .flow
                .as_ref()
                .map(|flow| match flow.direction {
                    UiFlowDirection::Row => {
                        let x = flow_cursor;
                        flow_cursor += child.layout.width + flow.gap;
                        (x, child.layout.y)
                    }
                    UiFlowDirection::Column => {
                        let y = flow_cursor;
                        flow_cursor += child.layout.height + flow.gap;
                        (child.layout.x, y)
                    }
                });
            collect_element_output_bounds_inner(
                child,
                child_parent,
                world,
                config,
                state,
                width,
                height,
                &mut subtree_bounds,
                child_flow,
                depth + 1,
                true,
            );
        }
    }
    if let Some((mut left, mut top, mut right, mut bottom)) = subtree_bounds {
        if include_self_effects {
            let effect_pad = element_raster_effect_padding(element, world, config, state);
            if effect_pad > 0 {
                left = (left - effect_pad).max(0);
                top = (top - effect_pad).max(0);
                right = (right + effect_pad).min(width as i32);
                bottom = (bottom + effect_pad).min(height as i32);
            }
        }
        *output_bounds = Some(match *output_bounds {
            Some((min_x, min_y, max_x, max_y)) => (
                min_x.min(left),
                min_y.min(top),
                max_x.max(right),
                max_y.max(bottom),
            ),
            None => (left, top, right, bottom),
        });
    }
}

/// Response calibrated against DisplayHolic Blank.mp4, using combos 2/4 for
/// fitting and 3/6 plus multiple-digit counters for validation. These constants
/// describe pixels, not animation timing; the Lua strength curves stay intact.
const UI_GLOW_SIGMA_PER_BLUR: f64 = 0.24;
const UI_GLOW_GAIN: f64 = 0.04;
const UI_BACKLIGHT_SIGMA: f64 = 14.6;
const UI_BACKLIGHT_GAIN: f64 = 0.015;

/// Small, bounded raster effects used by profile-backed HUD layers. The
/// strength expressions are evaluated from the same resolved frame state as
/// transforms and opacity, so seeking and MP4 export use identical values.
struct BlurScratch {
    row_bounds: Vec<Option<(usize, usize)>>,
    horiz_row_bounds: Vec<Option<(usize, usize)>>,
    horizontal: Vec<f64>,
    output: Vec<f64>,
}

impl BlurScratch {
    const fn new() -> Self {
        Self {
            row_bounds: Vec::new(),
            horiz_row_bounds: Vec::new(),
            horizontal: Vec::new(),
            output: Vec::new(),
        }
    }
}

struct EffectScratch {
    isolated_rgb: Vec<u8>,
    isolated_alpha: Vec<u8>,
    effect_rgb: Vec<f64>,
    effect_alpha: Vec<f64>,
    blur: BlurScratch,
}

impl EffectScratch {
    const fn new() -> Self {
        Self {
            isolated_rgb: Vec::new(),
            isolated_alpha: Vec::new(),
            effect_rgb: Vec::new(),
            effect_alpha: Vec::new(),
            blur: BlurScratch::new(),
        }
    }
}

#[derive(Hash, PartialEq, Eq)]
struct ScaledSpriteCacheKey {
    rgba_ptr: usize,
    rgba_len: usize,
    bm_width: u32,
    bm_height: u32,
    source: [u32; 4],
    dst_w: u32,
    dst_h: u32,
    x0_origin_bits: u64,
    y0_origin_bits: u64,
    a_bits: u64,
    d_bits: u64,
    rect_x_bits: u64,
    rect_y_bits: u64,
    rect_w_bits: u64,
    rect_h_bits: u64,
}

struct CachedScaledSprite {
    source_alive: std::sync::Weak<Vec<u8>>,
    width: usize,
    pixels: Vec<[u8; 4]>,
    row_spans: Vec<Option<(usize, usize)>>,
    bytes: usize,
}

const SCALED_SPRITE_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;
const SCALED_SPRITE_CACHE_MAX_ENTRY_BYTES: usize = 2 * 1024 * 1024;

struct ScaledSpriteCache {
    entries: std::collections::HashMap<ScaledSpriteCacheKey, CachedScaledSprite>,
    total_bytes: usize,
}

impl ScaledSpriteCache {
    fn new() -> Self {
        Self {
            entries: std::collections::HashMap::new(),
            total_bytes: 0,
        }
    }
}

thread_local! {
    static UI_EFFECT_SCRATCH: std::cell::RefCell<EffectScratch> =
        const { std::cell::RefCell::new(EffectScratch::new()) };
    static UI_SCALED_SPRITE_CACHE: std::cell::RefCell<ScaledSpriteCache> =
        std::cell::RefCell::new(ScaledSpriteCache::new());
}

#[allow(clippy::too_many_arguments)]
fn apply_ui_raster_effects_into(
    rgb: &[u8],
    alpha: &[u8],
    width: u32,
    height: u32,
    effects: &[UiRasterEffect],
    config: &RendererUiConfig,
    state: &UiFrameState,
    source_pixel_scale: f64,
    output_rgb: &mut Vec<f64>,
    output_alpha: &mut Vec<f64>,
    blur_scratch: &mut BlurScratch,
) -> Result<()> {
    let pixel_count = width as usize * height as usize;
    output_rgb.clear();
    output_rgb.reserve(pixel_count * 3);
    output_rgb.extend(rgb.iter().map(|value| f64::from(*value)));
    output_alpha.clear();
    output_alpha.reserve(pixel_count);
    output_alpha.extend(alpha.iter().map(|value| f64::from(*value)));
    for effect in effects {
        match effect {
            UiRasterEffect::Glow { strength, blur } => {
                let strength = evaluate_expression(strength, config, state)
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0);
                if strength <= 0.0 {
                    continue;
                }
                let sigma = (blur * UI_GLOW_SIGMA_PER_BLUR * source_pixel_scale).clamp(0.25, 64.0);
                gaussian_blur_ui_alpha_into(output_alpha, width, height, sigma, blur_scratch)?;
                let amount = strength * UI_GLOW_GAIN;
                for (index, &blurred_alpha) in blur_scratch.output.iter().enumerate() {
                    if blurred_alpha == 0.0 {
                        continue;
                    }
                    // Neutral emission fits the reference's default Glow;
                    // see the calibration report for native-kernel limits.
                    let emission = blurred_alpha * amount;
                    let rgb_off = index * 3;
                    output_rgb[rgb_off] += emission;
                    output_rgb[rgb_off + 1] += emission;
                    output_rgb[rgb_off + 2] += emission;
                    output_alpha[index] = (output_alpha[index] + emission).min(255.0);
                }
            }
            UiRasterEffect::Light {
                strength,
                backlight,
            } => {
                let strength = evaluate_expression(strength, config, state)
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0);
                if strength <= 0.0 {
                    continue;
                }
                if *backlight {
                    let sigma = (UI_BACKLIGHT_SIGMA * source_pixel_scale).clamp(0.25, 64.0);
                    gaussian_blur_ui_alpha_into(output_alpha, width, height, sigma, blur_scratch)?;
                    for (index, &blurred_alpha) in blur_scratch.output.iter().enumerate() {
                        // Backlight is spatial illumination outside the matte,
                        // not a permanent multiplier on the foreground PNG.
                        let diff = blurred_alpha - output_alpha[index];
                        if diff <= 0.0 {
                            continue;
                        }
                        let emission = diff * strength * UI_BACKLIGHT_GAIN;
                        let rgb_off = index * 3;
                        output_rgb[rgb_off] += emission;
                        output_rgb[rgb_off + 1] += emission;
                        output_rgb[rgb_off + 2] += emission;
                        output_alpha[index] = (output_alpha[index] + emission).min(255.0);
                    }
                } else {
                    let factor = 1.0 + strength / 100.0;
                    for channel in output_rgb.iter_mut() {
                        *channel *= factor;
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
fn apply_ui_raster_effects(
    rgb: &[u8],
    alpha: &[u8],
    width: u32,
    height: u32,
    effects: &[UiRasterEffect],
    config: &RendererUiConfig,
    state: &UiFrameState,
    source_pixel_scale: f64,
) -> Result<(Vec<f64>, Vec<f64>)> {
    let mut output_rgb = Vec::new();
    let mut output_alpha = Vec::new();
    let mut blur = BlurScratch::new();
    apply_ui_raster_effects_into(
        rgb,
        alpha,
        width,
        height,
        effects,
        config,
        state,
        source_pixel_scale,
        &mut output_rgb,
        &mut output_alpha,
        &mut blur,
    )?;
    Ok((output_rgb, output_alpha))
}

fn gaussian_blur_ui_alpha_into(
    alpha: &[f64],
    width: u32,
    height: u32,
    sigma: f64,
    scratch: &mut BlurScratch,
) -> Result<()> {
    let pixel_count = width as usize * height as usize;
    if width == 0 || height == 0 || alpha.len() != pixel_count {
        bail!("gameplay UI raster effect received inconsistent image dimensions");
    }
    let w = width as usize;
    let h = height as usize;
    scratch.row_bounds.clear();
    scratch.row_bounds.reserve(h);
    let mut nz_min_x = w;
    let mut nz_max_x = 0_usize;
    let mut nz_min_y = h;
    let mut nz_max_y = 0_usize;
    for y in 0..h {
        let row = &alpha[y * w..(y + 1) * w];
        let mut first = None;
        let mut last = 0_usize;
        for (x, &value) in row.iter().enumerate() {
            if value != 0.0 {
                if first.is_none() {
                    first = Some(x);
                }
                last = x;
            }
        }
        if let Some(rx0) = first {
            nz_min_x = nz_min_x.min(rx0);
            nz_max_x = nz_max_x.max(last);
            nz_min_y = nz_min_y.min(y);
            nz_max_y = nz_max_y.max(y);
            scratch.row_bounds.push(Some((rx0, last)));
        } else {
            scratch.row_bounds.push(None);
        }
    }
    scratch.output.clear();
    scratch.output.resize(pixel_count, 0.0);
    if nz_min_y > nz_max_y {
        return Ok(());
    }

    let radius = (sigma * 4.0).ceil().clamp(1.0, 256.0) as i32;
    let radius_u = radius as usize;
    let mut kernel: Vec<f64> = (-radius..=radius)
        .map(|offset| (-(f64::from(offset).powi(2)) / (2.0 * sigma * sigma)).exp())
        .collect();
    let total: f64 = kernel.iter().sum();
    for weight in &mut kernel {
        *weight /= total;
    }

    let out_x0 = nz_min_x.saturating_sub(radius_u);
    let out_x1 = (nz_max_x + radius_u).min(w - 1);
    let out_w = out_x1 - out_x0 + 1;
    let out_y0 = nz_min_y.saturating_sub(radius_u);
    let out_y1 = (nz_max_y + radius_u).min(h - 1);
    let nz_h = nz_max_y - nz_min_y + 1;

    // Compact horizontal pass storing only rows in [nz_min_y..=nz_max_y] and
    // columns in [out_x0..=out_x1]. Iterating `offset` outside keeps the exact
    // same IEEE-754 left-to-right summation order as the scalar reference while
    // turning both passes into contiguous, auto-vectorizable slice SAXPY loops
    // and skipping zero rows and empty margins completely.
    scratch.horizontal.clear();
    scratch.horizontal.resize(nz_h * out_w, 0.0);
    scratch.horiz_row_bounds.clear();
    scratch.horiz_row_bounds.reserve(nz_h);
    let w_i = w as i32;
    let out_x0_i = out_x0 as i32;
    let out_x1_i = out_x1 as i32;
    for y in nz_min_y..=nz_max_y {
        let Some((rx0, rx1)) = scratch.row_bounds[y] else {
            scratch.horiz_row_bounds.push(None);
            continue;
        };
        let hx0 = rx0.saturating_sub(radius_u);
        let hx1 = (rx1 + radius_u).min(w - 1);
        scratch
            .horiz_row_bounds
            .push(Some((hx0 - out_x0, hx1 - out_x0)));
        let src_row = &alpha[y * w..(y + 1) * w];
        let dst_row_base = (y - nz_min_y) * out_w;
        let rx0_i = rx0 as i32;
        let rx1_i = rx1 as i32;
        let hx0_i = hx0 as i32;
        let hx1_i = hx1 as i32;
        for (kernel_index, &weight) in kernel.iter().enumerate() {
            let offset = kernel_index as i32 - radius;
            let x_start = hx0_i.max(rx0_i - offset).max(out_x0_i);
            let x_end = hx1_i.min(rx1_i - offset).min(out_x1_i).min(w_i - 1);
            if x_start > x_end {
                continue;
            }
            let len = (x_end - x_start + 1) as usize;
            let src_start = (x_start + offset) as usize;
            let dst_start = dst_row_base + (x_start - out_x0_i) as usize;
            let src_slice = &src_row[src_start..src_start + len];
            let dst_slice = &mut scratch.horizontal[dst_start..dst_start + len];
            for (dst, &src) in dst_slice.iter_mut().zip(src_slice.iter()) {
                *dst += src * weight;
            }
        }
    }

    let nz_min_y_i = nz_min_y as i32;
    let nz_max_y_i = nz_max_y as i32;
    for y in out_y0..=out_y1 {
        let y_i = y as i32;
        let dst_row_base = y * w + out_x0;
        for (kernel_index, &weight) in kernel.iter().enumerate() {
            let offset = kernel_index as i32 - radius;
            let sy = y_i + offset;
            if sy < nz_min_y_i || sy > nz_max_y_i {
                continue;
            }
            let local_sy = (sy - nz_min_y_i) as usize;
            let Some((lx0, lx1)) = scratch.horiz_row_bounds[local_sy] else {
                continue;
            };
            let src_row_base = local_sy * out_w + lx0;
            let len = lx1 - lx0 + 1;
            let src_slice = &scratch.horizontal[src_row_base..src_row_base + len];
            let dst_slice = &mut scratch.output[dst_row_base + lx0..dst_row_base + lx0 + len];
            for (dst, &src) in dst_slice.iter_mut().zip(src_slice.iter()) {
                *dst += src * weight;
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy)]
struct UiRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[derive(Debug, Clone, Copy)]
struct UiMatrix {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
    opacity: f64,
    blend_mode: UiBlendMode,
}

impl UiMatrix {
    fn compose(self, other: Self) -> Self {
        Self {
            a: self.a * other.a + self.c * other.b,
            b: self.b * other.a + self.d * other.b,
            c: self.a * other.c + self.c * other.d,
            d: self.b * other.c + self.d * other.d,
            tx: self.a * other.tx + self.c * other.ty + self.tx,
            ty: self.b * other.tx + self.d * other.ty + self.ty,
            opacity: self.opacity * other.opacity,
            blend_mode: if other.blend_mode == UiBlendMode::Normal {
                self.blend_mode
            } else {
                other.blend_mode
            },
        }
    }
}

#[cfg(test)]
fn element_geometry(
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    config: &RendererUiConfig,
    state: &UiFrameState,
    style_opacity: f64,
) -> (UiRect, UiMatrix) {
    element_geometry_with_flow(
        element,
        parent,
        parent_matrix,
        config,
        state,
        style_opacity,
        None,
    )
}

fn element_geometry_with_flow(
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    config: &RendererUiConfig,
    state: &UiFrameState,
    style_opacity: f64,
    flow_pos: Option<(f64, f64)>,
) -> (UiRect, UiMatrix) {
    let mut bounds = if let Some((fx, fy)) = flow_pos {
        let margin = element.layout.margin;
        UiRect {
            x: parent.x + fx * parent.width + margin[0] * parent.width,
            y: parent.y + fy * parent.height + margin[1] * parent.height,
            width: (element.layout.width - margin[0] - margin[2]).max(0.0) * parent.width,
            height: (element.layout.height - margin[1] - margin[3]).max(0.0) * parent.height,
        }
    } else {
        layout_rect(&element.layout, parent)
    };
    let (opacity, offset_x, offset_y, scale_x, scale_y, rotation) =
        animation_values(element, config, state);
    bounds.x += offset_x;
    bounds.y += offset_y;
    let anchor = anchor_fraction(element.layout.anchor);
    let origin_x = bounds.x - bounds.width * anchor[0];
    let origin_y = bounds.y - bounds.height * anchor[1];
    let center_x = bounds.width * 0.5;
    let center_y = bounds.height * 0.5;
    let angle = (element.layout.rotation + rotation).to_radians();
    let cos = angle.cos();
    let sin = angle.sin();
    let local = UiMatrix {
        // Animation scale belongs in the element transform. Scaling only the
        // layout rectangle changes the alignment box, but bitmap-font glyphs
        // are sized from `font_size` and therefore remain visually static.
        // Apply it to the affine matrix around the anchor so text, counters,
        // images, and groups all receive the same actual transform.
        a: cos * element.layout.scale[0] * scale_x,
        b: sin * element.layout.scale[0] * scale_x,
        c: -sin * element.layout.scale[1] * scale_y,
        d: cos * element.layout.scale[1] * scale_y,
        tx: origin_x + center_x - cos * element.layout.scale[0] * scale_x * center_x
            + sin * element.layout.scale[1] * scale_y * center_y,
        ty: origin_y + center_y
            - sin * element.layout.scale[0] * scale_x * center_x
            - cos * element.layout.scale[1] * scale_y * center_y,
        opacity: (element.opacity * opacity * style_opacity).clamp(0.0, 1.0),
        blend_mode: element.blend_mode,
    };
    let world = parent_matrix.compose(local);
    let rect = UiRect {
        x: 0.0,
        y: 0.0,
        width: bounds.width,
        height: bounds.height,
    };
    (rect, world)
}

fn ui_root_matrix(output_w: f64, output_h: f64, design_size: [u32; 2], fit: UiFitMode) -> UiMatrix {
    let design_w = f64::from(design_size[0]);
    let design_h = f64::from(design_size[1]);
    let (scale_x, scale_y) = match fit {
        UiFitMode::Stretch => (output_w / design_w, output_h / design_h),
        UiFitMode::Contain | UiFitMode::Cover => {
            let scale = if fit == UiFitMode::Contain {
                (output_w / design_w).min(output_h / design_h)
            } else {
                (output_w / design_w).max(output_h / design_h)
            };
            (scale, scale)
        }
    };
    UiMatrix {
        a: scale_x,
        b: 0.0,
        c: 0.0,
        d: scale_y,
        tx: (output_w - design_w * scale_x) * 0.5,
        ty: (output_h - design_h * scale_y) * 0.5,
        opacity: 1.0,
        blend_mode: UiBlendMode::Normal,
    }
}

fn responsive_group_matrix(
    config: &RendererUiConfig,
    group_name: &str,
    output_w: f64,
    output_h: f64,
    root: UiMatrix,
) -> UiMatrix {
    let Some(layout) = config.responsive_layouts.get("4:3") else {
        return root;
    };
    let Some(group) = layout.groups.get(group_name) else {
        return root;
    };
    let reference_size = layout.reference_size;
    let alternate_size = layout.alternate_size;
    if reference_size[0] == 0 || reference_size[1] == 0 || alternate_size[0] == 0 {
        return root;
    }

    let reference_aspect = f64::from(reference_size[0]) / f64::from(reference_size[1]);
    let alternate_aspect = f64::from(alternate_size[0]) / f64::from(alternate_size[1]);
    let output_aspect = output_w / output_h.max(1.0);
    let blend = ((reference_aspect - output_aspect) / (reference_aspect - alternate_aspect))
        .clamp(0.0, 1.0);

    let source_design = [
        group.reference_center[0] * f64::from(config.design_size[0]) / f64::from(reference_size[0]),
        group.reference_center[1] * f64::from(config.design_size[1]) / f64::from(reference_size[1]),
    ];
    let source_output = [
        root.a * source_design[0] + root.tx,
        root.d * source_design[1] + root.ty,
    ];
    let source_normalized = [
        group.reference_center[0] / f64::from(reference_size[0]),
        group.reference_center[1] / f64::from(reference_size[1]),
    ];
    let alternate_normalized = [
        group.alternate_center[0] / f64::from(alternate_size[0]),
        group.alternate_center[1] / f64::from(alternate_size[1]),
    ];
    let target = [
        (source_normalized[0] + (alternate_normalized[0] - source_normalized[0]) * blend)
            * output_w,
        (source_normalized[1] + (alternate_normalized[1] - source_normalized[1]) * blend)
            * output_h,
    ];

    // The root contain fit already scales the 1920-wide reference by 0.75
    // at the alternate reference width (1440). Correct only the small
    // authored group-scale difference to avoid applying that width shrink
    // twice. For other output sizes, root scaling remains authoritative.
    let reference_resolution_scale = f64::from(alternate_size[0]) / f64::from(reference_size[0]);
    let alternate_correction = group.alternate_scale / reference_resolution_scale;
    let scale = 1.0 + (alternate_correction - 1.0) * blend;
    UiMatrix {
        a: scale,
        b: 0.0,
        c: 0.0,
        d: scale,
        tx: target[0] - scale * source_output[0],
        ty: target[1] - scale * source_output[1],
        opacity: 1.0,
        blend_mode: UiBlendMode::Normal,
    }
    .compose(root)
}

#[allow(clippy::too_many_arguments)]
fn render_element(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    alpha_target: Option<&mut [u8]>,
    depth: usize,
) -> Result<()> {
    render_element_inner(
        rgb,
        width,
        height,
        config,
        state,
        element,
        parent,
        parent_matrix,
        alpha_target,
        None,
        depth,
    )
}

#[allow(clippy::too_many_arguments)]
fn render_element_inner(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    mut alpha_target: Option<&mut [u8]>,
    flow_pos: Option<(f64, f64)>,
    depth: usize,
) -> Result<()> {
    if depth > 32
        || !element.enabled
        || element
            .visible_when
            .as_ref()
            .is_some_and(|condition| !evaluate_condition(condition, config, state))
    {
        return Ok(());
    }
    if element.raster_effects.is_empty() {
        return render_element_unfiltered(
            rgb,
            width,
            height,
            config,
            state,
            element,
            parent,
            parent_matrix,
            alpha_target,
            flow_pos,
            false,
            depth,
        );
    }
    let has_active_effect = element.raster_effects.iter().any(|effect| {
        let strength = match effect {
            UiRasterEffect::Glow { strength, .. } | UiRasterEffect::Light { strength, .. } => {
                strength
            }
        };
        evaluate_expression(strength, config, state)
            .unwrap_or(0.0)
            .clamp(0.0, 100.0)
            > 0.0
    });

    // Render effect-bearing layers into a small premultiplied surface. This
    // keeps the Glow/Light pass local to the authored element and lets it run
    // before the same Normal/Add blend operation used by the rest of the HUD.
    let mut bounds = None;
    collect_element_output_bounds_inner(
        element,
        parent,
        parent_matrix,
        config,
        state,
        width,
        height,
        &mut bounds,
        flow_pos,
        depth,
        false,
    );
    let Some((mut left, mut top, mut right, mut bottom)) = bounds else {
        return Ok(());
    };
    let mut style_opacity = 1.0;
    for style in &element.style_rules {
        if evaluate_condition(&style.when, config, state) {
            if let Some(value) = style.opacity {
                style_opacity = value;
            }
        }
    }
    let (_, effect_world) = element_geometry_with_flow(
        element,
        parent,
        parent_matrix,
        config,
        state,
        style_opacity,
        flow_pos,
    );
    let layer_blend_mode = effect_world.blend_mode;
    let draw_opacity = effect_world.opacity.clamp(0.0, 1.0);
    if draw_opacity <= 0.0 {
        return Ok(());
    }
    let glyph_scale = match &element.kind {
        UiElementKind::Counter {
            font_size,
            font: Some(font),
            ..
        }
        | UiElementKind::Text {
            font_size,
            font: Some(font),
            ..
        } => config
            .fonts
            .get(font)
            .map_or(1.0, |font| font_size / f64::from(font.glyph_height)),
        _ => 1.0,
    };
    // Filters operate in source pixels before obj.draw's scale. Preserve the
    // existing glyph geometry; only scale the filter's footprint with it.
    let source_pixel_scale = glyph_scale
        * (effect_world.a * effect_world.d - effect_world.b * effect_world.c)
            .abs()
            .sqrt();
    let glow_padding = if has_active_effect {
        element
            .raster_effects
            .iter()
            .filter_map(|effect| {
                let (strength, sigma) = match effect {
                    UiRasterEffect::Glow { strength, blur } => {
                        (strength, blur * UI_GLOW_SIGMA_PER_BLUR)
                    }
                    UiRasterEffect::Light {
                        strength,
                        backlight: true,
                    } => (strength, UI_BACKLIGHT_SIGMA),
                    _ => return None,
                };
                (evaluate_expression(strength, config, state)
                    .unwrap_or(0.0)
                    .clamp(0.0, 100.0)
                    > 0.0)
                    .then_some(((sigma * source_pixel_scale).clamp(0.25, 64.0) * 4.0).ceil() as i32)
            })
            .sum()
    } else {
        0
    };
    left = (left - glow_padding).max(0);
    top = (top - glow_padding).max(0);
    right = (right + glow_padding).min(width as i32);
    bottom = (bottom + glow_padding).min(height as i32);
    if right <= left || bottom <= top {
        return Ok(());
    }
    let isolated_width = (right - left) as u32;
    let isolated_height = (bottom - top) as u32;
    let iso_w = isolated_width as usize;
    let iso_h = isolated_height as usize;
    let iso_pixels = iso_w * iso_h;
    let frame_w = width as usize;
    let left_u = left as usize;
    let top_u = top as usize;

    UI_EFFECT_SCRATCH.with(|cell| {
        let mut scratch = cell.borrow_mut();
        scratch.isolated_rgb.clear();
        scratch.isolated_rgb.resize(iso_pixels * 3, 0);
        scratch.isolated_alpha.clear();
        scratch.isolated_alpha.resize(iso_pixels, 0);
        let mut isolated_matrix = parent_matrix;
        isolated_matrix.tx -= f64::from(left);
        isolated_matrix.ty -= f64::from(top);
        // Sono-Overlay calls obj.effect() before obj.draw(..., alpha). Evaluate
        // the source glyph and filters at full alpha, then apply the layer's
        // complete authored/animated opacity exactly once below.
        isolated_matrix.opacity = 1.0;
        let EffectScratch {
            isolated_rgb,
            isolated_alpha,
            effect_rgb,
            effect_alpha,
            blur,
        } = &mut *scratch;
        render_element_unfiltered(
            isolated_rgb,
            isolated_width,
            isolated_height,
            config,
            state,
            element,
            parent,
            isolated_matrix,
            Some(isolated_alpha.as_mut_slice()),
            flow_pos,
            true,
            depth,
        )?;
        if !has_active_effect {
            // Exact original premultiplied f64 rounding without allocating Vec<f64>
            // or invoking the blur pipeline when every effect strength is zero.
            match layer_blend_mode {
                UiBlendMode::Normal => {
                    for ly in 0..iso_h {
                        let row_off = ly * iso_w;
                        let dst_row_off = (top_u + ly) * frame_w + left_u;
                        for lx in 0..iso_w {
                            let index = row_off + lx;
                            let a_byte = isolated_alpha[index];
                            if a_byte == 0 {
                                continue;
                            }
                            let source_a =
                                (f64::from(a_byte) / 255.0 * draw_opacity).clamp(0.0, 1.0);
                            if source_a <= 0.0 {
                                continue;
                            }
                            let inv_a = 1.0 - source_a;
                            let target_index = dst_row_off + lx;
                            let dst_off = target_index * 3;
                            let src_off = index * 3;
                            rgb[dst_off] = (f64::from(isolated_rgb[src_off]) * draw_opacity
                                + f64::from(rgb[dst_off]) * inv_a)
                                .round()
                                .clamp(0.0, 255.0) as u8;
                            rgb[dst_off + 1] = (f64::from(isolated_rgb[src_off + 1]) * draw_opacity
                                + f64::from(rgb[dst_off + 1]) * inv_a)
                                .round()
                                .clamp(0.0, 255.0)
                                as u8;
                            rgb[dst_off + 2] = (f64::from(isolated_rgb[src_off + 2]) * draw_opacity
                                + f64::from(rgb[dst_off + 2]) * inv_a)
                                .round()
                                .clamp(0.0, 255.0)
                                as u8;
                            if let Some(destination_alpha) = alpha_target.as_deref_mut() {
                                let destination_a =
                                    f64::from(destination_alpha[target_index]) / 255.0;
                                destination_alpha[target_index] =
                                    ((source_a + destination_a * inv_a) * 255.0)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8;
                            }
                        }
                    }
                }
                UiBlendMode::Add => {
                    for ly in 0..iso_h {
                        let row_off = ly * iso_w;
                        let dst_row_off = (top_u + ly) * frame_w + left_u;
                        for lx in 0..iso_w {
                            let index = row_off + lx;
                            let a_byte = isolated_alpha[index];
                            if a_byte == 0 {
                                continue;
                            }
                            let source_a =
                                (f64::from(a_byte) / 255.0 * draw_opacity).clamp(0.0, 1.0);
                            if source_a <= 0.0 {
                                continue;
                            }
                            let target_index = dst_row_off + lx;
                            let dst_off = target_index * 3;
                            let src_off = index * 3;
                            rgb[dst_off] = (f64::from(isolated_rgb[src_off]) * draw_opacity
                                + f64::from(rgb[dst_off]))
                            .round()
                            .clamp(0.0, 255.0) as u8;
                            rgb[dst_off + 1] = (f64::from(isolated_rgb[src_off + 1]) * draw_opacity
                                + f64::from(rgb[dst_off + 1]))
                            .round()
                            .clamp(0.0, 255.0) as u8;
                            rgb[dst_off + 2] = (f64::from(isolated_rgb[src_off + 2]) * draw_opacity
                                + f64::from(rgb[dst_off + 2]))
                            .round()
                            .clamp(0.0, 255.0) as u8;
                            if let Some(destination_alpha) = alpha_target.as_deref_mut() {
                                let destination_a =
                                    f64::from(destination_alpha[target_index]) / 255.0;
                                destination_alpha[target_index] =
                                    ((source_a + destination_a * (1.0 - source_a)) * 255.0)
                                        .round()
                                        .clamp(0.0, 255.0)
                                        as u8;
                            }
                        }
                    }
                }
            }
            return Ok(());
        }

        // Crop raster effects to the tight non-zero alpha bounding box expanded
        // by glow_padding (outside that box both Glow and backlight are identically 0).
        let mut nz_min_x = iso_w;
        let mut nz_max_x = 0_usize;
        let mut nz_min_y = iso_h;
        let mut nz_max_y = 0_usize;
        for ly in 0..iso_h {
            let row = &isolated_alpha[ly * iso_w..(ly + 1) * iso_w];
            for (lx, &a) in row.iter().enumerate() {
                if a != 0 {
                    nz_min_x = nz_min_x.min(lx);
                    nz_max_x = nz_max_x.max(lx);
                    nz_min_y = nz_min_y.min(ly);
                    nz_max_y = nz_max_y.max(ly);
                }
            }
        }
        if nz_min_y > nz_max_y {
            return Ok(());
        }
        let mut eff_pad = glow_padding.max(0) as usize;
        let spatial_effect_count = element
            .raster_effects
            .iter()
            .filter(|e| {
                matches!(
                    e,
                    UiRasterEffect::Glow { .. }
                        | UiRasterEffect::Light {
                            backlight: true,
                            ..
                        }
                )
            })
            .count();
        if spatial_effect_count > 1 {
            // Multiple sequential spatial passes can expand the support slightly
            // beyond a single radius (Glow then backlight); sum their radii.
            eff_pad = element
                .raster_effects
                .iter()
                .filter_map(|effect| {
                    let (strength, sigma) = match effect {
                        UiRasterEffect::Glow { strength, blur } => {
                            (strength, blur * UI_GLOW_SIGMA_PER_BLUR)
                        }
                        UiRasterEffect::Light {
                            strength,
                            backlight: true,
                        } => (strength, UI_BACKLIGHT_SIGMA),
                        _ => return None,
                    };
                    (evaluate_expression(strength, config, state).unwrap_or(0.0) > 0.0).then_some(
                        ((sigma * source_pixel_scale).clamp(0.25, 64.0) * 4.0).ceil() as usize,
                    )
                })
                .sum();
        }
        let cx0 = nz_min_x.saturating_sub(eff_pad);
        let cx1 = (nz_max_x + eff_pad).min(iso_w - 1);
        let cy0 = nz_min_y.saturating_sub(eff_pad);
        let cy1 = (nz_max_y + eff_pad).min(iso_h - 1);
        let cw = cx1 - cx0 + 1;
        let ch = cy1 - cy0 + 1;

        let (src_rgb_slice, src_alpha_slice, comp_w, comp_h, comp_x0, comp_y0);
        let mut cropped_rgb;
        let mut cropped_alpha;
        if cw * ch < iso_pixels * 4 / 5 {
            cropped_rgb = Vec::with_capacity(cw * ch * 3);
            cropped_alpha = Vec::with_capacity(cw * ch);
            for ly in cy0..=cy1 {
                let row_start = ly * iso_w + cx0;
                cropped_rgb.extend_from_slice(&isolated_rgb[row_start * 3..(row_start + cw) * 3]);
                cropped_alpha.extend_from_slice(&isolated_alpha[row_start..row_start + cw]);
            }
            src_rgb_slice = cropped_rgb.as_slice();
            src_alpha_slice = cropped_alpha.as_slice();
            comp_w = cw;
            comp_h = ch;
            comp_x0 = left_u + cx0;
            comp_y0 = top_u + cy0;
        } else {
            src_rgb_slice = isolated_rgb.as_slice();
            src_alpha_slice = isolated_alpha.as_slice();
            comp_w = iso_w;
            comp_h = iso_h;
            comp_x0 = left_u;
            comp_y0 = top_u;
        }

        apply_ui_raster_effects_into(
            src_rgb_slice,
            src_alpha_slice,
            comp_w as u32,
            comp_h as u32,
            &element.raster_effects,
            config,
            state,
            source_pixel_scale,
            effect_rgb,
            effect_alpha,
            blur,
        )?;
        match layer_blend_mode {
            UiBlendMode::Normal => {
                for ly in 0..comp_h {
                    let row_off = ly * comp_w;
                    let dst_row_off = (comp_y0 + ly) * frame_w + comp_x0;
                    for lx in 0..comp_w {
                        let index = row_off + lx;
                        let source_a = (effect_alpha[index] / 255.0 * draw_opacity).clamp(0.0, 1.0);
                        if source_a <= 0.0 {
                            continue;
                        }
                        let inv_a = 1.0 - source_a;
                        let target_index = dst_row_off + lx;
                        let dst_off = target_index * 3;
                        let src_off = index * 3;
                        rgb[dst_off] = (effect_rgb[src_off] * draw_opacity
                            + f64::from(rgb[dst_off]) * inv_a)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        rgb[dst_off + 1] = (effect_rgb[src_off + 1] * draw_opacity
                            + f64::from(rgb[dst_off + 1]) * inv_a)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        rgb[dst_off + 2] = (effect_rgb[src_off + 2] * draw_opacity
                            + f64::from(rgb[dst_off + 2]) * inv_a)
                            .round()
                            .clamp(0.0, 255.0) as u8;
                        if let Some(destination_alpha) = alpha_target.as_deref_mut() {
                            let destination_a = f64::from(destination_alpha[target_index]) / 255.0;
                            destination_alpha[target_index] =
                                ((source_a + destination_a * inv_a) * 255.0)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
            UiBlendMode::Add => {
                for ly in 0..comp_h {
                    let row_off = ly * comp_w;
                    let dst_row_off = (comp_y0 + ly) * frame_w + comp_x0;
                    for lx in 0..comp_w {
                        let index = row_off + lx;
                        let source_a = (effect_alpha[index] / 255.0 * draw_opacity).clamp(0.0, 1.0);
                        if source_a <= 0.0 {
                            continue;
                        }
                        let target_index = dst_row_off + lx;
                        let dst_off = target_index * 3;
                        let src_off = index * 3;
                        rgb[dst_off] = (effect_rgb[src_off] * draw_opacity
                            + f64::from(rgb[dst_off]))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                        rgb[dst_off + 1] = (effect_rgb[src_off + 1] * draw_opacity
                            + f64::from(rgb[dst_off + 1]))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                        rgb[dst_off + 2] = (effect_rgb[src_off + 2] * draw_opacity
                            + f64::from(rgb[dst_off + 2]))
                        .round()
                        .clamp(0.0, 255.0) as u8;
                        if let Some(destination_alpha) = alpha_target.as_deref_mut() {
                            let destination_a = f64::from(destination_alpha[target_index]) / 255.0;
                            destination_alpha[target_index] =
                                ((source_a + destination_a * (1.0 - source_a)) * 255.0)
                                    .round()
                                    .clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
        Ok(())
    })
}

#[allow(clippy::too_many_arguments)]
fn render_element_unfiltered(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    mut alpha_target: Option<&mut [u8]>,
    flow_pos: Option<(f64, f64)>,
    override_opacity_one: bool,
    depth: usize,
) -> Result<()> {
    if depth > 32 || !element.enabled {
        return Ok(());
    }
    if element
        .visible_when
        .as_ref()
        .is_some_and(|condition| !evaluate_condition(condition, config, state))
    {
        return Ok(());
    }
    let (mut style_color, mut style_border, mut style_tint, mut style_asset, mut style_opacity) =
        (None, None, None, None, 1.0_f64);
    for style in &element.style_rules {
        if evaluate_condition(&style.when, config, state) {
            style_color = style.color.or(style_color);
            style_border = style.border.or(style_border);
            style_tint = style.tint.or(style_tint);
            style_asset = style.asset.as_deref().or(style_asset);
            if !override_opacity_one {
                if let Some(value) = style.opacity {
                    style_opacity = value;
                }
            }
        }
    }
    let (rect, mut world) = element_geometry_with_flow(
        element,
        parent,
        parent_matrix,
        config,
        state,
        style_opacity,
        flow_pos,
    );
    if override_opacity_one {
        world.opacity = 1.0;
    }
    match &element.kind {
        UiElementKind::Group | UiElementKind::Container => {}
        UiElementKind::Overlay { color } => {
            draw_transformed_rect(
                rgb,
                width,
                height,
                world,
                rect,
                style_color.unwrap_or(*color),
                0.0,
                alpha_target.as_deref_mut(),
            );
        }
        UiElementKind::Rectangle {
            color,
            border,
            radius,
        } => {
            draw_transformed_rect(
                rgb,
                width,
                height,
                world,
                rect,
                style_color.unwrap_or(*color),
                *radius,
                alpha_target.as_deref_mut(),
            );
            if let Some(border) = style_border.or(*border) {
                draw_transformed_border(
                    rgb,
                    width,
                    height,
                    world,
                    rect,
                    border,
                    (*radius).max(0.0),
                    alpha_target.as_deref_mut(),
                );
            }
        }
        UiElementKind::Text {
            text,
            value,
            color,
            font_size,
            font,
            align,
        } => {
            let text = format_template(text, value.as_ref(), config, state);
            draw_ui_text(
                rgb,
                width,
                height,
                world,
                rect,
                &text,
                style_color.unwrap_or(*color),
                *font_size,
                *align,
                font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                false,
                alpha_target.as_deref_mut(),
            );
        }
        UiElementKind::Counter {
            value,
            prefix,
            suffix,
            digits,
            max_digits,
            color,
            font_size,
            font,
            align,
        } => {
            let text =
                counter_display_text(value, prefix, suffix, *digits, *max_digits, config, state);
            draw_ui_text(
                rgb,
                width,
                height,
                world,
                rect,
                &text,
                style_color.unwrap_or(*color),
                *font_size,
                *align,
                font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                false,
                alpha_target.as_deref_mut(),
            );
        }
        UiElementKind::Gauge {
            value,
            maximum,
            orientation,
            fill,
            track,
            fill_asset,
            fill_source,
            mask_asset,
        }
        | UiElementKind::ProgressBar {
            value,
            maximum,
            orientation,
            fill,
            track,
            fill_asset,
            fill_source,
            mask_asset,
        } => {
            draw_gauge(
                rgb,
                width,
                height,
                world,
                rect,
                *track,
                style_color.unwrap_or(*fill),
                *orientation,
                value,
                maximum,
                style_asset.or(fill_asset.as_deref()),
                *fill_source,
                mask_asset.as_deref(),
                config,
                state,
                alpha_target.as_deref_mut(),
            );
        }
        UiElementKind::Image { asset, tint } | UiElementKind::Icon { asset, tint } => {
            let asset = style_asset.unwrap_or(asset.as_str());
            if let Some(bitmap) = config.loaded_assets.get(asset) {
                draw_transformed_image(
                    rgb,
                    width,
                    height,
                    world,
                    rect,
                    bitmap,
                    [0, 0, bitmap.width, bitmap.height],
                    style_tint.or(*tint),
                    alpha_target.as_deref_mut(),
                );
            }
        }
        UiElementKind::Sprite {
            asset,
            source,
            tint,
        } => {
            let asset = style_asset.unwrap_or(asset.as_str());
            if let Some(bitmap) = config.loaded_assets.get(asset) {
                draw_transformed_image(
                    rgb,
                    width,
                    height,
                    world,
                    rect,
                    bitmap,
                    *source,
                    style_tint.or(*tint),
                    alpha_target.as_deref_mut(),
                );
            }
        }
    }
    if element.children.is_empty() {
        return Ok(());
    }
    let pad = element.layout.padding;
    let child_parent = UiRect {
        x: pad[0] * rect.width,
        y: pad[1] * rect.height,
        width: (1.0 - pad[0] - pad[2]).max(0.0) * rect.width,
        height: (1.0 - pad[1] - pad[3]).max(0.0) * rect.height,
    };
    let mut children: Vec<_> = element.children.iter().collect();
    children.sort_by_key(|child| child.z_index);
    let mut flow_cursor = 0.0;
    for child in children {
        let child_flow = element
            .layout
            .flow
            .as_ref()
            .map(|flow| match flow.direction {
                UiFlowDirection::Row => {
                    let x = flow_cursor;
                    flow_cursor += child.layout.width + flow.gap;
                    (x, child.layout.y)
                }
                UiFlowDirection::Column => {
                    let y = flow_cursor;
                    flow_cursor += child.layout.height + flow.gap;
                    (child.layout.x, y)
                }
            });
        render_element_inner(
            rgb,
            width,
            height,
            config,
            state,
            child,
            child_parent,
            world,
            alpha_target.as_deref_mut(),
            child_flow,
            depth + 1,
        )?;
    }
    Ok(())
}

fn layout_rect(layout: &UiLayout, parent: UiRect) -> UiRect {
    let margin = layout.margin;
    UiRect {
        x: parent.x + layout.x * parent.width + margin[0] * parent.width,
        y: parent.y + layout.y * parent.height + margin[1] * parent.height,
        width: (layout.width - margin[0] - margin[2]).max(0.0) * parent.width,
        height: (layout.height - margin[1] - margin[3]).max(0.0) * parent.height,
    }
}

fn anchor_fraction(anchor: UiAnchor) -> [f64; 2] {
    match anchor {
        UiAnchor::TopLeft => [0.0, 0.0],
        UiAnchor::Top => [0.5, 0.0],
        UiAnchor::TopRight => [1.0, 0.0],
        UiAnchor::Left => [0.0, 0.5],
        UiAnchor::Center => [0.5, 0.5],
        UiAnchor::Right => [1.0, 0.5],
        UiAnchor::BottomLeft => [0.0, 1.0],
        UiAnchor::Bottom => [0.5, 1.0],
        UiAnchor::BottomRight => [1.0, 1.0],
    }
}

/// Evaluate Sono-Overlay's frame-based combo and judgment animations from
/// event timestamps. `frame_rate` is the output frame rate; no prior GUI frame
/// or accumulated delta time is needed, so direct seeks are deterministic.
pub(crate) fn apply_note_hud_animations(state: &mut UiGameplayState, time: f64, frame_rate: f64) {
    let fps = if frame_rate.is_finite() && frame_rate > 0.0 {
        frame_rate
    } else {
        30.0
    };
    let frame_delta = |event_time: f64| {
        let progress = (time - event_time) * fps;
        let nearest_frame = progress.round();
        if (progress - nearest_frame).abs() <= 1.0e-9 {
            nearest_frame
        } else {
            progress
        }
    };
    // sekai.obj2 pulses the AP title glow and shadow glyphs continuously,
    // independently of note events: min(1, (sin(time*pi*4/3)+1)/2).
    let ap_combo_alpha = ((time * std::f64::consts::PI * (4.0 / 3.0)).sin() + 1.0) * 0.5;
    state
        .variables
        .insert("ap_combo_alpha".into(), ap_combo_alpha.clamp(0.0, 1.0));
    // sekai.obj2 pulses only the overflow segment when life exceeds 1000.
    // The ordinary 0..1000 gauge is intentionally static.
    let life_overflow_alpha = ((time * std::f64::consts::PI).sin() + 1.0) * 0.5;
    state.variables.insert(
        "life_overflow_alpha".into(),
        life_overflow_alpha.clamp(0.0, 1.0),
    );
    let latest_note = state
        .variables
        .get("combo_event_time")
        .copied()
        .or(state.latest_event_time);
    if let Some(event_time) = latest_note {
        let mut progress = frame_delta(event_time);
        if progress < 1.0 {
            if let Some(previous_time) = state.variables.get("previous_combo_event_time") {
                progress = frame_delta(*previous_time);
            }
        }
        // `@Combo` applies AviUtl Glow and Light only to the transient
        // foreground glyph. Its Lua frame counter is in output frames and
        // defaults to speed=1.0. Keep the authored piecewise parameter curve
        // exact; the pixel filters themselves are approximated by the local
        // compositor because AviUtl's filter implementation is unavailable.
        let (glow_strength, light_strength) = if progress > 8.0 && progress < 11.0 {
            (progress, progress * 6.5)
        } else if progress >= 11.0 && progress < 14.0 {
            (
                (2.5 * (1.0 - (progress - 13.0) / 0.5)).max(0.0),
                (15.0 * (1.0 - (progress - 13.0) / 0.5)).max(0.0),
            )
        } else {
            (0.0, 0.0)
        };
        state
            .variables
            .insert("combo_glow_strength".into(), glow_strength);
        state
            .variables
            .insert("combo_light_strength".into(), light_strength);
        state.variables.insert(
            "combo_pop_scale".into(),
            (0.5 + progress / 16.0).min(1.0).max(0.0),
        );
        state
            .variables
            .insert("combo_pulse_scale".into(), 0.5 + progress / 16.0);
        state.variables.insert(
            "combo_pulse_opacity".into(),
            (1.0 - progress / 14.0).clamp(0.0, 1.0),
        );
        state.variables.insert(
            "combo_pulse_visible".into(),
            if progress < 14.0 { 1.0 } else { 0.0 },
        );
    } else {
        state.variables.insert("combo_pop_scale".into(), 1.0);
        state.variables.insert("combo_pulse_scale".into(), 1.0);
        state.variables.insert("combo_pulse_opacity".into(), 0.0);
        state.variables.insert("combo_pulse_visible".into(), 0.0);
        state.variables.insert("combo_glow_strength".into(), 0.0);
        state.variables.insert("combo_light_strength".into(), 0.0);
    }
    state.variables.insert(
        "combo_shadow_pulse_opacity".into(),
        (state
            .variables
            .get("combo_pulse_opacity")
            .copied()
            .unwrap_or(0.0)
            * state.variables["ap_combo_alpha"])
            .clamp(0.0, 1.0),
    );
    // `sekai.obj2` @Score uses the output frame counter for its transient
    // score-award glyphs: visible through age 30 inclusive, moving
    // horizontally for the first 12 frames with the source's 0.9 exponential
    // curve, at a fixed 0.42 sprite scale. The score panel layer transform in
    // `main2_16-9_1920x1080.object` is 150%, so source-local coordinates and
    // the 13.65 glyph advance are converted to this 1920x1080 design space.
    // `default.ini` sets score_speed=1.00 and wds_anim=0.
    let score_bonus = state
        .variables
        .get("score_bonus")
        .copied()
        .or_else(|| state.variables.get("score_delta").copied())
        .unwrap_or(0.0);
    let score_bonus_age = state.latest_event_time.map_or(-1.0, frame_delta);
    let score_len = if state.score < 0.0 {
        1 + format!("{:07.0}", state.score.abs()).len()
    } else {
        format!("{:08.0}", state.score).len()
    };
    let score_bonus_progress = (score_bonus_age / 12.0).clamp(0.0, 1.0);
    let score_bonus_curve = 1.0 - 0.9_f64.powf(score_bonus_progress * 12.0);
    state
        .variables
        .insert("score_bonus_absolute".into(), score_bonus.abs());
    state.variables.insert(
        "score_bonus_offset_x".into(),
        1.5 * (22.0 * (score_len as f64 - 8.0) + 47.0 * score_bonus_curve),
    );
    state.variables.insert(
        "score_bonus_opacity".into(),
        (1.3 * score_bonus_curve).clamp(0.0, 1.0),
    );
    state.variables.insert(
        "score_bonus_visible".into(),
        if score_bonus != 0.0 && state.combo > 0 && (0.0..=30.0).contains(&score_bonus_age) {
            1.0
        } else {
            0.0
        },
    );
    let judgment_progress = state.judgment_time.map(frame_delta);
    // In sekai.obj2, the fourth `obj.draw` argument is SCALE, not opacity.
    // The judgment sprite is drawn at its 2/3 reference size with alpha zero
    // before frame 2; it then grows according to the fourth-power curve until
    // frame 5, stays at 2/3 scale through frame 19, and is no longer drawn at
    // frame 20. The image's opacity is 1 during its visible interval.
    let judgment_scale = judgment_progress.map_or(0.0, |progress| {
        if progress < 2.0 {
            1.0
        } else if progress < 5.0 {
            1.0 - (-1.45 + progress / 4.0).powi(4)
        } else if progress < 20.0 {
            1.0
        } else {
            0.0
        }
    });
    let judgment_visible =
        judgment_progress.is_some_and(|progress| (2.0..20.0).contains(&progress));
    state
        .variables
        .insert("judgment_scale".into(), judgment_scale.clamp(0.0, 1.0));
    // Keep the alpha signal meaningful for compatible user profiles. The
    // default profile leaves image opacity at 1 and animates only its scale.
    state.variables.insert(
        "judgment_opacity".into(),
        if judgment_visible { 1.0 } else { 0.0 },
    );
    state.variables.insert(
        "judgment_visible".into(),
        if judgment_visible { 1.0 } else { 0.0 },
    );
}

fn animation_values(
    element: &UiElement,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> (f64, f64, f64, f64, f64, f64) {
    let (mut opacity, mut x, mut y, mut sx, mut sy, mut rotation) = (1.0, 0.0, 0.0, 1.0, 1.0, 0.0);
    for animation in &element.animations {
        if animation
            .when
            .as_ref()
            .is_some_and(|condition| !evaluate_condition(condition, config, state))
        {
            continue;
        }
        let animation_start = animation
            .start_from
            .as_ref()
            .and_then(|source| {
                evaluate_expression(
                    &UiExpression::Source {
                        source: source.clone(),
                    },
                    config,
                    state,
                )
            })
            .unwrap_or(animation.start);
        let value = if let Some(expression) = &animation.value_from_state {
            let Some(value) = evaluate_expression(expression, config, state) else {
                continue;
            };
            value
        } else {
            let mut t = ((state.time - animation_start) / animation.duration).clamp(0.0, 1.0);
            if animation.repeat && state.time >= animation_start {
                t = ((state.time - animation_start) / animation.duration).fract();
            }
            t = apply_easing(&animation.easing, t);
            animation.from + (animation.to - animation.from) * t
        };
        match animation.property {
            UiAnimationProperty::Opacity => opacity *= value.clamp(0.0, 1.0),
            UiAnimationProperty::OffsetX => x += value,
            UiAnimationProperty::OffsetY => y += value,
            UiAnimationProperty::ScaleX => sx *= value.max(0.0),
            UiAnimationProperty::ScaleY => sy *= value.max(0.0),
            UiAnimationProperty::Rotation => rotation += value,
        }
    }
    (opacity, x, y, sx, sy, rotation)
}

fn evaluate_expression(
    expression: &UiExpression,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Option<f64> {
    evaluate_expression_inner(expression, config, state, &mut BTreeSet::new(), 0)
}

fn evaluate_expression_inner(
    expression: &UiExpression,
    config: &RendererUiConfig,
    state: &UiFrameState,
    variables: &mut BTreeSet<String>,
    depth: usize,
) -> Option<f64> {
    if depth > 32 {
        return None;
    }
    let finite = |value: f64| value.is_finite().then_some(value);
    match expression {
        UiExpression::Constant { value } => finite(*value),
        UiExpression::Source { source } => match source {
            UiStateSource::Time => finite(state.time),
            UiStateSource::DeltaTime => finite(state.delta_time),
            UiStateSource::Progress => finite(state.progress),
            UiStateSource::RuntimeEntities => Some(state.runtime_entities as f64),
            UiStateSource::ActiveEntities => Some(state.active_entities as f64),
            UiStateSource::CallbackCount => Some(state.callbacks as f64),
            UiStateSource::DrawCount => Some(state.draws as f64),
            UiStateSource::ScheduledEventCount => Some(state.scheduled_events as f64),
            UiStateSource::Score => state.gameplay.as_ref().map(|gameplay| gameplay.score),
            UiStateSource::ScoreProgress => state.gameplay.as_ref().map(|gameplay| {
                gameplay
                    .variables
                    .get("score_progress")
                    .copied()
                    .unwrap_or_else(|| (gameplay.score / 800_000.0).clamp(0.0, 1.0))
            }),
            UiStateSource::Combo => state
                .gameplay
                .as_ref()
                .map(|gameplay| gameplay.combo as f64),
            UiStateSource::Life => state.gameplay.as_ref().map(|gameplay| gameplay.life),
            UiStateSource::LatestEventTime => state
                .gameplay
                .as_ref()
                .and_then(|gameplay| gameplay.latest_event_time),
            UiStateSource::JudgmentTime => state
                .gameplay
                .as_ref()
                .and_then(|gameplay| gameplay.judgment_time),
            UiStateSource::GameplayVariable { name } => state
                .gameplay
                .as_ref()
                .and_then(|gameplay| gameplay.variables.get(name).copied()),
            UiStateSource::PresentationValue { name } => {
                state.presentation_values.get(name).copied()
            }
            UiStateSource::Memory { block_id, index } => state
                .memory
                .as_ref()
                .map(|memory| memory.get(*block_id, *index)),
        },
        UiExpression::Variable { name } => {
            if !variables.insert(name.clone()) {
                return None;
            }
            let value = config.variables.get(name).and_then(|expression| {
                evaluate_expression_inner(expression, config, state, variables, depth + 1)
            });
            variables.remove(name);
            value
        }
        UiExpression::Add { left, right } => finite(
            evaluate_expression_inner(left, config, state, variables, depth + 1)?
                + evaluate_expression_inner(right, config, state, variables, depth + 1)?,
        ),
        UiExpression::Subtract { left, right } => finite(
            evaluate_expression_inner(left, config, state, variables, depth + 1)?
                - evaluate_expression_inner(right, config, state, variables, depth + 1)?,
        ),
        UiExpression::Multiply { left, right } => finite(
            evaluate_expression_inner(left, config, state, variables, depth + 1)?
                * evaluate_expression_inner(right, config, state, variables, depth + 1)?,
        ),
        UiExpression::Divide { left, right } => {
            let denominator =
                evaluate_expression_inner(right, config, state, variables, depth + 1)?;
            if denominator.abs() <= f64::EPSILON {
                None
            } else {
                finite(
                    evaluate_expression_inner(left, config, state, variables, depth + 1)?
                        / denominator,
                )
            }
        }
        UiExpression::Min { left, right } => finite(
            evaluate_expression_inner(left, config, state, variables, depth + 1)?.min(
                evaluate_expression_inner(right, config, state, variables, depth + 1)?,
            ),
        ),
        UiExpression::Max { left, right } => finite(
            evaluate_expression_inner(left, config, state, variables, depth + 1)?.max(
                evaluate_expression_inner(right, config, state, variables, depth + 1)?,
            ),
        ),
        UiExpression::Clamp {
            value,
            minimum,
            maximum,
        } => finite(
            evaluate_expression_inner(value, config, state, variables, depth + 1)?
                .clamp(*minimum, *maximum),
        ),
    }
}

fn evaluate_condition(
    condition: &UiCondition,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> bool {
    let compare = |left: &UiExpression, right: &UiExpression| {
        Some((
            evaluate_expression(left, config, state)?,
            evaluate_expression(right, config, state)?,
        ))
    };
    match condition {
        UiCondition::Truthy { value } => {
            evaluate_expression(value, config, state).is_some_and(|value| value != 0.0)
        }
        UiCondition::Greater { left, right } => compare(left, right).is_some_and(|(a, b)| a > b),
        UiCondition::GreaterOrEqual { left, right } => {
            compare(left, right).is_some_and(|(a, b)| a >= b)
        }
        UiCondition::Less { left, right } => compare(left, right).is_some_and(|(a, b)| a < b),
        UiCondition::LessOrEqual { left, right } => {
            compare(left, right).is_some_and(|(a, b)| a <= b)
        }
        UiCondition::Equal { left, right } => compare(left, right).is_some_and(|(a, b)| a == b),
        UiCondition::NotEqual { left, right } => compare(left, right).is_some_and(|(a, b)| a != b),
        UiCondition::StringEquals { source, value } => {
            let actual = match source {
                UiStringSource::Event => state
                    .gameplay
                    .as_ref()
                    .and_then(|gameplay| gameplay.event.as_deref()),
                UiStringSource::NoteType => state
                    .gameplay
                    .as_ref()
                    .and_then(|gameplay| gameplay.note_type.as_deref()),
                UiStringSource::Judgment => state
                    .gameplay
                    .as_ref()
                    .and_then(|gameplay| gameplay.judgment.as_deref()),
                UiStringSource::PresentationCategory { name } => {
                    state.presentation_categories.get(name).map(String::as_str)
                }
            };
            actual.is_some_and(|actual| actual == value)
        }
        UiCondition::All { conditions } => conditions
            .iter()
            .all(|condition| evaluate_condition(condition, config, state)),
        UiCondition::Any { conditions } => conditions
            .iter()
            .any(|condition| evaluate_condition(condition, config, state)),
        UiCondition::Not { condition } => !evaluate_condition(condition, config, state),
    }
}

fn format_template(
    template: &str,
    value: Option<&UiExpression>,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> String {
    let mut output = String::new();
    let mut remaining = template;
    while let Some(start) = remaining.find('{') {
        output.push_str(&remaining[..start]);
        let after_open = &remaining[start + 1..];
        let Some(end) = after_open.find('}') else {
            output.push_str(&remaining[start..]);
            remaining = "";
            break;
        };
        let key = &after_open[..end];
        let replacement = if key == "value" {
            value
                .and_then(|expression| evaluate_expression(expression, config, state))
                .map(format_value)
        } else {
            template_value(key, config, state)
        };
        if let Some(replacement) = replacement {
            output.push_str(&replacement);
        }
        remaining = &after_open[end + 1..];
    }
    output.push_str(remaining);
    output
}

fn template_value(key: &str, config: &RendererUiConfig, state: &UiFrameState) -> Option<String> {
    let source = match key {
        "time" => UiStateSource::Time,
        "delta_time" => UiStateSource::DeltaTime,
        "progress" => UiStateSource::Progress,
        "runtime_entities" => UiStateSource::RuntimeEntities,
        "active_entities" => UiStateSource::ActiveEntities,
        "callbacks" => UiStateSource::CallbackCount,
        "draws" => UiStateSource::DrawCount,
        "scheduled_events" => UiStateSource::ScheduledEventCount,
        "score" => UiStateSource::Score,
        "score_progress" => UiStateSource::ScoreProgress,
        "combo" => UiStateSource::Combo,
        "life" => UiStateSource::Life,
        "event" | "note_type" | "judgment" => {
            let gameplay = state.gameplay.as_ref()?;
            return match key {
                "event" => gameplay.event.clone(),
                "note_type" => gameplay.note_type.clone(),
                _ => gameplay.judgment.clone(),
            };
        }
        _ => {
            if let Some(name) = key.strip_prefix("variable.") {
                let expression = config.variables.get(name)?;
                return evaluate_expression(expression, config, state).map(format_value);
            }
            return state
                .gameplay
                .as_ref()?
                .variables
                .get(key)
                .copied()
                .map(format_value);
        }
    };
    evaluate_expression(&UiExpression::Source { source }, config, state).map(format_value)
}

// sekai-en.obj @Score: current - (current - previous) * (1 - min(1, frames/30))^3.
// Duration is 30 OUTPUT frames, independent of the popup's score_speed.
fn animated_score_count(previous: f64, current: f64, age: f64, frame_rate: f64) -> f64 {
    // Resets/decreases take effect immediately; never interpolate an old score
    // into a reset. Only increasing displayed scores are animated.
    if current <= previous {
        return current;
    }
    let fps = if frame_rate.is_finite() && frame_rate > 0.0 {
        frame_rate
    } else {
        30.0
    };
    let frames = age * fps;
    let nearest_frame = frames.round();
    let frames = if (frames - nearest_frame).abs() <= 1.0e-9 {
        nearest_frame
    } else {
        frames
    };
    let progress = (frames / 30.0).clamp(0.0, 1.0);
    if progress >= 1.0 {
        return current;
    }
    let value = current - (current - previous) * (1.0 - progress).powi(3);
    // Lua string.format("%.0f"): round displayed digits, not gameplay state.
    value.round_ties_even().clamp(previous, current)
}

fn evaluate_counter_expression(
    value: &UiExpression,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Option<f64> {
    if config.animate_score_count
        && matches!(
            value,
            UiExpression::Source {
                source: UiStateSource::Score
            }
        )
    {
        if let Some(display) = state
            .gameplay
            .as_ref()
            .and_then(|gameplay| gameplay.variables.get("display_score_count"))
        {
            return Some(*display);
        }
    }
    evaluate_expression(value, config, state)
}

fn format_counter(value: f64, digits: usize, max_digits: Option<usize>) -> String {
    let mut value = format_value(value);
    if let Some(max_digits) = max_digits.filter(|limit| *limit > 0) {
        let character_count = value.chars().count();
        if character_count > max_digits {
            value = value.chars().skip(character_count - max_digits).collect();
        }
    }
    if digits == 0 {
        value
    } else {
        format!("{value:0>digits$}")
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_gauge(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    track: [u8; 4],
    fill: [u8; 4],
    orientation: UiGaugeOrientation,
    value: &UiExpression,
    maximum: &UiExpression,
    fill_asset: Option<&str>,
    fill_source: Option<[f64; 4]>,
    mask_asset: Option<&str>,
    config: &RendererUiConfig,
    state: &UiFrameState,
    mut alpha_target: Option<&mut [u8]>,
) {
    draw_transformed_rect(
        rgb,
        width,
        height,
        matrix,
        rect,
        track,
        0.0,
        alpha_target.as_deref_mut(),
    );
    let Some(value) = evaluate_expression(value, config, state) else {
        return;
    };
    let Some(maximum) = evaluate_expression(maximum, config, state) else {
        return;
    };
    if maximum <= 0.0 {
        return;
    }
    let fraction = (value / maximum).clamp(0.0, 1.0);
    let mut filled = rect;
    let source = if let Some(asset) = fill_asset.and_then(|asset| config.loaded_assets.get(asset)) {
        let source = fill_source
            .and_then(|source| normalized_source_rect(source, asset))
            .unwrap_or([0, 0, asset.width, asset.height]);
        let mut source_region = source;
        match orientation {
            UiGaugeOrientation::LeftToRight => {
                filled.width *= fraction;
                source_region[2] = (f64::from(source[2]) * fraction).round().max(1.0) as u32;
            }
            UiGaugeOrientation::RightToLeft => {
                filled.x += rect.width * (1.0 - fraction);
                filled.width *= fraction;
                source_region[0] += (f64::from(source[2]) * (1.0 - fraction)).round() as u32;
                source_region[2] = (f64::from(source[2]) * fraction).round().max(1.0) as u32;
            }
            UiGaugeOrientation::BottomToTop => {
                filled.y += rect.height * (1.0 - fraction);
                filled.height *= fraction;
                source_region[1] += (f64::from(source[3]) * (1.0 - fraction)).round() as u32;
                source_region[3] = (f64::from(source[3]) * fraction).round().max(1.0) as u32;
            }
            UiGaugeOrientation::TopToBottom => {
                filled.height *= fraction;
                source_region[3] = (f64::from(source[3]) * fraction).round().max(1.0) as u32;
            }
        }
        Some((asset, source_region))
    } else {
        match orientation {
            UiGaugeOrientation::LeftToRight => filled.width *= fraction,
            UiGaugeOrientation::RightToLeft => {
                filled.x += rect.width * (1.0 - fraction);
                filled.width *= fraction;
            }
            UiGaugeOrientation::BottomToTop => {
                filled.y += rect.height * (1.0 - fraction);
                filled.height *= fraction;
            }
            UiGaugeOrientation::TopToBottom => filled.height *= fraction,
        }
        None
    };
    if let Some((bitmap, source)) = source {
        let mask = mask_asset
            .and_then(|asset| config.loaded_assets.get(asset))
            .map(|bitmap| bitmap.as_ref());
        draw_transformed_image_masked(
            rgb,
            width,
            height,
            matrix,
            filled,
            bitmap,
            source,
            None,
            mask,
            alpha_target.as_deref_mut(),
        );
    } else {
        draw_transformed_rect(rgb, width, height, matrix, filled, fill, 0.0, alpha_target);
    }
}

fn normalized_source_rect(source: [f64; 4], bitmap: &UiBitmap) -> Option<[u32; 4]> {
    if source
        .iter()
        .any(|value| !value.is_finite() || !(0.0..=1.0).contains(value))
        || source[2] <= 0.0
        || source[3] <= 0.0
        || source[0] + source[2] > 1.0 + f64::EPSILON
        || source[1] + source[3] > 1.0 + f64::EPSILON
    {
        return None;
    }
    let x = (source[0] * f64::from(bitmap.width)).round() as u32;
    let y = (source[1] * f64::from(bitmap.height)).round() as u32;
    let right = ((source[0] + source[2]) * f64::from(bitmap.width)).round() as u32;
    let bottom = ((source[1] + source[3]) * f64::from(bitmap.height)).round() as u32;
    (right > x && bottom > y && right <= bitmap.width && bottom <= bitmap.height).then_some([
        x,
        y,
        right - x,
        bottom - y,
    ])
}

/// One laid-out glyph in element-local space. Draw, GPU quad and output-bounds
/// code all consume this list so glyph geometry cannot drift between them.
struct UiTextGlyph<'a> {
    ch: char,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// Bitmap source; `None` selects the built-in 5x7 cell glyph drawn at `scale`.
    bitmap: Option<(&'a UiBitmap, [u32; 4])>,
    scale: f64,
}

#[allow(clippy::too_many_arguments)]
fn layout_ui_text<'a>(
    rect_width: f64,
    rect_height: f64,
    text: &str,
    font_size: f64,
    align: UiTextAlign,
    font_name: Option<&str>,
    fonts: &BTreeMap<String, UiBitmapFont>,
    loaded_assets: &'a BTreeMap<String, Arc<UiBitmap>>,
) -> Vec<UiTextGlyph<'a>> {
    let custom_font = font_name.and_then(|name| fonts.get(name));
    let scale = font_size / 7.0;
    let mut glyphs = Vec::new();
    let mut chars_drawn = 0;
    let lines: Vec<_> = text.split('\n').take(16).collect();
    let line_count = lines.len();
    for (line_index, line) in lines.into_iter().enumerate() {
        let chars: Vec<char> = line.chars().take(256 - chars_drawn).collect();
        chars_drawn += chars.len();
        if chars.is_empty() && chars_drawn >= 256 {
            break;
        }
        let metrics: Vec<_> = chars
            .iter()
            .map(|ch| text_glyph_metrics(*ch, font_size, custom_font, loaded_assets))
            .collect();
        let line_height = metrics
            .iter()
            .map(|(_, glyph_height, _)| *glyph_height)
            .fold(font_size, f64::max);
        let block_height = line_height * line_count as f64;
        let glyph_positions = text_glyph_positions(
            rect_width,
            &metrics,
            align,
            custom_font.is_some(),
            custom_font.and_then(|font| font.center_spacing),
            custom_font.map(|font| {
                font_size * f64::from(font.glyph_width) / f64::from(font.glyph_height.max(1))
            }),
        );
        let line_y = (rect_height - block_height) * 0.5 + line_index as f64 * line_height;
        for (index, (ch, (glyph_width, glyph_height, _))) in
            chars.into_iter().zip(metrics).enumerate()
        {
            let x = glyph_positions[index];
            if let Some((bitmap, source)) =
                custom_font.and_then(|font| bitmap_glyph(font, ch, loaded_assets))
            {
                glyphs.push(UiTextGlyph {
                    ch,
                    x,
                    y: line_y + (line_height - glyph_height) * 0.5,
                    width: glyph_width,
                    height: glyph_height,
                    bitmap: Some((bitmap, source)),
                    scale,
                });
            } else {
                glyphs.push(UiTextGlyph {
                    ch,
                    x,
                    y: line_y,
                    width: scale * 5.0,
                    height: scale * 7.0,
                    bitmap: None,
                    scale,
                });
            }
        }
    }
    glyphs
}

/// Union of the layout rect with the drawn extent of every glyph. Text that
/// exceeds its layout box (for example a 4-digit counter) must not be clipped
/// by isolated surfaces or effect bounds.
#[allow(clippy::too_many_arguments)]
fn ui_text_draw_rect(
    rect: UiRect,
    text: &str,
    font_size: f64,
    align: UiTextAlign,
    font_name: Option<&str>,
    config: &RendererUiConfig,
) -> UiRect {
    let glyphs = layout_ui_text(
        rect.width,
        rect.height,
        text,
        font_size,
        align,
        font_name,
        &config.fonts,
        &config.loaded_assets,
    );
    let mut min_x = rect.x;
    let mut min_y = rect.y;
    let mut max_x = rect.x + rect.width;
    let mut max_y = rect.y + rect.height;
    for glyph in &glyphs {
        min_x = min_x.min(glyph.x);
        min_y = min_y.min(glyph.y);
        max_x = max_x.max(glyph.x + glyph.width);
        max_y = max_y.max(glyph.y + glyph.height);
    }
    UiRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x,
        height: max_y - min_y,
    }
}

fn counter_display_text(
    value: &UiExpression,
    prefix: &str,
    suffix: &str,
    digits: usize,
    max_digits: Option<usize>,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> String {
    evaluate_counter_expression(value, config, state)
        .map(|value| {
            format!(
                "{prefix}{}{suffix}",
                format_counter(value, digits, max_digits)
            )
        })
        .unwrap_or_default()
}

/// Local-space rect that must be covered by an element's surface: the layout
/// rect plus the drawn glyph extent for Text and Counter elements.
fn element_text_draw_rect(
    element: &UiElement,
    rect: UiRect,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> UiRect {
    match &element.kind {
        UiElementKind::Text {
            text,
            value,
            font_size,
            font,
            align,
            ..
        } => {
            let text = format_template(text, value.as_ref(), config, state);
            ui_text_draw_rect(rect, &text, *font_size, *align, font.as_deref(), config)
        }
        UiElementKind::Counter {
            value,
            prefix,
            suffix,
            digits,
            max_digits,
            font_size,
            font,
            align,
            ..
        } => {
            let text =
                counter_display_text(value, prefix, suffix, *digits, *max_digits, config, state);
            ui_text_draw_rect(rect, &text, *font_size, *align, font.as_deref(), config)
        }
        _ => rect,
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_ui_text(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    align: UiTextAlign,
    font_name: Option<&str>,
    fonts: &BTreeMap<String, UiBitmapFont>,
    loaded_assets: &BTreeMap<String, Arc<UiBitmap>>,
    preserve_builtin_case: bool,
    mut alpha_target: Option<&mut [u8]>,
) {
    for glyph in layout_ui_text(
        rect.width,
        rect.height,
        text,
        font_size,
        align,
        font_name,
        fonts,
        loaded_assets,
    ) {
        if let Some((bitmap, source)) = glyph.bitmap {
            draw_transformed_image(
                rgb,
                width,
                height,
                matrix,
                UiRect {
                    x: glyph.x,
                    y: glyph.y,
                    width: glyph.width,
                    height: glyph.height,
                },
                bitmap,
                source,
                Some(color),
                alpha_target.as_deref_mut(),
            );
        } else {
            draw_builtin_glyph(
                rgb,
                width,
                height,
                matrix,
                glyph.x,
                glyph.y,
                glyph.scale,
                builtin_case(glyph.ch, preserve_builtin_case),
                color,
                alpha_target.as_deref_mut(),
            );
        }
    }
}

fn text_glyph_positions(
    rect_width: f64,
    metrics: &[(f64, f64, f64)],
    align: UiTextAlign,
    bitmap_font: bool,
    center_spacing: Option<f64>,
    center_anchor_glyph_width: Option<f64>,
) -> Vec<f64> {
    if metrics.is_empty() {
        return Vec::new();
    }

    if let Some(spacing) = center_spacing.filter(|spacing| spacing.is_finite() && *spacing > 0.0) {
        let count = metrics.len();
        // Some bitmap counters use larger shadow canvases than their
        // foreground glyphs. Their centers still share the authored digit
        // slots, so align the first/last slot using the font's canonical
        // glyph width rather than each image's expanded shadow bounds.
        let anchor_glyph_width = center_anchor_glyph_width
            .filter(|width| width.is_finite() && *width > 0.0)
            .unwrap_or(metrics[0].0);
        let first_center = match align {
            UiTextAlign::Center => {
                rect_width * 0.5 - (count.saturating_sub(1) as f64) * spacing * 0.5
            }
            UiTextAlign::Left => anchor_glyph_width * 0.5,
            UiTextAlign::Right => {
                rect_width - anchor_glyph_width * 0.5 - count.saturating_sub(1) as f64 * spacing
            }
        };
        return metrics
            .iter()
            .enumerate()
            .map(|(index, (glyph_width, _, _))| {
                first_center + index as f64 * spacing - glyph_width * 0.5
            })
            .collect();
    }

    let advance_width = metrics.iter().map(|(_, _, advance)| advance).sum::<f64>();
    // Center/right align bitmap glyphs by their visible bounds. The last
    // glyph may extend beyond its advance; aligning advance width alone shifts
    // the rendered word away from its actual group center.
    let text_width = if bitmap_font {
        metrics
            .last()
            .map_or(advance_width, |(last_width, _, last_advance)| {
                advance_width - last_advance + last_width
            })
    } else {
        advance_width
    };
    let mut x = match align {
        UiTextAlign::Left => 0.0,
        UiTextAlign::Center => (rect_width - text_width) * 0.5,
        UiTextAlign::Right => rect_width - text_width,
    };
    metrics
        .iter()
        .map(|(_, _, advance)| {
            let position = x;
            x += advance;
            position
        })
        .collect()
}

fn builtin_case(ch: char, preserve_case: bool) -> char {
    if preserve_case {
        ch
    } else {
        ch.to_ascii_uppercase()
    }
}

fn text_glyph_metrics(
    ch: char,
    font_size: f64,
    font: Option<&UiBitmapFont>,
    assets: &BTreeMap<String, Arc<UiBitmap>>,
) -> (f64, f64, f64) {
    if let Some(font) = font {
        if let Some((_, source)) = bitmap_glyph(font, ch, assets) {
            let glyph_scale = font
                .glyph_scales
                .get(&ch.to_string())
                .copied()
                .unwrap_or(1.0);
            let glyph_height = font_size * glyph_scale;
            let glyph_width = glyph_height * f64::from(source[2]) / f64::from(source[3].max(1));
            let advance = font
                .glyph_advances
                .get(&ch.to_string())
                .copied()
                .unwrap_or(font.advance);
            return (glyph_width, glyph_height, glyph_width * advance);
        }
    }
    let glyph_width = font_size * 5.0 / 7.0;
    (glyph_width, font_size, font_size * 6.0 / 7.0)
}

fn bitmap_glyph<'a>(
    font: &UiBitmapFont,
    ch: char,
    assets: &'a BTreeMap<String, Arc<UiBitmap>>,
) -> Option<(&'a UiBitmap, [u32; 4])> {
    if let Some(bitmap) = font
        .glyph_assets
        .get(&ch.to_string())
        .and_then(|asset| assets.get(asset))
    {
        return Some((bitmap, [0, 0, bitmap.width, bitmap.height]));
    }
    let bitmap = assets.get(&font.asset)?;
    if font.asset.is_empty() {
        return None;
    }
    let index = font
        .glyph_map
        .get(&ch.to_string())
        .copied()
        .unwrap_or_else(|| (ch as u32).saturating_sub(font.first_codepoint));
    let source_x = (index % font.columns).checked_mul(font.glyph_width)?;
    let source_y = (index / font.columns).checked_mul(font.glyph_height)?;
    if source_x.checked_add(font.glyph_width)? > bitmap.width
        || source_y.checked_add(font.glyph_height)? > bitmap.height
    {
        return None;
    }
    Some((
        bitmap,
        [source_x, source_y, font.glyph_width, font.glyph_height],
    ))
}

#[allow(clippy::too_many_arguments)]
fn draw_builtin_glyph(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    x: f64,
    y: f64,
    scale: f64,
    ch: char,
    color: [u8; 4],
    mut alpha_target: Option<&mut [u8]>,
) {
    for (row, bits) in builtin_glyph(ch).into_iter().enumerate() {
        for col in 0..5 {
            if bits & (1 << (4 - col)) != 0 {
                draw_transformed_rect(
                    rgb,
                    width,
                    height,
                    matrix,
                    UiRect {
                        x: x + col as f64 * scale,
                        y: y + row as f64 * scale,
                        width: scale,
                        height: scale,
                    },
                    color,
                    0.0,
                    alpha_target.as_deref_mut(),
                );
            }
        }
    }
}

#[allow(dead_code)]
pub(crate) fn measure_watermark_text(
    text: &str,
    font_size: f64,
    font_name: Option<&str>,
    fonts: &BTreeMap<String, UiBitmapFont>,
    assets: &BTreeMap<String, Arc<UiBitmap>>,
) -> [f64; 2] {
    let font = font_name.and_then(|name| fonts.get(name));
    let lines: Vec<_> = text.split('\n').take(16).collect();
    let width = lines
        .iter()
        .map(|line| {
            line.chars()
                .take(256)
                .map(|ch| text_glyph_metrics(ch, font_size, font, assets).2)
                .sum::<f64>()
        })
        .fold(0.0, f64::max);
    [width, font_size * lines.len() as f64]
}

#[allow(dead_code)]
pub(crate) fn render_watermark_text(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    font_name: Option<&str>,
    fonts: &BTreeMap<String, UiBitmapFont>,
    assets: &BTreeMap<String, Arc<UiBitmap>>,
    measured_size: [f64; 2],
    center: [f64; 2],
    scale: f64,
    rotation_degrees: f64,
    opacity: f64,
) {
    let [text_width, text_height] = measured_size;
    if text_width <= 0.0 || text_height <= 0.0 {
        return;
    }
    let angle = rotation_degrees.to_radians();
    let cosine = angle.cos() * scale;
    let sine = angle.sin() * scale;
    let local_center = [text_width * 0.5, text_height * 0.5];
    let matrix = UiMatrix {
        a: cosine,
        b: sine,
        c: -sine,
        d: cosine,
        tx: center[0] - cosine * local_center[0] + sine * local_center[1],
        ty: center[1] - sine * local_center[0] - cosine * local_center[1],
        opacity: opacity.clamp(0.0, 1.0),
        blend_mode: UiBlendMode::Normal,
    };
    draw_ui_text(
        rgb,
        width,
        height,
        matrix,
        UiRect {
            x: 0.0,
            y: 0.0,
            width: text_width,
            height: text_height,
        },
        text,
        color,
        font_size,
        UiTextAlign::Left,
        font_name,
        fonts,
        assets,
        true,
        None,
    );
}

#[allow(dead_code)]
pub(crate) fn render_watermark_image(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    bitmap: &UiBitmap,
    source: [u32; 4],
    tint: [u8; 4],
    center: [f64; 2],
    size: [f64; 2],
    rotation_degrees: f64,
    opacity: f64,
) {
    let angle = rotation_degrees.to_radians();
    let cosine = angle.cos();
    let sine = angle.sin();
    let local_center = [size[0] * 0.5, size[1] * 0.5];
    let matrix = UiMatrix {
        a: cosine,
        b: sine,
        c: -sine,
        d: cosine,
        tx: center[0] - cosine * local_center[0] + sine * local_center[1],
        ty: center[1] - sine * local_center[0] - cosine * local_center[1],
        opacity: opacity.clamp(0.0, 1.0),
        blend_mode: UiBlendMode::Normal,
    };
    draw_transformed_image(
        rgb,
        width,
        height,
        matrix,
        UiRect {
            x: 0.0,
            y: 0.0,
            width: size[0],
            height: size[1],
        },
        bitmap,
        source,
        Some(tint),
        None,
    );
}

/*
 * The bitmap font renderer uses a tiny built-in 5x7 font for missing glyphs.
 * Custom atlases remain cached by the renderer UI/watermark profile.
 */

fn builtin_glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        'a' => [0, 0, 14, 1, 15, 17, 15],
        'b' => [16, 16, 30, 17, 17, 17, 30],
        'c' => [0, 0, 14, 17, 16, 17, 14],
        'd' => [1, 1, 15, 17, 17, 17, 15],
        'e' => [0, 0, 14, 17, 31, 16, 14],
        'f' => [6, 9, 8, 28, 8, 8, 8],
        'g' => [0, 15, 17, 17, 15, 1, 14],
        'h' => [16, 16, 30, 17, 17, 17, 17],
        'i' => [4, 0, 12, 4, 4, 4, 14],
        'j' => [2, 0, 6, 2, 2, 18, 12],
        'k' => [16, 16, 18, 20, 24, 20, 18],
        'l' => [12, 4, 4, 4, 4, 4, 14],
        'm' => [0, 0, 26, 21, 21, 21, 21],
        'n' => [0, 0, 30, 17, 17, 17, 17],
        'o' => [0, 0, 14, 17, 17, 17, 14],
        'p' => [0, 30, 17, 17, 30, 16, 16],
        'q' => [0, 15, 17, 17, 15, 1, 1],
        'r' => [0, 0, 22, 25, 16, 16, 16],
        's' => [0, 15, 16, 14, 1, 30, 0],
        't' => [8, 8, 28, 8, 8, 9, 6],
        'u' => [0, 0, 17, 17, 17, 19, 13],
        'v' => [0, 0, 17, 17, 17, 10, 4],
        'w' => [0, 0, 17, 17, 21, 21, 10],
        'x' => [0, 0, 17, 10, 4, 10, 17],
        'y' => [0, 17, 17, 17, 15, 1, 14],
        'z' => [0, 0, 31, 2, 4, 8, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '.' => [0, 0, 0, 0, 0, 6, 6],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '※' => [21, 10, 31, 10, 21, 0, 0],
        '「' => [31, 16, 16, 16, 16, 16, 16],
        '」' => [1, 1, 1, 1, 1, 1, 31],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '%' => [17, 2, 4, 8, 17, 0, 0],
        ' ' => [0; 7],
        _ => [31, 17, 5, 4, 4, 0, 4],
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_transformed_rect(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    color: [u8; 4],
    radius: f64,
    alpha_target: Option<&mut [u8]>,
) {
    draw_transformed_shape(
        rgb,
        width,
        height,
        matrix,
        rect,
        radius,
        |_, _| true,
        color,
        alpha_target,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_transformed_border(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    color: [u8; 4],
    radius: f64,
    alpha_target: Option<&mut [u8]>,
) {
    let border = 2.0_f64.min(rect.width.min(rect.height) * 0.5);
    draw_transformed_shape(
        rgb,
        width,
        height,
        matrix,
        rect,
        radius,
        |x, y| x < border || y < border || x >= rect.width - border || y >= rect.height - border,
        color,
        alpha_target,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_transformed_shape(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    radius: f64,
    predicate: impl Fn(f64, f64) -> bool,
    color: [u8; 4],
    mut alpha_target: Option<&mut [u8]>,
) {
    if rect.width <= 0.0 || rect.height <= 0.0 || matrix.opacity <= 0.0 || color[3] == 0 {
        return;
    }
    let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
    if determinant.abs() < f64::EPSILON {
        return;
    }
    let Some(bounds) = transformed_bounds(matrix, rect, width, height) else {
        return;
    };
    let radius = radius.min(rect.width.min(rect.height) * 0.5);
    let radius_sq = radius * radius;
    let opacity = matrix.opacity.clamp(0.0, 1.0);
    let alpha = (f64::from(color[3]) * opacity).round() as u16;
    if alpha == 0 {
        return;
    }
    let axis_aligned = matrix.b == 0.0 && matrix.c == 0.0;
    for y in bounds.1..bounds.3 {
        let py = f64::from(y) + 0.5 - matrix.ty;
        if axis_aligned {
            let shape_y = (matrix.a * py) / determinant - rect.y;
            if shape_y < 0.0 || shape_y >= rect.height {
                continue;
            }
            for x in bounds.0..bounds.2 {
                let px = f64::from(x) + 0.5 - matrix.tx;
                let shape_x = (matrix.d * px) / determinant - rect.x;
                if shape_x < 0.0 || shape_x >= rect.width || !predicate(shape_x, shape_y) {
                    continue;
                }
                if radius > 0.0 {
                    let cx = if shape_x < radius {
                        radius
                    } else if shape_x > rect.width - radius {
                        rect.width - radius
                    } else {
                        shape_x
                    };
                    let cy = if shape_y < radius {
                        radius
                    } else if shape_y > rect.height - radius {
                        rect.height - radius
                    } else {
                        shape_y
                    };
                    let dx = shape_x - cx;
                    let dy = shape_y - cy;
                    if dx * dx + dy * dy > radius_sq {
                        continue;
                    }
                }
                blend_pixel_precomputed(
                    rgb,
                    width,
                    x,
                    y,
                    color,
                    alpha,
                    matrix.blend_mode,
                    alpha_target.as_deref_mut(),
                );
            }
            continue;
        }
        for x in bounds.0..bounds.2 {
            let px = f64::from(x) + 0.5 - matrix.tx;
            let local_x = (matrix.d * px - matrix.c * py) / determinant;
            let local_y = (-matrix.b * px + matrix.a * py) / determinant;
            let shape_x = local_x - rect.x;
            let shape_y = local_y - rect.y;
            if shape_x < 0.0
                || shape_y < 0.0
                || shape_x >= rect.width
                || shape_y >= rect.height
                || !predicate(shape_x, shape_y)
            {
                continue;
            }
            if radius > 0.0 {
                let cx = if shape_x < radius {
                    radius
                } else if shape_x > rect.width - radius {
                    rect.width - radius
                } else {
                    shape_x
                };
                let cy = if shape_y < radius {
                    radius
                } else if shape_y > rect.height - radius {
                    rect.height - radius
                } else {
                    shape_y
                };
                let dx = shape_x - cx;
                let dy = shape_y - cy;
                if dx * dx + dy * dy > radius_sq {
                    continue;
                }
            }
            blend_pixel_precomputed(
                rgb,
                width,
                x,
                y,
                color,
                alpha,
                matrix.blend_mode,
                alpha_target.as_deref_mut(),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_transformed_image(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    bitmap: &UiBitmap,
    source: [u32; 4],
    tint: Option<[u8; 4]>,
    alpha_target: Option<&mut [u8]>,
) {
    draw_transformed_image_masked(
        rgb,
        width,
        height,
        matrix,
        rect,
        bitmap,
        source,
        tint,
        None,
        alpha_target,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_transformed_image_masked(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    matrix: UiMatrix,
    rect: UiRect,
    bitmap: &UiBitmap,
    source: [u32; 4],
    tint: Option<[u8; 4]>,
    mask: Option<&UiBitmap>,
    mut alpha_target: Option<&mut [u8]>,
) {
    if rect.width <= 0.0
        || rect.height <= 0.0
        || source[2] == 0
        || source[3] == 0
        || matrix.opacity <= 0.0
        || tint.is_some_and(|t| t[3] == 0)
    {
        return;
    }
    if source[0]
        .checked_add(source[2])
        .is_none_or(|right| right > bitmap.width)
        || source[1]
            .checked_add(source[3])
            .is_none_or(|bottom| bottom > bitmap.height)
    {
        return;
    }
    let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
    if determinant.abs() < f64::EPSILON {
        return;
    }
    let Some(bounds) = transformed_bounds(matrix, rect, width, height) else {
        return;
    };
    let opacity = matrix.opacity.clamp(0.0, 1.0);
    let active_mask = mask.filter(|m| m.width == bitmap.width && m.height == bitmap.height);
    let src_x0 = f64::from(source[0]);
    let src_y0 = f64::from(source[1]);
    let src_w = f64::from(source[2]);
    let src_h = f64::from(source[3]);
    let bm_w = bitmap.width as usize;
    let rgba = bitmap.rgba.as_slice();
    let frame_w = width as usize;

    // Fast path for axis-aligned unmasked draws (`b == 0 && c == 0`): reuse a
    // bounded thread-local cache of exact pre-sampled RGBA sprites keyed by the
    // exact IEEE-754 sampling parameters. Static HUD panels, gauges, digits, and
    // settled combo/judgment sprites bypass bilinear sampling completely.
    if matrix.b == 0.0 && matrix.c == 0.0 && active_mask.is_none() {
        let blend_mode = matrix.blend_mode;
        let dst_w = (bounds.2 - bounds.0) as u32;
        let dst_h = (bounds.3 - bounds.1) as u32;
        let entry_bytes = dst_w as usize * dst_h as usize * 4;
        let cacheable = entry_bytes <= SCALED_SPRITE_CACHE_MAX_ENTRY_BYTES;
        if cacheable {
            let key = ScaledSpriteCacheKey {
                rgba_ptr: Arc::as_ptr(&bitmap.rgba) as usize,
                rgba_len: rgba.len(),
                bm_width: bitmap.width,
                bm_height: bitmap.height,
                source,
                dst_w,
                dst_h,
                x0_origin_bits: (f64::from(bounds.0) + 0.5 - matrix.tx).to_bits(),
                y0_origin_bits: (f64::from(bounds.1) + 0.5 - matrix.ty).to_bits(),
                a_bits: matrix.a.to_bits(),
                d_bits: matrix.d.to_bits(),
                rect_x_bits: rect.x.to_bits(),
                rect_y_bits: rect.y.to_bits(),
                rect_w_bits: rect.width.to_bits(),
                rect_h_bits: rect.height.to_bits(),
            };
            let hit = UI_SCALED_SPRITE_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if let Some(entry) = cache.entries.get(&key) {
                    if entry.source_alive.strong_count() > 0 {
                        blit_cached_sprite(
                            rgb,
                            width,
                            bounds.0,
                            bounds.1,
                            entry,
                            tint,
                            opacity,
                            blend_mode,
                            alpha_target.as_deref_mut(),
                        );
                        return true;
                    }
                    cache.total_bytes = cache.total_bytes.saturating_sub(entry.bytes);
                    cache.entries.remove(&key);
                }
                false
            });
            if hit {
                return;
            }
            let entry = build_cached_scaled_sprite(bitmap, source, bounds, matrix, rect);
            blit_cached_sprite(
                rgb,
                width,
                bounds.0,
                bounds.1,
                &entry,
                tint,
                opacity,
                blend_mode,
                alpha_target.as_deref_mut(),
            );
            UI_SCALED_SPRITE_CACHE.with(|cell| {
                let mut cache = cell.borrow_mut();
                if cache.total_bytes + entry.bytes > SCALED_SPRITE_CACHE_MAX_BYTES {
                    cache.entries.clear();
                    cache.total_bytes = 0;
                }
                cache.total_bytes += entry.bytes;
                cache.entries.insert(key, entry);
            });
            return;
        }
        let left_f = f64::from(source[0] as i32);
        let top_f = f64::from(source[1] as i32);
        let right_i = (source[0] + source[2] - 1) as i32;
        let bottom_i = (source[1] + source[3] - 1) as i32;
        let right_f = f64::from(right_i);
        let bottom_f = f64::from(bottom_i);

        let mut x_taps: Vec<(i32, usize, usize, f64, f64)> = Vec::with_capacity(dst_w as usize);
        for x in bounds.0..bounds.2 {
            let local_x = (matrix.d * (f64::from(x) + 0.5 - matrix.tx)) / determinant;
            let image_x = local_x - rect.x;
            if image_x < 0.0 || image_x >= rect.width {
                continue;
            }
            let source_x = src_x0 + image_x / rect.width * src_w;
            let sample_x = (source_x - 0.5).clamp(left_f, right_f);
            let x0 = sample_x.floor() as i32;
            let x1 = (x0 + 1).min(right_i);
            let tx = sample_x - f64::from(x0);
            x_taps.push((x, x0 as usize * 4, x1 as usize * 4, 1.0 - tx, tx));
        }
        if x_taps.is_empty() {
            return;
        }
        let has_alpha_target = alpha_target.is_some();
        for y in bounds.1..bounds.3 {
            let local_y = (matrix.a * (f64::from(y) + 0.5 - matrix.ty)) / determinant;
            let image_y = local_y - rect.y;
            if image_y < 0.0 || image_y >= rect.height {
                continue;
            }
            let source_y = src_y0 + image_y / rect.height * src_h;
            let sample_y = (source_y - 0.5).clamp(top_f, bottom_f);
            let y0 = sample_y.floor() as i32;
            let y1 = (y0 + 1).min(bottom_i);
            let ty = sample_y - f64::from(y0);
            let inv_ty = 1.0 - ty;
            let row0 = y0 as usize * bm_w * 4;
            let row1 = y1 as usize * bm_w * 4;
            let dst_row = y as usize * frame_w;
            if !has_alpha_target && tint.is_none() && blend_mode == UiBlendMode::Normal {
                for &(x, x0_off, x1_off, inv_tx, tx) in &x_taps {
                    let o00 = row0 + x0_off;
                    let o10 = row0 + x1_off;
                    let o01 = row1 + x0_off;
                    let o11 = row1 + x1_off;
                    if (rgba[o00 + 3] | rgba[o10 + 3] | rgba[o01 + 3] | rgba[o11 + 3]) == 0 {
                        continue;
                    }
                    let color = sample_rgba_bilinear_precomputed(
                        rgba,
                        o00,
                        o10,
                        o01,
                        o11,
                        inv_tx * inv_ty,
                        tx * inv_ty,
                        inv_tx * ty,
                        tx * ty,
                    );
                    let alpha = (f64::from(color[3]) * opacity).round() as u16;
                    if alpha == 0 {
                        continue;
                    }
                    let offset = (dst_row + x as usize) * 3;
                    if alpha == 255 {
                        rgb[offset] = color[0];
                        rgb[offset + 1] = color[1];
                        rgb[offset + 2] = color[2];
                    } else {
                        let inv_a = 255 - alpha;
                        rgb[offset] = ((u16::from(rgb[offset]) * inv_a
                            + u16::from(color[0]) * alpha)
                            / 255) as u8;
                        rgb[offset + 1] = ((u16::from(rgb[offset + 1]) * inv_a
                            + u16::from(color[1]) * alpha)
                            / 255) as u8;
                        rgb[offset + 2] = ((u16::from(rgb[offset + 2]) * inv_a
                            + u16::from(color[2]) * alpha)
                            / 255) as u8;
                    }
                }
            } else {
                for &(x, x0_off, x1_off, inv_tx, tx) in &x_taps {
                    let o00 = row0 + x0_off;
                    let o10 = row0 + x1_off;
                    let o01 = row1 + x0_off;
                    let o11 = row1 + x1_off;
                    if (rgba[o00 + 3] | rgba[o10 + 3] | rgba[o01 + 3] | rgba[o11 + 3]) == 0 {
                        continue;
                    }
                    let mut color = sample_rgba_bilinear_precomputed(
                        rgba,
                        o00,
                        o10,
                        o01,
                        o11,
                        inv_tx * inv_ty,
                        tx * inv_ty,
                        inv_tx * ty,
                        tx * ty,
                    );
                    if let Some(tint) = tint {
                        color[0] = (u16::from(color[0]) * u16::from(tint[0]) / 255) as u8;
                        color[1] = (u16::from(color[1]) * u16::from(tint[1]) / 255) as u8;
                        color[2] = (u16::from(color[2]) * u16::from(tint[2]) / 255) as u8;
                        color[3] = (u16::from(color[3]) * u16::from(tint[3]) / 255) as u8;
                    }
                    let alpha = (f64::from(color[3]) * opacity).round() as u16;
                    if alpha == 0 {
                        continue;
                    }
                    blend_pixel_precomputed(
                        rgb,
                        width,
                        x,
                        y,
                        color,
                        alpha,
                        blend_mode,
                        alpha_target.as_deref_mut(),
                    );
                }
            }
        }
        return;
    }

    for y in bounds.1..bounds.3 {
        let py = f64::from(y) + 0.5 - matrix.ty;
        for x in bounds.0..bounds.2 {
            let px = f64::from(x) + 0.5 - matrix.tx;
            let local_x = (matrix.d * px - matrix.c * py) / determinant;
            let local_y = (-matrix.b * px + matrix.a * py) / determinant;
            let image_x = local_x - rect.x;
            let image_y = local_y - rect.y;
            if image_x < 0.0 || image_y < 0.0 || image_x >= rect.width || image_y >= rect.height {
                continue;
            }
            let source_x = src_x0 + image_x / rect.width * src_w;
            let source_y = src_y0 + image_y / rect.height * src_h;
            let mut color = sample_rgba_bilinear(bitmap, source_x, source_y, source);
            if color[3] == 0 {
                continue;
            }
            if let Some(mask) = active_mask {
                let mask_alpha = sample_rgba_bilinear(mask, source_x, source_y, source)[3];
                color[3] = (u16::from(color[3]) * u16::from(mask_alpha) / 255) as u8;
                if color[3] == 0 {
                    continue;
                }
            }
            if let Some(tint) = tint {
                color[0] = (u16::from(color[0]) * u16::from(tint[0]) / 255) as u8;
                color[1] = (u16::from(color[1]) * u16::from(tint[1]) / 255) as u8;
                color[2] = (u16::from(color[2]) * u16::from(tint[2]) / 255) as u8;
                color[3] = (u16::from(color[3]) * u16::from(tint[3]) / 255) as u8;
                if color[3] == 0 {
                    continue;
                }
            }
            let alpha = (f64::from(color[3]) * opacity).round() as u16;
            if alpha == 0 {
                continue;
            }
            blend_pixel_precomputed(
                rgb,
                width,
                x,
                y,
                color,
                alpha,
                matrix.blend_mode,
                alpha_target.as_deref_mut(),
            );
        }
    }
}

fn build_cached_scaled_sprite(
    bitmap: &UiBitmap,
    source: [u32; 4],
    bounds: (i32, i32, i32, i32),
    matrix: UiMatrix,
    rect: UiRect,
) -> CachedScaledSprite {
    let dst_w = (bounds.2 - bounds.0) as usize;
    let dst_h = (bounds.3 - bounds.1) as usize;
    let mut pixels = vec![[0_u8; 4]; dst_w * dst_h];
    let mut row_spans = Vec::with_capacity(dst_h);
    let src_x0 = f64::from(source[0]);
    let src_y0 = f64::from(source[1]);
    let src_w = f64::from(source[2]);
    let src_h = f64::from(source[3]);
    let left_f = f64::from(source[0] as i32);
    let top_f = f64::from(source[1] as i32);
    let right_i = (source[0] + source[2] - 1) as i32;
    let bottom_i = (source[1] + source[3] - 1) as i32;
    let right_f = f64::from(right_i);
    let bottom_f = f64::from(bottom_i);
    let bm_w = bitmap.width as usize;
    let rgba = bitmap.rgba.as_slice();

    let x0_origin = f64::from(bounds.0) + 0.5 - matrix.tx;
    let y0_origin = f64::from(bounds.1) + 0.5 - matrix.ty;
    let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
    let mut x_taps: Vec<(usize, usize, usize, f64, f64)> = Vec::with_capacity(dst_w);
    for lx in 0..dst_w {
        let local_x = (matrix.d * (x0_origin + lx as f64)) / determinant;
        let image_x = local_x - rect.x;
        if image_x < 0.0 || image_x >= rect.width {
            continue;
        }
        let source_x = src_x0 + image_x / rect.width * src_w;
        let sample_x = (source_x - 0.5).clamp(left_f, right_f);
        let x0 = sample_x.floor() as i32;
        let x1 = (x0 + 1).min(right_i);
        let tx = sample_x - f64::from(x0);
        x_taps.push((lx, x0 as usize * 4, x1 as usize * 4, 1.0 - tx, tx));
    }

    for ly in 0..dst_h {
        let local_y = (matrix.a * (y0_origin + ly as f64)) / determinant;
        let image_y = local_y - rect.y;
        if image_y < 0.0 || image_y >= rect.height {
            row_spans.push(None);
            continue;
        }
        let source_y = src_y0 + image_y / rect.height * src_h;
        let sample_y = (source_y - 0.5).clamp(top_f, bottom_f);
        let y0 = sample_y.floor() as i32;
        let y1 = (y0 + 1).min(bottom_i);
        let ty = sample_y - f64::from(y0);
        let inv_ty = 1.0 - ty;
        let row0 = y0 as usize * bm_w * 4;
        let row1 = y1 as usize * bm_w * 4;
        let dst_row = ly * dst_w;
        let mut first = None;
        let mut last = 0_usize;
        for &(lx, x0_off, x1_off, inv_tx, tx) in &x_taps {
            let o00 = row0 + x0_off;
            let o10 = row0 + x1_off;
            let o01 = row1 + x0_off;
            let o11 = row1 + x1_off;
            if (rgba[o00 + 3] | rgba[o10 + 3] | rgba[o01 + 3] | rgba[o11 + 3]) == 0 {
                continue;
            }
            let color = sample_rgba_bilinear_precomputed(
                rgba,
                o00,
                o10,
                o01,
                o11,
                inv_tx * inv_ty,
                tx * inv_ty,
                inv_tx * ty,
                tx * ty,
            );
            if color[3] == 0 {
                continue;
            }
            pixels[dst_row + lx] = color;
            if first.is_none() {
                first = Some(lx);
            }
            last = lx;
        }
        row_spans.push(first.map(|x0| (x0, last)));
    }
    let bytes = pixels.len() * 4;
    CachedScaledSprite {
        source_alive: Arc::downgrade(&bitmap.rgba),
        width: dst_w,
        pixels,
        row_spans,
        bytes,
    }
}

#[allow(clippy::too_many_arguments)]
fn blit_cached_sprite(
    rgb: &mut [u8],
    width: u32,
    left: i32,
    top: i32,
    sprite: &CachedScaledSprite,
    tint: Option<[u8; 4]>,
    opacity: f64,
    blend_mode: UiBlendMode,
    mut alpha_target: Option<&mut [u8]>,
) {
    let frame_w = width as usize;
    let left_u = left as usize;
    let top_u = top as usize;
    let src_w = sprite.width;
    if alpha_target.is_none() && tint.is_none() && blend_mode == UiBlendMode::Normal {
        if opacity == 1.0 {
            for (ly, span) in sprite.row_spans.iter().enumerate() {
                let Some((x0, x1)) = *span else {
                    continue;
                };
                let src_row = &sprite.pixels[ly * src_w + x0..=ly * src_w + x1];
                let dst_start = ((top_u + ly) * frame_w + left_u + x0) * 3;
                let dst_row = &mut rgb[dst_start..dst_start + src_row.len() * 3];
                for (i, &color) in src_row.iter().enumerate() {
                    let a = color[3];
                    if a == 0 {
                        continue;
                    }
                    let off = i * 3;
                    if a == 255 {
                        dst_row[off] = color[0];
                        dst_row[off + 1] = color[1];
                        dst_row[off + 2] = color[2];
                    } else {
                        let alpha = u16::from(a);
                        let inv_a = 255 - alpha;
                        dst_row[off] = ((u16::from(dst_row[off]) * inv_a
                            + u16::from(color[0]) * alpha)
                            / 255) as u8;
                        dst_row[off + 1] = ((u16::from(dst_row[off + 1]) * inv_a
                            + u16::from(color[1]) * alpha)
                            / 255) as u8;
                        dst_row[off + 2] = ((u16::from(dst_row[off + 2]) * inv_a
                            + u16::from(color[2]) * alpha)
                            / 255) as u8;
                    }
                }
            }
        } else {
            for (ly, span) in sprite.row_spans.iter().enumerate() {
                let Some((x0, x1)) = *span else {
                    continue;
                };
                let src_row = &sprite.pixels[ly * src_w + x0..=ly * src_w + x1];
                let dst_start = ((top_u + ly) * frame_w + left_u + x0) * 3;
                let dst_row = &mut rgb[dst_start..dst_start + src_row.len() * 3];
                for (i, &color) in src_row.iter().enumerate() {
                    if color[3] == 0 {
                        continue;
                    }
                    let alpha = (f64::from(color[3]) * opacity).round() as u16;
                    if alpha == 0 {
                        continue;
                    }
                    let off = i * 3;
                    if alpha == 255 {
                        dst_row[off] = color[0];
                        dst_row[off + 1] = color[1];
                        dst_row[off + 2] = color[2];
                    } else {
                        let inv_a = 255 - alpha;
                        dst_row[off] = ((u16::from(dst_row[off]) * inv_a
                            + u16::from(color[0]) * alpha)
                            / 255) as u8;
                        dst_row[off + 1] = ((u16::from(dst_row[off + 1]) * inv_a
                            + u16::from(color[1]) * alpha)
                            / 255) as u8;
                        dst_row[off + 2] = ((u16::from(dst_row[off + 2]) * inv_a
                            + u16::from(color[2]) * alpha)
                            / 255) as u8;
                    }
                }
            }
        }
        return;
    }

    for (ly, span) in sprite.row_spans.iter().enumerate() {
        let Some((x0, x1)) = *span else {
            continue;
        };
        let y = top + ly as i32;
        let src_row = &sprite.pixels[ly * src_w + x0..=ly * src_w + x1];
        for (i, &mut_color) in src_row.iter().enumerate() {
            if mut_color[3] == 0 {
                continue;
            }
            let mut color = mut_color;
            if let Some(tint) = tint {
                color[0] = (u16::from(color[0]) * u16::from(tint[0]) / 255) as u8;
                color[1] = (u16::from(color[1]) * u16::from(tint[1]) / 255) as u8;
                color[2] = (u16::from(color[2]) * u16::from(tint[2]) / 255) as u8;
                color[3] = (u16::from(color[3]) * u16::from(tint[3]) / 255) as u8;
                if color[3] == 0 {
                    continue;
                }
            }
            let alpha = (f64::from(color[3]) * opacity).round() as u16;
            if alpha == 0 {
                continue;
            }
            blend_pixel_precomputed(
                rgb,
                width,
                left + (x0 + i) as i32,
                y,
                color,
                alpha,
                blend_mode,
                alpha_target.as_deref_mut(),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn sample_rgba_bilinear_precomputed(
    rgba: &[u8],
    o00: usize,
    o10: usize,
    o01: usize,
    o11: usize,
    w00: f64,
    w10: f64,
    w01: f64,
    w11: f64,
) -> [u8; 4] {
    let sa00 = f64::from(rgba[o00 + 3]) / 255.0;
    let sa10 = f64::from(rgba[o10 + 3]) / 255.0;
    let sa01 = f64::from(rgba[o01 + 3]) / 255.0;
    let sa11 = f64::from(rgba[o11 + 3]) / 255.0;
    let alpha = sa00 * w00 + sa10 * w10 + sa01 * w01 + sa11 * w11;
    if alpha <= f64::EPSILON {
        return [0, 0, 0, 0];
    }
    let r = f64::from(rgba[o00]) * sa00 * w00
        + f64::from(rgba[o10]) * sa10 * w10
        + f64::from(rgba[o01]) * sa01 * w01
        + f64::from(rgba[o11]) * sa11 * w11;
    let g = f64::from(rgba[o00 + 1]) * sa00 * w00
        + f64::from(rgba[o10 + 1]) * sa10 * w10
        + f64::from(rgba[o01 + 1]) * sa01 * w01
        + f64::from(rgba[o11 + 1]) * sa11 * w11;
    let b = f64::from(rgba[o00 + 2]) * sa00 * w00
        + f64::from(rgba[o10 + 2]) * sa10 * w10
        + f64::from(rgba[o01 + 2]) * sa01 * w01
        + f64::from(rgba[o11 + 2]) * sa11 * w11;
    [
        (r / alpha).round().clamp(0.0, 255.0) as u8,
        (g / alpha).round().clamp(0.0, 255.0) as u8,
        (b / alpha).round().clamp(0.0, 255.0) as u8,
        (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

fn sample_rgba_bilinear(bitmap: &UiBitmap, x: f64, y: f64, source: [u32; 4]) -> [u8; 4] {
    let left = source[0] as i32;
    let top = source[1] as i32;
    let right = (source[0] + source[2] - 1) as i32;
    let bottom = (source[1] + source[3] - 1) as i32;
    let sample_x = (x - 0.5).clamp(f64::from(left), f64::from(right));
    let sample_y = (y - 0.5).clamp(f64::from(top), f64::from(bottom));
    let x0 = sample_x.floor() as i32;
    let y0 = sample_y.floor() as i32;
    let x1 = (x0 + 1).min(right);
    let y1 = (y0 + 1).min(bottom);
    let bm_w = bitmap.width as usize;
    let rgba = bitmap.rgba.as_slice();
    let row0 = y0 as usize * bm_w * 4;
    let row1 = y1 as usize * bm_w * 4;
    let o00 = row0 + x0 as usize * 4;
    let o10 = row0 + x1 as usize * 4;
    let o01 = row1 + x0 as usize * 4;
    let o11 = row1 + x1 as usize * 4;
    if (rgba[o00 + 3] | rgba[o10 + 3] | rgba[o01 + 3] | rgba[o11 + 3]) == 0 {
        return [0, 0, 0, 0];
    }
    let tx = sample_x - f64::from(x0);
    let ty = sample_y - f64::from(y0);
    let inv_tx = 1.0 - tx;
    let inv_ty = 1.0 - ty;
    sample_rgba_bilinear_precomputed(
        rgba,
        o00,
        o10,
        o01,
        o11,
        inv_tx * inv_ty,
        tx * inv_ty,
        inv_tx * ty,
        tx * ty,
    )
}

fn transformed_bounds(
    matrix: UiMatrix,
    rect: UiRect,
    output_width: u32,
    output_height: u32,
) -> Option<(i32, i32, i32, i32)> {
    let points = [
        (rect.x, rect.y),
        (rect.x + rect.width, rect.y),
        (rect.x + rect.width, rect.y + rect.height),
        (rect.x, rect.y + rect.height),
    ]
    .map(|(x, y)| {
        (
            matrix.a * x + matrix.c * y + matrix.tx,
            matrix.b * x + matrix.d * y + matrix.ty,
        )
    });
    let min_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .clamp(0.0, f64::from(output_width)) as i32;
    let max_x = points
        .iter()
        .map(|point| point.0)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .clamp(0.0, f64::from(output_width)) as i32;
    let min_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .clamp(0.0, f64::from(output_height)) as i32;
    let max_y = points
        .iter()
        .map(|point| point.1)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .clamp(0.0, f64::from(output_height)) as i32;
    (max_x > min_x && max_y > min_y).then_some((min_x, min_y, max_x, max_y))
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn blend_pixel_precomputed(
    rgb: &mut [u8],
    width: u32,
    x: i32,
    y: i32,
    color: [u8; 4],
    alpha: u16,
    blend_mode: UiBlendMode,
    alpha_target: Option<&mut [u8]>,
) {
    let pixel_index = y as usize * width as usize + x as usize;
    let offset = pixel_index * 3;
    if let Some(alpha_plane) = alpha_target {
        if alpha == 255 && blend_mode == UiBlendMode::Normal {
            rgb[offset] = color[0];
            rgb[offset + 1] = color[1];
            rgb[offset + 2] = color[2];
            alpha_plane[pixel_index] = 255;
            return;
        }
        let source_alpha = f64::from(alpha) / 255.0;
        let destination_alpha = f64::from(alpha_plane[pixel_index]) / 255.0;
        let inv_source_alpha = 1.0 - source_alpha;
        let output_alpha = source_alpha + destination_alpha * inv_source_alpha;
        let output_alpha_byte = (output_alpha * 255.0).round().clamp(0.0, 255.0) as u8;
        match blend_mode {
            UiBlendMode::Normal => {
                rgb[offset] = (f64::from(color[0]) * source_alpha
                    + f64::from(rgb[offset]) * inv_source_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                rgb[offset + 1] = (f64::from(color[1]) * source_alpha
                    + f64::from(rgb[offset + 1]) * inv_source_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
                rgb[offset + 2] = (f64::from(color[2]) * source_alpha
                    + f64::from(rgb[offset + 2]) * inv_source_alpha)
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
            UiBlendMode::Add => {
                rgb[offset] = (f64::from(color[0]) * source_alpha + f64::from(rgb[offset]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                rgb[offset + 1] = (f64::from(color[1]) * source_alpha + f64::from(rgb[offset + 1]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
                rgb[offset + 2] = (f64::from(color[2]) * source_alpha + f64::from(rgb[offset + 2]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            }
        }
        alpha_plane[pixel_index] = output_alpha_byte;
        return;
    }
    match blend_mode {
        UiBlendMode::Normal => {
            if alpha == 255 {
                rgb[offset] = color[0];
                rgb[offset + 1] = color[1];
                rgb[offset + 2] = color[2];
            } else {
                let inv_alpha = 255 - alpha;
                rgb[offset] = ((u16::from(rgb[offset]) * inv_alpha + u16::from(color[0]) * alpha)
                    / 255) as u8;
                rgb[offset + 1] = ((u16::from(rgb[offset + 1]) * inv_alpha
                    + u16::from(color[1]) * alpha)
                    / 255) as u8;
                rgb[offset + 2] = ((u16::from(rgb[offset + 2]) * inv_alpha
                    + u16::from(color[2]) * alpha)
                    / 255) as u8;
            }
        }
        UiBlendMode::Add => {
            rgb[offset] =
                (u16::from(rgb[offset]) + (u16::from(color[0]) * alpha + 127) / 255).min(255) as u8;
            rgb[offset + 1] = (u16::from(rgb[offset + 1])
                + (u16::from(color[1]) * alpha + 127) / 255)
                .min(255) as u8;
            rgb[offset + 2] = (u16::from(rgb[offset + 2])
                + (u16::from(color[2]) * alpha + 127) / 255)
                .min(255) as u8;
        }
    }
}

#[allow(dead_code, clippy::too_many_arguments)]
fn blend_pixel(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    x: i32,
    y: i32,
    color: [u8; 4],
    opacity: f64,
    blend_mode: UiBlendMode,
    alpha_target: Option<&mut [u8]>,
) {
    if x < 0 || y < 0 || x >= width as i32 || y >= height as i32 {
        return;
    }
    let alpha = (f64::from(color[3]) * opacity.clamp(0.0, 1.0)).round() as u16;
    if alpha == 0 {
        return;
    }
    blend_pixel_precomputed(rgb, width, x, y, color, alpha, blend_mode, alpha_target);
}

fn draw_value_panel(
    rgb: &mut [u8],
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    panel_w: i32,
    panel_h: i32,
    label: &str,
    value: f64,
    maximum: Option<f64>,
    theme: &UiTheme,
) {
    blend_rect(
        rgb,
        width,
        height,
        x,
        y,
        panel_w,
        panel_h,
        theme.panel,
        theme.panel_alpha,
    );
    draw_text(
        rgb,
        width,
        height,
        x + 7,
        y + 5,
        &label.to_uppercase(),
        theme.label,
    );
    draw_text(
        rgb,
        width,
        height,
        x + panel_w / 2,
        y + 5,
        &format_value(value),
        theme.text,
    );
    if let Some(maximum) = maximum {
        let fraction = (value / maximum).clamp(0.0, 1.0);
        let bar_w = panel_w - 14;
        blend_rect(
            rgb,
            width,
            height,
            x + 7,
            y + panel_h - 5,
            bar_w,
            2,
            theme.progress_track,
            255,
        );
        blend_rect(
            rgb,
            width,
            height,
            x + 7,
            y + panel_h - 5,
            (f64::from(bar_w) * fraction).round() as i32,
            2,
            theme.accent,
            255,
        );
    }
}

fn format_value(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1.0e15 {
        format!("{value:.0}")
    } else {
        format!("{value:.2}")
    }
}

fn blend_rect(
    rgb: &mut [u8],
    width: i32,
    height: i32,
    x: i32,
    y: i32,
    rect_w: i32,
    rect_h: i32,
    color: [u8; 3],
    alpha: u8,
) {
    for py in y.max(0)..(y + rect_h).min(height) {
        for px in x.max(0)..(x + rect_w).min(width) {
            let offset = (py as usize * width as usize + px as usize) * 3;
            for channel in 0..3 {
                rgb[offset + channel] = ((u16::from(rgb[offset + channel])
                    * u16::from(255 - alpha)
                    + u16::from(color[channel]) * u16::from(alpha))
                    / 255) as u8;
            }
        }
    }
}

fn draw_text(rgb: &mut [u8], width: i32, height: i32, x: i32, y: i32, text: &str, color: [u8; 3]) {
    let mut cursor = x;
    for ch in text.chars().take(32) {
        let rows = glyph(ch);
        for (row, bits) in rows.into_iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) != 0 {
                    blend_rect(
                        rgb,
                        width,
                        height,
                        cursor + col,
                        y + row as i32,
                        1,
                        1,
                        color,
                        255,
                    );
                }
            }
        }
        cursor += 6;
    }
}

fn glyph(ch: char) -> [u8; 7] {
    match ch {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [14, 17, 16, 16, 16, 17, 14],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [14, 4, 4, 4, 4, 4, 14],
        'J' => [7, 2, 2, 2, 18, 18, 12],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '.' => [0, 0, 0, 0, 0, 6, 6],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        '%' => [17, 2, 4, 8, 17, 0, 0],
        ' ' => [0; 7],
        _ => [31, 17, 5, 4, 4, 0, 4],
    }
}

impl RendererUiConfig {
    pub fn set_browser_data(
        &mut self,
        assets: BTreeMap<String, Arc<UiBitmap>>,
        mut events: Vec<UiGameplayEvent>,
    ) -> Result<()> {
        if events.len() > 200_000
            || events.iter().any(|event| {
                !event.time.is_finite()
                    || event.time < 0.0
                    || event.event.trim().is_empty()
                    || event.payload.values().any(|v| !v.is_finite())
            })
        {
            bail!("invalid browser gameplay event track");
        }
        events.sort_by(|a, b| a.time.total_cmp(&b.time));
        self.loaded_assets = assets;
        self.loaded_events = events;
        self.external_data_loaded = true;
        self.validate()
    }
}

/// Portable GPU draw-plan description for Runtime UI compositing.
/// Built from the exact same layout, animation, condition, scoring, and text
/// evaluation logic as the CPU `render_gameplay_ui` oracle so desktop `wgpu`
/// and browser `WebGPU` share identical semantics.
#[derive(Debug, Clone, Serialize)]
pub struct UiGpuPlan {
    pub width: u32,
    pub height: u32,
    /// Immutable RGBA8 textures referenced by `UiGpuQuad::texture_index` and
    /// `UiGpuQuad::mask_index`. Skipped during JSON serialization; hosts fetch
    /// bytes once per unique `cache_key` and cache them on the GPU.
    #[serde(skip)]
    pub textures: Vec<UiGpuTexture>,
    pub commands: Vec<UiGpuCommand>,
    pub max_layer_depth: usize,
}

#[derive(Debug, Clone)]
pub struct UiGpuTexture {
    pub cache_key: u64,
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UiGpuBlend {
    /// Straight-alpha source over: `rgb = src.rgb * src.a + dst.rgb * (1 - src.a)`.
    Normal,
    /// Straight-alpha additive: `rgb = src.rgb * src.a + dst.rgb`.
    Add,
    /// Premultiplied source over: `rgb = src.rgb + dst.rgb * (1 - src.a)`.
    PremulNormal,
    /// Premultiplied additive: `rgb = src.rgb + dst.rgb`.
    PremulAdd,
}

#[derive(Debug, Clone, Serialize)]
pub struct UiGpuQuad {
    /// Clamped output bounding box `[min_x, min_y, max_x, max_y]` in target pixel coords.
    pub bounds: [i32; 4],
    /// Affine transform `[a, b, c, d, tx, ty]` from local coords to target pixel coords.
    pub matrix: [f32; 6],
    /// Local rectangle `[x, y, width, height]`.
    pub rect: [f32; 4],
    /// Source rectangle `[x, y, width, height]` in bitmap pixels.
    pub source: [u32; 4],
    /// Straight RGBA color (for solid shapes) or tint multiplier (for textured quads) in `0..=1`.
    pub color: [f32; 4],
    /// Element opacity in `0..=1`.
    pub opacity: f32,
    /// Rounded-rectangle corner radius in local coords (`0` for sharp rects).
    pub radius: f32,
    /// Border thickness in local coords (`0` for filled shapes).
    pub border: f32,
    /// Index into `UiGpuPlan::textures`, or `u32::MAX` for solid shapes.
    pub texture_index: u32,
    /// Optional mask texture index (same dimensions as source), or `u32::MAX`.
    pub mask_index: u32,
    pub blend: UiGpuBlend,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiGpuEffect {
    Glow { sigma: f32, radius: u32, amount: f32 },
    Backlight { sigma: f32, radius: u32, amount: f32 },
    LightGain { factor: f32 },
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UiGpuCommand {
    Quad(UiGpuQuad),
    BeginLayer {
        bounds: [i32; 4],
        width: u32,
        height: u32,
    },
    EndLayer {
        bounds: [i32; 4],
        width: u32,
        height: u32,
        effects: Vec<UiGpuEffect>,
        opacity: f32,
        blend: UiBlendMode,
    },
}

impl UiGpuPlan {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            textures: Vec::new(),
            commands: Vec::new(),
            max_layer_depth: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.commands.is_empty()
    }

    fn intern_texture(&mut self, bitmap: &UiBitmap) -> u32 {
        let key = ui_bitmap_cache_key(bitmap);
        if let Some(pos) = self.textures.iter().position(|t| {
            t.cache_key == key
                && t.width == bitmap.width
                && t.height == bitmap.height
                && Arc::ptr_eq(&t.rgba, &bitmap.rgba)
        }) {
            return pos as u32;
        }
        let idx = self.textures.len() as u32;
        self.textures.push(UiGpuTexture {
            cache_key: key,
            width: bitmap.width,
            height: bitmap.height,
            rgba: bitmap.rgba.clone(),
        });
        idx
    }

    fn push_solid_quad(
        &mut self,
        target_w: u32,
        target_h: u32,
        matrix: UiMatrix,
        rect: UiRect,
        color: [u8; 4],
        radius: f64,
        border: f64,
    ) {
        if rect.width <= 0.0 || rect.height <= 0.0 || matrix.opacity <= 0.0 || color[3] == 0 {
            return;
        }
        let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
        if determinant.abs() < f64::EPSILON {
            return;
        }
        let Some((min_x, min_y, max_x, max_y)) = transformed_bounds(matrix, rect, target_w, target_h)
        else {
            return;
        };
        let opacity = matrix.opacity.clamp(0.0, 1.0);
        if (f64::from(color[3]) * opacity).round() as u16 == 0 {
            return;
        }
        let clamped_radius = radius.max(0.0).min(rect.width.min(rect.height) * 0.5);
        self.commands.push(UiGpuCommand::Quad(UiGpuQuad {
            bounds: [min_x, min_y, max_x, max_y],
            matrix: [
                matrix.a as f32,
                matrix.b as f32,
                matrix.c as f32,
                matrix.d as f32,
                matrix.tx as f32,
                matrix.ty as f32,
            ],
            rect: [
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            ],
            source: [0, 0, 0, 0],
            color: color.map(|c| f32::from(c) / 255.0),
            opacity: opacity as f32,
            radius: clamped_radius as f32,
            border: border.max(0.0) as f32,
            texture_index: u32::MAX,
            mask_index: u32::MAX,
            blend: match matrix.blend_mode {
                UiBlendMode::Normal => UiGpuBlend::Normal,
                UiBlendMode::Add => UiGpuBlend::Add,
            },
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn push_image_quad(
        &mut self,
        target_w: u32,
        target_h: u32,
        matrix: UiMatrix,
        rect: UiRect,
        bitmap: &UiBitmap,
        source: [u32; 4],
        tint: Option<[u8; 4]>,
        mask: Option<&UiBitmap>,
    ) {
        if rect.width <= 0.0
            || rect.height <= 0.0
            || source[2] == 0
            || source[3] == 0
            || matrix.opacity <= 0.0
            || tint.is_some_and(|t| t[3] == 0)
        {
            return;
        }
        if source[0]
            .checked_add(source[2])
            .is_none_or(|right| right > bitmap.width)
            || source[1]
                .checked_add(source[3])
                .is_none_or(|bottom| bottom > bitmap.height)
        {
            return;
        }
        let determinant = matrix.a * matrix.d - matrix.b * matrix.c;
        if determinant.abs() < f64::EPSILON {
            return;
        }
        let Some((min_x, min_y, max_x, max_y)) = transformed_bounds(matrix, rect, target_w, target_h)
        else {
            return;
        };
        let texture_index = self.intern_texture(bitmap);
        let mask_index = mask
            .filter(|m| m.width == bitmap.width && m.height == bitmap.height)
            .map_or(u32::MAX, |m| self.intern_texture(m));
        let color = tint
            .map(|t| t.map(|c| f32::from(c) / 255.0))
            .unwrap_or([1.0; 4]);
        self.commands.push(UiGpuCommand::Quad(UiGpuQuad {
            bounds: [min_x, min_y, max_x, max_y],
            matrix: [
                matrix.a as f32,
                matrix.b as f32,
                matrix.c as f32,
                matrix.d as f32,
                matrix.tx as f32,
                matrix.ty as f32,
            ],
            rect: [
                rect.x as f32,
                rect.y as f32,
                rect.width as f32,
                rect.height as f32,
            ],
            source,
            color,
            opacity: matrix.opacity.clamp(0.0, 1.0) as f32,
            radius: 0.0,
            border: 0.0,
            texture_index,
            mask_index,
            blend: match matrix.blend_mode {
                UiBlendMode::Normal => UiGpuBlend::Normal,
                UiBlendMode::Add => UiGpuBlend::Add,
            },
        }));
    }

    #[allow(clippy::too_many_arguments)]
    fn push_builtin_glyph_quads(
        &mut self,
        target_w: u32,
        target_h: u32,
        matrix: UiMatrix,
        x: f64,
        y: f64,
        scale: f64,
        ch: char,
        color: [u8; 4],
    ) {
        // Merge horizontally contiguous lit pixels per row to cut quad count
        // dramatically while keeping exact pixel coverage.
        for (row, bits) in builtin_glyph(ch).into_iter().enumerate() {
            let mut col = 0;
            while col < 5 {
                if bits & (1 << (4 - col)) == 0 {
                    col += 1;
                    continue;
                }
                let start = col;
                while col < 5 && (bits & (1 << (4 - col)) != 0) {
                    col += 1;
                }
                self.push_solid_quad(
                    target_w,
                    target_h,
                    matrix,
                    UiRect {
                        x: x + start as f64 * scale,
                        y: y + row as f64 * scale,
                        width: (col - start) as f64 * scale,
                        height: scale,
                    },
                    color,
                    0.0,
                    0.0,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_text_quads(
        &mut self,
        target_w: u32,
        target_h: u32,
        matrix: UiMatrix,
        rect: UiRect,
        text: &str,
        color: [u8; 4],
        font_size: f64,
        align: UiTextAlign,
        font_name: Option<&str>,
        fonts: &BTreeMap<String, UiBitmapFont>,
        loaded_assets: &BTreeMap<String, Arc<UiBitmap>>,
        preserve_builtin_case: bool,
    ) {
        for glyph in layout_ui_text(
            rect.width,
            rect.height,
            text,
            font_size,
            align,
            font_name,
            fonts,
            loaded_assets,
        ) {
            if let Some((bitmap, source)) = glyph.bitmap {
                self.push_image_quad(
                    target_w,
                    target_h,
                    matrix,
                    UiRect {
                        x: glyph.x,
                        y: glyph.y,
                        width: glyph.width,
                        height: glyph.height,
                    },
                    bitmap,
                    source,
                    Some(color),
                    None,
                );
            } else {
                self.push_builtin_glyph_quads(
                    target_w,
                    target_h,
                    matrix,
                    glyph.x,
                    glyph.y,
                    glyph.scale,
                    builtin_case(glyph.ch, preserve_builtin_case),
                    color,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn append_watermark_text(
        &mut self,
        text: &str,
        color: [u8; 4],
        font_size: f64,
        font_name: Option<&str>,
        fonts: &BTreeMap<String, UiBitmapFont>,
        assets: &BTreeMap<String, Arc<UiBitmap>>,
        measured_size: [f64; 2],
        center: [f64; 2],
        scale: f64,
        rotation_degrees: f64,
        opacity: f64,
    ) {
        let [text_width, text_height] = measured_size;
        if text_width <= 0.0 || text_height <= 0.0 {
            return;
        }
        let angle = rotation_degrees.to_radians();
        let cosine = angle.cos() * scale;
        let sine = angle.sin() * scale;
        let local_center = [text_width * 0.5, text_height * 0.5];
        let matrix = UiMatrix {
            a: cosine,
            b: sine,
            c: -sine,
            d: cosine,
            tx: center[0] - cosine * local_center[0] + sine * local_center[1],
            ty: center[1] - sine * local_center[0] - cosine * local_center[1],
            opacity: opacity.clamp(0.0, 1.0),
            blend_mode: UiBlendMode::Normal,
        };
        let target_w = self.width;
        let target_h = self.height;
        self.push_text_quads(
            target_w,
            target_h,
            matrix,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: text_width,
                height: text_height,
            },
            text,
            color,
            font_size,
            UiTextAlign::Left,
            font_name,
            fonts,
            assets,
            true,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn append_watermark_image(
        &mut self,
        bitmap: &UiBitmap,
        source: [u32; 4],
        tint: [u8; 4],
        center: [f64; 2],
        size: [f64; 2],
        rotation_degrees: f64,
        opacity: f64,
    ) {
        let angle = rotation_degrees.to_radians();
        let cosine = angle.cos();
        let sine = angle.sin();
        let local_center = [size[0] * 0.5, size[1] * 0.5];
        let matrix = UiMatrix {
            a: cosine,
            b: sine,
            c: -sine,
            d: cosine,
            tx: center[0] - cosine * local_center[0] + sine * local_center[1],
            ty: center[1] - sine * local_center[0] - cosine * local_center[1],
            opacity: opacity.clamp(0.0, 1.0),
            blend_mode: UiBlendMode::Normal,
        };
        let target_w = self.width;
        let target_h = self.height;
        self.push_image_quad(
            target_w,
            target_h,
            matrix,
            UiRect {
                x: 0.0,
                y: 0.0,
                width: size[0],
                height: size[1],
            },
            bitmap,
            source,
            Some(tint),
            None,
        );
    }
}

fn ui_bitmap_cache_key(bitmap: &UiBitmap) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (Arc::as_ptr(&bitmap.rgba) as usize).hash(&mut hasher);
    bitmap.width.hash(&mut hasher);
    bitmap.height.hash(&mut hasher);
    bitmap.rgba.len().hash(&mut hasher);
    hasher.finish()
}

/// Build a GPU draw plan for `render_gameplay_ui_validated`.
/// Returns `Ok(None)` when the mode requires CPU fallback (e.g. `Legacy`).
pub(crate) fn build_gameplay_ui_gpu_plan(
    width: u32,
    height: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<Option<UiGpuPlan>> {
    let mut plan = UiGpuPlan::new(width, height);
    if append_gameplay_ui_gpu_plan(&mut plan, config, state)? {
        Ok(Some(plan))
    } else {
        Ok(None)
    }
}

/// Append gameplay UI commands into an existing `UiGpuPlan`.
/// Returns `Ok(false)` when the active UI mode requires CPU fallback.
pub(crate) fn append_gameplay_ui_gpu_plan(
    plan: &mut UiGpuPlan,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<bool> {
    match config.mode {
        GameplayUiMode::Off => Ok(true),
        GameplayUiMode::Legacy => Ok(false),
        GameplayUiMode::Custom => {
            if !config.enabled {
                return Ok(true);
            }
            if config.elements.is_empty() && !config.intentionally_empty {
                let mut fallback = config.clone();
                fallback.design_size = [plan.width.max(1), plan.height.max(1)];
                fallback.fit = UiFitMode::Stretch;
                fallback.elements =
                    default_gameplay_ui_elements(plan.width, plan.height, None, None, None);
                fallback.intentionally_empty = false;
                let resolved = fallback.resolve_presentation_state(state)?;
                append_custom_ui_gpu_plan(plan, &fallback, &resolved)?;
                return Ok(true);
            }
            let resolved = config.resolve_presentation_state(state)?;
            append_custom_ui_gpu_plan(plan, config, &resolved)?;
            Ok(true)
        }
    }
}

fn append_custom_ui_gpu_plan(
    plan: &mut UiGpuPlan,
    config: &RendererUiConfig,
    state: &UiFrameState,
) -> Result<()> {
    if !config.enabled || config.elements.is_empty() {
        return Ok(());
    }
    let width = plan.width;
    let height = plan.height;
    let design_w = f64::from(config.design_size[0]);
    let design_h = f64::from(config.design_size[1]);
    let output_w = f64::from(width);
    let output_h = f64::from(height);
    let root = ui_root_matrix(output_w, output_h, config.design_size, config.fit);
    let screen = UiRect {
        x: 0.0,
        y: 0.0,
        width: design_w,
        height: design_h,
    };
    let mut ordered: Vec<&UiElement> = config.elements.iter().collect();
    ordered.sort_by_key(|element| element.z_index);
    let mut isolation_groups: std::collections::HashMap<&str, (i32, usize, Vec<&UiElement>)> =
        std::collections::HashMap::new();
    for (ordered_idx, element) in ordered.iter().enumerate() {
        if let Some(group_name) = element.isolation_group.as_deref() {
            let entry = isolation_groups
                .entry(group_name)
                .or_insert_with(|| (element.z_index, ordered_idx, Vec::new()));
            if element.z_index > entry.0 {
                entry.0 = element.z_index;
                entry.1 = ordered_idx;
            }
            entry.2.push(*element);
        }
    }
    for (ordered_idx, element) in ordered.into_iter().enumerate() {
        if let Some(group_name) = element.isolation_group.as_deref() {
            if let Some((_, trigger_idx, group)) = isolation_groups.get(group_name) {
                if ordered_idx == *trigger_idx {
                    append_isolated_ui_group_gpu(plan, config, state, group, screen, root)?;
                }
            }
            continue;
        }
        let element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, output_w, output_h, root)
        });
        append_element_gpu(plan, width, height, config, state, element, screen, element_root, None, false, 0, 0);
    }
    Ok(())
}

fn append_isolated_ui_group_gpu(
    plan: &mut UiGpuPlan,
    config: &RendererUiConfig,
    state: &UiFrameState,
    elements: &[&UiElement],
    screen: UiRect,
    root: UiMatrix,
) -> Result<()> {
    let width = plan.width;
    let height = plan.height;
    let mut bounds = None;
    for element in elements {
        let element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, f64::from(width), f64::from(height), root)
        });
        collect_element_output_bounds(
            element,
            screen,
            element_root,
            config,
            state,
            width,
            height,
            &mut bounds,
            0,
        );
    }
    let Some((left, top, right, bottom)) = bounds else {
        return Ok(());
    };
    let isolated_width = (right - left) as u32;
    let isolated_height = (bottom - top) as u32;
    if isolated_width == 0 || isolated_height == 0 {
        return Ok(());
    }
    plan.max_layer_depth = plan.max_layer_depth.max(1);
    plan.commands.push(UiGpuCommand::BeginLayer {
        bounds: [left, top, right, bottom],
        width: isolated_width,
        height: isolated_height,
    });
    for element in elements {
        let mut element_root = element.responsive_group.as_deref().map_or(root, |group| {
            responsive_group_matrix(config, group, f64::from(width), f64::from(height), root)
        });
        element_root.tx -= f64::from(left);
        element_root.ty -= f64::from(top);
        append_element_gpu(
            plan,
            isolated_width,
            isolated_height,
            config,
            state,
            element,
            screen,
            element_root,
            None,
            false,
            0,
            1,
        );
    }
    plan.commands.push(UiGpuCommand::EndLayer {
        bounds: [left, top, right, bottom],
        width: isolated_width,
        height: isolated_height,
        effects: Vec::new(),
        opacity: 1.0,
        blend: UiBlendMode::Normal,
    });
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn append_element_gpu(
    plan: &mut UiGpuPlan,
    target_w: u32,
    target_h: u32,
    config: &RendererUiConfig,
    state: &UiFrameState,
    element: &UiElement,
    parent: UiRect,
    parent_matrix: UiMatrix,
    flow_pos: Option<(f64, f64)>,
    override_opacity_one: bool,
    depth: usize,
    layer_depth: usize,
) {
    if depth > 32
        || !element.enabled
        || element
            .visible_when
            .as_ref()
            .is_some_and(|condition| !evaluate_condition(condition, config, state))
    {
        return;
    }
    if !override_opacity_one && !element.raster_effects.is_empty() {
        let mut bounds = None;
        collect_element_output_bounds_inner(
            element,
            parent,
            parent_matrix,
            config,
            state,
            target_w,
            target_h,
            &mut bounds,
            flow_pos,
            depth,
            false,
        );
        let Some((mut left, mut top, mut right, mut bottom)) = bounds else {
            return;
        };
        let mut style_opacity = 1.0;
        for style in &element.style_rules {
            if evaluate_condition(&style.when, config, state) {
                if let Some(value) = style.opacity {
                    style_opacity = value;
                }
            }
        }
        let (_, effect_world) = element_geometry_with_flow(
            element,
            parent,
            parent_matrix,
            config,
            state,
            style_opacity,
            flow_pos,
        );
        let layer_blend_mode = effect_world.blend_mode;
        let draw_opacity = effect_world.opacity.clamp(0.0, 1.0);
        if draw_opacity <= 0.0 {
            return;
        }
        let glyph_scale = match &element.kind {
            UiElementKind::Counter {
                font_size,
                font: Some(font),
                ..
            }
            | UiElementKind::Text {
                font_size,
                font: Some(font),
                ..
            } => config
                .fonts
                .get(font)
                .map_or(1.0, |font| font_size / f64::from(font.glyph_height)),
            _ => 1.0,
        };
        let source_pixel_scale = glyph_scale
            * (effect_world.a * effect_world.d - effect_world.b * effect_world.c)
                .abs()
                .sqrt();
        let mut effects = Vec::new();
        let mut max_pad = 0_i32;
        for effect in &element.raster_effects {
            match effect {
                UiRasterEffect::Glow { strength, blur } => {
                    let s = evaluate_expression(strength, config, state)
                        .unwrap_or(0.0)
                        .clamp(0.0, 100.0);
                    if s > 0.0 {
                        let sigma =
                            (blur * UI_GLOW_SIGMA_PER_BLUR * source_pixel_scale).clamp(0.25, 64.0);
                        let radius = (sigma * 4.0).ceil().clamp(1.0, 256.0) as u32;
                        max_pad = max_pad.saturating_add(radius as i32);
                        effects.push(UiGpuEffect::Glow {
                            sigma: sigma as f32,
                            radius,
                            amount: (s * UI_GLOW_GAIN) as f32,
                        });
                    }
                }
                UiRasterEffect::Light {
                    strength,
                    backlight,
                } => {
                    let s = evaluate_expression(strength, config, state)
                        .unwrap_or(0.0)
                        .clamp(0.0, 100.0);
                    if s > 0.0 {
                        if *backlight {
                            let sigma = (UI_BACKLIGHT_SIGMA * source_pixel_scale).clamp(0.25, 64.0);
                            let radius = (sigma * 4.0).ceil().clamp(1.0, 256.0) as u32;
                            max_pad = max_pad.saturating_add(radius as i32);
                            effects.push(UiGpuEffect::Backlight {
                                sigma: sigma as f32,
                                radius,
                                amount: (s * UI_BACKLIGHT_GAIN) as f32,
                            });
                        } else {
                            effects.push(UiGpuEffect::LightGain {
                                factor: (1.0 + s / 100.0) as f32,
                            });
                        }
                    }
                }
            }
        }
        left = (left - max_pad).max(0);
        top = (top - max_pad).max(0);
        right = (right + max_pad).min(target_w as i32);
        bottom = (bottom + max_pad).min(target_h as i32);
        if right <= left || bottom <= top {
            return;
        }
        let isolated_width = (right - left) as u32;
        let isolated_height = (bottom - top) as u32;
        let mut isolated_matrix = parent_matrix;
        isolated_matrix.tx -= f64::from(left);
        isolated_matrix.ty -= f64::from(top);
        isolated_matrix.opacity = 1.0;
        let next_layer_depth = layer_depth + 1;
        plan.max_layer_depth = plan.max_layer_depth.max(next_layer_depth);
        plan.commands.push(UiGpuCommand::BeginLayer {
            bounds: [left, top, right, bottom],
            width: isolated_width,
            height: isolated_height,
        });
        append_element_gpu(
            plan,
            isolated_width,
            isolated_height,
            config,
            state,
            element,
            parent,
            isolated_matrix,
            flow_pos,
            true,
            depth,
            next_layer_depth,
        );
        plan.commands.push(UiGpuCommand::EndLayer {
            bounds: [left, top, right, bottom],
            width: isolated_width,
            height: isolated_height,
            effects,
            opacity: draw_opacity as f32,
            blend: layer_blend_mode,
        });
        return;
    }

    let (mut style_color, mut style_border, mut style_tint, mut style_asset, mut style_opacity) =
        (None, None, None, None, 1.0_f64);
    for style in &element.style_rules {
        if evaluate_condition(&style.when, config, state) {
            style_color = style.color.or(style_color);
            style_border = style.border.or(style_border);
            style_tint = style.tint.or(style_tint);
            style_asset = style.asset.as_deref().or(style_asset);
            if !override_opacity_one {
                if let Some(value) = style.opacity {
                    style_opacity = value;
                }
            }
        }
    }
    let (rect, mut world) = element_geometry_with_flow(
        element,
        parent,
        parent_matrix,
        config,
        state,
        style_opacity,
        flow_pos,
    );
    if override_opacity_one {
        world.opacity = 1.0;
    }
    match &element.kind {
        UiElementKind::Group | UiElementKind::Container => {}
        UiElementKind::Overlay { color } => {
            plan.push_solid_quad(
                target_w,
                target_h,
                world,
                rect,
                style_color.unwrap_or(*color),
                0.0,
                0.0,
            );
        }
        UiElementKind::Rectangle {
            color,
            border,
            radius,
        } => {
            plan.push_solid_quad(
                target_w,
                target_h,
                world,
                rect,
                style_color.unwrap_or(*color),
                *radius,
                0.0,
            );
            if let Some(border) = style_border.or(*border) {
                let border_w = 2.0_f64.min(rect.width.min(rect.height) * 0.5);
                plan.push_solid_quad(
                    target_w,
                    target_h,
                    world,
                    rect,
                    border,
                    (*radius).max(0.0),
                    border_w,
                );
            }
        }
        UiElementKind::Text {
            text,
            value,
            color,
            font_size,
            font,
            align,
        } => {
            let text = format_template(text, value.as_ref(), config, state);
            plan.push_text_quads(
                target_w,
                target_h,
                world,
                rect,
                &text,
                style_color.unwrap_or(*color),
                *font_size,
                *align,
                font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                false,
            );
        }
        UiElementKind::Counter {
            value,
            prefix,
            suffix,
            digits,
            max_digits,
            color,
            font_size,
            font,
            align,
        } => {
            let text =
                counter_display_text(value, prefix, suffix, *digits, *max_digits, config, state);
            plan.push_text_quads(
                target_w,
                target_h,
                world,
                rect,
                &text,
                style_color.unwrap_or(*color),
                *font_size,
                *align,
                font.as_deref(),
                &config.fonts,
                &config.loaded_assets,
                false,
            );
        }
        UiElementKind::Gauge {
            value,
            maximum,
            orientation,
            fill,
            track,
            fill_asset,
            fill_source,
            mask_asset,
        }
        | UiElementKind::ProgressBar {
            value,
            maximum,
            orientation,
            fill,
            track,
            fill_asset,
            fill_source,
            mask_asset,
        } => {
            plan.push_solid_quad(target_w, target_h, world, rect, *track, 0.0, 0.0);
            if let (Some(v), Some(m)) = (
                evaluate_expression(value, config, state),
                evaluate_expression(maximum, config, state),
            ) {
                if m > 0.0 {
                    let fraction = (v / m).clamp(0.0, 1.0);
                    let mut filled = rect;
                    let fill_asset = style_asset.or(fill_asset.as_deref());
                    let source =
                        fill_asset.and_then(|asset| config.loaded_assets.get(asset)).map(|bitmap| {
                            let base = fill_source
                                .and_then(|s| normalized_source_rect(s, bitmap))
                                .unwrap_or([0, 0, bitmap.width, bitmap.height]);
                            let mut region = base;
                            match orientation {
                                UiGaugeOrientation::LeftToRight => {
                                    filled.width *= fraction;
                                    region[2] =
                                        (f64::from(base[2]) * fraction).round().max(1.0) as u32;
                                }
                                UiGaugeOrientation::RightToLeft => {
                                    filled.x += rect.width * (1.0 - fraction);
                                    filled.width *= fraction;
                                    region[0] +=
                                        (f64::from(base[2]) * (1.0 - fraction)).round() as u32;
                                    region[2] =
                                        (f64::from(base[2]) * fraction).round().max(1.0) as u32;
                                }
                                UiGaugeOrientation::BottomToTop => {
                                    filled.y += rect.height * (1.0 - fraction);
                                    filled.height *= fraction;
                                    region[1] +=
                                        (f64::from(base[3]) * (1.0 - fraction)).round() as u32;
                                    region[3] =
                                        (f64::from(base[3]) * fraction).round().max(1.0) as u32;
                                }
                                UiGaugeOrientation::TopToBottom => {
                                    filled.height *= fraction;
                                    region[3] =
                                        (f64::from(base[3]) * fraction).round().max(1.0) as u32;
                                }
                            }
                            (bitmap, region)
                        });
                    if let Some((bitmap, region)) = source {
                        let mask = mask_asset
                            .as_ref()
                            .and_then(|asset| config.loaded_assets.get(asset))
                            .map(|b| b.as_ref());
                        plan.push_image_quad(
                            target_w,
                            target_h,
                            world,
                            filled,
                            bitmap,
                            region,
                            None,
                            mask,
                        );
                    } else {
                        match orientation {
                            UiGaugeOrientation::LeftToRight => filled.width *= fraction,
                            UiGaugeOrientation::RightToLeft => {
                                filled.x += rect.width * (1.0 - fraction);
                                filled.width *= fraction;
                            }
                            UiGaugeOrientation::BottomToTop => {
                                filled.y += rect.height * (1.0 - fraction);
                                filled.height *= fraction;
                            }
                            UiGaugeOrientation::TopToBottom => filled.height *= fraction,
                        }
                        plan.push_solid_quad(
                            target_w,
                            target_h,
                            world,
                            filled,
                            style_color.unwrap_or(*fill),
                            0.0,
                            0.0,
                        );
                    }
                }
            }
        }
        UiElementKind::Image { asset, tint } | UiElementKind::Icon { asset, tint } => {
            let asset = style_asset.unwrap_or(asset.as_str());
            if let Some(bitmap) = config.loaded_assets.get(asset) {
                plan.push_image_quad(
                    target_w,
                    target_h,
                    world,
                    rect,
                    bitmap,
                    [0, 0, bitmap.width, bitmap.height],
                    style_tint.or(*tint),
                    None,
                );
            }
        }
        UiElementKind::Sprite {
            asset,
            source,
            tint,
        } => {
            let asset = style_asset.unwrap_or(asset.as_str());
            if let Some(bitmap) = config.loaded_assets.get(asset) {
                plan.push_image_quad(
                    target_w,
                    target_h,
                    world,
                    rect,
                    bitmap,
                    *source,
                    style_tint.or(*tint),
                    None,
                );
            }
        }
    }
    if element.children.is_empty() {
        return;
    }
    let pad = element.layout.padding;
    let child_parent = UiRect {
        x: pad[0] * rect.width,
        y: pad[1] * rect.height,
        width: (1.0 - pad[0] - pad[2]).max(0.0) * rect.width,
        height: (1.0 - pad[1] - pad[3]).max(0.0) * rect.height,
    };
    let mut children: Vec<_> = element.children.iter().collect();
    children.sort_by_key(|child| child.z_index);
    let mut flow_cursor = 0.0;
    for child in children {
        let child_flow = element
            .layout
            .flow
            .as_ref()
            .map(|flow| match flow.direction {
                UiFlowDirection::Row => {
                    let x = flow_cursor;
                    flow_cursor += child.layout.width + flow.gap;
                    (x, child.layout.y)
                }
                UiFlowDirection::Column => {
                    let y = flow_cursor;
                    flow_cursor += child.layout.height + flow.gap;
                    (child.layout.x, y)
                }
            });
        append_element_gpu(
            plan,
            target_w,
            target_h,
            config,
            state,
            child,
            child_parent,
            world,
            child_flow,
            false,
            depth + 1,
            layer_depth,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn isolation_group_order_matches_z_index_ties_and_non_grouped_elements() {
        let solid =
            |id: &str, z_index: i32, isolation_group: Option<&str>, color: [u8; 4]| UiElement {
                id: id.into(),
                z_index,
                isolation_group: isolation_group.map(str::to_owned),
                kind: UiElementKind::Rectangle {
                    color,
                    border: None,
                    radius: 0.0,
                },
                ..UiElement::default()
            };
        let mut config = RendererUiConfig {
            mode: GameplayUiMode::Custom,
            enabled: true,
            design_size: [4, 4],
            fit: UiFitMode::Stretch,
            elements: vec![
                solid("g-low", 1, Some("g"), [255, 0, 0, 255]),
                solid("mid", 2, None, [0, 255, 0, 255]),
                solid("g-tie-a", 5, Some("g"), [0, 0, 255, 255]),
                solid("tie-mid", 5, None, [20, 40, 60, 255]),
                solid("g-tie-b", 5, Some("g"), [255, 255, 0, 255]),
            ],
            ..RendererUiConfig::default()
        };
        config.validate().unwrap();
        let state = UiFrameState::default();
        let mut actual = vec![0u8; 4 * 4 * 3];
        render_gameplay_ui(&mut actual, 4, 4, &config, &state).unwrap();
        assert_eq!(&actual[..3], &[20, 40, 60]);

        config.elements.push(UiElement {
            id: "g2-a".into(),
            z_index: 3,
            isolation_group: Some("g2".into()),
            blend_mode: UiBlendMode::Add,
            kind: UiElementKind::Rectangle {
                color: [100, 0, 0, 255],
                border: None,
                radius: 0.0,
            },
            ..UiElement::default()
        });
        config.elements.push(UiElement {
            id: "g2-b".into(),
            z_index: 7,
            isolation_group: Some("g2".into()),
            blend_mode: UiBlendMode::Add,
            kind: UiElementKind::Rectangle {
                color: [0, 120, 0, 255],
                border: None,
                radius: 0.0,
            },
            ..UiElement::default()
        });
        config
            .elements
            .push(solid("under-g2", 6, None, [10, 10, 10, 255]));
        config.validate().unwrap();
        let mut with_g2 = vec![0u8; 4 * 4 * 3];
        render_gameplay_ui(&mut with_g2, 4, 4, &config, &state).unwrap();
        assert_eq!(&with_g2[..3], &[100, 120, 0]);
        let mut validated_path = vec![0u8; 4 * 4 * 3];
        render_gameplay_ui_validated(&mut validated_path, 4, 4, &config, &state).unwrap();
        assert_eq!(with_g2, validated_path);
    }

    #[test]
    fn public_render_entry_points_still_reject_invalid_configs() {
        let mut rgb = vec![0u8; 8 * 8 * 3];
        let state = UiFrameState::default();

        let invalid_size = RendererUiConfig {
            design_size: [0, 8],
            ..RendererUiConfig::default()
        };
        assert!(render_gameplay_ui(&mut rgb, 8, 8, &invalid_size, &state).is_err());
        assert!(render_overlay(&mut rgb, 8, 8, 0.0, 0.0, 1.0, &invalid_size, |_| Ok(0.0)).is_err());

        let invalid_legacy = RendererUiConfig {
            mode: GameplayUiMode::Legacy,
            enabled: true,
            primary_metric: UiMetric {
                enabled: true,
                maximum: Some(-1.0),
                ..UiMetric::default()
            },
            ..RendererUiConfig::default()
        };
        assert!(render_gameplay_ui(&mut rgb, 8, 8, &invalid_legacy, &state).is_err());
        assert!(
            render_overlay(&mut rgb, 8, 8, 0.0, 0.0, 1.0, &invalid_legacy, |_| Ok(0.0)).is_err()
        );
    }
}
