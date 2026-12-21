use renderer::formats::{load_level, LevelData, LevelEntity};
use renderer::sono_overlay_scoring::{simulate, Forecast, ForecastConfig, ForecastFrame};
use serde_json::{json, Value};
use std::hint::black_box;
use std::mem::size_of;
use std::path::PathBuf;
use std::time::Instant;

const TRIALS: usize = 7;
const WARMUPS: usize = 2;
const QUERIES_PER_MIX: usize = 512;
const MIN_LINEAR_SPEEDUP: f64 = 4.0;
const MAX_100K_TO_10K_SCALING: f64 = 3.5;
const LINEAR_MUTANT_ENV: &str = "SONO_STATE_AT_LINEAR_MUTANT";

#[derive(Clone, Copy, Eq, PartialEq)]
enum QueryMix {
    Sequential,
    DeterministicRandom,
    EventBoundaries,
    RepeatedSeek,
    EdgeCases,
}

impl QueryMix {
    fn name(self) -> &'static str {
        match self {
            Self::Sequential => "sequential",
            Self::DeterministicRandom => "deterministic_random",
            Self::EventBoundaries => "event_boundaries",
            Self::RepeatedSeek => "repeated_seek",
            Self::EdgeCases => "edge_cases",
        }
    }
}

fn linear_scan(forecast: &Forecast, time: f64) -> Option<&ForecastFrame> {
    if !time.is_finite() || forecast.frames.is_empty() {
        return None;
    }
    forecast
        .frames
        .iter()
        .take_while(|frame| frame.time < time)
        .last()
        .or_else(|| (time == 0.0).then(|| &forecast.frames[0]))
}

fn previous_float(value: f64) -> f64 {
    if value == 0.0 {
        return -f64::from_bits(1);
    }
    if value > 0.0 {
        f64::from_bits(value.to_bits() - 1)
    } else {
        f64::from_bits(value.to_bits() + 1)
    }
}

fn next_float(value: f64) -> f64 {
    if value == 0.0 {
        return f64::from_bits(1);
    }
    if value > 0.0 {
        f64::from_bits(value.to_bits() + 1)
    } else {
        f64::from_bits(value.to_bits() - 1)
    }
}

fn query_mix(forecast: &Forecast, mix: QueryMix, seed: u64) -> Vec<f64> {
    let last = forecast
        .frames
        .last()
        .map_or(1.0, |frame| frame.time.max(1.0));
    match mix {
        QueryMix::Sequential => (0..QUERIES_PER_MIX)
            .map(|index| last * (index as f64) / ((QUERIES_PER_MIX - 1) as f64))
            .collect(),
        QueryMix::DeterministicRandom => {
            let mut state = seed;
            (0..QUERIES_PER_MIX)
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    (state as f64 / u64::MAX as f64) * last
                })
                .collect()
        }
        QueryMix::EventBoundaries => {
            let mut queries = Vec::with_capacity(QUERIES_PER_MIX * 3);
            let step = (forecast.frames.len() / QUERIES_PER_MIX).max(1);
            for frame in forecast.frames.iter().step_by(step).take(QUERIES_PER_MIX) {
                queries.push(previous_float(frame.time));
                queries.push(frame.time);
                queries.push(next_float(frame.time));
            }
            queries
        }
        QueryMix::RepeatedSeek => {
            let frame_count = forecast.frames.len();
            (0..QUERIES_PER_MIX)
                .map(|index| {
                    let slot = (index % 64) * (frame_count - 1) / 63;
                    forecast.frames[slot].time
                })
                .collect()
        }
        QueryMix::EdgeCases => {
            let first = forecast.frames[0].time;
            let last = forecast.frames.last().unwrap().time;
            vec![
                f64::NEG_INFINITY,
                -1.0,
                previous_float(first),
                -0.0,
                0.0,
                next_float(first),
                previous_float(last),
                last,
                next_float(last),
                f64::INFINITY,
                f64::NAN,
            ]
        }
    }
}

fn verify_exact_semantics(forecast: &Forecast, queries: &[f64]) -> u64 {
    let mut expected_checksum = None;
    for _ in 0..3 {
        let mut checksum = 0_u64;
        for &time in queries {
            let expected = linear_scan(forecast, time);
            let actual = forecast.state_at(time);
            let same_frame = match (expected, actual) {
                (Some(expected), Some(actual)) => std::ptr::eq(expected, actual),
                (None, None) => true,
                _ => false,
            };
            assert!(
                same_frame,
                "state_at disagrees with linear reference at {time:?}"
            );
            if let Some(frame) = actual {
                checksum = checksum.wrapping_add(
                    frame.source_entity.unwrap_or(usize::MAX) as u64
                        ^ frame.combo as u64
                        ^ frame.score as u64,
                );
            }
        }
        if let Some(expected) = expected_checksum {
            assert_eq!(checksum, expected, "repeated seek checksum changed");
        } else {
            expected_checksum = Some(checksum);
        }
    }
    expected_checksum.unwrap_or(0)
}

fn time_queries(
    forecast: &Forecast,
    queries: &[f64],
    lookup: fn(&Forecast, f64) -> Option<&ForecastFrame>,
) -> (f64, u64) {
    let start = Instant::now();
    let mut checksum = 0_u64;
    for &time in queries {
        if let Some(frame) = black_box(lookup(black_box(forecast), black_box(time))) {
            checksum = checksum.wrapping_add(
                frame.source_entity.unwrap_or(usize::MAX) as u64
                    ^ frame.combo as u64
                    ^ frame.score as u64,
            );
        }
    }
    let nanos_per_query = start.elapsed().as_nanos() as f64 / queries.len() as f64;
    (nanos_per_query, checksum)
}

fn measure_pair(
    forecast: &Forecast,
    queries: &[f64],
    candidate_lookup: fn(&Forecast, f64) -> Option<&ForecastFrame>,
) -> (Vec<f64>, Vec<f64>) {
    for _ in 0..WARMUPS {
        let (_, fast_checksum) = time_queries(forecast, queries, candidate_lookup);
        let (_, linear_checksum) = time_queries(forecast, queries, linear_scan);
        assert_eq!(fast_checksum, linear_checksum);
    }
    let mut fast_samples = Vec::with_capacity(TRIALS);
    let mut linear_samples = Vec::with_capacity(TRIALS);
    for trial in 0..TRIALS {
        let (fast, fast_checksum, linear, linear_checksum) = if trial % 2 == 0 {
            let (fast, fast_checksum) = time_queries(forecast, queries, candidate_lookup);
            let (linear, linear_checksum) = time_queries(forecast, queries, linear_scan);
            (fast, fast_checksum, linear, linear_checksum)
        } else {
            let (linear, linear_checksum) = time_queries(forecast, queries, linear_scan);
            let (fast, fast_checksum) = time_queries(forecast, queries, candidate_lookup);
            (fast, fast_checksum, linear, linear_checksum)
        };
        assert_eq!(fast_checksum, linear_checksum, "trial {trial} checksum");
        fast_samples.push(fast);
        linear_samples.push(linear);
    }
    (fast_samples, linear_samples)
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    sorted[sorted.len() / 2]
}

fn estimate_retained_storage(forecast: &Forecast) -> usize {
    let frames = forecast.frames.capacity() * size_of::<ForecastFrame>()
        + forecast
            .frames
            .iter()
            .map(|frame| {
                frame.archetype.as_ref().map_or(0, String::capacity)
                    + frame.judgment.as_ref().map_or(0, String::capacity)
            })
            .sum::<usize>();
    let events = forecast.events.capacity()
        * size_of::<renderer::sono_overlay_scoring::NoteEvent>()
        + forecast
            .events
            .iter()
            .map(|event| event.archetype.capacity())
            .sum::<usize>();
    let diagnostics = forecast.diagnostics.capacity()
        * size_of::<renderer::sono_overlay_scoring::ScoringDiagnostic>()
        + forecast
            .diagnostics
            .iter()
            .map(|diagnostic| {
                diagnostic.archetype.capacity()
                    + diagnostic.entity_indices.capacity() * size_of::<usize>()
            })
            .sum::<usize>();
    frames + events + diagnostics
}

fn build_synthetic(note_count: usize) -> LevelData {
    let mut entities = Vec::with_capacity(note_count + 1);
    entities.push(LevelEntity {
        archetype: json!("#BPM_CHANGE"),
        data: json!([
            {"name":"#BEAT", "value":0.0},
            {"name":"#BPM", "value":120.0}
        ]),
        extra: Default::default(),
    });
    for index in 0..note_count {
        entities.push(LevelEntity {
            archetype: Value::String("NormalTapNote".into()),
            data: json!([{ "name":"#BEAT", "value":(index as f64) * 0.125 }]),
            extra: Default::default(),
        });
    }
    LevelData {
        bgm_offset: None,
        entities,
        metadata: None,
        extra: Default::default(),
    }
}

fn simulate_level(level: &LevelData) -> Forecast {
    simulate(
        level,
        &ForecastConfig {
            team_power: 250_000.0,
            level_rating: Some(13.0),
            ..ForecastConfig::default()
        },
    )
    .expect("benchmark forecast must simulate")
}

fn workload_samples(
    name: &str,
    forecast: &Forecast,
    output: &mut serde_json::Map<String, Value>,
    candidate_lookup: fn(&Forecast, f64) -> Option<&ForecastFrame>,
) {
    assert!(
        !forecast.frames.is_empty(),
        "{name}: forecast has no states"
    );
    let mixes = [
        QueryMix::Sequential,
        QueryMix::DeterministicRandom,
        QueryMix::EventBoundaries,
        QueryMix::RepeatedSeek,
        QueryMix::EdgeCases,
    ];
    for (index, mix) in mixes.into_iter().enumerate() {
        let queries = query_mix(forecast, mix, 0x8f3a_9b27_d104_65c1 ^ index as u64);
        verify_exact_semantics(forecast, &queries);
        let (fast, linear) = measure_pair(forecast, &queries, candidate_lookup);
        let fast_median = median(&fast);
        let linear_median = median(&linear);
        let speedup = linear_median / fast_median;
        output.insert(
            format!("{name}_{}_state_at_ns_per_query", mix.name()),
            json!(fast),
        );
        output.insert(
            format!("{name}_{}_linear_scan_ns_per_query", mix.name()),
            json!(linear),
        );
        if name == "synthetic_100k" && mix == QueryMix::RepeatedSeek {
            assert!(
                speedup >= MIN_LINEAR_SPEEDUP,
                "linear-scan mutant control was not separated from state_at: {speedup:.2}x < {MIN_LINEAR_SPEEDUP:.2}x"
            );
        }
    }
}

#[test]
#[ignore = "release-only scoring lookup benchmark; requires the checked-in Baumkuchen chart fixture"]
fn scoring_state_at_release_benchmark() {
    assert!(!cfg!(debug_assertions), "run with cargo test --release");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let chart_path = root.join(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    assert!(
        chart_path.is_file(),
        "required chart fixture missing: {}",
        chart_path.display()
    );

    let mut samples = serde_json::Map::new();
    let mut workload_metadata = serde_json::Map::new();
    let chart = load_level(&chart_path).expect("Baumkuchen chart fixture must load");
    let real = simulate_level(&chart);
    let candidate_lookup = if std::env::var_os(LINEAR_MUTANT_ENV).is_some() {
        eprintln!("mutation check active: candidate lookups use the linear-scan mutant");
        linear_scan as fn(&Forecast, f64) -> Option<&ForecastFrame>
    } else {
        Forecast::state_at
    };
    workload_metadata.insert(
        "baumkuchen".into(),
        json!({
            "fixture": "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
            "notes": real.supported_notes,
            "events": real.events.len(),
            "frames": real.frames.len(),
            "estimated_retained_forecast_bytes": estimate_retained_storage(&real),
        }),
    );
    workload_samples("baumkuchen", &real, &mut samples, candidate_lookup);

    for (name, note_count) in [("synthetic_10k", 10_000), ("synthetic_100k", 100_000)] {
        let forecast = simulate_level(&build_synthetic(note_count));
        assert_eq!(forecast.supported_notes, note_count, "{name} note count");
        workload_metadata.insert(
            name.into(),
            json!({
                "notes": forecast.supported_notes,
                "events": forecast.events.len(),
                "frames": forecast.frames.len(),
                "estimated_retained_forecast_bytes": estimate_retained_storage(&forecast),
            }),
        );
        workload_samples(name, &forecast, &mut samples, candidate_lookup);
    }

    let result = json!({
        "workload": "Sono-Overlay Forecast::state_at release lookup qualification",
        "configuration": {
            "profile": "release",
            "trials_per_mix": TRIALS,
            "warmups_per_mix": WARMUPS,
            "query_mixes": ["sequential", "deterministic_random", "event_boundaries", "repeated_seek", "edge_cases"],
            "queries_per_mix": QUERIES_PER_MIX,
            "correctness": "exact frame identity against a linear reference, repeated three times per query mix",
            "linear_scan_mutant_min_speedup": MIN_LINEAR_SPEEDUP,
            "linear_mutation_check_active": std::env::var_os(LINEAR_MUTANT_ENV).is_some(),
            "synthetic_100k_vs_10k_max_state_at_scaling": MAX_100K_TO_10K_SCALING,
            "workloads": workload_metadata,
            "memory_note": "retained Forecast Vec capacities plus owned String and diagnostic-index capacities; excludes allocator metadata, stack, temporary construction peaks, and unrelated process memory",
        },
        "samples": samples,
    });

    let ten_k = samples_median(&result, "synthetic_10k_repeated_seek_state_at_ns_per_query");
    let hundred_k = samples_median(
        &result,
        "synthetic_100k_repeated_seek_state_at_ns_per_query",
    );
    let scaling = hundred_k / ten_k;
    assert!(
        scaling <= MAX_100K_TO_10K_SCALING,
        "state_at scaling exceeded gate: 100k/10k = {scaling:.2}x > {MAX_100K_TO_10K_SCALING:.2}x"
    );

    let output_path = root.join("target/test-harness/scoring-state-at-samples.json");
    std::fs::create_dir_all(output_path.parent().unwrap())
        .expect("create benchmark report directory");
    std::fs::write(
        &output_path,
        serde_json::to_vec_pretty(&result).expect("serialize benchmark samples"),
    )
    .expect("write benchmark sample data");
    eprintln!(
        "release scoring benchmark samples: {}",
        output_path.display()
    );
    eprintln!("linear mutant gate: {MIN_LINEAR_SPEEDUP:.2}x; 100k/10k scaling: {scaling:.2}x");
}

fn samples_median(result: &Value, metric: &str) -> f64 {
    let values = result["samples"][metric]
        .as_array()
        .unwrap_or_else(|| panic!("missing benchmark metric {metric}"));
    let mut values = values
        .iter()
        .map(|value| value.as_f64().expect("finite numeric sample"))
        .collect::<Vec<_>>();
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}
