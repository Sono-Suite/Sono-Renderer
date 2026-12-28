use super::*;

#[test]
fn mv_percentage_validation_and_shared_roundtrip() {
    let mut config: RenderConfig =
        serde_json::from_value(serde_json::json!({"engine":"e", "resources":"r", "level":"l"}))
            .unwrap();
    assert_eq!(config.mv_background, 100.0);
    assert!(config.mv_enabled);
    assert!(!config.apply_engine_background_rotation);
    assert!(config.watermark.enabled);
    assert!(!config.watermark.moving.enabled);
    config.mv_enabled = false;
    config.apply_engine_background_rotation = true;
    for percent in [0.0, 40.0, 100.0] {
        config.mv_background = percent;
        config.validate().unwrap();
        let copy: RenderConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(copy.mv_background, percent);
        assert!(copy.apply_engine_background_rotation);
        assert!(!copy.mv_enabled);
    }
    for percent in [-0.01, 100.01, f64::NAN, f64::INFINITY] {
        config.mv_background = percent;
        assert!(config.validate().is_err());
    }
}

#[test]
fn old_render_configs_default_to_unity_speed_and_preserve_pitch() {
    let legacy: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine":"e", "resources":"r", "level":"l"
    }))
    .unwrap();
    assert_eq!(legacy.playback_speed, 1.0);
    assert_eq!(
        legacy.audio_speed_mode,
        crate::export_timeline::AudioSpeedMode::PreservePitch
    );
    legacy.validate().unwrap();

    let mut config = legacy;
    for (speed, mode) in [
        (1.0 / 128.0, crate::export_timeline::AudioSpeedMode::Mute),
        (0.25, crate::export_timeline::AudioSpeedMode::PreservePitch),
        (1.37, crate::export_timeline::AudioSpeedMode::PitchShift),
        (128.0, crate::export_timeline::AudioSpeedMode::PreservePitch),
    ] {
        config.playback_speed = speed;
        config.audio_speed_mode = mode;
        config.validate().unwrap();
        let copy: RenderConfig =
            serde_json::from_value(serde_json::to_value(&config).unwrap()).unwrap();
        assert_eq!(copy.playback_speed, speed);
        assert_eq!(copy.audio_speed_mode, mode);
    }
    for invalid in [0.0, -0.5, 1.0 / 256.0, 256.0, f64::NAN] {
        config.playback_speed = invalid;
        assert!(config.validate().is_err());
    }
}

#[test]
fn old_render_configs_default_to_permissive_watch_compatibility_and_seed_roundtrips() {
    let legacy: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine":"e", "resources":"r", "level":"l"
    }))
    .unwrap();
    assert_eq!(
        legacy.watch_compatibility_policy,
        crate::runtime::WatchCompatibilityPolicy::Permissive
    );
    assert_eq!(
        legacy.watch_random_seed,
        crate::runtime::DEFAULT_WATCH_RANDOM_SEED
    );

    let mut config = legacy;
    config.watch_compatibility_policy = crate::runtime::WatchCompatibilityPolicy::Strict;
    config.watch_random_seed = 17;
    let encoded = serde_json::to_value(&config).unwrap();
    let decoded: RenderConfig = serde_json::from_value(encoded).unwrap();
    assert_eq!(
        decoded.watch_compatibility_policy,
        config.watch_compatibility_policy
    );
    assert_eq!(decoded.watch_random_seed, 17);
    assert!(decoded.hw_mv_decode);
    assert!(decoded.hw_video_encode);
    assert!(!decoded.experimental_vm_enabled);

    config.hw_mv_decode = false;
    config.hw_video_encode = false;
    config.experimental_vm_enabled = true;
    let encoded_exp = serde_json::to_value(&config).unwrap();
    let decoded_exp: RenderConfig = serde_json::from_value(encoded_exp).unwrap();
    assert!(!decoded_exp.hw_mv_decode);
    assert!(!decoded_exp.hw_video_encode);
    assert!(decoded_exp.experimental_vm_enabled);
}

#[test]
fn config_json_preserves_arbitrary_level_option_indices_and_layer_toggles() {
    let json = serde_json::json!({
        "engine":"e.zip", "resources":"r.scp", "level":"l.zip",
        "level_options":[{"index":1,"value":10.5},{"index":73,"value":-2.0}],
        "layers":{"particles":false,"sfx":true,"bgm":false},
        "ui":{"enabled":true,"primary_metric":{"enabled":true,"label":"POINTS",
            "provider":{"kind":"fixed","value":95},"maximum":100}
        }
    });
    let config: RenderConfig = serde_json::from_value(json).unwrap();
    assert_eq!(
        config.level_options[1],
        LevelOptionValue {
            index: 73,
            value: -2.0
        }
    );
    assert!(!config.layers.particles && config.layers.sfx && !config.layers.bgm);
    let encoded = serde_json::to_value(config).unwrap();
    assert_eq!(encoded["level_options"][1]["index"], 73);
}

#[test]
fn shared_config_roundtrip_resolves_relative_ui_and_watermark_assets() {
    let directory = tempfile::tempdir().unwrap();
    let png_path = directory.path().join("pixel.png");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([30, 80, 120, 255]))
        .save(&png_path)
        .unwrap();
    std::fs::write(directory.path().join("events.json"), "[]").unwrap();

    let mut config = RenderConfig::default();
    config.engine = "engine.zip".into();
    config.resources = "resources.scp".into();
    config.level = "level.json.gz".into();
    config.ui.assets.insert("badge".into(), "pixel.png".into());
    config.ui.events_file = Some("events.json".into());
    config
        .watermark
        .assets
        .insert("mark".into(), "pixel.png".into());
    let path = directory.path().join("renderer.json");
    config.save_config(&path).unwrap();

    let loaded = RenderConfig::load_config(&path).unwrap();
    assert_eq!(loaded.ui.assets["badge"], png_path.canonicalize().unwrap());
    assert_eq!(
        loaded.ui.events_file.as_ref().unwrap(),
        &directory.path().join("events.json").canonicalize().unwrap()
    );
    assert_eq!(loaded.ui.loaded_asset_dimensions("badge"), Some((2, 2)));
    assert!(loaded.watermark.loaded_assets.contains_key("mark"));
    assert_eq!(loaded.width, 640);
    assert_eq!(loaded.fps, 12);
}

#[test]
fn default_renderer_config_can_be_serialized_as_an_editable_template() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("default.json");
    RenderConfig::default().save_config(&path).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(saved["format"], CONFIG_FILE_FORMAT);
    assert_eq!(saved["schema_version"], CONFIG_FILE_SCHEMA_VERSION);
    let loaded = RenderConfig::load_config(&path).unwrap();
    assert_eq!(
        serde_json::to_value(&loaded).unwrap(),
        serde_json::to_value(RenderConfig::default()).unwrap()
    );
    assert!(loaded.engine.as_os_str().is_empty());
    assert!(loaded.watermark.enabled);
    assert!(!loaded.watermark.moving.enabled);
}

#[test]
fn config_file_schema_accepts_legacy_flat_documents_and_rejects_future_versions() {
    let legacy = br#"{"engine":"e","resources":"r","level":"l","width":720}"#;
    let decoded = decode_config_file(legacy).unwrap();
    assert_eq!(decoded.width, 720);

    let mut current = serde_json::to_value(RenderConfig::default()).unwrap();
    current["format"] = serde_json::Value::String(CONFIG_FILE_FORMAT.into());
    current["schema_version"] = serde_json::Value::from(CONFIG_FILE_SCHEMA_VERSION);
    assert!(decode_config_file(&serde_json::to_vec(&current).unwrap()).is_ok());

    current["schema_version"] = serde_json::Value::from(CONFIG_FILE_SCHEMA_VERSION + 1);
    assert!(decode_config_file(&serde_json::to_vec(&current).unwrap())
        .unwrap_err()
        .to_string()
        .contains("newer than supported"));
}

#[test]
fn config_save_replaces_atomically_and_a_rejected_save_preserves_the_previous_file() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("renderer.json");
    let first = RenderConfig::default();
    first.save_config(&path).unwrap();
    let old_bytes = std::fs::read(&path).unwrap();

    let mut invalid = first.clone();
    invalid.width = 0;
    assert!(invalid.save_config(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), old_bytes);

    let mut replacement = first;
    replacement.width = 1280;
    replacement.save_config(&path).unwrap();
    assert_eq!(RenderConfig::load_config(&path).unwrap().width, 1280);
}

#[test]
fn notification_settings_roundtrip_and_legacy_config_defaults_are_preserved() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("notification-config.json");
    let mut config = RenderConfig::default();
    config.notifications.discord.enabled = true;
    config.notifications.discord.bot_id = Some("123456789012345600".into());
    config.notifications.discord.bot_token_env = "RENDERER_BOT_TOKEN_ENV".into();
    config
        .notifications
        .discord
        .destinations
        .push(crate::notifications::DiscordDestination {
            guild_id: Some("123456789012345601".into()),
            channel_id: "123456789012345602".into(),
            events: vec![crate::notifications::RendererEventKind::RenderFailed],
            ..Default::default()
        });
    config.notifications.progress_mode = crate::notifications::ProgressMode::Milestones;
    config.notifications.progress_milestones = vec![20, 60, 90];
    config.save_config(&path).unwrap();
    let loaded = RenderConfig::load_config(&path).unwrap();
    assert_eq!(loaded.notifications, config.notifications);
    let json = std::fs::read_to_string(path).unwrap();
    assert!(json.contains("RENDERER_BOT_TOKEN_ENV"));
    assert!(json.contains("bot_token_env"));
    assert!(!json.contains("bot_token\": \""));

    let legacy: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": "e", "resources": "r", "level": "l"
    }))
    .unwrap();
    assert_eq!(
        legacy.notifications,
        crate::notifications::NotificationConfig::default()
    );
}

#[test]
fn config_preflight_rejects_missing_assets_and_required_project_files() {
    let directory = tempfile::tempdir().unwrap();
    let mut config = RenderConfig::default();
    config.engine = directory.path().join("engine.zip");
    config.resources = directory.path().join("resources.scp");
    config.level = directory.path().join("level.json.gz");
    config.music = Some(directory.path().join("music.mp3"));
    config.output = Some(directory.path().join("output.mp4"));
    for path in [
        &config.engine,
        &config.resources,
        &config.level,
        config.music.as_ref().unwrap(),
    ] {
        std::fs::write(path, b"").unwrap();
    }
    config.validate_export_inputs().unwrap();

    config.width = 641;
    assert!(config
        .validate_export_inputs()
        .unwrap_err()
        .to_string()
        .contains("even"));
    config.width = 640;
    std::fs::remove_file(&config.level).unwrap();
    assert!(config
        .validate_export_inputs()
        .unwrap_err()
        .to_string()
        .contains("level input"));

    let file = directory.path().join("invalid-assets.json");
    config.level = "level.json.gz".into();
    config.ui = crate::render_ui::RendererUiConfig::default();
    config
        .ui
        .assets
        .insert("missing".into(), "missing.png".into());
    config.save_config(&file).unwrap();
    let error = RenderConfig::load_config(&file).unwrap_err();
    assert!(error.to_string().contains("gameplay UI asset"), "{error:#}");
}

#[test]
fn preview_and_export_share_config_defaults_and_frame_alignment() {
    let json = serde_json::json!({
        "engine":"engine.zip", "resources":"resources.scp", "level":"level.zip"
    });
    let config: RenderConfig = serde_json::from_value(json).unwrap();
    assert_eq!(config.start_time, 0.0);
    assert_eq!(config.duration, 2.0);
    assert_eq!((config.fps, config.width, config.height), (12, 640, 360));
    assert_eq!(config.video_crf, 18);
    assert_eq!(config.video_preset, VideoPreset::Medium);
    assert_eq!(config.layers, RenderLayers::default());
    assert_eq!(config.backend, RenderBackend::Wgpu);
    assert_eq!(
        config.execution_mode,
        crate::sono_gcc::WatchExecutionMode::Interpreter
    );
    assert!(config.parallel_watch_updates);
    assert_eq!(config.watch_workers, None);
    assert!(config.compile_sono_gcc_on_demand);
    assert!(!config.concurrent_sfx_prepass);
    assert!(config.frame_pipeline);
    assert!(config.ui.enabled);
    assert_eq!((0.01_f64 * 12.0).ceil() as u64, 1);
}

#[test]
fn encoder_quality_range_and_preset_names_are_stable() {
    let mut config = RenderConfig::default();
    for crf in [0, 18, 51] {
        config.video_crf = crf;
        config.validate().unwrap();
    }
    config.video_crf = 52;
    assert!(config.validate().unwrap_err().to_string().contains("CRF"));
    assert_eq!(VideoPreset::Veryslow.ffmpeg_name(), "veryslow");
    assert_eq!(VideoPreset::Medium.ffmpeg_name(), "medium");
}

#[test]
fn shared_config_loads_next_rush_engine_zip_through_standard_loader() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    if !engine_path.is_file() {
        eprintln!(
            "skipping shared_config_loads_next_rush_engine_zip_through_standard_loader: missing {}",
            engine_path.display()
        );
        return;
    }
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": "resources.scp",
        "level": "level.zip"
    }))
    .unwrap();

    let package = config.load_engine_package().unwrap();
    assert!(!package.watch.nodes.is_empty());
    assert!(package.watch.update_spawn.is_some());
}

#[test]
fn next_rush_shared_preview_initializes_baumkuchen_at_cli_options() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    if !engine_path.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping next_rush_shared_preview_initializes_baumkuchen_at_cli_options: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = formats::load_engine(&engine_path).unwrap();
    let level = formats::load_level(&level_path).unwrap();
    let options = [(1, 10.8), (22, 1.0)];
    let mut stepper = crate::offline::WatchFrameStepper::new_with_engine_options(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        12,
        &options,
    )
    .unwrap();

    // Preview shares the same frame-zero initialization and monotonically advances
    // through the requested frame, just as video export does.
    let report = stepper.advance_to(0).unwrap();
    assert!(report.callbacks.iter().any(|callback| {
        callback.archetype == "Initialization"
            && callback.stage == crate::watch_runtime::LifecycleStage::Preprocess
    }));
    assert_eq!(
        stepper.runtime_mut().global_memory.get(2002, 1),
        f64::from(10.8_f32)
    );
    assert_eq!(stepper.runtime_mut().global_memory.get(2002, 22), 1.0);
}

#[test]
fn next_rush_event_only_prepass_matches_render_session_events_and_runtime() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping next_rush_event_only_prepass_matches_render_session_events_and_runtime: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = formats::load_engine(&engine_path).unwrap();
    let level = formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults.get("skins").unwrap();
    let background = defaults.get("backgrounds").map(String::as_str);
    let effects = defaults.get("effects").map(String::as_str);
    let particles = defaults.get("particles").map(String::as_str);
    let options = [(1, 10.8), (22, 1.0)];
    let mut render = FrameSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        &resources,
        skin,
        background,
        effects,
        particles,
        64,
        36,
        12,
        &options,
        false,
        RendererUiConfig::default(),
        0.0,
        2.0,
        RenderBackend::Cpu,
        false,
        false,
    )
    .unwrap();
    let mut events = crate::offline::EventSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        &resources,
        skin,
        background,
        effects,
        particles,
        64,
        36,
        12,
        &options,
        false,
        false,
        false,
    )
    .unwrap();
    let mut saw_audio_events = false;
    for frame_index in 0..120 {
        let event_report = events.advance_global_frame(frame_index).unwrap();
        let rendered_report = render.render_global_frame(frame_index).unwrap().report;
        assert_eq!(event_report.callbacks, rendered_report.callbacks);
        assert_eq!(event_report.runtime_update, rendered_report.runtime_update);
        assert_eq!(
            event_report.runtime_update_after_callbacks,
            rendered_report.runtime_update_after_callbacks
        );
        assert_eq!(event_report.audio_events, rendered_report.audio_events);
        assert_eq!(
            event_report.scheduled_effects,
            rendered_report.scheduled_effects
        );
        assert_eq!(
            event_report.scheduled_looped_effects,
            rendered_report.scheduled_looped_effects
        );
        assert_eq!(
            event_report.scheduled_looped_effect_stops,
            rendered_report.scheduled_looped_effect_stops
        );
        assert_eq!(
            event_report.particle_events,
            rendered_report.particle_events
        );
        assert_eq!(
            event_report.destroyed_particle_effects,
            rendered_report.destroyed_particle_effects
        );
        saw_audio_events |= !event_report.audio_events.is_empty()
            || !event_report.scheduled_effects.is_empty()
            || !event_report.scheduled_looped_effects.is_empty()
            || !event_report.scheduled_looped_effect_stops.is_empty();
    }
    assert!(
        saw_audio_events,
        "Baumkuchen fixture should exercise SFX events"
    );
}

#[test]
fn next_rush_baumkuchen_shared_preview_matches_cpu_reference_on_wgpu() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping next_rush_baumkuchen_shared_preview_matches_cpu_reference_on_wgpu: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": resources,
        "level": level_path,
        "start_time": 0.0,
        "duration": 0.25,
        "fps": 12,
        "width": 320,
        "height": 180,
        "level_options": [{"index": 1, "value": 10.8}, {"index": 22, "value": 1.0}],
        "layers": {"particles": false, "sfx": false, "bgm": false},
        "watermark": {
            "enabled": true,
            "attribution": {"font_size": 16.0, "opacity": 0.68, "margin": 8.0},
            "moving": {
                "enabled": true,
                "content": {"kind": "text", "text": "VM GCC PARITY"},
                "font_size": 23.0,
                "opacity": 0.28,
                "start": [0.5, 0.5],
                "bounds": [0.05, 0.05, 0.9, 0.9],
                "movement": {"kind": "random-waypoints", "segment_seconds": 0.8},
                "seed": 731,
                "layer": "topmost"
            }
        },
        "backend": "wgpu"
    }))
    .unwrap();

    let cpu = {
        let mut cpu_config = config.clone();
        cpu_config.backend = RenderBackend::Cpu;
        cpu_config.render_frame(0.0).unwrap()
    };
    let frame = config.render_frame(0.0).unwrap();
    let uploaded =
        crate::gpu_render::with_uploaded_base_reference(|| config.render_frame(0.0).unwrap());
    if let Some(index) = frame
        .rgb
        .iter()
        .zip(&uploaded.rgb)
        .position(|(a, b)| a != b)
    {
        panic!(
            "clear/upload first divergence at pixel ({}, {}), channel {}: {} != {}",
            index / 3 % 320,
            index / 3 / 320,
            index % 3,
            frame.rgb[index],
            uploaded.rgb[index],
        );
    }
    assert_eq!(frame.rgb.len(), uploaded.rgb.len());
    assert_eq!(
        crate::offline::hash_rgb(&frame.rgb),
        crate::offline::hash_rgb(&uploaded.rgb)
    );
    assert_gpu_not_catastrophic("render_frame CPU/WGPU", &cpu.rgb, &frame.rgb);
}

#[test]
fn real_chart_scoring_is_applied_by_the_shared_preview_frame_pipeline() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/bike/bike.json.gz");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping real_chart_scoring_is_applied_by_the_shared_preview_frame_pipeline: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let level = formats::load_level(&level_path).unwrap();
    let forecast = crate::sono_overlay_scoring::simulate(
        &level,
        &crate::sono_overlay_scoring::ForecastConfig::default(),
    )
    .unwrap();
    let first_note = forecast
        .events
        .iter()
        .find(|event| !event.skill_activation)
        .unwrap();
    assert!(first_note.time > 0.1, "fixture needs a pre-note checkpoint");
    let before_time = first_note.time - 0.05;
    let after_time = first_note.time + 0.05;

    let mut ui = RendererUiConfig::reference_default();
    ui.enabled = true;
    // The ordinary/minimal configuration has no scoring block. It must
    // still produce the automatic forecast at the shared render boundary.
    ui.scoring = None;
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": repo.join("TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip"),
        "resources": repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp"),
        "level": level_path,
        "start_time": 0.0,
        "duration": after_time + 0.1,
        "fps": 60,
        "width": 320,
        "height": 180,
        "layers": {"particles": false, "sfx": false, "bgm": false},
        "ui": ui,
        "backend": "cpu"
    }))
    .unwrap();

    let frames = config.render_frames(&[before_time, after_time]).unwrap();
    let before = frames[0].ui_state.gameplay.as_ref().unwrap();
    let after = frames[1].ui_state.gameplay.as_ref().unwrap();
    assert!(frames[1]
        .ui_state
        .scoring_status
        .as_deref()
        .unwrap()
        .starts_with("Gameplay values: Auto-generated All Perfect"));
    assert!(after.score > before.score);
    assert!(after.combo > before.combo);
    assert_eq!(after.variables["effective_level_rating"], 0.0);
    assert_eq!(
        after.life, 1_000.0,
        "the overlay exposes a selected life track, not a universal note-life formula"
    );
    assert_eq!(after.judgment.as_deref(), Some("PERFECT"));
    assert_eq!(after.judgment_time, Some(first_note.time));
    assert!(after.variables.contains_key("score_progress"));
    assert_eq!(before.variables["combo_pulse_visible"], 0.0);
    assert_eq!(before.variables["judgment_opacity"], 0.0);
    assert!(after.variables["combo_pop_scale"] > 0.5);
    assert!(after.variables["combo_pop_scale"] <= 1.0);
    assert!(after.variables["combo_pulse_opacity"] > 0.0);
    assert!(after.variables["judgment_opacity"] > 0.0);
    assert_ne!(
        frames[0].rgb, frames[1].rgb,
        "the preview compositor must draw the event-driven HUD state"
    );
}

#[test]
fn next_rush_armageddon_shared_preview_initialization_succeeds() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_path =
        repo.join("TestingSuite/Next Sekai Engine/levels/Touhou - ARMAGEDDON/Armageddon.json.gz");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping next_rush_armageddon_shared_preview_initialization_succeeds: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": resources,
        "level": level_path,
        "start_time": 14.0,
        "duration": 2.0,
        "fps": 12,
        "width": 128,
        "height": 72,
        "level_options": [{"index": 1, "value": 10.8}, {"index": 22, "value": 1.0}],
        "layers": {"particles": false, "sfx": false, "bgm": false}
    }))
    .unwrap();

    // Build the expensive Watch snapshot once. The previous test rendered
    // the complete 14-second ARMAGEDDON traversal independently on CPU
    // and WGPU, although only the raster backend differs between passes.
    let stage_start = std::time::Instant::now();
    eprintln!("ARMAGEDDON diagnostic: materializing config");
    let mut config = config.materialized_config().unwrap();
    eprintln!(
        "ARMAGEDDON diagnostic: config materialized in {:?}",
        stage_start.elapsed()
    );
    config.profile = true;
    let stage_start = std::time::Instant::now();
    eprintln!("ARMAGEDDON diagnostic: loading engine package");
    let package = config.load_engine_package().unwrap();
    eprintln!(
        "ARMAGEDDON diagnostic: engine package loaded in {:?}",
        stage_start.elapsed()
    );
    let stage_start = std::time::Instant::now();
    let level = formats::load_level(&config.level).unwrap();
    eprintln!(
        "ARMAGEDDON diagnostic: full level loaded in {:?} ({} entities)",
        stage_start.elapsed(),
        level.entities.len()
    );
    let stage_start = std::time::Instant::now();
    eprintln!("ARMAGEDDON diagnostic: constructing frame session");
    let mut session = configured_test_frame_session(&config, &package, &level, RenderBackend::Wgpu);
    eprintln!(
        "ARMAGEDDON diagnostic: frame session constructed in {:?}",
        stage_start.elapsed()
    );
    let frame_index = (14.0_f64 * f64::from(config.fps)).ceil() as u64;
    // Report stage-level progress for this unusually expensive real
    // fixture. Profiling uses the renderer's existing Performance Lab
    // counters rather than a separate timing model.
    eprintln!("ARMAGEDDON diagnostic: preparing Watch frame 0/{frame_index}");
    let stage_start = std::time::Instant::now();
    let first = session.prepare_global_frame(0).unwrap();
    eprintln!(
        "ARMAGEDDON Watch frame 0/{frame_index}: total={:?} profile={:?}",
        stage_start.elapsed(),
        first.report.runtime_profile
    );
    for checkpoint in 1..frame_index {
        let stage_start = std::time::Instant::now();
        let prepared = session.prepare_global_frame(checkpoint).unwrap();
        let profile = &prepared.report.runtime_profile;
        let (vm, preparation) = prepared.producer_timings();
        if checkpoint % u64::from(config.fps) == 0 || checkpoint + 1 == frame_index {
            eprintln!(
                "ARMAGEDDON Watch frame {checkpoint}/{frame_index}: total={:?} timeline={:.3}s frame={:?} Watch={:?} preparation={:?} callbacks={} evaluations={}",
                stage_start.elapsed(),
                prepared.report.timeline.unwrap_or_default(),
                profile.frame,
                vm,
                preparation,
                profile.callbacks,
                profile.evaluations,
            );
        }
    }
    eprintln!("ARMAGEDDON Watch preparing final frame {frame_index}/{frame_index}");
    let prepared = session.prepare_global_frame(frame_index).unwrap();
    let frame = session
        .render_prepared_with_backend(prepared.clone(), RenderBackend::Cpu)
        .unwrap();
    assert_eq!(frame.report.runtime_update[0], 14.0);
    assert_eq!(frame.rgb.len(), 128 * 72 * 3);
    let gpu = session
        .render_prepared_with_backend(prepared, RenderBackend::Wgpu)
        .unwrap();
    assert_gpu_not_catastrophic("prepared frame CPU/WGPU", &frame.rgb, &gpu.rgb);
}

#[test]
fn gameplay_ui_event_state_is_composited_by_real_preview_pipeline() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture = repo.join("TestingSuite/Next Sekai Engine/levels/larp 64x");
    let engine_path = fixture.join("Next RUSH.zip");
    let resources = fixture.join("ProSeka Faithful 0.8.4.scp");
    let level_path = fixture.join("larp 64x.json.gz");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping gameplay_ui_event_state_is_composited_by_real_preview_pipeline: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let mut config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": resources,
        "level": level_path,
        "start_time": 0.0,
        "duration": 3.0,
        "fps": 12,
        "width": 640,
        "height": 360,
        "layers": {"particles": false, "sfx": false, "bgm": false},
        "watermark": {"enabled": false}
    }))
    .unwrap();
    let (mut imported_ui, import_report) =
        RendererUiConfig::import_asset_pack(repo.join("assets/presentation-pack.json"), None)
            .unwrap();
    assert!(import_report.loaded_assets.iter().any(|id| id == "judge.1"));
    imported_ui.scoring = Some(crate::render_ui::UiScoringConfig {
        source: crate::render_ui::UiScoringSource::EventTrack,
        initial_score: 0.0,
        initial_combo: 0,
        initial_life: 1_000.0,
        minimum_life: 0.0,
        maximum_life: 1_000.0,
        rules: vec![
            crate::render_ui::UiScoreRule {
                event: "hit".into(),
                note_type: Some("normal".into()),
                score: 100.0,
                combo: crate::render_ui::UiComboChange::Increment,
                life: -120.0,
                judgement: "PERFECT".into(),
                ..Default::default()
            },
            crate::render_ui::UiScoreRule {
                event: "hit".into(),
                note_type: Some("special".into()),
                score: 200.0,
                combo: crate::render_ui::UiComboChange::Increment,
                life: 40.0,
                judgement: "GREAT".into(),
                ..Default::default()
            },
            crate::render_ui::UiScoreRule {
                event: "miss".into(),
                note_type: Some("normal".into()),
                combo: crate::render_ui::UiComboChange::Reset,
                life: -300.0,
                judgement: "MISS".into(),
                ..Default::default()
            },
        ],
        forecast: Default::default(),
    });
    for (id, source, font, y) in [
        (
            "imported-score",
            crate::render_ui::UiStateSource::Score,
            "score",
            0.20,
        ),
        (
            "imported-life",
            crate::render_ui::UiStateSource::Life,
            "life",
            0.34,
        ),
    ] {
        imported_ui.elements.push(crate::render_ui::UiElement {
            id: id.into(),
            layout: crate::render_ui::UiLayout {
                x: 0.04,
                y,
                width: 0.36,
                height: 0.10,
                ..Default::default()
            },
            kind: crate::render_ui::UiElementKind::Counter {
                value: crate::render_ui::UiExpression::Source { source },
                prefix: String::new(),
                suffix: String::new(),
                digits: 0,
                max_digits: None,
                color: [255; 4],
                font_size: 44.0,
                font: Some(font.into()),
                align: crate::render_ui::UiTextAlign::Left,
            },
            ..Default::default()
        });
    }
    config.ui = imported_ui;
    config.ui.events_file = Some(repo.join("ui-profiles/example-events.json"));
    config.ui.load_external_data().unwrap();
    let config = config.materialized_config().unwrap();
    let package = config.load_engine_package().unwrap();
    let level = formats::load_level(&config.level).unwrap();
    let mut session = configured_test_frame_session(&config, &package, &level, RenderBackend::Wgpu);
    let initial = session.prepare_global_frame(0).unwrap();
    let initial_frame = session
        .render_prepared_with_backend(initial, RenderBackend::Cpu)
        .unwrap();
    assert_eq!(
        initial_frame.ui_state.gameplay.as_ref().map(|state| (
            state.score,
            state.combo,
            state.life
        )),
        Some((0.0, 0, 1_000.0))
    );
    let prepared = session
        .prepare_global_frame((1.25_f64 * f64::from(config.fps)).ceil() as u64)
        .unwrap();
    let cpu_frame = session
        .render_prepared_with_backend(prepared.clone(), RenderBackend::Cpu)
        .unwrap();
    let gpu_frame = session
        .render_prepared_with_backend(prepared.clone(), RenderBackend::Wgpu)
        .unwrap();
    let gameplay = cpu_frame.ui_state.gameplay.as_ref().unwrap();
    assert_eq!(
        (gameplay.score, gameplay.combo, gameplay.life),
        (100.0, 1, 880.0)
    );
    assert_eq!(gameplay.judgment.as_deref(), Some("PERFECT"));
    assert_eq!(gameplay.latest_event_time, Some(1.0));

    let second_hit = session
        .prepare_global_frame((1.75_f64 * f64::from(config.fps)).ceil() as u64)
        .unwrap();
    let second_hit_frame = session
        .render_prepared_with_backend(second_hit, RenderBackend::Cpu)
        .unwrap();
    let second_hit_state = second_hit_frame.ui_state.gameplay.as_ref().unwrap();
    assert_eq!(
        (
            second_hit_state.score,
            second_hit_state.combo,
            second_hit_state.life
        ),
        (300.0, 2, 920.0)
    );
    assert_eq!(second_hit_state.judgment.as_deref(), Some("GREAT"));

    let miss = session
        .prepare_global_frame((2.5_f64 * f64::from(config.fps)).ceil() as u64)
        .unwrap();
    let miss_frame = session
        .render_prepared_with_backend(miss, RenderBackend::Cpu)
        .unwrap();
    let miss_state = miss_frame.ui_state.gameplay.as_ref().unwrap();
    assert_eq!(
        (miss_state.score, miss_state.combo, miss_state.life),
        (300.0, 0, 620.0)
    );
    assert_eq!(miss_state.judgment.as_deref(), Some("MISS"));
    assert_eq!(cpu_frame.ui_state.gameplay, gpu_frame.ui_state.gameplay);
    assert_eq!(cpu_frame.ui_state.time, gpu_frame.ui_state.time);
    assert_gpu_not_catastrophic("gameplay HUD CPU/WGPU", &cpu_frame.rgb, &gpu_frame.rgb);

    let mut plain_config = config.clone();
    plain_config.ui.mode = crate::render_ui::GameplayUiMode::Off;
    plain_config.ui.enabled = false;
    let plain_cpu = session
        .render_prepared_with_backend_and_ui(
            prepared.clone(),
            RenderBackend::Cpu,
            plain_config.ui.clone(),
        )
        .unwrap();
    let plain_gpu = session
        .render_prepared_with_backend_and_ui(prepared.clone(), RenderBackend::Wgpu, plain_config.ui)
        .unwrap();
    let changed_cpu_pixels = cpu_frame
        .rgb
        .chunks_exact(3)
        .zip(plain_cpu.rgb.chunks_exact(3))
        .filter(|(hud, scene)| hud != scene)
        .count();
    assert!(
        changed_cpu_pixels > 500,
        "expected visible CPU HUD pixels, got {changed_cpu_pixels}"
    );
    let changed_gpu_pixels = gpu_frame
        .rgb
        .chunks_exact(3)
        .zip(plain_gpu.rgb.chunks_exact(3))
        .filter(|(hud, scene)| hud != scene)
        .count();
    assert!(
        changed_gpu_pixels > 500,
        "expected visible WGPU HUD pixels, got {changed_gpu_pixels}"
    );

    let repeated_cpu = session
        .render_prepared_with_backend(prepared.clone(), RenderBackend::Cpu)
        .unwrap();
    let repeated_gpu = session
        .render_prepared_with_backend(prepared, RenderBackend::Wgpu)
        .unwrap();
    assert_eq!(cpu_frame.ui_state.gameplay, repeated_cpu.ui_state.gameplay);
    assert_eq!(cpu_frame.rgb, repeated_cpu.rgb);
    assert_eq!(gpu_frame.ui_state.gameplay, repeated_gpu.ui_state.gameplay);
    assert_eq!(gpu_frame.rgb, repeated_gpu.rgb);
}

#[test]
fn next_rush_lapis_shared_preview_matches_cpu_reference_on_wgpu() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_path =
        repo.join("TestingSuite/Next Sekai Engine/levels/DIAMOND Lapis/DIAMOND Lapis.json.gz");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() {
        eprintln!(
            "skipping next_rush_lapis_shared_preview_matches_cpu_reference_on_wgpu: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": resources,
        "level": level_path,
        "start_time": 0.0, "duration": 1.0, "fps": 12, "width": 160, "height": 90,
        "layers": {"particles": false, "sfx": false, "bgm": false}
    }))
    .unwrap();
    let cpu = config.render_frame(0.0).unwrap();
    let mut gpu_config = config;
    gpu_config.backend = RenderBackend::Wgpu;
    gpu_config.mv = Some("deliberately absent disabled movie.mp4".into());
    gpu_config.mv_enabled = false;
    let gpu = gpu_config.render_frame(0.0).unwrap();
    assert_gpu_not_catastrophic("shared preview CPU/WGPU", &cpu.rgb, &gpu.rgb);
}

fn configured_test_frame_session<'a>(
    config: &RenderConfig,
    package: &'a formats::EnginePackage,
    level: &'a formats::LevelData,
    backend: RenderBackend,
) -> FrameSession<'a> {
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = config
        .skin
        .as_deref()
        .or_else(|| defaults.get("skins").map(String::as_str))
        .or(package.metadata.skin_name.as_deref())
        .unwrap();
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
        level,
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
        backend,
        config.profile,
        config.trace_entity_id.is_some(),
        &config.resource_overrides,
        config.watermark.clone(),
        None,
    )
    .unwrap();
    session.set_execution_mode_with_compile_policy(
        config.execution_mode,
        config.compile_sono_gcc_on_demand,
    );
    if config.experimental_vm_enabled {
        session.set_experimental_mode_enabled(true);
    }
    session
        .set_watch_compatibility(config.watch_compatibility_policy, config.watch_random_seed)
        .unwrap();
    session
        .set_parallel_updates(config.parallel_watch_updates, config.watch_workers)
        .unwrap();
    session
}

/// GPU output is not required to match CPU output pixel for pixel. This only
/// catches catastrophic faults (blank or missing frames, swapped channels,
/// wrong placement or size, missing layers): the mean absolute channel
/// difference must be at most 6 and fewer than 1% of channel values may differ
/// by more than 48.
fn assert_gpu_not_catastrophic(label: &str, cpu: &[u8], gpu: &[u8]) {
    assert_eq!(cpu.len(), gpu.len(), "{label}: frame size mismatch");
    let n = cpu.len().max(1) as f64;
    let mut sum = 0_u64;
    let mut over_48 = 0_usize;
    for (&c, &g) in cpu.iter().zip(gpu) {
        let diff = c.abs_diff(g);
        sum += u64::from(diff);
        over_48 += usize::from(diff > 48);
    }
    let mean = sum as f64 / n;
    let fraction = over_48 as f64 / n;
    assert!(
        mean <= 6.0,
        "{label}: mean absolute channel difference {mean:.4} exceeds 6"
    );
    assert!(
        fraction < 0.01,
        "{label}: {fraction:.6} of channel values differ by more than 48 (limit 1%)"
    );
}

#[test]
fn zero_setup_defaults_fills_nse_bundle_and_preserves_explicit_overrides() {
    let mut config = RenderConfig::default();
    config.engine = PathBuf::new();
    config.resources = PathBuf::new();
    config.resource_overrides = ResourceOverrides::default();
    config.apply_zero_setup_defaults().unwrap();

    assert!(config
        .engine
        .file_name()
        .is_some_and(|n| n == crate::nse_updater::NSE_ENGINE_ZIP_FILENAME));
    assert!(crate::nse_updater::is_active_nse_skin_path(
        &config.resources
    ));
    assert!(config.resource_overrides.effects.as_ref().is_some_and(|p| p
        .file_name()
        .is_some_and(|n| n == crate::nse_updater::NSE_DEFAULTS_SCP_FILENAME)));
    assert_eq!(
        config.resource_overrides.effects,
        config.resource_overrides.particles
    );
    assert_eq!(
        config.resource_overrides.effects,
        config.resource_overrides.background
    );

    let custom_particles = PathBuf::from("custom-particles.scp");
    let mut partial = RenderConfig::default();
    partial.engine = PathBuf::new();
    partial.resources = PathBuf::new();
    partial.resource_overrides.particles = Some(custom_particles.clone());
    partial.apply_zero_setup_defaults().unwrap();
    assert_eq!(partial.resource_overrides.particles, Some(custom_particles));
    assert!(partial.resource_overrides.effects.is_some());
    assert!(partial.resource_overrides.background.is_some());

    let custom_engine = PathBuf::from("custom-engine.zip");
    let custom_skin = PathBuf::from("custom-resources.scp");
    let mut explicit = RenderConfig::default();
    explicit.engine = custom_engine.clone();
    explicit.resources = custom_skin.clone();
    explicit.resource_overrides = ResourceOverrides::default();
    explicit.apply_zero_setup_defaults().unwrap();
    assert_eq!(explicit.engine, custom_engine);
    assert_eq!(explicit.resources, custom_skin);
    assert_eq!(explicit.resource_overrides, ResourceOverrides::default());
}

#[test]
fn sfx_volume_defaults_to_full_and_validates_range() {
    let legacy: RenderConfig =
        serde_json::from_str(r#"{"engine":"e","resources":"r","level":"l"}"#).unwrap();
    assert_eq!(legacy.sfx_volume, 1.0);
    assert_eq!(legacy.bgm_volume, 1.0);
    legacy.validate().unwrap();

    for valid in [0.0, 0.5, 1.0] {
        let mut config = RenderConfig::default();
        config.sfx_volume = valid;
        config.bgm_volume = valid;
        config.validate().unwrap();
    }
    for invalid in [f64::NAN, f64::INFINITY, -0.1, 1.1] {
        let mut config = RenderConfig::default();
        config.sfx_volume = invalid;
        assert!(
            config.validate().is_err(),
            "expected invalid sfx_volume {invalid} to fail validation"
        );
        let mut config = RenderConfig::default();
        config.bgm_volume = invalid;
        assert!(
            config.validate().is_err(),
            "expected invalid bgm_volume {invalid} to fail validation"
        );
    }
}

#[test]
fn replay_touch_defaults_disabled_roundtrips_and_validates() {
    let legacy: RenderConfig =
        serde_json::from_str(r#"{"engine":"e","resources":"r","level":"l"}"#).unwrap();
    assert!(!legacy.replay_touch.enabled);
    assert_eq!(legacy.replay_touch.opacity, 0.65);
    assert_eq!(legacy.replay_touch.radius, 28.0);
    assert_eq!(legacy.replay_touch.thickness, 4.0);
    legacy.validate().unwrap();

    let mut configured = legacy;
    configured.replay_touch.enabled = true;
    configured.replay_touch.opacity = 0.5;
    configured.replay_touch.radius = 32.0;
    configured.replay_touch.thickness = 5.0;
    let json = serde_json::to_string(&configured).unwrap();
    let roundtripped: RenderConfig = serde_json::from_str(&json).unwrap();
    assert_eq!(roundtripped.replay_touch, configured.replay_touch);
    roundtripped.validate().unwrap();

    let mut invalid = configured;
    invalid.replay_touch.opacity = 1.5;
    assert!(invalid.validate().is_err());
}

#[test]
#[ignore = "real local SIGNAL visual capture: writes target/signal-glow-check/signal_{cpu,wgpu}_t{15,30}.png"]
fn signal_ap_combo_glow_capture_cpu_and_wgpu() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Signal/signal.json.gz");
    let mv_path =
        repo.join("TestingSuite/Next Sekai Engine/levels/Signal/SIGNAL_213beda49383667f_CFR60.mp4");
    if !engine_path.is_file() || !resources.is_file() || !level_path.is_file() || !mv_path.is_file()
    {
        eprintln!(
            "skipping signal_ap_combo_glow_capture_cpu_and_wgpu: local SIGNAL TestingSuite fixtures unavailable"
        );
        return;
    }

    let out_dir = repo.join("target/signal-glow-check");
    std::fs::create_dir_all(&out_dir).unwrap();

    let width = 1280u32;
    let height = 720u32;
    let fps = 60u32;
    let config: RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine_path,
        "resources": resources,
        "level": level_path,
        "video": mv_path,
        "mv_enabled": true,
        "start_time": 0.0,
        "duration": 31.0,
        "fps": fps,
        "width": width,
        "height": height,
        "level_options": [{"index": 1, "value": 10.8}, {"index": 22, "value": 1.0}],
        "layers": {"particles": false, "sfx": false, "bgm": false},
    }))
    .unwrap();
    let config = config.materialized_config().unwrap();
    let package = config.load_engine_package().unwrap();
    let level = formats::load_level(&config.level).unwrap();
    let mut session = configured_test_frame_session(&config, &package, &level, RenderBackend::Wgpu);

    for t_secs in [15u64, 30u64] {
        let frame_index = t_secs * u64::from(fps);
        let prepared = session.prepare_global_frame(frame_index).unwrap();
        let cpu_frame = session
            .render_prepared_with_backend(prepared.clone(), RenderBackend::Cpu)
            .unwrap();
        let wgpu_frame = session
            .render_prepared_with_backend(prepared, RenderBackend::Wgpu)
            .unwrap();

        assert_eq!(cpu_frame.rgb.len(), (width * height * 3) as usize);
        assert_eq!(wgpu_frame.rgb.len(), (width * height * 3) as usize);

        let cpu_path = out_dir.join(format!("signal_cpu_t{t_secs}.png"));
        let wgpu_path = out_dir.join(format!("signal_wgpu_t{t_secs}.png"));
        image::RgbImage::from_raw(width, height, cpu_frame.rgb)
            .expect("cpu RGB buffer size matches dimensions")
            .save(&cpu_path)
            .unwrap();
        image::RgbImage::from_raw(width, height, wgpu_frame.rgb)
            .expect("wgpu RGB buffer size matches dimensions")
            .save(&wgpu_path)
            .unwrap();
        eprintln!(
            "saved {} and {} (t={t_secs}s, frame={frame_index})",
            cpu_path.display(),
            wgpu_path.display()
        );
    }
}

#[test]
fn unset_export_input_is_reported_as_not_set_rather_than_an_empty_path() {
    let mut config = RenderConfig::default();
    config.output = Some(std::env::temp_dir().join("sono-unset-input-test.mp4"));
    let error = config
        .validate_export_inputs()
        .expect_err("an unset engine must be refused");
    let message = error.to_string();
    assert!(
        message.starts_with("engine input is not set"),
        "unexpected message: {message}"
    );
    assert!(
        !message.ends_with(": "),
        "message ends with an empty path: {message}"
    );
}

#[test]
fn saved_watermark_size_from_an_earlier_release_is_replaced_once() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.json");
    let mut config = RenderConfig::default();
    config.engine = "engine.zip".into();
    config.resources = "resources.scp".into();
    config.level = "level.json.gz".into();
    config.watermark.attribution.font_size = 20.0;
    config.save_config(&path).unwrap();
    let saved_size = |path: &std::path::Path| {
        RenderConfig::load_config(path)
            .unwrap()
            .watermark
            .attribution
            .font_size
    };
    // A size saved by this release is kept.
    assert_eq!(saved_size(&path), 20.0);

    let mut document: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    document
        .as_object_mut()
        .unwrap()
        .remove("watermark_size_revision");
    std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
    assert_eq!(saved_size(&path), 42.0);

    // A hand-written file without the schema marker keeps its size.
    let object = document.as_object_mut().unwrap();
    object.remove("format");
    object.remove("schema_version");
    std::fs::write(&path, serde_json::to_vec(&document).unwrap()).unwrap();
    assert_eq!(saved_size(&path), 20.0);
}
