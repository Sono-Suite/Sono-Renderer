#[path = "support/skip_report.rs"]
mod skip_report;

use renderer::formats::{load_level, LevelData, LevelEntity};
use renderer::sono_overlay_scoring::{
    extract_events_with_policy, simulate, ExtractionPolicy, ForecastConfig, RatingSource, ScoreMode,
};
use serde_json::{json, Value};

fn assert_close(actual: f64, expected: f64) {
    let tolerance = 1e-12_f64.max(expected.abs().max(actual.abs()) * 1e-12);
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual={actual:?}, expected={expected:?}, tolerance={tolerance:?}"
    );
}

fn entity(name: &str, beat: Option<f64>) -> LevelEntity {
    let data = beat.map_or_else(
        || json!([]),
        |beat| json!([{ "name": "#BEAT", "value": beat }]),
    );
    LevelEntity {
        archetype: Value::String(name.into()),
        data,
        extra: Default::default(),
    }
}
fn bpm(beat: f64, value: f64) -> LevelEntity {
    LevelEntity {
        archetype: json!("#BPM_CHANGE"),
        data: json!([
            {"name":"#BEAT","value":beat}, {"name":"#BPM","value":value}
        ]),
        extra: Default::default(),
    }
}
fn level(entities: Vec<LevelEntity>) -> LevelData {
    LevelData {
        bgm_offset: None,
        entities,
        metadata: None,
        extra: Default::default(),
    }
}

#[test]
fn every_baseline_weight_class_is_locked() {
    let cases: &[(&str, f64)] = &[
        ("NormalTapNote", 1.0),
        ("NormalFlickNote", 1.0),
        ("NormalSlideStartNote", 1.0),
        ("NormalSlideEndNote", 1.0),
        ("NormalTraceFlickNote", 1.0),
        ("NonDirectionalTraceFlickNote", 1.0),
        ("NormalHeadTapNote", 1.0),
        ("NormalHeadFlickNote", 1.0),
        ("NormalHeadTraceFlickNote", 1.0),
        ("NormalHeadReleaseNote", 1.0),
        ("NormalTailTapNote", 1.0),
        ("NormalTailFlickNote", 1.0),
        ("NormalTailTraceFlickNote", 1.0),
        ("NormalTailReleaseNote", 1.0),
        ("TapNote", 1.0),
        ("CriticalTapNote", 2.0),
        ("CriticalSlideStartNote", 2.0),
        ("CriticalSlideEndNote", 2.0),
        ("CriticalHeadTapNote", 2.0),
        ("CriticalHeadReleaseNote", 2.0),
        ("CriticalTailTapNote", 2.0),
        ("CriticalTailReleaseNote", 2.0),
        ("CriticalFlickNote", 3.0),
        ("CriticalSlideEndFlickNote", 3.0),
        ("CriticalTraceFlickNote", 3.0),
        ("CriticalHeadFlickNote", 3.0),
        ("CriticalHeadTraceFlickNote", 3.0),
        ("CriticalTailFlickNote", 3.0),
        ("CriticalTailTraceFlickNote", 3.0),
        ("NormalSlideTickNote", 0.1),
        ("IgnoredSlideTickNote", 0.1),
        ("NormalAttachedSlideTickNote", 0.1),
        ("NormalTraceNote", 0.1),
        ("DamageNote", 0.1),
        ("NormalTraceSlideStartNote", 0.1),
        ("NormalTraceSlideEndNote", 0.1),
        ("NormalHeadTraceNote", 0.1),
        ("NormalTailTraceNote", 0.1),
        ("TransientHiddenTickNote", 0.1),
        ("NormalTickNote", 0.1),
        ("SingleHoldNote", 0.1),
        ("CriticalSlideTickNote", 0.2),
        ("CriticalAttachedSlideTickNote", 0.2),
        ("CriticalTraceNote", 0.2),
        ("CriticalTraceSlideStartNote", 0.2),
        ("CriticalTraceSlideEndNote", 0.2),
        ("CriticalHeadTraceNote", 0.2),
        ("CriticalTailTraceNote", 0.2),
        ("CriticalTickNote", 0.2),
        ("DoubleHoldNote", 0.2),
    ];
    for &(name, weight) in cases {
        let got = extract_events_with_policy(
            &level(vec![entity(name, Some(1.0))]),
            false,
            ExtractionPolicy::Permissive,
        )
        .unwrap();
        assert_eq!(got.events.len(), 1, "{name}");
        assert_close(got.events[0].weight, weight);
        assert_close(got.weighted_note_count, weight);
        assert_close(got.rank_weighted_note_count, weight);
    }
    let zero_names = [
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
        "FakeNormalTapNote",
        "FakeCriticalTapNote",
        "FakeNormalFlickNote",
        "FakeCriticalFlickNote",
        "FakeNormalTraceNote",
        "FakeCriticalTraceNote",
        "FakeNormalTraceFlickNote",
        "FakeCriticalTraceFlickNote",
        "FakeNormalReleaseNote",
        "FakeCriticalReleaseNote",
        "FakeNormalHeadTapNote",
        "FakeCriticalHeadTapNote",
        "FakeNormalHeadFlickNote",
        "FakeCriticalHeadFlickNote",
        "FakeNormalHeadTraceNote",
        "FakeCriticalHeadTraceNote",
        "FakeNormalHeadTraceFlickNote",
        "FakeCriticalHeadTraceFlickNote",
        "FakeNormalHeadReleaseNote",
        "FakeCriticalHeadReleaseNote",
        "FakeNormalTailTapNote",
        "FakeCriticalTailTapNote",
        "FakeNormalTailFlickNote",
        "FakeCriticalTailFlickNote",
        "FakeNormalTailTraceNote",
        "FakeCriticalTailTraceNote",
        "FakeNormalTailTraceFlickNote",
        "FakeCriticalTailTraceFlickNote",
        "FakeNormalTailReleaseNote",
        "FakeCriticalTailReleaseNote",
        "FakeTransientHiddenTickNote",
        "FakeNormalTickNote",
        "FakeCriticalTickNote",
        "FakeAnchorNote",
        "FakeDamageNote",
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
    let mut entities = vec![entity("NormalTapNote", Some(0.0))];
    entities.extend(zero_names.iter().map(|name| entity(name, Some(0.0))));
    let result =
        extract_events_with_policy(&level(entities), false, ExtractionPolicy::Permissive).unwrap();
    assert_eq!(result.weighted_note_count, 1.0);
    assert_eq!(result.rank_weighted_note_count, 1.0);
    assert_eq!(result.events.len(), 1);
}

#[test]
fn all_flick_substitutions_preserve_base_rank_weight_and_drop_trace_slide_end() {
    let map: [(&str, f64, f64); 14] = [
        ("NormalTapNote", 1.0, 1.0),
        ("CriticalTapNote", 2.0, 3.0),
        ("NormalSlideEndNote", 1.0, 1.0),
        ("CriticalSlideEndNote", 2.0, 3.0),
        ("NormalTraceNote", 0.1, 1.0),
        ("CriticalTraceNote", 0.2, 3.0),
        ("NormalTraceSlideEndNote", 0.1, 0.0),
        ("CriticalTraceSlideEndNote", 0.2, 0.0),
        ("NormalTailTapNote", 1.0, 1.0),
        ("CriticalTailTapNote", 2.0, 3.0),
        ("NormalTailTraceNote", 0.1, 1.0),
        ("CriticalTailTraceNote", 0.2, 3.0),
        ("NormalTailReleaseNote", 1.0, 1.0),
        ("CriticalTailReleaseNote", 2.0, 3.0),
    ];
    for &(name, base, flick) in &map {
        let l = level(vec![
            entity("NormalTapNote", Some(1.0)),
            entity(name, Some(2.0)),
        ]);
        let result = extract_events_with_policy(&l, true, ExtractionPolicy::Permissive).unwrap();
        assert_close(result.rank_weighted_note_count, base + 1.0);
        assert_close(result.weighted_note_count, flick + 1.0);
        assert_eq!(
            result.events.len(),
            1 + usize::from(flick > 0.0),
            "{name} event count"
        );
        if flick > 0.0 {
            assert_close(
                result
                    .events
                    .iter()
                    .find(|e| e.archetype == name)
                    .unwrap()
                    .weight,
                flick,
            );
        }
    }
}

#[test]
fn bpm_fallback_duplicates_and_strict_timing_boundaries_are_locked() {
    let no_bpm = extract_events_with_policy(
        &level(vec![
            entity("NormalTapNote", Some(-4.0)),
            entity("NormalTapNote", Some(2.0)),
        ]),
        false,
        ExtractionPolicy::Permissive,
    )
    .unwrap();
    assert_eq!(
        no_bpm.events.iter().map(|e| e.time).collect::<Vec<_>>(),
        vec![0.0, 0.0]
    );
    let l = level(vec![
        bpm(0.0, 120.0),
        bpm(4.0, 60.0),
        bpm(4.0, 90.0),
        entity("NormalTapNote", Some(4.0)),
        entity("CriticalTapNote", Some(6.0)),
    ]);
    let x = extract_events_with_policy(&l, false, ExtractionPolicy::Permissive).unwrap();
    assert_eq!(
        x.events.iter().map(|e| e.source_entity).collect::<Vec<_>>(),
        vec![3, 4]
    );
    assert_close(x.events[0].time, 2.0);
    assert_close(x.events[1].time, 2.0 + 2.0 * 60.0 / 90.0);
    assert!(extract_events_with_policy(
        &level(vec![bpm(0.0, 0.0), entity("NormalTapNote", Some(1.0))]),
        false,
        ExtractionPolicy::Permissive
    )
    .unwrap_err()
    .to_string()
    .contains("invalid beat/BPM"));
}

#[test]
fn combo_skill_score_deltas_and_state_queries_cover_boundaries() {
    let mut entities = vec![bpm(0.0, 60.0), entity("Skill", Some(1.0))];
    entities.extend((0..205).map(|i| entity("NormalTapNote", Some(2.0 + i as f64))));
    let forecast = simulate(
        &level(entities),
        &ForecastConfig {
            team_power: 1000.0,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    let f101 = &forecast.frames[102];
    let f201 = &forecast.frames[202];
    assert_eq!(f101.combo, 101);
    assert_eq!(f201.combo, 201);
    assert!(f101.score_delta > 0.0 && f201.score_delta > 0.0);
    let skill = &forecast.frames[1];
    assert!(skill.skill_active);
    assert_eq!(skill.combo, 0);
    assert_eq!(skill.score, 0.0);
    assert_eq!(forecast.state_at(0.0).unwrap().combo, 0);
    assert!(forecast.state_at(forecast.frames[2].time).unwrap().combo < 1);
    assert_eq!(
        forecast
            .state_at(forecast.frames[2].time + 1e-9)
            .unwrap()
            .combo,
        1
    );
    assert!(forecast.state_at(f64::NAN).is_none());
    assert!(forecast.state_at(f64::INFINITY).is_none());
}

#[test]
fn skills_keep_feedback_overlap_and_disable_rules() {
    let l = level(vec![
        bpm(0.0, 60.0),
        entity("NormalTapNote", Some(1.0)),
        entity("Skill", Some(2.0)),
        entity("Skill", Some(4.0)),
        entity("NormalTapNote", Some(7.0)),
        entity("NormalTapNote", Some(9.0001)),
    ]);
    let on = simulate(
        &l,
        &ForecastConfig {
            team_power: 1000.0,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(on.frames[2].judgment, Some("PERFECT".into()));
    assert_eq!(on.frames[2].combo, 1);
    assert!(on.frames[4].skill_active); // activation at beat 4 covers beat 9 exactly
    assert!(!on.frames[5].skill_active);
    let off = simulate(
        &l,
        &ForecastConfig {
            team_power: 1000.0,
            level_rating: Some(5.0),
            chart_skills_enabled: false,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(!off.frames.iter().any(|f| f.skill_active));
    assert!(off.frames.iter().any(|f| f.skill_activation));
    assert_eq!(off.frames[3].score, on.frames[3].score);
}

#[test]
fn rating_precedence_config_errors_and_life_clamp_are_stable() {
    let mut l = level(vec![entity("NormalTapNote", Some(1.0))]);
    l.metadata = Some(json!({"rating":{"level":12.0,"value":10.0}}));
    let metadata = simulate(&l, &ForecastConfig::default()).unwrap();
    assert_eq!(metadata.level_rating, 12.0);
    assert_eq!(metadata.rating_source, RatingSource::LevelMetadata);
    let explicit = simulate(
        &l,
        &ForecastConfig {
            level_rating: Some(0.0),
            initial_life: 1200.0,
            minimum_life: 0.0,
            maximum_life: 1000.0,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(explicit.level_rating, 0.0);
    assert_eq!(explicit.rating_source, RatingSource::UserOverride);
    assert!(explicit.frames.iter().all(|f| f.life == 1000.0));
    let negative = simulate(
        &l,
        &ForecastConfig {
            team_power: -1.0,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(negative.frames[1].rank_code, 5.0);
    assert_eq!(negative.frames[1].score_progress, 0.0);
    for config in [
        ForecastConfig {
            team_power: f64::NAN,
            ..Default::default()
        },
        ForecastConfig {
            initial_life: f64::INFINITY,
            ..Default::default()
        },
        ForecastConfig {
            minimum_life: 2.0,
            maximum_life: 1.0,
            ..Default::default()
        },
        ForecastConfig {
            level_rating: Some(f64::NAN),
            ..Default::default()
        },
    ] {
        assert!(simulate(&l, &config).is_err());
    }
}

#[test]
fn malformed_and_unknown_entities_preserve_exact_error_and_diagnostic_behavior() {
    assert!(simulate(&level(vec![]), &ForecastConfig::default())
        .unwrap_err()
        .to_string()
        .contains("no scoring notes"));
    let non_string = level(vec![LevelEntity {
        archetype: json!(7),
        data: json!([]),
        extra: Default::default(),
    }]);
    assert_eq!(
        simulate(&non_string, &ForecastConfig::default())
            .unwrap_err()
            .to_string(),
        "LevelData entity 0 has a non-string archetype"
    );
    let missing = level(vec![LevelEntity {
        archetype: json!("NormalTapNote"),
        data: json!([{"name":"#X","value":0}]),
        extra: Default::default(),
    }]);
    assert_eq!(
        simulate(&missing, &ForecastConfig::default())
            .unwrap_err()
            .to_string(),
        "scoring entity 0 (NormalTapNote) is missing numeric #BEAT"
    );
    let bad_bpm = level(vec![entity("#BPM_CHANGE", None)]);
    assert_eq!(
        simulate(&bad_bpm, &ForecastConfig::default())
            .unwrap_err()
            .to_string(),
        "BPM entity 0 is missing numeric #BEAT"
    );
    let missing_bpm_value = level(vec![LevelEntity {
        archetype: json!("#BPM_CHANGE"),
        data: json!([{"name":"#BEAT","value":0.0}]),
        extra: Default::default(),
    }]);
    assert_eq!(
        simulate(&missing_bpm_value, &ForecastConfig::default())
            .unwrap_err()
            .to_string(),
        "BPM entity 0 is missing numeric #BPM"
    );
    let invalid_bpm = level(vec![bpm(0.0, -120.0), entity("NormalTapNote", Some(1.0))]);
    assert_eq!(
        simulate(&invalid_bpm, &ForecastConfig::default())
            .unwrap_err()
            .to_string(),
        "BPM entity 0 has invalid beat/BPM values"
    );
    let unknown = level(vec![
        entity("ZebraNote", None),
        entity("OddNote", Some(1.0)),
        entity("OddNote", None),
        entity("AlphaNote", Some(0.5)),
        entity("NormalTapNote", Some(2.0)),
    ]);
    let permissive =
        extract_events_with_policy(&unknown, false, ExtractionPolicy::Permissive).unwrap();
    assert_eq!(
        permissive
            .diagnostics
            .iter()
            .map(|d| d.archetype.as_str())
            .collect::<Vec<_>>(),
        vec!["AlphaNote", "OddNote", "ZebraNote"]
    );
    assert_eq!(permissive.diagnostics[0].entity_indices, vec![3]);
    assert!(permissive.diagnostics[0].potentially_scoring);
    assert_eq!(permissive.diagnostics[1].entity_indices, vec![1, 2]);
    assert!(permissive.diagnostics[1].potentially_scoring);
    assert_eq!(permissive.diagnostics[2].entity_indices, vec![0]);
    assert!(!permissive.diagnostics[2].potentially_scoring);
    assert_eq!(extract_events_with_policy(&unknown,false,ExtractionPolicy::Strict).unwrap_err().to_string(),
        "chart scoring is unsupported: beat-bearing archetype \"OddNote\" at entity 1 is not in Sono-Overlay's verified weight map");
}

#[test]
fn deterministic_seeded_sequence_has_locked_intermediate_snapshots() {
    let mut state = 0x5eed_cafe_d15c_a11eu64;
    let names = [
        "NormalTapNote",
        "CriticalTapNote",
        "NormalTraceNote",
        "CriticalFlickNote",
        "SingleHoldNote",
        "DoubleHoldNote",
        "NormalTailReleaseNote",
    ];
    let mut entities = vec![
        bpm(0.0, 128.0),
        entity("Skill", Some(4.0)),
        entity("Skill", Some(11.0)),
    ];
    for _ in 0..400 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let n = names[(state as usize) % names.len()];
        let beat = ((state >> 16) % 300) as f64 / 10.0;
        entities.push(entity(n, Some(beat)));
    }
    let l = level(entities);
    for mode in [ScoreMode::Standard, ScoreMode::Tournament] {
        for all_flick in [false, true] {
            let f = simulate(
                &l,
                &ForecastConfig {
                    team_power: 98765.25,
                    level_rating: Some(17.25),
                    score_mode: mode,
                    all_flick,
                    ..Default::default()
                },
            )
            .unwrap();
            let expected_fingerprint = match (mode, all_flick) {
                (ScoreMode::Standard, false) => 11_906_118_049_139_395_791,
                (ScoreMode::Standard, true) => 2_994_244_760_767_496_236,
                (ScoreMode::Tournament, false) => 5_699_274_003_246_637_411,
                (ScoreMode::Tournament, true) => 5_699_274_003_246_637_411,
            };
            assert_eq!(forecast_fingerprint(&f), expected_fingerprint);

            assert_eq!(f.frames.len(), f.events.len() + 1);
            assert_eq!(
                f.supported_notes,
                f.events.iter().filter(|e| !e.skill_activation).count()
            );
            assert!(f.frames.windows(2).all(|p| p[0].time <= p[1].time));
            assert_eq!(f.frames.last().unwrap().combo, f.supported_notes as i64);
        }
    }
}

#[test]
fn real_baumkuchen_fixture_baseline_samples_are_reproducible() {
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    if !path.is_file() {
        skip_report::report_skip(
            "real_baumkuchen_fixture_baseline_samples_are_reproducible",
            &format!("missing fixture {}", path.display()),
        );
        return;
    }
    let chart = load_level(&path).unwrap();
    let f = simulate(
        &chart,
        &ForecastConfig {
            team_power: 250_000.0,
            level_rating: Some(13.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(f.supported_notes > 100);

    assert_eq!(f.frames.len(), f.events.len() + 1);
    let hidden_tick = f
        .events
        .iter()
        .find(|event| event.source_entity == 467)
        .expect("Baumkuchen entity 467 is the sixth scoring event");
    assert_eq!(hidden_tick.archetype, "TransientHiddenTickNote");
    assert_close(hidden_tick.beat, 5.5);
    assert_close(hidden_tick.time, 2.64);
    assert!(hidden_tick.time < 2.64);

    let previous_float = f64::from_bits(hidden_tick.time.to_bits() - 1);
    let next_float = f64::from_bits(hidden_tick.time.to_bits() + 1);
    assert_eq!(f.state_at(previous_float).unwrap().combo, 5);
    assert_eq!(f.state_at(hidden_tick.time).unwrap().combo, 5);
    assert_eq!(f.state_at(next_float).unwrap().combo, 6);
    assert_eq!(f.state_at(2.64).unwrap().combo, 6);
}

#[test]
fn rank_thresholds_ties_even_and_fractional_deltas_are_locked() {
    let thresholds: [(f64, f64, f64); 5] = [
        (20_000.0, 1.0, 746.0 / 1650.0),
        (400_000.0, 2.0, 990.0 / 1650.0),
        (840_000.0, 3.0, 1234.0 / 1650.0),
        (1_040_000.0, 4.0, 1478.0 / 1650.0),
        (1_200_000.0, 4.0, 1.0),
    ];
    for (threshold, code, progress) in thresholds {
        let make = |score: f64| {
            simulate(
                &level(vec![entity("NormalTapNote", Some(1.0))]),
                &ForecastConfig {
                    team_power: score / 4.0,
                    level_rating: Some(5.0),
                    ..Default::default()
                },
            )
            .unwrap()
            .frames[1]
                .clone()
        };
        let at = make(threshold);
        assert_eq!(at.rank_code, code, "threshold {threshold}");
        assert_close(at.score_progress, progress);
        let below = make(threshold - 4.0);
        if threshold == 20_000.0 {
            assert_eq!(below.rank_code, 5.0);
        } else {
            assert!(below.rank_code <= code, "below {threshold}");
        }
        let above = make(threshold + 4.0);
        assert!(above.rank_code >= code, "above {threshold}");
    }
    let even_down = simulate(
        &level(vec![entity("NormalTapNote", Some(1.0))]),
        &ForecastConfig {
            team_power: 0.125,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(even_down.frames[1].score, 0.0);
    assert_eq!(even_down.frames[1].score_delta, 0.0);
    let even_up = simulate(
        &level(vec![entity("NormalTapNote", Some(1.0))]),
        &ForecastConfig {
            team_power: 0.375,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(even_up.frames[1].score, 2.0);
    assert_eq!(even_up.frames[1].score_delta, 1.0);
}

#[test]
fn tournament_rank_boundaries_use_base_weight_count() {
    let l = level(
        (0..10)
            .map(|i| entity("NormalTapNote", Some(i as f64)))
            .collect(),
    );
    let f = simulate(
        &l,
        &ForecastConfig {
            score_mode: ScoreMode::Tournament,
            all_flick: true,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f.weighted_note_count, 10.0);
    assert_eq!(f.rank_weighted_note_count, 10.0);
    assert_eq!(f.frames[3].rank_code, 4.0); // score 9 reaches S threshold 8
    assert_eq!(f.frames[4].rank_code, 4.0); // score 12 reaches S threshold 8
    assert_eq!(f.frames[5].rank_code, 4.0);
    assert_eq!(f.frames[6].rank_code, 4.0); // S threshold 8
    assert_eq!(f.frames[8].rank_code, 4.0); // border threshold 10
    assert_eq!(f.frames[10].rank_code, 4.0); // border threshold 10
}

#[test]
fn empty_and_non_array_positive_entities_count_weight_without_events() {
    for data in [json!([]), json!({"not":"an array"})] {
        let entity = LevelEntity {
            archetype: json!("NormalTapNote"),
            data,
            extra: Default::default(),
        };
        let extracted =
            extract_events_with_policy(&level(vec![entity]), false, ExtractionPolicy::Permissive)
                .unwrap();
        assert_eq!(extracted.weighted_note_count, 1.0);
        assert_eq!(extracted.rank_weighted_note_count, 1.0);
        assert!(extracted.events.is_empty());
        assert_eq!(extracted.ignored_entities, 1);
    }
    let duplicate_beat = LevelEntity {
        archetype: json!("NormalTapNote"),
        data: json!([
            {"name":"#BEAT","value":"bad"},{"name":"#BEAT","value":2.0}
        ]),
        extra: Default::default(),
    };
    let duplicate = extract_events_with_policy(
        &level(vec![duplicate_beat]),
        false,
        ExtractionPolicy::Permissive,
    )
    .unwrap();
    assert_eq!(duplicate.events[0].beat, 2.0);
}

#[test]
fn finite_extreme_configuration_reports_score_overflow_without_panicking() {
    let l = level(vec![entity("NormalTapNote", Some(1.0))]);
    let error = simulate(
        &l,
        &ForecastConfig {
            team_power: f64::MAX,
            level_rating: Some(f64::MAX),
            ..Default::default()
        },
    )
    .unwrap_err();
    assert_eq!(
        error.to_string(),
        "Sono-Overlay forecast produced a non-finite score"
    );
}

#[test]
fn metadata_paths_direct_numeric_fallback_and_nonfinite_fallback_are_locked() {
    for (metadata, expected) in [
        (json!({"rating":9.0}), 9.0),
        (json!({"rating":{"level":12.0,"value":8.0}}), 12.0),
        (json!({"rating":{"value":11.0}}), 11.0),
    ] {
        let mut l = level(vec![entity("NormalTapNote", Some(1.0))]);
        l.metadata = Some(metadata);
        let result = simulate(&l, &ForecastConfig::default()).unwrap();
        assert_eq!(result.level_rating, expected);
        assert_eq!(result.rating_source, RatingSource::LevelMetadata);
    }
    let mut l = level(vec![entity("NormalTapNote", Some(1.0))]);
    l.metadata = Some(json!({"rating":{"level":null,"value":null}}));
    let fallback = simulate(&l, &ForecastConfig::default()).unwrap();
    assert_eq!(fallback.level_rating, 0.0);
    assert_eq!(fallback.rating_source, RatingSource::DefaultZero);

    for metadata in [json!({"level":17.0}), json!({"value":22.0})] {
        let mut l = level(vec![entity("NormalTapNote", Some(1.0))]);
        l.metadata = Some(metadata);
        let fallback = simulate(&l, &ForecastConfig::default()).unwrap();
        assert_eq!(fallback.level_rating, 0.0);
        assert_eq!(fallback.rating_source, RatingSource::DefaultZero);
    }
}

#[test]
fn standard_rank_rating_clamps_match_at_both_extremes() {
    let l = level(vec![entity("NormalTapNote", Some(1.0))]);
    let low = simulate(
        &l,
        &ForecastConfig {
            team_power: 100_000.0 / 0.975,
            level_rating: Some(0.0),
            ..Default::default()
        },
    )
    .unwrap();
    let floor = simulate(
        &l,
        &ForecastConfig {
            team_power: 100_000.0,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(low.frames[1].score, floor.frames[1].score);
    assert_eq!(low.frames[1].rank_code, floor.frames[1].rank_code);
    assert_close(low.frames[1].score_progress, floor.frames[1].score_progress);
    let high = simulate(
        &l,
        &ForecastConfig {
            team_power: 100_000.0,
            level_rating: Some(100.0),
            ..Default::default()
        },
    )
    .unwrap();
    let ceiling = simulate(
        &l,
        &ForecastConfig {
            team_power: 100_000.0 * 1.475 / 1.175,
            level_rating: Some(40.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(high.frames[1].score, ceiling.frames[1].score);
    assert_eq!(high.frames[1].rank_code, ceiling.frames[1].rank_code);
    assert_close(
        high.frames[1].score_progress,
        ceiling.frames[1].score_progress,
    );
}

#[test]
fn overlapping_skill_expiry_and_same_time_source_order_are_locked() {
    let overlap = level(vec![
        bpm(0.0, 60.0),
        entity("Skill", Some(1.0)),
        entity("Skill", Some(4.0)),
        entity("NormalTapNote", Some(9.0)),
        entity("NormalTapNote", Some(9.0001)),
    ]);
    let f = simulate(
        &overlap,
        &ForecastConfig {
            team_power: 1000.0,
            level_rating: Some(5.0),
            ..Default::default()
        },
    )
    .unwrap();
    assert!(f.frames[3].skill_active);
    assert!(!f.frames[4].skill_active);
    assert_eq!(f.frames[3].score_delta, 4000.0);
    assert_eq!(f.frames[4].score_delta, 2000.0);
    let skill_first = level(vec![
        bpm(0.0, 60.0),
        entity("Skill", Some(2.0)),
        entity("NormalTapNote", Some(2.0)),
    ]);
    let note_first = level(vec![
        bpm(0.0, 60.0),
        entity("NormalTapNote", Some(2.0)),
        entity("Skill", Some(2.0)),
    ]);
    let cfg = ForecastConfig {
        team_power: 1000.0,
        level_rating: Some(5.0),
        ..Default::default()
    };
    let a = simulate(&skill_first, &cfg).unwrap();
    let b = simulate(&note_first, &cfg).unwrap();
    assert_eq!(a.frames[1].source_entity, Some(1));
    assert_eq!(a.frames[2].source_entity, Some(2));
    assert_eq!(b.frames[1].source_entity, Some(1));
    assert_eq!(b.frames[2].source_entity, Some(2));
    assert_eq!(a.frames[2].score_delta, 8000.0);
    assert_eq!(b.frames[1].score_delta, 4000.0);
}

#[test]
fn unusual_bpm_values_have_baseline_errors_and_timing() {
    let before = level(vec![
        bpm(-2.0, 60.0),
        entity("NormalTapNote", Some(-3.0)),
        entity("NormalTapNote", Some(-2.0)),
        entity("NormalTapNote", Some(0.0)),
    ]);
    let result = extract_events_with_policy(&before, false, ExtractionPolicy::Permissive).unwrap();
    assert_eq!(
        result.events.iter().map(|e| e.time).collect::<Vec<_>>(),
        vec![-1.0, 0.0, 2.0]
    );
    for value in [0.0, -60.0] {
        assert_eq!(
            extract_events_with_policy(
                &level(vec![bpm(0.0, value), entity("NormalTapNote", Some(1.0))]),
                false,
                ExtractionPolicy::Permissive
            )
            .unwrap_err()
            .to_string(),
            "BPM entity 0 has invalid beat/BPM values"
        );
    }
    let huge = level(vec![
        bpm(0.0, f64::MIN_POSITIVE),
        entity("NormalTapNote", Some(f64::MAX)),
    ]);
    assert_eq!(
        extract_events_with_policy(&huge, false, ExtractionPolicy::Permissive)
            .unwrap_err()
            .to_string(),
        "note entity 1 resolved to an invalid time"
    );
}

#[test]
fn multiple_negative_bpm_changes_and_pre_first_note_match_baseline() {
    let chart = level(vec![
        bpm(-4.0, 120.0),
        bpm(-2.0, 60.0),
        bpm(2.0, 120.0),
        entity("NormalTapNote", Some(-5.0)),
        entity("NormalTapNote", Some(-4.0)),
        entity("NormalTapNote", Some(-3.0)),
        entity("NormalTapNote", Some(-2.0)),
        entity("NormalTapNote", Some(-1.0)),
        entity("NormalTapNote", Some(0.0)),
        entity("NormalTapNote", Some(2.0)),
        entity("NormalTapNote", Some(3.0)),
    ]);
    let result = extract_events_with_policy(&chart, false, ExtractionPolicy::Permissive).unwrap();
    assert_eq!(
        result
            .events
            .iter()
            .map(|event| event.source_entity)
            .collect::<Vec<_>>(),
        (3..11).collect::<Vec<_>>()
    );
    let times = result
        .events
        .iter()
        .map(|event| event.time)
        .collect::<Vec<_>>();
    let expected = [0.0, 0.0, 0.5, 1.0, 2.0, 3.0, 5.0, 5.5];
    for (actual, expected) in times.into_iter().zip(expected) {
        assert_close(actual, expected);
    }
}

#[test]
fn positive_first_bpm_anchor_matches_single_and_multiple_change_baseline() {
    let single = level(vec![
        bpm(2.0, 120.0),
        entity("NormalTapNote", Some(1.0)),
        entity("NormalTapNote", Some(2.0)),
        entity("NormalTapNote", Some(3.0)),
    ]);
    let single = extract_events_with_policy(&single, false, ExtractionPolicy::Permissive).unwrap();
    for (event, expected) in single.events.iter().zip([-0.5, 0.0, 0.5]) {
        assert_close(event.time, expected);
    }

    let multiple = level(vec![
        bpm(2.0, 120.0),
        bpm(4.0, 60.0),
        entity("NormalTapNote", Some(1.0)),
        entity("NormalTapNote", Some(2.0)),
        entity("NormalTapNote", Some(3.0)),
        entity("NormalTapNote", Some(4.0)),
        entity("NormalTapNote", Some(5.0)),
    ]);
    let multiple =
        extract_events_with_policy(&multiple, false, ExtractionPolicy::Permissive).unwrap();
    for (event, expected) in multiple.events.iter().zip([0.0, 0.0, 0.5, 1.0, 2.0]) {
        assert_close(event.time, expected);
    }
}

#[test]
fn tournament_exact_progress_thresholds_use_base_count() {
    let l = level(
        (0..15)
            .map(|i| entity("NormalTapNote", Some(i as f64)))
            .collect(),
    );
    let f = simulate(
        &l,
        &ForecastConfig {
            score_mode: ScoreMode::Tournament,
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(f.rank_weighted_note_count, 15.0);
    assert_eq!(f.frames[2].score, 6.0);
    assert_eq!(f.frames[2].rank_code, 1.0);
    assert_close(f.frames[2].score_progress, 746.0 / 1650.0f64);
    assert_eq!(f.frames[3].score, 9.0);
    assert_eq!(f.frames[3].rank_code, 3.0);
    assert_close(f.frames[3].score_progress, 1234.0 / 1650.0f64);
    assert_eq!(f.frames[4].score, 12.0);
    assert_eq!(f.frames[4].rank_code, 4.0);
    assert_close(f.frames[4].score_progress, 1478.0 / 1650.0f64);
    assert_eq!(f.frames[5].score, 15.0);
    assert_eq!(f.frames[5].score_progress, 1.0);
}
fn forecast_fingerprint(f: &renderer::sono_overlay_scoring::Forecast) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    let mut mix = |value: u64| {
        hash ^= value;
        hash = hash.wrapping_mul(0x100000001b3);
    };
    for frame in &f.frames {
        mix(frame.score as i64 as u64);
        mix(frame.score_delta as i64 as u64);
        mix(frame.combo as u64);
        mix(frame.rank_code as u64);
        mix(u64::from(frame.skill_active));
        mix(frame.source_entity.map_or(u64::MAX, |i| i as u64));
        mix(frame.archetype.as_ref().map_or(0, |s| s.len() as u64));
    }
    hash
}
