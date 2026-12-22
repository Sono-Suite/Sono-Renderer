//! Explicit, fixture-backed Phase 4 qualification. Unlike opportunistic unit
//! fixtures, every chart and its engine are required inputs for this test.
use renderer::{
    formats,
    offline::{hash_draw_commands, hash_rgb, FrameSession},
    sono_overlay_scoring::{simulate, ForecastConfig},
    watch_runtime::WatchRuntime,
};
use serde_json::{json, Value};
use std::{fs, path::Path};

const NEXT: &str = "TestingSuite/Next Sekai Engine";
const CHARTS: &[(&str, &str, &str, &str)] = &[
    (
        "baumkuchen",
        "levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
        "engine/Next Sekai Engine.zip",
        "levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ),
    (
        "displayholic",
        "levels/ABM - DISPLAYHOLIC/displayholic full.json.gz",
        "engine/Next Sekai Engine.zip",
        "levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ),
    (
        "horizon_dreamer",
        "../Horizon/dreamer.json.gz",
        "../Horizon/Horizon.zip",
        "../Horizon/project(1).scp",
    ),
    (
        "armageddon",
        "levels/Touhou - ARMAGEDDON/Armageddon.json.gz",
        "engine/Next Sekai Engine.zip",
        "skin/ProSeka Faithful 0.8.3.scp",
    ),
    (
        "larp_64x",
        "levels/larp 64x/larp 64x.json.gz",
        "engine/Next Sekai Engine.zip",
        "levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ),
    (
        "exorcist",
        "levels/exorcist/exorcist.json.gz",
        "engine/Next Sekai Engine.zip",
        "levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ),
    (
        "bike",
        "levels/bike/bike.json.gz",
        "engine/Next Sekai Engine.zip",
        "levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ),
];

fn run_chart(name: &str, level_path: &Path, engine_path: &Path, resources_path: &Path) -> Value {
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
    assert!(
        resources_path.is_file(),
        "required {name} resource pack missing: {}",
        resources_path.display()
    );
    let defaults = package.metadata.resource_defaults();
    let resource = |category: &str, metadata: Option<&str>| {
        defaults
            .iter()
            .find(|(key, _)| key == category)
            .map(|(_, value)| value.clone())
            .or_else(|| metadata.map(str::to_owned))
    };
    let skin = resource("skins", package.metadata.skin_name.as_deref())
        .unwrap_or_else(|| panic!("{name} engine has no skin default"));
    let background = resource("backgrounds", package.metadata.background_name.as_deref());
    let effects = resource("effects", package.metadata.effect_name.as_deref());
    let particles = resource("particles", package.metadata.particle_name.as_deref());
    let mut runtime = WatchRuntime::new(&package.watch, &level)
        .unwrap_or_else(|e| panic!("Watch runtime {name}: {e:#}"));
    runtime.bind_engine_rom(&package.rom).unwrap();
    runtime
        .bind_engine_option_defaults(&package.configuration)
        .unwrap();
    runtime
        .bind_engine_ui_configuration(&package.configuration)
        .unwrap();
    // Match BrowserRenderer::create_runtime: Watch evaluation depends on the
    // output aspect ratio and on which selected resource names are available.
    runtime.set_screen_aspect_ratio(128.0 / 72.0).unwrap();
    runtime
        .bind_skin_sprite_names(&formats::load_skin_sprite_names(resources_path, &skin).unwrap())
        .unwrap();
    if let Some(name) = effects.as_deref() {
        if let Some(names) = formats::load_effect_clip_names_optional(resources_path, name).unwrap()
        {
            runtime.bind_effect_clip_names(&names).unwrap();
        }
    }
    if let Some(name) = particles.as_deref() {
        if let Some(names) =
            formats::load_particle_effect_names_optional(resources_path, name).unwrap()
        {
            runtime.bind_particle_effect_names(&names).unwrap();
        }
    }
    let mut cpu = FrameSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        resources_path,
        &skin,
        background.as_deref(),
        effects.as_deref(),
        particles.as_deref(),
        128,
        72,
        60,
        &[],
        false,
        renderer::render_ui::RendererUiConfig::default(),
        0.0,
        2.0,
        renderer::render::RenderBackend::Cpu,
        false,
        false,
    )
    .unwrap_or_else(|e| panic!("create CPU frame session for {name}: {e:#}"));
    let cpu_frame = cpu
        .render_global_frame(60)
        .unwrap_or_else(|e| panic!("render CPU frame for {name}: {e:#}"));
    assert_eq!(
        cpu_frame.rgb.len(),
        128 * 72 * 3,
        "{name} CPU RGB frame size"
    );
    assert!(
        cpu_frame.rgb.iter().any(|&channel| channel != 0),
        "{name} CPU frame is all zero"
    );
    assert!(
        cpu_frame.report.display_list.sprites.len() > 0,
        "{name} CPU frame has no draw commands"
    );
    let mut cpu_replay = FrameSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        resources_path,
        &skin,
        background.as_deref(),
        effects.as_deref(),
        particles.as_deref(),
        128,
        72,
        60,
        &[],
        false,
        renderer::render_ui::RendererUiConfig::default(),
        0.0,
        2.0,
        renderer::render::RenderBackend::Cpu,
        false,
        false,
    )
    .unwrap_or_else(|e| panic!("create CPU replay for {name}: {e:#}"));
    let replay_cpu_frame = cpu_replay
        .render_global_frame(60)
        .unwrap_or_else(|e| panic!("render CPU replay frame for {name}: {e:#}"));
    assert_eq!(
        hash_rgb(&cpu_frame.rgb),
        hash_rgb(&replay_cpu_frame.rgb),
        "{name} CPU RGB output nondeterministic"
    );
    let first_report = runtime.frame(0.0).unwrap();
    eprintln!("qualifying {name}: Watch frame 0 complete");
    // BrowserRenderer advances every output frame through frame_index / fps.
    // Evaluating t=1.0 directly would skip frames 1..59 and compare different
    // Watch state and per-frame counters with the browser's frame index 60.
    let second_report = (1..=60)
        .map(|frame| runtime.frame(f64::from(frame) / 60.0).unwrap())
        .last()
        .unwrap();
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
    replay.set_screen_aspect_ratio(128.0 / 72.0).unwrap();
    replay
        .bind_skin_sprite_names(&formats::load_skin_sprite_names(resources_path, &skin).unwrap())
        .unwrap();
    if let Some(name) = effects.as_deref() {
        if let Some(names) = formats::load_effect_clip_names_optional(resources_path, name).unwrap()
        {
            replay.bind_effect_clip_names(&names).unwrap();
        }
    }
    if let Some(name) = particles.as_deref() {
        if let Some(names) =
            formats::load_particle_effect_names_optional(resources_path, name).unwrap()
        {
            replay.bind_particle_effect_names(&names).unwrap();
        }
    }
    let replay_first = replay.frame(0.0).unwrap();
    eprintln!("qualifying {name}: replay frame 0 complete");
    let replay_second = (1..=60)
        .map(|frame| replay.frame(f64::from(frame) / 60.0).unwrap())
        .last()
        .unwrap();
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
        "cpu_frame": {"time":cpu_frame.report.timeline,"width":128,"height":72,"rgb_bytes":cpu_frame.rgb.len(),"rgb_hash":hash_rgb(&cpu_frame.rgb),"draw_hash":hash_draw_commands(&cpu_frame.report.display_list),"draws":cpu_frame.report.display_list.sprites.len()},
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
    for &(name, chart, engine, resources) in CHARTS {
        results.push(run_chart(
            name,
            &root.join(NEXT).join(chart),
            &root.join(NEXT).join(engine),
            &root.join(NEXT).join(resources),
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
