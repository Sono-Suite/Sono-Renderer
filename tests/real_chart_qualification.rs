//! Explicit, fixture-backed Phase 4 qualification. Unlike opportunistic unit
//! fixtures, every chart and its engine are required inputs for this test.
use renderer::{
    formats,
    offline::hash_draw_commands,
    sono_overlay_scoring::{simulate, ForecastConfig},
    watch_runtime::WatchRuntime,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

const NEXT: &str = "TestingSuite/Next Sekai Engine";
const CHARTS: &[(&str, &str, &str)] = &[
    (
        "baumkuchen",
        "levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
    (
        "displayholic",
        "levels/ABM - DISPLAYHOLIC/displayholic full.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
    (
        "horizon_dreamer",
        "../Horizon/dreamer.json.gz",
        "../Horizon/Horizon.zip",
    ),
    (
        "armageddon",
        "levels/Touhou - ARMAGEDDON/Armageddon.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
    (
        "larp_64x",
        "levels/larp 64x/larp 64x.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
    (
        "exorcist",
        "levels/exorcist/exorcist.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
    (
        "bike",
        "levels/bike/bike.json.gz",
        "engine/Next Sekai Engine.zip",
    ),
];

fn run_chart(name: &str, level_path: &Path, engine_path: &Path) -> Value {
    eprintln!("qualifying {name}: loading chart and engine");
    assert!(
        level_path.is_file(),
        "required {name} chart fixture missing: {}",
        level_path.display()
    );
    assert!(
        engine_path.is_file(),
        "required {name} engine fixture missing: {}",
        engine_path.display()
    );
    let level = formats::load_level(level_path).unwrap_or_else(|e| panic!("load {name}: {e:#}"));
    let forecast = simulate(&level, &ForecastConfig::default())
        .unwrap_or_else(|e| panic!("score {name}: {e:#}"));
    let package = formats::load_engine(engine_path)
        .unwrap_or_else(|e| panic!("load engine for {name}: {e:#}"));
    let mut runtime = WatchRuntime::new(&package.watch, &level)
        .unwrap_or_else(|e| panic!("Watch runtime {name}: {e:#}"));
    runtime.bind_engine_rom(&package.rom).unwrap();
    runtime
        .bind_engine_option_defaults(&package.configuration)
        .unwrap();
    runtime
        .bind_engine_ui_configuration(&package.configuration)
        .unwrap();
    let first_report = runtime.frame(0.0).unwrap();
    eprintln!("qualifying {name}: Watch frame 0 complete");
    let second_report = runtime.frame(1.0).unwrap();
    let reports = [first_report, second_report];
    let first = serde_json::to_value(&reports[0]).unwrap();
    let mut replay = WatchRuntime::new(&package.watch, &level).unwrap();
    replay.bind_engine_rom(&package.rom).unwrap();
    replay
        .bind_engine_option_defaults(&package.configuration)
        .unwrap();
    replay
        .bind_engine_ui_configuration(&package.configuration)
        .unwrap();
    let replay_first = replay.frame(0.0).unwrap();
    eprintln!("qualifying {name}: replay frame 0 complete");
    let replay_second = replay.frame(1.0).unwrap();
    let replay_reports = [replay_first, replay_second];
    assert_eq!(
        first,
        serde_json::to_value(&replay_reports[0]).unwrap(),
        "{name} frame 0 nondeterministic"
    );
    assert_eq!(
        hash_draw_commands(&reports[1].display_list),
        hash_draw_commands(&replay_reports[1].display_list),
        "{name} draw list nondeterministic"
    );
    json!({
        "name": name,
        "fixture": level_path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap().to_string_lossy().replace('\\', "/"),
        "engine": engine_path.strip_prefix(env!("CARGO_MANIFEST_DIR")).unwrap().to_string_lossy().replace('\\', "/"),
        "entities": level.entities.len(),
        "scoring": {"supported_notes": forecast.supported_notes, "weighted_note_count": forecast.weighted_note_count, "events": forecast.events.len(), "frames": forecast.frames.len(), "diagnostics": forecast.diagnostics.len()},
        "frames": reports.iter().map(|r| {
            let state = forecast.state_at(r.timeline.unwrap_or(0.0));
            json!({"time":r.timeline,"callbacks":r.callbacks.len(),"evaluations":r.vm_evaluations,"functions":r.function_counts,"draw_hash":hash_draw_commands(&r.display_list),"draws":r.display_list.sprites.len(),"audio_events":r.audio_events.len(),"particles":r.particle_events.len(),"score_state":state.map(|s| json!({"score":s.score,"combo":s.combo,"life":s.life,"judgment":s.judgment,"score_progress":s.score_progress}))})
        }).collect::<Vec<_>>()
    })
}

#[test]
#[ignore = "explicit local real-chart qualification; requires all seven engine and level fixtures"]
fn seven_real_charts_watch_scoring_and_determinism_qualification() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut results = Vec::new();
    for &(name, chart, engine) in CHARTS {
        results.push(run_chart(
            name,
            &root.join(NEXT).join(chart),
            &root.join(NEXT).join(engine),
        ));
    }
    let output = root.join("target/real-chart-qualification/artifact.json");
    fs::create_dir_all(output.parent().unwrap()).unwrap();
    fs::write(
        &output,
        serde_json::to_vec_pretty(&json!({"schema":1,"charts":results})).unwrap(),
    )
    .unwrap();
    eprintln!("real chart qualification artifact: {}", output.display());
}
