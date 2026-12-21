// Copied from Sono-Renderer src/sono_overlay_scoring.rs (MIT).
//! Deterministic chart-score forecast matching Sono-Overlay's `ped.go` rules.
//!
//! This adapter consumes Sonolus LevelData only; it does not inspect Watch
//! memory, render calls, audio, or gameplay pixels. It intentionally models
//! the reference forecast's perfect-judge score path. It is not a player
//! replay, a miss simulator, or a universal Sonolus scoring contract.

use crate::formats::LevelData;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Copy, Clone, Debug, Eq, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum ScoreMode {
    #[default]
    Standard,
    Tournament,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ForecastConfig {
    pub team_power: f64,
    pub level_rating: Option<f64>,
    pub score_mode: ScoreMode,
    pub all_flick: bool,
    pub chart_skills_enabled: bool,
    pub judgment: Option<String>,
    pub initial_life: f64,
    pub minimum_life: f64,
    pub maximum_life: f64,
}
impl Default for ForecastConfig {
    fn default() -> Self {
        Self {
            team_power: 250_000.0,
            level_rating: None,
            score_mode: ScoreMode::Standard,
            all_flick: false,
            chart_skills_enabled: true,
            judgment: Some("PERFECT".into()),
            initial_life: 1000.0,
            minimum_life: 0.0,
            maximum_life: 1000.0,
        }
    }
}
#[derive(Debug, Clone, PartialEq)]
pub struct NoteEvent {
    pub time: f64,
    pub beat: f64,
    pub source_entity: usize,
    pub archetype: String,
    pub weight: f64,
    pub combo_contribution: u8,
    pub skill_activation: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ForecastFrame {
    pub time: f64,
    pub source_entity: Option<usize>,
    pub archetype: Option<String>,
    pub skill_activation: bool,
    pub note_weight: f64,
    pub score: f64,
    pub score_delta: f64,
    pub combo: i64,
    pub life: f64,
    pub judgment: Option<String>,
    pub rank_code: f64,
    pub score_progress: f64,
    pub skill_active: bool,
    pub skill_activation_time: Option<f64>,
    pub combo_event_time: Option<f64>,
    pub previous_combo_event_time: Option<f64>,
    pub judgment_time: Option<f64>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoringDiagnostic {
    pub archetype: String,
    pub entity_indices: Vec<usize>,
    pub potentially_scoring: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct ExtractedEvents {
    pub events: Vec<NoteEvent>,
    pub weighted_note_count: f64,
    pub rank_weighted_note_count: f64,
    pub ignored_entities: usize,
    pub diagnostics: Vec<ScoringDiagnostic>,
}
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ExtractionPolicy {
    Permissive,
    Strict,
}
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum RatingSource {
    UserOverride,
    LevelMetadata,
    DefaultZero,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Forecast {
    pub events: Vec<NoteEvent>,
    pub frames: Vec<ForecastFrame>,
    pub weighted_note_count: f64,
    pub rank_weighted_note_count: f64,
    pub supported_notes: usize,
    pub ignored_entities: usize,
    pub level_rating: f64,
    pub rating_source: RatingSource,
    pub diagnostics: Vec<ScoringDiagnostic>,
}
impl Forecast {
    pub fn potentially_incomplete(&self) -> bool {
        self.diagnostics.iter().any(|d| d.potentially_scoring)
    }
    pub fn state_at(&self, time: f64) -> Option<&ForecastFrame> {
        if !time.is_finite() {
            return None;
        }
        if self.frames.is_empty() {
            return None;
        }
        let first_not_before = self.frames.partition_point(|frame| frame.time < time);
        if first_not_before > 0 {
            self.frames.get(first_not_before - 1)
        } else if time == 0.0 {
            self.frames.first()
        } else {
            None
        }
    }
}

fn base_weight(s: &str) -> Option<f64> {
    if matches!(
        s,
        "NormalTapNote"
            | "NormalFlickNote"
            | "NormalSlideStartNote"
            | "NormalSlideEndNote"
            | "NormalSlideEndFlickNote"
            | "NormalTraceFlickNote"
            | "NonDirectionalTraceFlickNote"
            | "NormalHeadTapNote"
            | "NormalHeadFlickNote"
            | "NormalHeadTraceFlickNote"
            | "NormalHeadReleaseNote"
            | "NormalTailTapNote"
            | "NormalTailFlickNote"
            | "NormalTailTraceFlickNote"
            | "NormalTailReleaseNote"
            | "TapNote"
    ) {
        Some(1.0)
    } else if matches!(
        s,
        "CriticalTapNote"
            | "CriticalSlideStartNote"
            | "CriticalSlideEndNote"
            | "CriticalHeadTapNote"
            | "CriticalHeadReleaseNote"
            | "CriticalTailTapNote"
            | "CriticalTailReleaseNote"
    ) {
        Some(2.0)
    } else if matches!(
        s,
        "CriticalFlickNote"
            | "CriticalSlideEndFlickNote"
            | "CriticalTraceFlickNote"
            | "CriticalHeadFlickNote"
            | "CriticalHeadTraceFlickNote"
            | "CriticalTailFlickNote"
            | "CriticalTailTraceFlickNote"
    ) {
        Some(3.0)
    } else if matches!(
        s,
        "NormalSlideTickNote"
            | "IgnoredSlideTickNote"
            | "NormalAttachedSlideTickNote"
            | "NormalTraceNote"
            | "DamageNote"
            | "NormalTraceSlideStartNote"
            | "NormalTraceSlideEndNote"
            | "NormalHeadTraceNote"
            | "NormalTailTraceNote"
            | "TransientHiddenTickNote"
            | "NormalTickNote"
            | "SingleHoldNote"
    ) {
        Some(0.1)
    } else if matches!(
        s,
        "CriticalSlideTickNote"
            | "CriticalAttachedSlideTickNote"
            | "CriticalTraceNote"
            | "CriticalTraceSlideStartNote"
            | "CriticalTraceSlideEndNote"
            | "CriticalHeadTraceNote"
            | "CriticalTailTraceNote"
            | "CriticalTickNote"
            | "DoubleHoldNote"
    ) {
        Some(0.2)
    } else {
        const ZERO: &[&str] = &[
            "#BPM_CHANGE",
            "Initialization",
            "InputManager",
            "Stage",
            "HiddenSlideTickNote",
            "NormalSlideConnector",
            "CriticalSlideConnector",
            "SimLine",
            "NormalSlotEffect",
            "SlideSlotEffect",
            "FlickSlotEffect",
            "CriticalSlotEffect",
            "NormalSlotGlowEffect",
            "SlideSlotGlowEffect",
            "FlickSlotGlowEffect",
            "CriticalSlotGlowEffect",
            "NormalTraceSlotEffect",
            "NormalTraceSlotGlowEffect",
            "DamageSlotEffect",
            "DamageSlotGlowEffect",
            "TimeScaleGroup",
            "TimeScaleChange",
            "#TIMESCALE_CHANGE",
            "#TIMESCALE_GROUP",
            "CameraChange",
            "StageMaskChange",
            "StagePivotChange",
            "StageStyleChange",
            "StageTransformChange",
            "_InputManager",
            "SlideManager",
            "Connector",
            "SlotGlowEffect",
            "SlotEffect",
            "AnchorNote",
            "FeverChance",
            "FeverStart",
            "RotateEvent",
            "ShiftEvent",
            "ZoomEvent",
            "LaneEffect",
            "LaneActivation",
            "SingleHoldConnector",
            "DoubleHoldConnector",
            "NormalTraceSlideEndFlickNote",
            "CriticalTraceSlideEndFlickNote",
        ];
        if ZERO.contains(&s)
            || matches!(
                s,
                "FakeNormalTapNote"
                    | "FakeCriticalTapNote"
                    | "FakeNormalFlickNote"
                    | "FakeCriticalFlickNote"
                    | "FakeNormalTraceNote"
                    | "FakeCriticalTraceNote"
                    | "FakeNormalTraceFlickNote"
                    | "FakeCriticalTraceFlickNote"
                    | "FakeNormalReleaseNote"
                    | "FakeCriticalReleaseNote"
                    | "FakeNormalHeadTapNote"
                    | "FakeCriticalHeadTapNote"
                    | "FakeNormalHeadFlickNote"
                    | "FakeCriticalHeadFlickNote"
                    | "FakeNormalHeadTraceNote"
                    | "FakeCriticalHeadTraceNote"
                    | "FakeNormalHeadTraceFlickNote"
                    | "FakeCriticalHeadTraceFlickNote"
                    | "FakeNormalHeadReleaseNote"
                    | "FakeCriticalHeadReleaseNote"
                    | "FakeNormalTailTapNote"
                    | "FakeCriticalTailTapNote"
                    | "FakeNormalTailFlickNote"
                    | "FakeCriticalTailFlickNote"
                    | "FakeNormalTailTraceNote"
                    | "FakeCriticalTailTraceNote"
                    | "FakeNormalTailTraceFlickNote"
                    | "FakeCriticalTailTraceFlickNote"
                    | "FakeNormalTailReleaseNote"
                    | "FakeCriticalTailReleaseNote"
                    | "FakeTransientHiddenTickNote"
                    | "FakeNormalTickNote"
                    | "FakeCriticalTickNote"
                    | "FakeAnchorNote"
                    | "FakeDamageNote"
            )
        {
            Some(0.0)
        } else if s == "Skill" {
            Some(0.0)
        } else {
            None
        }
    }
}
fn number_field(data: &Value, name: &str) -> Option<f64> {
    data.as_array()?.iter().find_map(|v| {
        if v.get("name").and_then(Value::as_str) == Some(name) {
            v.get("value").and_then(Value::as_f64)
        } else {
            None
        }
    })
}
fn has_field(data: &Value, name: &str) -> bool {
    data.as_array().is_some_and(|a| {
        a.iter()
            .any(|v| v.get("name").and_then(Value::as_str) == Some(name))
    })
}
fn all_flick_weight(s: &str, base: f64, enabled: bool) -> f64 {
    if !enabled {
        return base;
    }
    match s {
        "CriticalTapNote"
        | "CriticalSlideEndNote"
        | "CriticalTraceNote"
        | "CriticalTailTapNote"
        | "CriticalTailTraceNote"
        | "CriticalTailReleaseNote" => 3.0,
        "NormalTraceNote" | "NormalTailTraceNote" => 1.0,
        "NormalTraceSlideEndNote" | "CriticalTraceSlideEndNote" => 0.0,
        _ => base,
    }
}

pub fn extract_events_with_policy(
    level: &LevelData,
    all_flick: bool,
    policy: ExtractionPolicy,
) -> Result<ExtractedEvents> {
    let mut bpm = Vec::<(f64, f64, usize)>::new();
    let mut events = Vec::new();
    let mut weighted = 0.0;
    let mut rank = 0.0;
    let mut ignored = 0;
    let mut diag: BTreeMap<String, (Vec<usize>, bool)> = BTreeMap::new();
    for (i, e) in level.entities.iter().enumerate() {
        let Some(name) = e.archetype.as_str() else {
            return Err(anyhow!("LevelData entity {i} has a non-string archetype"));
        };
        if name == "#BPM_CHANGE" {
            let beat = number_field(&e.data, "#BEAT")
                .ok_or_else(|| anyhow!("BPM entity {i} is missing numeric #BEAT"))?;
            let rate = number_field(&e.data, "#BPM")
                .ok_or_else(|| anyhow!("BPM entity {i} is missing numeric #BPM"))?;
            if !beat.is_finite() || !rate.is_finite() || rate <= 0.0 {
                return Err(anyhow!("BPM entity {i} has invalid beat/BPM values"));
            }
            bpm.push((beat, rate, i));
            continue;
        }
        if name == "Skill" {
            let beat = number_field(&e.data, "#BEAT")
                .ok_or_else(|| anyhow!("Skill entity {i} is missing numeric #BEAT"))?;
            if !beat.is_finite() {
                return Err(anyhow!("Skill entity {i} has a non-finite #BEAT"));
            }
            events.push((beat, i, name.to_owned(), 0.0, true));
            continue;
        }
        let Some(base) = base_weight(name) else {
            let has = has_field(&e.data, "#BEAT");
            let x = diag.entry(name.to_owned()).or_insert((Vec::new(), false));
            x.0.push(i);
            x.1 |= has;
            if has && policy == ExtractionPolicy::Strict {
                return Err(anyhow!("chart scoring is unsupported: beat-bearing archetype {name:?} at entity {i} is not in Sono-Overlay's verified weight map"));
            }
            ignored += 1;
            continue;
        };
        if base > 0.0 {
            rank += base;
            let w = all_flick_weight(name, base, all_flick);
            if w > 0.0 {
                weighted += w;
                if !e.data.is_array() || e.data.as_array().is_some_and(Vec::is_empty) {
                    ignored += 1;
                    continue;
                }
                let beat = number_field(&e.data, "#BEAT").ok_or_else(|| {
                    anyhow!("scoring entity {i} ({name}) is missing numeric #BEAT")
                })?;
                if !beat.is_finite() {
                    return Err(anyhow!("scoring entity {i} has a non-finite #BEAT"));
                }
                events.push((beat, i, name.to_owned(), w, false));
            } else {
                ignored += 1
            }
        } else {
            ignored += 1
        }
    }
    if !weighted.is_finite() || (weighted <= 0.0 && !diag.values().any(|x| x.1)) {
        return Err(anyhow!(
            "chart has no scoring notes recognized by Sono-Overlay's weight map"
        ));
    }
    bpm.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.2.cmp(&b.2)));
    events.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let events = events
        .into_iter()
        .map(|(beat, i, name, w, skill)| {
            let time = resolve_time(beat, &bpm);
            if !time.is_finite() {
                return Err(anyhow!("note entity {i} resolved to an invalid time"));
            }
            Ok(NoteEvent {
                time,
                beat,
                source_entity: i,
                archetype: name,
                weight: w,
                combo_contribution: u8::from(!skill),
                skill_activation: skill,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(ExtractedEvents {
        events,
        weighted_note_count: weighted,
        rank_weighted_note_count: rank,
        ignored_entities: ignored,
        diagnostics: diag
            .into_iter()
            .map(
                |(archetype, (entity_indices, potentially_scoring))| ScoringDiagnostic {
                    archetype,
                    entity_indices,
                    potentially_scoring,
                },
            )
            .collect(),
    })
}
fn resolve_time(beat: f64, bpm: &[(f64, f64, usize)]) -> f64 {
    if bpm.is_empty() {
        return 0.0;
    }
    if bpm.len() == 1 {
        let (b, r, _) = bpm[0];
        return (beat - b) * 60.0 / r;
    }
    let mut cursor = bpm[0].0;
    if beat < cursor {
        return 0.0;
    }
    let mut elapsed = 0.0;
    let mut seconds_per_beat = 60.0 / bpm[0].1;
    let mut index = 0;
    while index + 1 < bpm.len() && bpm[index + 1].0 == cursor {
        index += 1;
        seconds_per_beat = 60.0 / bpm[index].1;
    }
    index += 1;
    while index < bpm.len() {
        let change = bpm[index].0;
        if change >= beat {
            return elapsed + (beat - cursor) * seconds_per_beat;
        }
        elapsed += (change - cursor) * seconds_per_beat;
        cursor = change;
        while index + 1 < bpm.len() && bpm[index + 1].0 == change {
            index += 1;
        }
        seconds_per_beat = 60.0 / bpm[index].1;
        index += 1;
    }
    elapsed + (beat - cursor) * seconds_per_beat
}
pub fn extract_events(
    level: &LevelData,
    all_flick: bool,
) -> Result<(Vec<NoteEvent>, f64, f64, usize)> {
    let x = extract_events_with_policy(level, all_flick, ExtractionPolicy::Permissive)?;
    Ok((
        x.events,
        x.weighted_note_count,
        x.rank_weighted_note_count,
        x.ignored_entities,
    ))
}
fn metadata_rating(level: &LevelData) -> Option<f64> {
    let m = level.metadata.as_ref()?;
    if let Some(x) = m.get("rating").and_then(Value::as_f64) {
        return Some(x);
    }
    let r = m.get("rating")?;
    r.get("level")
        .and_then(Value::as_f64)
        .or_else(|| r.get("value").and_then(Value::as_f64))
}
fn rank(score: f64, units: f64, mode: ScoreMode, rating: f64) -> (f64, f64) {
    let r = rating.clamp(5.0, 40.0);
    let (border, s, a, b, c) = match mode {
        ScoreMode::Standard => (
            1_200_000.0 + (r - 5.0) * 4100.0,
            1_040_000.0 + (r - 5.0) * 5200.0,
            840_000.0 + (r - 5.0) * 4200.0,
            400_000.0 + (r - 5.0) * 2000.0,
            20_000.0 + (r - 5.0) * 100.0,
        ),
        ScoreMode::Tournament => (
            (units * 1.0).floor(),
            (units * 0.8).floor(),
            (units * 0.666).floor(),
            (units * 0.533).floor(),
            (units * 0.4).floor(),
        ),
    };
    if score < 0.0 {
        return (5.0, 0.0);
    }
    if score >= border {
        return (4.0, 1.0);
    }
    let (code, p) = if score >= s {
        (
            4.0,
            1478.0 / 1650.0 + (score - s) / (border - s) * (172.0 / 1650.0),
        )
    } else if score >= a {
        (
            3.0,
            1234.0 / 1650.0 + (score - a) / (s - a) * (244.0 / 1650.0),
        )
    } else if score >= b {
        (
            2.0,
            990.0 / 1650.0 + (score - b) / (a - b) * (244.0 / 1650.0),
        )
    } else if score >= c {
        (
            1.0,
            746.0 / 1650.0 + (score - c) / (b - c) * (244.0 / 1650.0),
        )
    } else {
        (
            5.0,
            if c > 0.0 {
                score / c * 746.0 / 1650.0
            } else {
                0.0
            },
        )
    };
    (code, p.clamp(0.0, 1.0))
}
pub fn simulate(level: &LevelData, config: &ForecastConfig) -> Result<Forecast> {
    if !config.team_power.is_finite()
        || !config.initial_life.is_finite()
        || !config.minimum_life.is_finite()
        || !config.maximum_life.is_finite()
        || config.minimum_life > config.maximum_life
    {
        return Err(anyhow!(
            "Sono-Overlay forecast settings contain invalid numeric values"
        ));
    }
    let (rating, source) = if let Some(r) = config.level_rating {
        if !r.is_finite() {
            return Err(anyhow!("Sono-Overlay level rating must be finite"));
        }
        (r, RatingSource::UserOverride)
    } else if let Some(r) = metadata_rating(level) {
        if r.is_finite() {
            (r, RatingSource::LevelMetadata)
        } else {
            (0.0, RatingSource::DefaultZero)
        }
    } else {
        (0.0, RatingSource::DefaultZero)
    };
    let ex = extract_events_with_policy(level, config.all_flick, ExtractionPolicy::Permissive)?;
    let life = config
        .initial_life
        .clamp(config.minimum_life, config.maximum_life);
    let (rc, rp) = rank(0.0, ex.rank_weighted_note_count, config.score_mode, rating);
    let mut frames = vec![ForecastFrame {
        time: 0.0,
        source_entity: None,
        archetype: None,
        skill_activation: false,
        note_weight: 0.0,
        score: 0.0,
        score_delta: 0.0,
        combo: 0,
        life,
        judgment: None,
        rank_code: rc,
        score_progress: rp,
        skill_active: false,
        skill_activation_time: None,
        combo_event_time: None,
        previous_combo_event_time: None,
        judgment_time: None,
    }];
    let mut score = 0.0;
    let mut combo = 0i64;
    let mut active_until = None;
    let mut activation = None;
    let mut prev_combo = None;
    let mut judgement = None;
    let mut judgement_time = None;
    let factor = (rating - 5.0) * 0.005 + 1.0;
    for e in &ex.events {
        let old = score;
        let mut delta = 0.0;
        if e.skill_activation {
            if config.chart_skills_enabled {
                activation = Some(e.time);
                active_until = Some(e.time + 5.0)
            }
        } else {
            combo = combo.saturating_add(e.combo_contribution as i64);
            let mult = (1.0 + 0.01 * ((combo.saturating_sub(1) / 100) as f64)).min(1.1);
            let sm = if active_until.is_some_and(|t| e.time <= t) {
                2.0
            } else {
                1.0
            };
            let inc = match config.score_mode {
                ScoreMode::Standard => {
                    config.team_power / ex.weighted_note_count * 4.0 * e.weight * factor * mult * sm
                }
                ScoreMode::Tournament => 3.0,
            };
            score += inc;
            if !score.is_finite() {
                return Err(anyhow!("Sono-Overlay forecast produced a non-finite score"));
            }
            delta = (score - old).trunc();
            if e.time > 0.0 {
                if let Some(j) = &config.judgment {
                    judgement = Some(j.clone());
                    judgement_time = Some(e.time)
                }
            }
        }
        let (rc, rp) = rank(
            score,
            ex.rank_weighted_note_count,
            config.score_mode,
            rating,
        );
        frames.push(ForecastFrame {
            time: e.time,
            source_entity: Some(e.source_entity),
            archetype: Some(e.archetype.clone()),
            skill_activation: e.skill_activation,
            note_weight: e.weight,
            score: score.round_ties_even(),
            score_delta: delta,
            combo,
            life,
            judgment: judgement.clone(),
            rank_code: rc,
            score_progress: rp,
            skill_active: active_until.is_some_and(|t| e.time <= t),
            skill_activation_time: activation,
            combo_event_time: Some(e.time),
            previous_combo_event_time: prev_combo,
            judgment_time: judgement_time,
        });
        prev_combo = Some(e.time);
    }
    Ok(Forecast {
        supported_notes: ex.events.iter().filter(|e| !e.skill_activation).count(),
        events: ex.events,
        frames,
        weighted_note_count: ex.weighted_note_count,
        rank_weighted_note_count: ex.rank_weighted_note_count,
        ignored_entities: ex.ignored_entities,
        level_rating: rating,
        rating_source: source,
        diagnostics: ex.diagnostics,
    })
}
