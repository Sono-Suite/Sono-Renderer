//! Unified chart presentation configuration, metadata resolution, results
//! provenance, and validation.
//!
//! Covers BOTH the pre-chart intro card and the post-chart AP/results screen
//! under a single `ChartPresentationConfig` schema with one master opt-in
//! switch (`enabled: false` by default) and independent stage toggles.
//! Pure `wasm32`-clean data structures and helpers with zero rendering or I/O
//! dependencies.

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;

#[path = "chart_presentation/auto_play_badge.rs"]
pub mod auto_play_badge;
#[path = "chart_presentation/render.rs"]
pub mod render;
#[path = "chart_presentation/typography.rs"]
pub mod typography;

pub const MAX_STAGE_DURATION_SECONDS: f64 = 30.0;
/// Full duration of the embedded `Sono-Overlay` `assets/ap.mp4` animation
/// (617 frames @ 60 fps = 10.28335 s).
pub const DEFAULT_AP_VIDEO_DURATION_SECONDS: f64 = 10.28335;
pub const MIN_FONT_SIZE: f64 = 8.0;
pub const MAX_FONT_SIZE: f64 = 192.0;

pub const AUTO_SCALING_WARNING: &str =
    "ULTRA EXPERIMENTAL — Arbitrary aspect-ratio auto-scaling may produce visual inconsistencies.";

/// Output aspect-ratio policy for presentation and viewport scaling.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AspectMode {
    #[default]
    #[serde(rename = "16:9")]
    SixteenNine,
    #[serde(rename = "4:3")]
    FourThree,
    #[serde(rename = "auto")]
    Auto,
}

const DEFAULT_BACKGROUND_COLOR: [u8; 4] = [12, 14, 22, 255];
const DEFAULT_ACCENT_COLOR: [u8; 4] = [82, 196, 255, 255];
const DEFAULT_TEXT_COLOR: [u8; 4] = [245, 247, 250, 255];
const DEFAULT_FONT_SIZE: f64 = 48.0;

/// Unified configuration for optional pre-chart intro and post-chart results
/// presentation screens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartPresentationConfig {
    /// Master opt-in switch. Disabled by default so existing exports remain
    /// bit-identical unless explicitly enabled.
    pub enabled: bool,
    /// Enable the pre-chart intro card when `enabled` is `true`.
    #[serde(alias = "introEnabled")]
    pub intro_enabled: bool,
    /// Enable the post-chart AP/results screen when `enabled` is `true`.
    #[serde(alias = "resultsEnabled")]
    pub results_enabled: bool,
    /// When `true` (default), skip intro and results screens on partial/range exports.
    #[serde(alias = "onlyOnFullChart")]
    pub only_on_full_chart: bool,
    /// Optional manual metadata overrides (take precedence over chart metadata).
    #[serde(alias = "metadataOverrides")]
    pub metadata_overrides: ChartMetadataOverrides,
    /// Visual styling shared by intro and results screens.
    pub style: ChartPresentationStyle,
    /// Pre-chart intro stage timing (`duration_seconds == 0.0` skips the stage).
    /// Defaults to the 5 s reference timeline.
    #[serde(deserialize_with = "deserialize_intro_timing")]
    pub intro: StageTiming,
    /// Post-chart results stage timing (`duration_seconds == 0.0` skips the stage).
    /// Defaults to the AP ending reference timeline (380 frames at 60 FPS).
    #[serde(deserialize_with = "deserialize_results_timing")]
    pub results: StageTiming,
    /// Source selection policy for post-chart results data.
    #[serde(alias = "resultsSource")]
    pub results_source: ResultDataMode,
    /// Optional manual results override (used when `results_source == Manual`,
    /// or as fallback under `Auto` if present).
    #[serde(alias = "manualResults")]
    pub manual_results: Option<ChartResultsSummary>,
    /// Output aspect-ratio mode (`16:9` default preserves legacy behavior).
    #[serde(default, alias = "aspectMode")]
    pub aspect_mode: AspectMode,
    /// Draw the AUTO-PLAY badge over gameplay frames (NF-06). Off by default so
    /// existing profiles render unchanged; independent of `enabled`.
    #[serde(default, alias = "autoPlayBadge")]
    pub auto_play_badge: bool,
}

impl Default for ChartPresentationConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            intro_enabled: true,
            results_enabled: true,
            only_on_full_chart: true,
            metadata_overrides: ChartMetadataOverrides::default(),
            style: ChartPresentationStyle::default(),
            intro: StageTiming::reference(INTRO_REFERENCE_SECONDS),
            results: StageTiming::reference(ENDING_REFERENCE_SECONDS),
            results_source: ResultDataMode::default(),
            manual_results: None,
            aspect_mode: AspectMode::default(),
            auto_play_badge: false,
        }
    }
}

/// Optional manual overrides for chart display metadata.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartMetadataOverrides {
    pub title: Option<String>,
    pub artists: Option<String>,
    pub author: Option<String>,
    pub difficulty: Option<String>,
    pub level: Option<String>,
    pub subtitle: Option<String>,
    #[serde(alias = "coverPath")]
    pub cover_path: Option<PathBuf>,
}

/// Shared visual style settings for intro and results screens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChartPresentationStyle {
    #[serde(alias = "backgroundColor")]
    pub background_color: [u8; 4],
    #[serde(alias = "accentColor")]
    pub accent_color: [u8; 4],
    #[serde(alias = "textColor")]
    pub text_color: [u8; 4],
    #[serde(alias = "fontSize")]
    pub font_size: f64,
    #[serde(alias = "assetPackPath")]
    pub asset_pack_path: Option<PathBuf>,
    #[serde(alias = "animationPreset")]
    pub animation_preset: PresentationAnimationPreset,
}

impl Default for ChartPresentationStyle {
    fn default() -> Self {
        Self {
            background_color: DEFAULT_BACKGROUND_COLOR,
            accent_color: DEFAULT_ACCENT_COLOR,
            text_color: DEFAULT_TEXT_COLOR,
            font_size: DEFAULT_FONT_SIZE,
            asset_pack_path: None,
            animation_preset: PresentationAnimationPreset::default(),
        }
    }
}

/// Animation preset for presentation transitions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PresentationAnimationPreset {
    #[default]
    Fade,
    Slide,
    None,
}

/// Duration and transition timing for one presentation stage.
/// A `duration_seconds` of `0.0` cleanly skips the stage without error.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct StageTiming {
    #[serde(alias = "durationSeconds")]
    pub duration_seconds: f64,
    #[serde(alias = "transitionSeconds")]
    pub transition_seconds: f64,
}

/// Reference intro length of the `Sono-Overlay` timeline.
pub const INTRO_REFERENCE_SECONDS: f64 = 5.0;
/// Reference AP ending length: 380 frames at 60 FPS.
pub const ENDING_REFERENCE_SECONDS: f64 = 380.0 / 60.0;

/// A saved stage object may omit fields. A missing duration means the reference
/// length; an explicit value, including `0`, is kept.
#[derive(Deserialize)]
struct SavedStageTiming {
    #[serde(alias = "durationSeconds")]
    duration_seconds: Option<f64>,
    #[serde(default, alias = "transitionSeconds")]
    transition_seconds: f64,
}

fn deserialize_stage<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
    reference_seconds: f64,
) -> std::result::Result<StageTiming, D::Error> {
    let saved = SavedStageTiming::deserialize(deserializer)?;
    Ok(StageTiming {
        duration_seconds: saved.duration_seconds.unwrap_or(reference_seconds),
        transition_seconds: saved.transition_seconds,
    })
}

fn deserialize_intro_timing<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<StageTiming, D::Error> {
    deserialize_stage(deserializer, INTRO_REFERENCE_SECONDS)
}

fn deserialize_results_timing<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<StageTiming, D::Error> {
    deserialize_stage(deserializer, ENDING_REFERENCE_SECONDS)
}

impl StageTiming {
    fn reference(duration_seconds: f64) -> Self {
        Self {
            duration_seconds,
            transition_seconds: 0.0,
        }
    }

    pub fn validate(&self, stage_name: &str) -> Result<()> {
        if !self.duration_seconds.is_finite()
            || !(0.0..=MAX_STAGE_DURATION_SECONDS).contains(&self.duration_seconds)
        {
            bail!(
                "presentation {stage_name}.duration_seconds must be finite and in 0.0..={MAX_STAGE_DURATION_SECONDS}"
            );
        }
        if !self.transition_seconds.is_finite()
            || self.transition_seconds < 0.0
            || self.transition_seconds > self.duration_seconds
        {
            bail!(
                "presentation {stage_name}.transition_seconds must be finite and in 0.0..=duration_seconds"
            );
        }
        Ok(())
    }
}

/// Policy selecting where post-chart results data comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultDataMode {
    #[default]
    Auto,
    AutoplayForecast,
    Manual,
}

/// Provenance tag attached to resolved post-chart results summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultDataSource {
    AutoplayForecast,
    ReplayData,
    ManualOverride,
}

/// Summary displayed on the post-chart AP/results screen with explicit provenance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChartResultsSummary {
    pub source: ResultDataSource,
    pub score: u64,
    pub perfect: u64,
    pub great: u64,
    pub good: u64,
    pub bad: u64,
    pub miss: u64,
    #[serde(alias = "maxCombo")]
    pub max_combo: u64,
    #[serde(alias = "isAllPerfect")]
    pub is_all_perfect: bool,
    #[serde(alias = "isFullCombo")]
    pub is_full_combo: bool,
    #[serde(alias = "potentiallyIncomplete")]
    pub potentially_incomplete: bool,
}

/// Build a `ChartResultsSummary` from a `sono_overlay_scoring::Forecast`,
/// tagging provenance as `ResultDataSource::AutoplayForecast` and propagating
/// `potentially_incomplete` honestly.
pub fn summary_from_autoplay_forecast(
    forecast: &crate::sono_overlay_scoring::Forecast,
) -> ChartResultsSummary {
    let mut perfect = 0u64;
    let mut great = 0u64;
    let mut good = 0u64;
    let mut bad = 0u64;
    let mut miss = 0u64;
    let mut max_combo = 0u64;
    let mut score = 0u64;

    for frame in &forecast.frames {
        if frame.combo > 0 {
            max_combo = max_combo.max(frame.combo as u64);
        }
        if frame.score.is_finite() && frame.score >= 0.0 {
            score = frame.score.round() as u64;
        }
        if let Some(judgment) = frame.judgment.as_deref() {
            match judgment.trim().to_ascii_lowercase().as_str() {
                "perfect" => perfect += 1,
                "great" => great += 1,
                "good" => good += 1,
                "bad" => bad += 1,
                "miss" => miss += 1,
                _ => {}
            }
        }
    }

    let potentially_incomplete = forecast.potentially_incomplete();
    let is_full_combo =
        !potentially_incomplete && good == 0 && bad == 0 && miss == 0 && (perfect + great) > 0;
    let is_all_perfect = is_full_combo && great == 0;

    ChartResultsSummary {
        source: ResultDataSource::AutoplayForecast,
        score,
        perfect,
        great,
        good,
        bad,
        miss,
        max_combo,
        is_all_perfect,
        is_full_combo,
        potentially_incomplete,
    }
}

/// Resolved display metadata for rendering intro and results screens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedChartMetadata {
    pub title: Option<String>,
    pub artists: Option<String>,
    pub author: Option<String>,
    pub difficulty: Option<String>,
    pub level: Option<String>,
    pub subtitle: Option<String>,
    pub cover_path: Option<PathBuf>,
}

fn non_empty_trimmed(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

fn extract_localized_string(value: Option<&Value>) -> Option<String> {
    match value? {
        Value::String(s) => non_empty_trimmed(Some(s)),
        Value::Number(n) => Some(n.to_string()),
        Value::Object(map) => {
            if let Some(en) = map.get("en").and_then(|v| v.as_str()) {
                if let Some(trimmed) = non_empty_trimmed(Some(en)) {
                    return Some(trimmed);
                }
            }
            if let Some(ja) = map.get("ja").and_then(|v| v.as_str()) {
                if let Some(trimmed) = non_empty_trimmed(Some(ja)) {
                    return Some(trimmed);
                }
            }
            map.values()
                .filter_map(Value::as_str)
                .find_map(|s| non_empty_trimmed(Some(s)))
        }
        _ => None,
    }
}

/// Resolve display metadata from an optional Sonolus `item.json` JSON object,
/// applying non-empty trimmed manual overrides with precedence.
pub fn resolve_metadata(
    overrides: &ChartMetadataOverrides,
    level_metadata: Option<&Value>,
) -> ResolvedChartMetadata {
    let field = |key: &str| level_metadata.and_then(|m| extract_localized_string(m.get(key)));

    ResolvedChartMetadata {
        title: non_empty_trimmed(overrides.title.as_deref()).or_else(|| field("title")),
        artists: non_empty_trimmed(overrides.artists.as_deref()).or_else(|| field("artists")),
        author: non_empty_trimmed(overrides.author.as_deref()).or_else(|| field("author")),
        difficulty: non_empty_trimmed(overrides.difficulty.as_deref())
            .or_else(|| field("difficulty")),
        level: non_empty_trimmed(overrides.level.as_deref())
            .or_else(|| field("level"))
            .or_else(|| field("rating")),
        subtitle: non_empty_trimmed(overrides.subtitle.as_deref()),
        cover_path: overrides.cover_path.clone(),
    }
}

fn seconds_to_frames(secs: f64, fps: u32) -> u64 {
    if secs > 0.0 {
        (secs * f64::from(fps.max(1)) - 1e-10).ceil().max(0.0) as u64
    } else {
        0
    }
}

impl ChartPresentationConfig {
    /// Validate finite/bounded numeric fields regardless of `enabled`.
    /// Stage durations of `0.0` remain valid and cleanly skip that stage.
    pub fn validate(&self) -> Result<()> {
        if !self.style.font_size.is_finite()
            || !(MIN_FONT_SIZE..=MAX_FONT_SIZE).contains(&self.style.font_size)
        {
            bail!("presentation style.font_size must be finite and in {MIN_FONT_SIZE}..={MAX_FONT_SIZE}");
        }
        self.intro.validate("intro")?;
        self.results.validate("results")?;
        Ok(())
    }

    fn effective_stage_seconds(
        &self,
        stage_enabled: bool,
        stage: StageTiming,
        is_full_chart: bool,
    ) -> f64 {
        if !self.enabled || !stage_enabled || (self.only_on_full_chart && !is_full_chart) {
            return 0.0;
        }
        if stage.duration_seconds.is_finite() && stage.duration_seconds > 0.0 {
            stage.duration_seconds
        } else {
            0.0
        }
    }

    /// Effective pre-chart intro duration in seconds (never negative).
    pub fn effective_intro_seconds(&self, is_full_chart: bool) -> f64 {
        self.effective_stage_seconds(self.intro_enabled, self.intro, is_full_chart)
    }

    /// Deterministic pre-chart intro frame count.
    pub fn effective_intro_frames(&self, fps: u32, is_full_chart: bool) -> u64 {
        seconds_to_frames(self.effective_intro_seconds(is_full_chart), fps)
    }

    /// Effective post-chart results duration in seconds (never negative).
    pub fn effective_results_seconds(&self, is_full_chart: bool) -> f64 {
        self.effective_stage_seconds(self.results_enabled, self.results, is_full_chart)
    }

    /// Deterministic post-chart results frame count.
    pub fn effective_results_frames(&self, fps: u32, is_full_chart: bool) -> u64 {
        seconds_to_frames(self.effective_results_seconds(is_full_chart), fps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sono_overlay_scoring::{Forecast, ForecastFrame, RatingSource, ScoringDiagnostic};
    use serde_json::json;

    fn sample_frame(time: f64, score: f64, combo: i64, judgment: Option<&str>) -> ForecastFrame {
        ForecastFrame {
            time,
            source_entity: None,
            archetype: None,
            skill_activation: false,
            note_weight: 1.0,
            score,
            score_delta: 0.0,
            combo,
            life: 1000.0,
            judgment: judgment.map(ToOwned::to_owned),
            rank_code: 0.0,
            score_progress: 0.0,
            skill_active: false,
            skill_activation_time: None,
            combo_event_time: None,
            previous_combo_event_time: None,
            judgment_time: None,
        }
    }

    #[test]
    fn default_off_serde_roundtrip_and_legacy_json() {
        let legacy: ChartPresentationConfig = serde_json::from_value(json!({})).unwrap();
        assert!(!legacy.enabled);
        assert!(legacy.intro_enabled);
        assert!(legacy.results_enabled);
        assert!(legacy.only_on_full_chart);
        assert_eq!(legacy.intro.duration_seconds, INTRO_REFERENCE_SECONDS);
        assert_eq!(legacy.results.duration_seconds, ENDING_REFERENCE_SECONDS);
        // Disabled by default: the reference durations render nothing.
        assert_eq!(legacy.effective_intro_frames(60, true), 0);
        assert_eq!(legacy.effective_results_frames(60, true), 0);
        // Enabling supplies the reference lengths, independently per stage.
        let enabled: ChartPresentationConfig =
            serde_json::from_value(json!({ "enabled": true })).unwrap();
        assert_eq!(enabled.effective_intro_frames(60, true), 300);
        assert_eq!(enabled.effective_results_frames(60, true), 380);
        assert_eq!(enabled.effective_results_frames(24, true), 152);
        // Explicitly saved zero durations survive, and partial objects do not
        // become zero.
        let saved: ChartPresentationConfig = serde_json::from_value(json!({
            "enabled": true,
            "intro": { "duration_seconds": 0.0 },
            "results": { "transitionSeconds": 0.5 }
        }))
        .unwrap();
        assert_eq!(saved.effective_intro_frames(60, true), 0);
        assert_eq!(saved.effective_results_frames(60, true), 380);
        assert_eq!(legacy.results_source, ResultDataMode::Auto);
        assert_eq!(legacy.manual_results, None);
        assert_eq!(legacy.style.font_size, DEFAULT_FONT_SIZE);
        assert!(legacy.validate().is_ok());

        let mut cfg = legacy;
        cfg.enabled = true;
        cfg.only_on_full_chart = false;
        cfg.intro = StageTiming {
            duration_seconds: 2.5,
            transition_seconds: 0.5,
        };
        cfg.results = StageTiming {
            duration_seconds: 3.0,
            transition_seconds: 0.75,
        };
        cfg.metadata_overrides.title = Some("Custom Title".into());
        cfg.metadata_overrides.cover_path = Some(PathBuf::from("cover.png"));
        cfg.results_source = ResultDataMode::Manual;
        cfg.manual_results = Some(ChartResultsSummary {
            source: ResultDataSource::ManualOverride,
            score: 1_234_567,
            perfect: 500,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 500,
            is_all_perfect: true,
            is_full_combo: true,
            potentially_incomplete: false,
        });
        let encoded = serde_json::to_value(&cfg).unwrap();
        let decoded: ChartPresentationConfig = serde_json::from_value(encoded).unwrap();
        assert_eq!(decoded, cfg);
        assert!(decoded.validate().is_ok());
    }

    #[test]
    fn validation_checks_bounds_even_when_disabled() {
        let mut cfg = ChartPresentationConfig::default();

        cfg.intro.duration_seconds = -1.0;
        assert!(cfg.validate().is_err());
        cfg.intro.duration_seconds = 31.0;
        assert!(cfg.validate().is_err());
        cfg.intro.duration_seconds = f64::NAN;
        assert!(cfg.validate().is_err());

        cfg.intro.duration_seconds = 2.0;
        cfg.intro.transition_seconds = 2.5;
        assert!(cfg.validate().is_err());
        cfg.intro.transition_seconds = -0.1;
        assert!(cfg.validate().is_err());
        cfg.intro.transition_seconds = 0.5;

        cfg.results.duration_seconds = 2.0;
        cfg.results.transition_seconds = f64::INFINITY;
        assert!(cfg.validate().is_err());
        cfg.results.transition_seconds = 0.5;

        cfg.style.font_size = 7.9;
        assert!(cfg.validate().is_err());
        cfg.style.font_size = 192.1;
        assert!(cfg.validate().is_err());
        cfg.style.font_size = f64::NAN;
        assert!(cfg.validate().is_err());
        cfg.style.font_size = 36.0;
        assert!(cfg.validate().is_ok());

        // Enabled with 0.0 stage duration is allowed (cleanly skips that stage).
        cfg.enabled = true;
        cfg.intro = StageTiming::default();
        cfg.results = StageTiming::default();
        assert!(cfg.validate().is_ok());
        assert_eq!(cfg.effective_intro_seconds(true), 0.0);
        assert_eq!(cfg.effective_results_seconds(true), 0.0);
    }

    #[test]
    fn resolve_metadata_extracts_localized_values_and_respects_overrides() {
        let meta = json!({
            "title": { "ja": "日本語タイトル", "en": "English Title" },
            "artists": { "ja": "アーティスト" },
            "author": "Chart Author",
            "difficulty": "Master",
            "rating": 32
        });

        let overrides = ChartMetadataOverrides {
            title: Some("  Override Title  ".into()),
            artists: Some("   ".into()),
            subtitle: Some("Special Edition".into()),
            cover_path: Some(PathBuf::from("art/jacket.png")),
            ..Default::default()
        };

        let resolved = resolve_metadata(&overrides, Some(&meta));
        assert_eq!(resolved.title.as_deref(), Some("Override Title"));
        assert_eq!(resolved.artists.as_deref(), Some("アーティスト"));
        assert_eq!(resolved.author.as_deref(), Some("Chart Author"));
        assert_eq!(resolved.difficulty.as_deref(), Some("Master"));
        assert_eq!(resolved.level.as_deref(), Some("32"));
        assert_eq!(resolved.subtitle.as_deref(), Some("Special Edition"));
        assert_eq!(resolved.cover_path, Some(PathBuf::from("art/jacket.png")));

        let meta_with_level = json!({ "level": "32+", "rating": 32 });
        let resolved_level =
            resolve_metadata(&ChartMetadataOverrides::default(), Some(&meta_with_level));
        assert_eq!(resolved_level.level.as_deref(), Some("32+"));
    }

    #[test]
    fn effective_intro_and_results_respect_toggles_and_full_chart() {
        let mut cfg = ChartPresentationConfig {
            enabled: false,
            intro_enabled: true,
            results_enabled: true,
            only_on_full_chart: true,
            intro: StageTiming {
                duration_seconds: 1.5,
                transition_seconds: 0.25,
            },
            results: StageTiming {
                duration_seconds: 2.0,
                transition_seconds: 0.5,
            },
            ..Default::default()
        };
        assert_eq!(cfg.effective_intro_frames(60, true), 0);
        assert_eq!(cfg.effective_results_frames(60, true), 0);

        cfg.enabled = true;
        assert_eq!(cfg.effective_intro_seconds(true), 1.5);
        assert_eq!(cfg.effective_intro_frames(60, true), 90);
        assert_eq!(cfg.effective_results_seconds(true), 2.0);
        assert_eq!(cfg.effective_results_frames(60, true), 120);

        // Partial export skipped while only_on_full_chart == true.
        assert_eq!(cfg.effective_intro_seconds(false), 0.0);
        assert_eq!(cfg.effective_results_seconds(false), 0.0);

        // Independent stage toggles.
        cfg.only_on_full_chart = false;
        cfg.intro_enabled = false;
        assert_eq!(cfg.effective_intro_frames(60, false), 0);
        assert_eq!(cfg.effective_results_frames(60, false), 120);

        // Boundary precision and fps == 0 safety.
        assert_eq!(seconds_to_frames(0.01, 60), 1);
        assert_eq!(seconds_to_frames(1.5, 0), 2);
    }

    #[test]
    fn summary_from_autoplay_forecast_tags_provenance_and_incompleteness() {
        let mut forecast = Forecast {
            events: Vec::new(),
            frames: vec![
                sample_frame(1.0, 500_000.0, 1, Some("perfect")),
                sample_frame(2.0, 1_000_000.0, 2, Some("perfect")),
            ],
            weighted_note_count: 2.0,
            rank_weighted_note_count: 2.0,
            supported_notes: 2,
            ignored_entities: 0,
            level_rating: 30.0,
            rating_source: RatingSource::LevelMetadata,
            diagnostics: Vec::new(),
        };

        let ap = summary_from_autoplay_forecast(&forecast);
        assert_eq!(ap.source, ResultDataSource::AutoplayForecast);
        assert_eq!(ap.score, 1_000_000);
        assert_eq!(ap.perfect, 2);
        assert_eq!(ap.great, 0);
        assert_eq!(ap.max_combo, 2);
        assert!(ap.is_all_perfect);
        assert!(ap.is_full_combo);
        assert!(!ap.potentially_incomplete);

        forecast.diagnostics.push(ScoringDiagnostic {
            archetype: "UnknownNote".into(),
            entity_indices: vec![9],
            potentially_scoring: true,
        });
        let incomplete = summary_from_autoplay_forecast(&forecast);
        assert_eq!(incomplete.source, ResultDataSource::AutoplayForecast);
        assert!(incomplete.potentially_incomplete);
        assert!(!incomplete.is_all_perfect);
        assert!(!incomplete.is_full_combo);
    }

    #[test]
    fn aspect_mode_defaults_to_16_9_and_roundtrips() {
        let legacy: ChartPresentationConfig = serde_json::from_value(json!({})).unwrap();
        assert_eq!(legacy.aspect_mode, AspectMode::SixteenNine);
        assert_eq!(
            serde_json::to_value(AspectMode::SixteenNine).unwrap(),
            json!("16:9")
        );
        assert_eq!(
            serde_json::to_value(AspectMode::FourThree).unwrap(),
            json!("4:3")
        );
        assert_eq!(
            serde_json::to_value(AspectMode::Auto).unwrap(),
            json!("auto")
        );

        for mode in [
            AspectMode::SixteenNine,
            AspectMode::FourThree,
            AspectMode::Auto,
        ] {
            let mut cfg = ChartPresentationConfig::default();
            cfg.aspect_mode = mode;
            let encoded = serde_json::to_value(&cfg).unwrap();
            let decoded: ChartPresentationConfig = serde_json::from_value(encoded).unwrap();
            assert_eq!(decoded.aspect_mode, mode);
        }
    }

    #[test]
    fn camel_case_ipc_payload_is_accepted_without_silent_defaults() {
        let camel = json!({
            "enabled": true,
            "introEnabled": true,
            "resultsEnabled": true,
            "onlyOnFullChart": false,
            "metadataOverrides": { "title": "T", "coverPath": "cover.png" },
            "style": {
                "fontSize": 42.0,
                "animationPreset": "slide",
                "backgroundColor": [1, 2, 3, 255]
            },
            "intro": { "durationSeconds": 2.5, "transitionSeconds": 0.5 },
            "results": { "durationSeconds": 3.0, "transitionSeconds": 0.75 },
            "resultsSource": "manual",
            "manualResults": {
                "source": "manual_override",
                "score": 10,
                "perfect": 1,
                "great": 0,
                "good": 0,
                "bad": 0,
                "miss": 0,
                "maxCombo": 1,
                "isAllPerfect": true,
                "isFullCombo": true,
                "potentiallyIncomplete": false
            },
            "aspectMode": "4:3"
        });
        let parsed: ChartPresentationConfig = serde_json::from_value(camel).unwrap();
        assert!(parsed.enabled);
        assert!(parsed.intro_enabled);
        assert!(parsed.results_enabled);
        assert!(!parsed.only_on_full_chart);
        assert_eq!(parsed.intro.duration_seconds, 2.5);
        assert_eq!(parsed.intro.transition_seconds, 0.5);
        assert_eq!(parsed.results.duration_seconds, 3.0);
        assert_eq!(parsed.results.transition_seconds, 0.75);
        assert_eq!(parsed.style.font_size, 42.0);
        assert_eq!(
            parsed.style.animation_preset,
            PresentationAnimationPreset::Slide
        );
        assert_eq!(parsed.style.background_color, [1, 2, 3, 255]);
        assert_eq!(parsed.metadata_overrides.title.as_deref(), Some("T"));
        assert_eq!(
            parsed.metadata_overrides.cover_path,
            Some(PathBuf::from("cover.png"))
        );
        assert_eq!(parsed.results_source, ResultDataMode::Manual);
        assert_eq!(parsed.manual_results.as_ref().map(|m| m.max_combo), Some(1));
        assert_eq!(parsed.aspect_mode, AspectMode::FourThree);
        assert!(parsed.validate().is_ok());

        // Persisted (saved-profile) serialization stays snake_case.
        let serialized = serde_json::to_value(&parsed).unwrap();
        assert!(serialized.get("intro_enabled").is_some());
        assert!(serialized.get("introEnabled").is_none());
        assert_eq!(serialized["intro"]["duration_seconds"].as_f64(), Some(2.5));
    }
}

#[cfg(test)]
mod auto_play_badge_profile_tests {
    use super::*;

    #[test]
    fn auto_play_badge_defaults_off_and_round_trips_through_profiles() {
        let default = ChartPresentationConfig::default();
        assert!(!default.auto_play_badge);
        let legacy: ChartPresentationConfig = serde_json::from_str("{\"enabled\":true}").unwrap();
        assert!(
            !legacy.auto_play_badge,
            "saved profiles without the key stay off"
        );
        let mut on = ChartPresentationConfig::default();
        on.auto_play_badge = true;
        let saved = serde_json::to_string(&on).unwrap();
        let restored: ChartPresentationConfig = serde_json::from_str(&saved).unwrap();
        assert!(restored.auto_play_badge);
        assert_eq!(restored, on);
        let camel: ChartPresentationConfig =
            serde_json::from_str("{\"autoPlayBadge\":true}").unwrap();
        assert!(camel.auto_play_badge);
    }
}
