use super::*;
use std::path::PathBuf;

#[test]
fn encoder_override_parsing_keeps_auto_default_and_forced_values() {
    assert_eq!(parse_encoder_override("").unwrap(), EncoderOverride::Auto);
    assert_eq!(
        parse_encoder_override(" AUTO ").unwrap(),
        EncoderOverride::Auto
    );
    assert_eq!(
        parse_encoder_override("software").unwrap(),
        EncoderOverride::Forced(None)
    );
    assert_eq!(
        parse_encoder_override("nvenc").unwrap(),
        EncoderOverride::Forced(Some(HardwareEncoder::Nvenc))
    );
    assert_eq!(
        parse_encoder_override("AMF").unwrap(),
        EncoderOverride::Forced(Some(HardwareEncoder::Amf))
    );
    assert_eq!(
        parse_encoder_override("qsv").unwrap(),
        EncoderOverride::Forced(Some(HardwareEncoder::Qsv))
    );
    assert!(parse_encoder_override("other").is_err());
}

#[test]
fn hardware_encoders_are_default_in_probe_order_with_software_plan_reserved() {
    assert_eq!(
        HardwareEncoder::PROBE_ORDER,
        [
            HardwareEncoder::Nvenc,
            HardwareEncoder::Amf,
            HardwareEncoder::Qsv
        ]
    );
    assert_eq!(VideoEncoderPlan::SOFTWARE.ffmpeg, None);
    assert!(!VideoEncoderPlan::SOFTWARE.direct_nvenc);
}

#[test]
fn hardware_encoder_args_use_request_crf_without_offset() {
    assert_eq!(
        hardware_encoder_args(HardwareEncoder::Nvenc, 23),
        [
            "-c:v",
            "h264_nvenc",
            "-preset",
            "p4",
            "-rc",
            "vbr",
            "-cq",
            "23",
            "-b:v",
            "0"
        ]
    );
    assert_eq!(
        hardware_encoder_args(HardwareEncoder::Amf, 23),
        ["-c:v", "h264_amf", "-rc", "cqp", "-qp_i", "23", "-qp_p", "23", "-quality", "balanced"]
    );
    assert_eq!(
        hardware_encoder_args(HardwareEncoder::Qsv, 23),
        [
            "-c:v",
            "h264_qsv",
            "-global_quality",
            "23",
            "-preset",
            "medium"
        ]
    );
    // Out-of-range CRF is clamped to H.264's QP range, never offset upward.
    assert_eq!(hardware_encoder_args(HardwareEncoder::Nvenc, 60)[7], "51");
}

#[test]
fn software_encoder_and_pixel_formats_are_explicit() {
    assert_eq!(
        video_encoder_args(None, "medium", 23),
        ["-c:v", "libx264", "-preset", "medium", "-crf", "23"]
    );
    assert_eq!(HardwareEncoder::Nvenc.pixel_format(), "yuv420p");
    assert_eq!(HardwareEncoder::Amf.pixel_format(), "nv12");
    assert_eq!(HardwareEncoder::Qsv.pixel_format(), "nv12");
}

#[test]
fn hardware_failure_retries_once_with_libx264_only_for_automatic_selection() {
    let control = crate::export_control::ExportControl::default();
    let hardware = VideoEncoderPlan {
        ffmpeg: Some(HardwareEncoder::Amf),
        direct_nvenc: false,
    };
    let mut attempts = Vec::new();
    let result = run_with_encoder_fallback(&control, hardware, true, |plan| {
        attempts.push(plan);
        if plan == hardware {
            Err(VideoEncoderFailure("encoder failed".into()).into())
        } else {
            Ok(7)
        }
    })
    .unwrap();
    assert_eq!(result, 7);
    assert_eq!(attempts, [hardware, VideoEncoderPlan::SOFTWARE]);

    // Forced encoders never retry: the encoder error surfaces unchanged.
    let mut attempts = Vec::new();
    let forced: Result<()> = run_with_encoder_fallback(&control, hardware, false, |plan| {
        attempts.push(plan);
        Err(VideoEncoderFailure("encoder failed".into()).into())
    });
    assert!(forced.is_err());
    assert_eq!(attempts, [hardware]);

    // libx264 selections run exactly once.
    let mut attempts = Vec::new();
    run_with_encoder_fallback(&control, VideoEncoderPlan::SOFTWARE, true, |plan| {
        attempts.push(plan);
        Ok(())
    })
    .unwrap();
    assert_eq!(attempts, [VideoEncoderPlan::SOFTWARE]);

    let mut attempts = Vec::new();
    let failure: Result<()> = run_with_encoder_fallback(&control, hardware, true, |plan| {
        attempts.push(plan);
        Err(anyhow::anyhow!("render failed"))
    });
    assert!(failure.is_err());
    assert_eq!(attempts, [hardware]);

    let write_error = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        .context("writing raw RGB frame 4 to FFmpeg");
    assert!(is_video_encoder_failure(&write_error));
    let unrelated = anyhow::Error::new(std::io::Error::from(std::io::ErrorKind::BrokenPipe))
        .context("reading some other stream");
    assert!(!is_video_encoder_failure(&unrelated));

    let cancelled = crate::export_control::ExportControl::default();
    cancelled.cancel();
    let hardware = VideoEncoderPlan {
        ffmpeg: Some(HardwareEncoder::Nvenc),
        direct_nvenc: true,
    };
    let result: Result<()> =
        run_with_encoder_fallback(&cancelled, hardware, true, |_| panic!("must not start"));
    assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
    let during_attempt = crate::export_control::ExportControl::default();
    let mut attempts = Vec::new();
    let result: Result<()> = run_with_encoder_fallback(&during_attempt, hardware, true, |plan| {
        attempts.push(plan);
        during_attempt.cancel();
        Err(VideoEncoderFailure("encoder failed while cancelling".into()).into())
    });
    assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
    assert_eq!(attempts, [hardware]);
}

#[test]
fn hardware_probe_rejects_invalid_geometry_without_spawning() {
    let control = crate::export_control::ExportControl::default();
    for encoder in HardwareEncoder::PROBE_ORDER {
        assert!(
            !probe_hardware_encoder(Path::new("not-used"), encoder, 0, 1080, 60, 23, &control)
                .unwrap()
        );
        assert!(!probe_hardware_encoder(
            Path::new("not-used"),
            encoder,
            1921,
            1080,
            60,
            23,
            &control
        )
        .unwrap());
    }
}

#[test]
fn cancelled_overwrite_preserves_original_output_file() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("existing.mp4");
    let original_bytes = b"original-video-content-must-survive";
    std::fs::write(&output, original_bytes).unwrap();
    let mut staged = tempfile::Builder::new()
        .prefix("sono-final-")
        .suffix(".mp4")
        .tempfile_in(dir.path())
        .unwrap();
    std::io::Write::write_all(&mut staged, b"partial-new-render").unwrap();
    let control = crate::export_control::ExportControl::default();
    control.cancel();
    let publish: Result<()> = (|| {
        control.check()?;
        staged
            .persist(&output)
            .map_err(|e| e.error)
            .context("publishing validated export")?;
        Ok(())
    })();
    assert!(publish
        .unwrap_err()
        .is::<crate::export_control::Cancelled>());
    assert_eq!(std::fs::read(&output).unwrap(), original_bytes);
}

#[test]
fn join_on_drop_reaps_background_worker_on_early_return() {
    let finished = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = finished.clone();
    {
        let _guard = JoinOnDrop::new(Some(std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(50));
            flag.store(true, std::sync::atomic::Ordering::Release);
        })));
    }
    assert!(finished.load(std::sync::atomic::Ordering::Acquire));
}

#[test]
#[ignore = "real FFmpeg export integration: run explicitly for the current Windows toolchain"]
fn real_automatic_ap_chart_export_contains_gameplay_ui() {
    real_ap_chart_export(false);
}

#[test]
#[ignore = "real FFmpeg export integration: run explicitly for the current Windows toolchain"]
fn real_optional_score_count_chart_export() {
    real_ap_chart_export(true);
}

#[test]
#[ignore = "real FFmpeg export integration: verifies Intro -> Chart -> AP Results MP4"]
fn real_chart_presentation_intro_and_ap_results_export() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repository.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources =
        repository.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repository.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    if !engine.is_file() || !resources.is_file() || !level.is_file() {
        eprintln!("skipping real_chart_presentation_intro_and_ap_results_export: local TestingSuite fixtures unavailable");
        return;
    }
    let tools = crate::export_mv::tests::tools()
        .expect("checked-in FFmpeg 8.1 pair for real export validation");
    let output_directory = repository.join("target/acceptance-output");
    std::fs::create_dir_all(&output_directory).unwrap();
    let output_path = output_directory.join("chart-presentation-e2e.mp4");
    let mut config = RenderConfig::default();
    config.engine = engine;
    config.resources = resources;
    config.level = level;
    config.output = Some(output_path.clone());
    config.start_time = 0.0;
    config.duration = 2.0;
    config.fps = 30;
    config.width = 640;
    config.height = 360;
    config.backend = crate::render::RenderBackend::Cpu;
    config.presentation.enabled = true;
    config.presentation.intro_enabled = true;
    config.presentation.results_enabled = true;
    config.presentation.only_on_full_chart = false;
    config.presentation.intro.duration_seconds = 1.5;
    config.presentation.intro.transition_seconds = 0.3;
    config.presentation.results.duration_seconds = 1.5;
    config.presentation.results.transition_seconds = 0.3;
    config.presentation.metadata_overrides.title = Some("Baumkuchen x Retry Now".into());
    config.presentation.metadata_overrides.artists = Some("Various Artists".into());
    config.presentation.metadata_overrides.difficulty = Some("MASTER".into());
    config.presentation.metadata_overrides.level = Some("31".into());
    let report = export_using_tools(
        ExportRequest {
            engine: &config.engine,
            resources: &config.resources,
            level: &config.level,
            music: &config.resources,
            mv: None,
            mv_background: 0.0,
            apply_engine_background_rotation: false,
            resource_overrides: &config.resource_overrides,
            output: &output_path,
            start_time: config.start_time,
            duration: config.duration,
            whole_chart: false,
            fps: config.fps,
            width: config.width,
            height: config.height,
            video_crf: config.video_crf,
            video_preset: config.video_preset,
            trace_entity_id: None,
            level_option_overrides: &[],
            skin_name: None,
            particles_enabled: false,
            sfx_enabled: false,
            sfx_volume: 0.0,
            bgm_enabled: false,
            bgm_volume: 0.0,
            playback_speed: 1.0,
            audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
            direct_gpu_encode: false,
            hw_mv_decode: false,
            hw_video_encode: false,
            ffmpeg_filter_threads: false,
            ui: &config.ui,
            presentation: &config.presentation,
            watermark: &crate::watermark::WatermarkConfig::default(),
            backend: crate::render::RenderBackend::Cpu,
            execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
            watch_compatibility_policy: config.watch_compatibility_policy,
            watch_random_seed: config.watch_random_seed,
            parallel_watch_updates: false,
            watch_workers: None,
            compile_sono_gcc_on_demand: false,
            profile: false,
            profile_frames: false,
            validate_determinism: false,
            concurrent_sfx_prepass: false,
            frame_pipeline: false,
            replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
        },
        Box::new(|_| {}),
        move || Ok(tools),
    )
    .unwrap();
    assert!(
        output_path.is_file(),
        "expected MP4 output at {}",
        output_path.display()
    );
    let video = report.probe["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("video stream");
    let nb_frames: u64 = video["nb_frames"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        nb_frames, 150,
        "expected 45 intro + 60 chart + 45 results = 150 frames"
    );
    let duration: f64 = video["duration"].as_str().unwrap().parse().unwrap();
    assert!(
        (duration - 5.0).abs() < 0.1,
        "unexpected duration {duration}"
    );
}

#[test]
fn audio_padding_preserves_legacy_filter_and_pads_both_stems_equally() {
    let legacy = audio_map_args_with_volume_and_padding(true, true, 1.0, 0, 0);
    let orig = audio_map_args_with_volume(true, true, 1.0);
    assert_eq!(legacy, orig);
    let padded = audio_map_args_with_volume_and_padding(true, true, 0.8, 66150, 220500);
    let joined = padded.join(" ");
    assert!(joined.contains(
        "[1:a]volume=0.800000,adelay=66150S:all=1,apad=whole_len=220500,atrim=end_sample=220500"
    ));
    assert!(
        joined.contains("[2:a]adelay=66150S:all=1,apad=whole_len=220500,atrim=end_sample=220500")
    );
}

fn real_ap_chart_export(animate_score_count: bool) {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repository.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources =
        repository.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repository.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    if !engine.is_file() || !resources.is_file() || !level.is_file() {
        eprintln!("skipping real_ap_chart_export: local TestingSuite fixtures unavailable");
        return;
    }
    let tools = crate::export_mv::tests::tools()
        .expect("checked-in FFmpeg 8.1 pair for real export validation");
    let output_directory = repository.join("target/acceptance-output");
    std::fs::create_dir_all(&output_directory).unwrap();
    let mut config = RenderConfig::default();
    config.engine = engine;
    config.resources = resources;
    config.level = level;
    config.output = Some(output_directory.join(format!(
        "sono-overlay-scoring-{}.mp4",
        crate::performance::unix_time_ms()
    )));
    config.start_time = 0.0;
    config.duration = 4.0;
    config.fps = 60;
    config.width = 1920;
    config.height = 1080;
    config.level_options = vec![
        crate::render::LevelOptionValue {
            index: 1,
            value: 10.8,
        },
        crate::render::LevelOptionValue {
            index: 22,
            value: 1.0,
        },
    ];
    config.layers.particles = false;
    config.layers.sfx = false;
    config.layers.bgm = false;
    config.backend = crate::render::RenderBackend::Cpu;
    let (imported_ui, import_report) = crate::render_ui::RendererUiConfig::import_asset_pack(
        repository.join("assets/presentation-pack.json"),
        None,
    )
    .unwrap();
    assert_eq!(
        imported_ui.profile_name,
        "Sono-Renderer supplied presentation reference — Sono-Overlay reference HUD"
    );
    assert_eq!(
        imported_ui.assets[&imported_ui.fonts["combo"].glyph_assets["8"]],
        PathBuf::from("pack://combo.p8")
    );
    assert_eq!(
        imported_ui.assets[&imported_ui.fonts["combo-burst"].glyph_assets["8"]],
        PathBuf::from("pack://combo.b8")
    );
    assert_eq!(
        imported_ui.fonts["combo.glyph-family.n"].glyph_assets["8"],
        "combo.n8"
    );
    assert!(import_report
        .unconfigured_element_families
        .iter()
        .all(|family| family != "combo.glyph-family.n"));
    config.ui = if animate_score_count {
        crate::render_ui::RendererUiConfig::reference_default()
    } else {
        imported_ui
    };
    config.ui.animate_score_count = animate_score_count;
    config.ui.enabled = true;
    // Exercise the user-facing default: no scoring block and no manual
    // event file. The shared render session must prepare All Perfect data.
    config.ui.scoring = None;
    assert_eq!(
        config.ui.resolved_scoring_source(),
        crate::render_ui::UiScoringSource::SonoOverlay
    );
    let level = crate::formats::load_level(&config.level).unwrap();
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
    // The forecast intentionally uses a strict event-time boundary; the
    // event is visible on the first output sample after its timestamp.
    let first_note_state = forecast.state_at(first_note.time + 1.0 / 60.0).unwrap();
    assert!(first_note_state.score > 0.0);
    assert!(first_note_state.combo > 0);
    assert_eq!(first_note_state.judgment.as_deref(), Some("PERFECT"));
    let combo_46_event = forecast
        .frames
        .iter()
        .find(|frame| frame.combo == 46 && frame.source_entity.is_some())
        .expect("real Baumkuchen chart has an All Perfect combo-46 event");
    let combo_46_time = combo_46_event.time;
    // Export three consecutive late-pop frames where the Lua source
    // enables both Glow and Light. The full age sequence is captured by
    // the compositor test; this integration checks its real MP4 path.
    config.start_time = combo_46_time + 9.0 / 60.0;
    config.duration = if animate_score_count { 15.0 } else { 3.0 } / 60.0;
    if animate_score_count {
        let mut prepared = config.ui.clone();
        prepared.prepare_scoring_for_level(&level);
        let state = prepared
            .gameplay_state_at_with_frame_rate(config.start_time, 60.0)
            .unwrap()
            .unwrap();
        assert!(state.variables["display_score_count"] < state.score);
        println!(
            "Opt-in main score: displayed={}, authoritative={}",
            state.variables["display_score_count"], state.score
        );
        prepared.prepare_external_data().unwrap();
        let mut samples = Vec::new();
        for frame in [0, 7, 14] {
            let time = config.start_time + f64::from(frame) / 60.0;
            let mut gameplay = prepared
                .gameplay_state_at_with_frame_rate(time, 60.0)
                .unwrap()
                .unwrap();
            samples.push(serde_json::json!({
                "frame": frame, "time": time, "score": gameplay.score,
                "displayed": gameplay.variables["display_score_count"]
            }));
            let frame_state = crate::render_ui::UiFrameState {
                time,
                frame_rate: 60.0,
                gameplay: Some(gameplay.clone()),
                ..Default::default()
            };
            let mut animated = vec![0; 1920 * 1080 * 3];
            crate::render_ui::render_gameplay_ui(
                &mut animated,
                1920,
                1080,
                &prepared,
                &frame_state,
            )
            .unwrap();
            image::RgbImage::from_raw(1920, 1080, animated.clone())
                .unwrap()
                .save(output_directory.join(format!("score-count-preview-{frame}.png")))
                .unwrap();
            let mut immediate = vec![0; animated.len()];
            let mut instant_config = prepared.clone();
            instant_config.animate_score_count = false;
            gameplay.variables.remove("display_score_count");
            let instant_state = crate::render_ui::UiFrameState {
                gameplay: Some(gameplay),
                ..frame_state
            };
            crate::render_ui::render_gameplay_ui(
                &mut immediate,
                1920,
                1080,
                &instant_config,
                &instant_state,
            )
            .unwrap();
            assert_ne!(animated, immediate);
            image::RgbImage::from_raw(1920, 1080, immediate)
                .unwrap()
                .save(output_directory.join(format!("score-count-immediate-{frame}.png")))
                .unwrap();
        }
        std::fs::write(
            output_directory.join("score-count-samples.json"),
            serde_json::to_vec_pretty(&samples).unwrap(),
        )
        .unwrap();
    }

    let report = export_config_with_tools_controlled(
        &config,
        Box::new(|_| {}),
        || Ok(tools.clone()),
        crate::export_control::ExportControl::default(),
    )
    .unwrap();
    assert_eq!(
        report.submitted_frames,
        if animate_score_count { 15 } else { 3 }
    );
    assert!(config.output.as_ref().unwrap().metadata().unwrap().len() > 0);
    assert_eq!(report.probe["streams"][0]["codec_name"], "h264");
    assert_eq!(report.probe["streams"][0]["width"], 1920);
    assert_eq!(report.probe["streams"][0]["height"], 1080);
    assert!(report
        .watch_execution_status
        .contains("Sono VM / interpreter selected"));
    println!(
        "Generated real gameplay-HUD MP4 around combo 46 at chart time {combo_46_time:.6}: {}",
        config.output.as_ref().unwrap().display(),
    );
}

struct SlowSink(Duration);

impl Write for SlowSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        std::thread::sleep(self.0);
        Ok(buffer.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct BrokenSink;

impl Write for BrokenSink {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "simulated FFmpeg stdin closure",
        ))
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct PanickingSink;

impl Write for PanickingSink {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        panic!("simulated output worker panic")
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

struct DiscardSink;

impl Write for DiscardSink {
    fn write(&mut self, buffer: &[u8]) -> std::io::Result<usize> {
        Ok(buffer.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

// End-to-end seam uses the same exporter and installed tools without
// asking unit-test executables to provision FFmpeg in target/debug/deps.
#[test]
fn single_watch_export_audio_pipeline_offsets_and_failure_cleanup() {
    let Some(tools) = crate::export_mv::tests::tools() else {
        return;
    };
    // Jobs and benchmarks in this test save performance records. Keep the
    // store in a test-owned directory that is removed on every exit path.
    let _performance_store = crate::performance::IsolatedTestStore::new();
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping single_watch_export_audio_pipeline_offsets_and_failure_cleanup: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults.get("skins").unwrap();
    let effect = defaults.get("effects").unwrap();
    let assets = crate::formats::load_effect_assets_optional(&resources, effect)
        .unwrap()
        .unwrap();
    let binding = crate::offline::effect_clip_bindings(&package.watch)
        .unwrap()
        .into_iter()
        .find(|(_, name)| {
            assets
                .clips
                .get(name)
                .and_then(Option::as_ref)
                .is_some_and(|v| !v.is_empty())
        })
        .unwrap();
    let fixture = crate::export_mv::tests::fixture(&tools, false);
    let engine = fixture.path().join("engine.zip");
    let level_path = fixture.path().join("level.json");
    let music = fixture.path().join("bgm.wav");
    let mv = fixture.path().join("timestamped.mkv");
    fs::write(
        &music,
        crate::audio::wav_header(44100, 1, &[10000_i16.to_le_bytes(); 44100].concat()),
    )
    .unwrap();
    let mut ui = crate::render_ui::RendererUiConfig::default();
    ui.intentionally_empty = true;
    // All calls are valid signatures. Sonolus 1.1.5 Watch ignores the immediate
    // Play in initialize and updateSequential; the scheduled effect beside it
    // exercises post-preprocess events, and the preprocess ones straddle
    // nonzero export starts and the output end.
    for (backend, pipeline, start, offset, sfx, whole, validate) in [
        (
            crate::render::RenderBackend::Cpu,
            false,
            0.0,
            0.1,
            true,
            false,
            false,
        ),
        (
            crate::render::RenderBackend::Cpu,
            true,
            0.3,
            -0.15,
            true,
            false,
            false,
        ),
        (
            crate::render::RenderBackend::Wgpu,
            true,
            0.0,
            -0.1,
            true,
            false,
            false,
        ),
        (
            crate::render::RenderBackend::Wgpu,
            false,
            0.3,
            0.1,
            false,
            false,
            false,
        ),
        (
            crate::render::RenderBackend::Cpu,
            true,
            0.0,
            0.0,
            true,
            true,
            false,
        ),
        (
            crate::render::RenderBackend::Wgpu,
            true,
            0.0,
            0.0,
            true,
            true,
            false,
        ),
        (
            crate::render::RenderBackend::Cpu,
            false,
            0.0,
            0.0,
            true,
            false,
            true,
        ),
    ] {
        let mut presentation_reference = None;
        for percent in [100.0, 40.0, 0.0] {
            let watch: crate::watch::WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Note","hasInput":true,"spawnTime":{"index":0},"despawnTime":{"index":1},"preprocess":{"index":7},
                "initialize": if whole { serde_json::Value::Null } else { serde_json::json!({"index":10}) },
                "updateSequential": if whole { serde_json::Value::Null } else { serde_json::json!({"index":10}) }}],
            "skin":{"sprites":[]}, "effect":{"clips":[{"id":binding.0,"name":binding.1}]},
            "nodes":[{"value":0},{"value":0.8},{"value":binding.0},{"value":0.15},{"value":1.45},
                {"func":"PlayScheduled","args":[2,3,0]}, {"func":"PlayScheduled","args":[2,4,0]},
                {"func":"Execute","args":[5,6]}, {"func":"Play","args":[2,0]},
                {"func":"PlayScheduled","args":[2,3,0]}, {"func":"Execute","args":[8,9]}]
        })).unwrap();
            let mut archive = zip::ZipWriter::new(fs::File::create(&engine).unwrap());
            for (name, value) in [
                (
                    "engine.json",
                    serde_json::json!({"skin_name":skin,"effect_name":effect}),
                ),
                ("EngineConfiguration", serde_json::json!({"options":[]})),
                ("EngineWatchData", serde_json::to_value(&watch).unwrap()),
            ] {
                archive
                    .start_file(name, zip::write::SimpleFileOptions::default())
                    .unwrap();
                archive
                    .write_all(&serde_json::to_vec(&value).unwrap())
                    .unwrap();
            }
            archive.finish().unwrap();
            let level: crate::formats::LevelData = serde_json::from_value(
                serde_json::json!({"bgmOffset":offset,"entities":[{"archetype":"Note","data":[]}]}),
            )
            .unwrap();
            fs::write(&level_path, serde_json::to_vec(&level).unwrap()).unwrap();
            let output = fixture.path().join("export.mp4");
            let phases = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
            let captured = phases.clone();
            let report = export_using_tools(
                ExportRequest {
                    engine: &engine,
                    resources: &resources,
                    level: &level_path,
                    music: &music,
                    mv: Some(&mv),
                    mv_background: percent,
                    apply_engine_background_rotation: false,
                    resource_overrides: &crate::render::ResourceOverrides::default(),
                    output: &output,
                    start_time: start,
                    duration: 0.75,
                    whole_chart: whole,
                    fps: 12,
                    width: 64,
                    height: 36,
                    video_crf: 18,
                    video_preset: crate::render::VideoPreset::Medium,
                    trace_entity_id: None,
                    level_option_overrides: &[],
                    skin_name: None,
                    particles_enabled: false,
                    sfx_enabled: sfx,
                    sfx_volume: 1.0,
                    bgm_enabled: true,
                    bgm_volume: 1.0,
                    playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                    audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                    direct_gpu_encode: false,
                    hw_mv_decode: true,
                    hw_video_encode: false,
                    ffmpeg_filter_threads: true,
                    ui: &ui,
                    presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
                    watermark: &crate::watermark::WatermarkConfig::default(),
                    backend,
                    execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                    watch_compatibility_policy:
                        crate::runtime::WatchCompatibilityPolicy::Permissive,
                    watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                    parallel_watch_updates: true,
                    watch_workers: None,
                    compile_sono_gcc_on_demand: true,
                    profile: true,
                    profile_frames: false,
                    validate_determinism: validate,
                    concurrent_sfx_prepass: true,
                    frame_pipeline: pipeline,
                    replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
                },
                Box::new(move |event| captured.lock().unwrap().push(event.phase)),
                || Ok(tools.clone()),
            )
            .unwrap();
            assert_eq!(report.performance.workload.execution_mode, "interpreter");
            assert_eq!(report.performance.frames, report.submitted_frames);
            assert_eq!(report.performance.pipeline_overlap.is_some(), pipeline);
            assert!(report.performance.profiling_detail_enabled);
            assert_eq!(
                report.diagnostics.performance_record_id.as_deref(),
                Some(report.performance.id.as_str())
            );
            let validation = &report.diagnostics.media.as_ref().unwrap().output_validation;
            assert!(validation.ffprobe_succeeded);
            assert_eq!(validation.submitted_frames, report.submitted_frames);
            assert_eq!(validation.width, Some(64));
            assert_eq!(validation.height, Some(36));
            for phase in [
                "Preparing",
                "Rendering",
                "AudioMixing",
                "AudioEncoding",
                "Finalizing",
            ] {
                assert!(report.performance.stage_timings.iter().any(|stage| {
                    stage.name == phase
                        && stage.semantics == crate::performance::StageSemantics::ExclusiveWallSpan
                }));
            }
            let invariants = (
                report.submitted_frames,
                report.timeline.watch_start.to_bits(),
                report.timeline.duration.to_bits(),
                report.sfx_event_sha1.clone(),
                report
                    .frame_diagnostics
                    .iter()
                    .map(|f| {
                        (
                            f.global_frame_index,
                            f.runtime_update.map(f64::to_bits),
                            f.mv_media_pts.map(f64::to_bits),
                        )
                    })
                    .collect::<Vec<_>>(),
            );
            if let Some((old, hash)) = &presentation_reference {
                assert_eq!(&invariants, old);
                assert_ne!(&report.second_pass_hash, hash);
            } else {
                presentation_reference = Some((invariants, report.second_pass_hash.clone()));
            }
            assert_eq!(report.watch_traversals, if validate { 2 } else { 1 });
            assert_eq!(report.event_pass_runtime_frames, 0);
            assert_eq!(report.rgb_spool_bytes, 0);
            assert!(!report.concurrent_sfx_prepass_used);
            assert_eq!(
                report.stream_runtime_frames,
                (report.timeline_end * 12.0).round() as u64
            );
            assert_eq!(
                report.bgm_pcm_sample_frames,
                Some(report.timeline.audio_sample_frames)
            );
            assert_eq!(report.probe["streams"][1]["start_time"], "0.000000");
            if validate {
                assert_eq!(report.deterministic_frame_hashes_match, Some(true));
            }
            let range = FrameRange::new(start, report.timeline.duration, 12).unwrap();
            let reference = EventSession::new_configured(
                &watch,
                &[],
                &serde_json::json!({"options":[]}),
                &level,
                &resources,
                skin,
                None,
                Some(effect),
                None,
                64,
                36,
                12,
                &[],
                false,
                false,
                false,
            )
            .unwrap();
            let events =
                collect_event_only_requests(reference, range, false, &AtomicU8::new(0)).unwrap();
            assert_eq!(
                report.sfx_event_sha1,
                hash_audio_requests(&if sfx {
                    events.requests
                } else {
                    empty_audio_requests()
                })
                .unwrap()
            );
            assert_eq!(report.sfx_event_counts.audio_events, 0);
            if sfx && !whole {
                // More than the two that preprocess schedules.
                assert!(report.sfx_event_counts.scheduled_effects > 2);
            }
            let phases = phases.lock().unwrap();
            assert!(phases.contains(&crate::export_progress::ExportPhase::AudioMixing));
            assert!(phases.contains(&crate::export_progress::ExportPhase::AudioEncoding));
            assert_eq!(
                phases.last(),
                Some(&crate::export_progress::ExportPhase::Complete)
            );
            assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with("sono-")));
        }
    }

    // The same real renderer is also exercised through the persistent job
    // manager: a failed job must leave its sibling queued job runnable,
    // and the successful result is atomically published at the requested
    // output path without exposing the staging filename.
    let queue_store = fixture.path().join("render-jobs.json");
    let broken_engine = fixture.path().join("removed-engine.zip");
    fs::copy(&engine, &broken_engine).unwrap();
    let make_job_config = |engine_path: std::path::PathBuf, output: std::path::PathBuf| {
        let mut config = crate::render::RenderConfig::default();
        config.engine = engine_path;
        config.resources = resources.clone();
        config.level = level_path.clone();
        config.output = Some(output);
        config.duration = 2.0;
        config.fps = 12;
        config.width = 64;
        config.height = 36;
        config.ui = crate::render_ui::RendererUiConfig::default();
        config.ui.intentionally_empty = true;
        config.backend = crate::render::RenderBackend::Cpu;
        config.job_manager.max_concurrent_jobs = 2;
        config.layers.particles = false;
        config.layers.sfx = false;
        config.layers.bgm = false;
        config.notifications.enabled = false;
        config.profile = true;
        config
    };
    let manager = crate::job_manager::RenderJobManager::open_at(
        &queue_store,
        crate::job_manager::JobManagerConfig {
            max_concurrent_jobs: 2,
            ..crate::job_manager::JobManagerConfig::default()
        },
    )
    .unwrap();
    let profile_manager = crate::config_profiles::ConfigProfileManager::open_at(
        fixture.path().join("config-profiles.json"),
    )
    .unwrap();
    let failed_id = manager
        .enqueue(
            make_job_config(
                broken_engine.clone(),
                fixture.path().join("should-not-exist.mp4"),
            ),
            None,
        )
        .unwrap();
    fs::remove_file(&broken_engine).unwrap();
    let queued_output = fixture.path().join("job-manager-render.mp4");
    let vm_profile_config = make_job_config(engine.clone(), queued_output.clone());
    let vm_profile = profile_manager
        .create("Queue VM fixture", vm_profile_config.clone())
        .unwrap();
    let completed_id = manager
        .enqueue_from_profile(
            vm_profile_config.clone(),
            None,
            vm_profile.id.clone(),
            vm_profile.name.clone(),
        )
        .unwrap();
    let mut updated_vm_profile = vm_profile_config.clone();
    updated_vm_profile.duration = 4.0;
    profile_manager
        .update(&vm_profile.id, updated_vm_profile)
        .unwrap();
    let gcc_output = fixture.path().join("job-manager-gcc-render.mp4");
    let mut gcc_config = make_job_config(engine.clone(), gcc_output.clone());
    gcc_config.execution_mode = crate::sono_gcc::WatchExecutionMode::SonoGcc;
    let gcc_profile = profile_manager
        .create("Queue GCC fixture", gcc_config.clone())
        .unwrap();
    let gcc_id = manager
        .enqueue_from_profile(
            gcc_config,
            None,
            gcc_profile.id.clone(),
            gcc_profile.name.clone(),
        )
        .unwrap();
    profile_manager.delete(&gcc_profile.id).unwrap();
    manager.start().unwrap();
    manager.wait_until_idle().unwrap();
    let failed = manager.inspect(&failed_id).unwrap();
    let completed = manager.inspect(&completed_id).unwrap();
    let gcc = manager.inspect(&gcc_id).unwrap();
    assert_eq!(failed.state, crate::job_manager::JobState::Failed);
    assert!(failed.diagnostic.is_some());
    assert_eq!(
        completed.state,
        crate::job_manager::JobState::Completed,
        "VM profile job failed: {:?}",
        completed.diagnostic
    );
    assert_eq!(
        gcc.state,
        crate::job_manager::JobState::Completed,
        "Sono-GCC profile job failed: {:?}",
        gcc.diagnostic
    );
    assert_eq!(
        completed.profile_id.as_deref(),
        Some(vm_profile.id.as_str())
    );
    assert_eq!(completed.profile_name.as_deref(), Some("Queue VM fixture"));
    assert_eq!(completed.config.duration, vm_profile_config.duration);
    assert_eq!(gcc.profile_id.as_deref(), Some(gcc_profile.id.as_str()));
    assert_eq!(gcc.profile_name.as_deref(), Some("Queue GCC fixture"));
    assert!(profile_manager.get(&gcc_profile.id).is_err());
    assert!(queued_output.is_file());
    assert!(gcc_output.is_file());
    let (Some(vm_started), Some(vm_finished), Some(gcc_started), Some(gcc_finished)) = (
        completed.started_unix_time_ms,
        completed.finished_unix_time_ms,
        gcc.started_unix_time_ms,
        gcc.finished_unix_time_ms,
    ) else {
        panic!("completed integration jobs must retain their execution intervals");
    };
    assert!(
        vm_started < gcc_finished && gcc_started < vm_finished,
        "two-worker renderer jobs did not overlap: VM {vm_started}..{vm_finished}, GCC {gcc_started}..{gcc_finished}"
    );
    let vm_outcome = completed.outcome.as_ref().unwrap();
    let gcc_outcome = gcc.outcome.as_ref().unwrap();
    let performance_store = crate::performance::PerformanceStore::open_default().unwrap();
    let vm_performance = performance_store
        .get(vm_outcome.performance_record_id.as_deref().unwrap())
        .unwrap();
    let gcc_performance = performance_store
        .get(gcc_outcome.performance_record_id.as_deref().unwrap())
        .unwrap();
    assert_eq!(
        gcc_performance.gcc_codegen_version.as_deref(),
        Some(crate::sono_gcc::compiler_identity().0)
    );
    assert_eq!(
        gcc_performance.gcc_runtime_abi.as_deref(),
        Some(crate::sono_gcc::compiler_identity().1)
    );
    let history_store = manager.history_store().unwrap();
    let failed_history = history_store
        .get(&crate::render_history::history_id(&failed_id, 1))
        .unwrap();
    let vm_history = history_store
        .get(&crate::render_history::history_id(&completed_id, 1))
        .unwrap();
    let gcc_history = history_store
        .get(&crate::render_history::history_id(&gcc_id, 1))
        .unwrap();
    assert_eq!(
        failed_history.status,
        crate::render_history::HistoryStatus::Failed
    );
    assert!(failed_history.error.is_some());
    assert!(failed_history.diagnostic_record_id.is_some());
    assert_eq!(
        vm_history.status,
        crate::render_history::HistoryStatus::Completed
    );
    assert_eq!(
        vm_history.profile_id.as_deref(),
        Some(vm_profile.id.as_str())
    );
    assert_eq!(
        vm_history.config_snapshot.duration,
        vm_profile_config.duration
    );
    assert_eq!(
        vm_history.performance_record_id.as_deref(),
        Some(vm_performance.id.as_str())
    );
    assert!(vm_history.diagnostic_record_id.is_some());
    assert_eq!(
        gcc_history.status,
        crate::render_history::HistoryStatus::Completed
    );
    assert_eq!(
        gcc_history.profile_id.as_deref(),
        Some(gcc_profile.id.as_str())
    );
    assert_eq!(
        gcc_history.performance_record_id.as_deref(),
        Some(gcc_performance.id.as_str())
    );
    assert_eq!(gcc_history.cache_state, gcc_performance.gcc_cache_state);
    assert!(vm_performance.queue_wait_time_ms.is_some());
    assert!(gcc_performance.queue_wait_time_ms.is_some());
    assert!(vm_performance.total_user_latency_ms.unwrap() >= vm_performance.execution_time_ms);
    assert!(gcc_performance.total_user_latency_ms.unwrap() >= gcc_performance.execution_time_ms);
    assert!(gcc_performance.gcc_cache_state.is_some());
    let backend_comparison = crate::performance::compare_records(&vm_performance, &gcc_performance);
    if gcc_performance.gcc_cache_state.as_deref() == Some("fallback") {
        assert!(!backend_comparison.comparable);
        assert!(backend_comparison
            .differences
            .iter()
            .any(|difference| difference == "effective Watch execution backend"));
    } else {
        assert!(backend_comparison.comparable);
    }
    assert_eq!(vm_outcome.rgb_sequence_sha1, gcc_outcome.rgb_sequence_sha1);
    assert_eq!(vm_outcome.sfx_event_sha1, gcc_outcome.sfx_event_sha1);
    assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains("partial.mp4")));

    // A manifest exported from the real VM history record must preserve
    // resolved inputs after the source profile changes, then submit a new
    // ordinary queue job and link its own history result to the manifest.
    let manifest_path = fixture.path().join("vm-render.sonomanifest.json");
    let manifest_generation_started = Instant::now();
    let manifest = crate::render_manifest::RenderManifest::from_history_with_performance(
        &vm_history,
        Some(&vm_performance),
    )
    .unwrap();
    let manifest_generation_elapsed = manifest_generation_started.elapsed();
    let manifest_input_bytes = manifest
        .inputs
        .iter()
        .filter(|input| input.active)
        .filter_map(|input| input.size_bytes)
        .sum::<u64>();
    manifest.save_atomic(&manifest_path).unwrap();
    let manifest = crate::render_manifest::RenderManifest::load(&manifest_path).unwrap();
    let manifest_verification_started = Instant::now();
    let verification = manifest.verify(&Default::default()).unwrap();
    let manifest_verification_elapsed = manifest_verification_started.elapsed();
    eprintln!(
        "RENDER_MANIFEST_IO active_inputs={} input_mib={:.2} generate_ms={:.3} verify_ms={:.3}",
        manifest.inputs.iter().filter(|input| input.active).count(),
        manifest_input_bytes as f64 / (1024.0 * 1024.0),
        manifest_generation_elapsed.as_secs_f64() * 1000.0,
        manifest_verification_elapsed.as_secs_f64() * 1000.0,
    );
    assert!(verification.can_reproduce_exact_backend);
    assert!(verification
        .items
        .iter()
        .filter(
            |item| item.category == crate::render_manifest::DifferenceCategory::InputContent
                && item.affects_semantics
        )
        .all(|item| item.status == crate::render_manifest::VerificationStatus::Match));
    let reproduced_output = fixture.path().join("manifest-reproduction.mp4");
    let reproduced_config = manifest
        .build_reproduction_config(&Default::default(), &reproduced_output)
        .unwrap();
    assert_eq!(reproduced_config.duration, vm_profile_config.duration);
    let reproduction_job_id = manager
        .enqueue_with_metadata(
            reproduced_config,
            None,
            manifest
                .provenance
                .profile_id
                .clone()
                .zip(manifest.provenance.profile_name.clone()),
            crate::job_manager::RenderJobMetadata {
                original_job_id: manifest.provenance.job_id.clone(),
                rerendered_from_history_id: manifest.provenance.history_id.clone(),
                reproduced_from_manifest_sha256: Some(manifest.manifest_sha256.clone()),
                ..Default::default()
            },
        )
        .unwrap();
    manager.wait_until_idle().unwrap();
    let reproduced = manager.inspect(&reproduction_job_id).unwrap();
    assert_eq!(reproduced.state, crate::job_manager::JobState::Completed);
    assert!(reproduced_output.is_file());
    assert_eq!(
        reproduced.reproduced_from_manifest_sha256.as_deref(),
        Some(manifest.manifest_sha256.as_str())
    );
    let reproduced_history = history_store
        .get(&crate::render_history::history_id(&reproduction_job_id, 1))
        .unwrap();
    assert_eq!(
        reproduced_history
            .reproduced_from_manifest_sha256
            .as_deref(),
        Some(manifest.manifest_sha256.as_str())
    );
    assert_eq!(
        reproduced_history.rgb_sequence_sha1,
        vm_history.rgb_sequence_sha1
    );
    assert_eq!(reproduced_history.sfx_event_sha1, vm_history.sfx_event_sha1);

    // Restore the missing input and retry the exact saved configuration.
    // This exercises a real failed attempt followed by a successful retry.
    fs::copy(&engine, &broken_engine).unwrap();
    manager.retry(&failed_id).unwrap();
    manager.wait_until_idle().unwrap();
    let retried = manager.inspect(&failed_id).unwrap();
    assert_eq!(retried.state, crate::job_manager::JobState::Completed);
    assert_eq!(retried.attempt, 2);
    assert_eq!(retried.previous_attempt_diagnostics.len(), 1);
    assert!(fixture.path().join("should-not-exist.mp4").is_file());
    let retry_history = history_store
        .get(&crate::render_history::history_id(&failed_id, 2))
        .unwrap();
    assert_eq!(
        retry_history.status,
        crate::render_history::HistoryStatus::Completed
    );
    assert_eq!(
        retry_history.retried_from_history_id.as_deref(),
        Some(crate::render_history::history_id(&failed_id, 1).as_str())
    );

    // Exercise the actual benchmark runner and its opt-in detailed-profile
    // overhead estimate on this short real-render fixture. The assertion
    // checks record shape only; wall-time thresholds would be machine-noise
    // sensitive and do not belong in a correctness integration test.
    let mut telemetry_config = make_job_config(
        engine.clone(),
        fixture.path().join("telemetry-benchmark.mp4"),
    );
    telemetry_config.duration = 0.25;
    telemetry_config.frame_pipeline = false;
    let telemetry_benchmark =
        crate::performance::run_benchmark(telemetry_config, 0, 1, false, true).unwrap();
    let overhead = telemetry_benchmark.telemetry_overhead.as_ref().unwrap();
    assert_eq!(overhead.detailed_samples.len(), 1);
    assert_eq!(telemetry_benchmark.backends[0].samples.len(), 1);
    eprintln!(
        "PERF_LAB_OVERHEAD lightweight={:.3}ms detailed={:.3}ms delta={:+.3}ms ({})",
        overhead.lightweight_median_ms,
        overhead.detailed_median_ms,
        overhead.overhead_ms,
        overhead.classification
    );

    // Cancel a live long render through the job manager. The final path
    // must remain absent and the partial staging file must be cleaned up.
    let cancelled_output = fixture.path().join("job-manager-cancelled.mp4");
    let mut cancellable_config = make_job_config(engine.clone(), cancelled_output.clone());
    cancellable_config.duration = 30.0;
    let cancelled_id = manager.enqueue(cancellable_config, None).unwrap();
    let activation_deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        let state = manager.inspect(&cancelled_id).unwrap().state;
        if state.is_active() {
            break;
        }
        assert_eq!(state, crate::job_manager::JobState::Queued);
        assert!(
            std::time::Instant::now() < activation_deadline,
            "cancel fixture never became active"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    manager.cancel(&cancelled_id).unwrap();
    manager.wait_until_idle().unwrap();
    let cancelled = manager.inspect(&cancelled_id).unwrap();
    assert_eq!(cancelled.state, crate::job_manager::JobState::Cancelled);
    assert!(!cancelled_output.exists());
    assert!(!fixture
        .path()
        .join(format!(
            ".job-manager-cancelled.{}.partial.mp4",
            cancelled.id
        ))
        .exists());
    drop(manager);

    // Keep the short, non-divisor frame-rate case covered end to end. The
    // default MP4 track timescale rounded this 27-frame 239 FPS clip to
    // 240 FPS and correctly failed the strict FFprobe validation.
    let short_239_output = fixture.path().join("short-239-fps.mp4");
    let short_239_report = export_using_tools(
        ExportRequest {
            engine: &engine,
            resources: &resources,
            level: &level_path,
            music: &music,
            mv: None,
            mv_background: 100.0,
            apply_engine_background_rotation: false,
            resource_overrides: &crate::render::ResourceOverrides::default(),
            output: &short_239_output,
            start_time: 0.0,
            duration: 0.11,
            whole_chart: false,
            fps: 239,
            width: 16,
            height: 24,
            // Exercise non-default shared encoder settings through the
            // actual FFmpeg invocation on this small output.
            video_crf: 22,
            video_preset: crate::render::VideoPreset::Fast,
            trace_entity_id: None,
            level_option_overrides: &[],
            skin_name: None,
            particles_enabled: false,
            sfx_enabled: false,
            sfx_volume: 1.0,
            bgm_enabled: false,
            bgm_volume: 1.0,
            playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
            audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
            direct_gpu_encode: false,
            hw_mv_decode: true,
            hw_video_encode: false,
            ffmpeg_filter_threads: true,
            ui: &ui,
            presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
            watermark: &crate::watermark::WatermarkConfig::default(),
            backend: crate::render::RenderBackend::Cpu,
            execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
            watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::Permissive,
            watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
            parallel_watch_updates: true,
            watch_workers: None,
            compile_sono_gcc_on_demand: true,
            profile: false,
            profile_frames: false,
            validate_determinism: false,
            concurrent_sfx_prepass: false,
            frame_pipeline: true,
            replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
        },
        Box::new(|_| {}),
        || Ok(tools.clone()),
    )
    .unwrap();
    assert_eq!(short_239_report.submitted_frames, 27);
    assert!(short_239_output.is_file());

    for phase in [
        crate::export_progress::ExportPhase::Rendering,
        crate::export_progress::ExportPhase::AudioEncoding,
        crate::export_progress::ExportPhase::Finalizing,
    ] {
        let output = fixture.path().join("cancelled.mp4");
        fs::write(&output, b"prior output").unwrap();
        let control = crate::export_control::ExportControl::default();
        let cancel = control.clone();
        let result = export_using_tools_controlled(
            ExportRequest {
                engine: &engine,
                resources: &resources,
                level: &level_path,
                music: &music,
                mv: Some(&mv),
                mv_background: 40.0,
                apply_engine_background_rotation: false,
                resource_overrides: &Default::default(),
                output: &output,
                start_time: 0.0,
                duration: 0.5,
                whole_chart: false,
                fps: 12,
                width: 64,
                height: 36,
                video_crf: 18,
                video_preset: crate::render::VideoPreset::Medium,
                trace_entity_id: None,
                level_option_overrides: &[],
                skin_name: None,
                particles_enabled: false,
                sfx_enabled: true,
                sfx_volume: 1.0,
                bgm_enabled: true,
                bgm_volume: 1.0,
                playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
                audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
                direct_gpu_encode: false,
                hw_mv_decode: true,
                hw_video_encode: false,
                ffmpeg_filter_threads: true,
                ui: &ui,
                presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
                watermark: &crate::watermark::WatermarkConfig::default(),
                backend: crate::render::RenderBackend::Cpu,
                execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
                watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::Permissive,
                watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
                parallel_watch_updates: true,
                watch_workers: None,
                compile_sono_gcc_on_demand: true,
                profile: false,
                profile_frames: false,
                validate_determinism: false,
                concurrent_sfx_prepass: false,
                frame_pipeline: true,
                replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
            },
            Box::new(move |event| {
                if event.phase == phase {
                    cancel.cancel();
                }
            }),
            || Ok(tools.clone()),
            control,
        );
        assert!(result.unwrap_err().is::<crate::export_control::Cancelled>());
        assert_eq!(fs::read(&output).unwrap(), b"prior output");
        assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("sono-")));
    }
    // Failure after video+audio construction (probe) must preserve a prior
    // output and clean every staged media file, never publish partial data.
    let output = fixture.path().join("preserved.mp4");
    fs::write(&output, b"prior output").unwrap();
    let mut broken_tools = tools.clone();
    broken_tools.ffprobe = fixture.path().join("missing-ffprobe");
    let result = export_using_tools(
        ExportRequest {
            engine: &engine,
            resources: &resources,
            level: &level_path,
            music: &music,
            mv: None,
            mv_background: 100.0,
            apply_engine_background_rotation: false,
            resource_overrides: &crate::render::ResourceOverrides::default(),
            output: &output,
            start_time: 0.0,
            duration: 0.25,
            whole_chart: false,
            fps: 12,
            width: 64,
            height: 36,
            video_crf: 18,
            video_preset: crate::render::VideoPreset::Medium,
            trace_entity_id: None,
            level_option_overrides: &[],
            skin_name: None,
            particles_enabled: false,
            sfx_enabled: true,
            sfx_volume: 1.0,
            bgm_enabled: false,
            bgm_volume: 1.0,
            playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
            audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
            direct_gpu_encode: false,
            hw_mv_decode: true,
            hw_video_encode: false,
            ffmpeg_filter_threads: true,
            ui: &ui,
            presentation: &crate::chart_presentation::ChartPresentationConfig::default(),
            watermark: &crate::watermark::WatermarkConfig::default(),
            backend: crate::render::RenderBackend::Cpu,
            execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
            watch_compatibility_policy: crate::runtime::WatchCompatibilityPolicy::Permissive,
            watch_random_seed: crate::runtime::DEFAULT_WATCH_RANDOM_SEED,
            parallel_watch_updates: true,
            watch_workers: None,
            compile_sono_gcc_on_demand: true,
            profile: false,
            profile_frames: false,
            validate_determinism: false,
            concurrent_sfx_prepass: false,
            frame_pipeline: true,
            replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
        },
        Box::new(|_| {}),
        || Ok(broken_tools),
    );
    assert!(result.unwrap_err().to_string().contains("FFprobe"));
    assert_eq!(fs::read(&output).unwrap(), b"prior output");
    assert!(fs::read_dir(fixture.path()).unwrap().all(|entry| !entry
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("sono-")));
}

#[test]
fn no_sfx_production_export_has_no_prepass() {
    assert_eq!(prepass_plan(false, false), PrepassPlan::None);
    assert_eq!(prepass_plan(true, false), PrepassPlan::None);
    assert_eq!(prepass_plan(false, true), PrepassPlan::FullValidation);
    assert_eq!(prepass_plan(true, true), PrepassPlan::FullValidation);
}

#[test]
fn explicit_determinism_validation_compares_draw_and_rgb_hashes() {
    let diagnostic = |draw: &str, rgb: &str| FrameDiagnostic {
        mv_media_pts: None,
        output_local_frame_index: 0,
        global_frame_index: 0,
        requested_timeline_time: 0.0,
        runtime_timeline: None,
        runtime_update: [0.0; 4],
        runtime_update_after_callbacks: [0.0; 4],
        timescale: 1.0,
        callback_count: 0,
        vm_evaluations: 0,
        sono_gcc_regions_executed: 0,
        sono_gcc_vm_to_native_cut_calls: 0,
        runtime_frame_count: 0,
        runtime_entity_count: 0,
        active_entity_count: 0,
        draw_count: 0,
        raw_draw_sha1: draw.to_owned(),
        rgb_sha1: rgb.to_owned(),
        target_entity_draws: Vec::new(),
        audio_events: Vec::new(),
        scheduled_effects: Vec::new(),
        scheduled_looped_effects: Vec::new(),
        scheduled_looped_effect_stops: Vec::new(),
    };
    let first = [diagnostic("draw-a", "rgb-a")];
    assert!(compare_frame_diagnostics(
        &first,
        &[diagnostic("draw-a", "rgb-a")]
    ));
    assert!(!compare_frame_diagnostics(
        &first,
        &[diagnostic("draw-b", "rgb-a")]
    ));
    assert!(!compare_frame_diagnostics(
        &first,
        &[diagnostic("draw-a", "rgb-b")]
    ));
    assert!(!compare_frame_diagnostics(&first, &[]));
}

#[test]
fn streaming_without_preflight_matches_sequential_baumkuchen_frame() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping streaming_without_preflight_matches_sequential_baumkuchen_frame: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let make_session = || {
        FrameSession::new_configured(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &resources,
            defaults.get("skins").unwrap(),
            defaults.get("backgrounds").map(String::as_str),
            defaults.get("effects").map(String::as_str),
            defaults.get("particles").map(String::as_str),
            320,
            180,
            12,
            &[(1, 10.8), (22, 1.0)],
            false,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            0.25,
            crate::render::RenderBackend::Wgpu,
            true,
            false,
        )
        .unwrap()
    };
    let expected_frame = make_session().render_global_frame(0).unwrap();
    let session = make_session();
    let range = FrameRange {
        first_index: 0,
        frame_count: 1,
        fps: 12,
    };
    let mut output = Vec::new();
    let frames = stream_frames(
        session,
        range,
        &mut output,
        None,
        &package.watch,
        None,
        None,
        "FFmpeg handoff",
        "FFmpeg final input flush/close",
        None,
        true,
    )
    .unwrap();
    assert_eq!(frames.len(), 1);
    assert_eq!(
        frames[0].rgb_sha1,
        crate::offline::hash_rgb(&expected_frame.rgb)
    );
    assert_eq!(output.len(), 320 * 180 * 3);
}

#[test]
fn mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping mv_pipeline_matches_sequential_and_cpu_wgpu_share_composition: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let Some(tools) = crate::export_mv::tests::tools() else {
        return;
    };
    let fixture = crate::export_mv::tests::fixture_yuv420p_smooth(&tools, false);
    let mv = fixture.path().join("timestamped.mkv");
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let range = FrameRange::new(0.0, 1.5, 8).unwrap();
    let timeline = crate::export_timeline::ExportTimeline::new(0.0, range, -0.125).unwrap();
    let make = |backend, mv_enabled| {
        let mut session = FrameSession::new_configured(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &resources,
            defaults.get("skins").unwrap(),
            defaults.get("backgrounds").map(String::as_str),
            defaults.get("effects").map(String::as_str),
            defaults.get("particles").map(String::as_str),
            64,
            36,
            8,
            &[(1, 10.8), (22, 1.0)],
            true,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            1.5,
            backend,
            false,
            false,
        )
        .unwrap();
        if mv_enabled {
            session
                .configure_mv(&tools, &mv, timeline, &Default::default())
                .unwrap();
        }
        session
    };
    let mut backend_rgbs = Vec::new();
    for backend in [
        crate::render::RenderBackend::Cpu,
        crate::render::RenderBackend::Wgpu,
    ] {
        let mut sequential_rgb = Vec::new();
        let expected = stream_frames(
            make(backend, true),
            range,
            &mut sequential_rgb,
            None,
            &package.watch,
            None,
            None,
            "test handoff",
            "test close",
            None,
            true,
        )
        .unwrap();
        assert_eq!(
            expected.iter().map(|f| f.mv_media_pts).collect::<Vec<_>>(),
            vec![
                None,
                Some(0.0),
                Some(0.0),
                Some(0.25),
                Some(0.25),
                Some(0.5),
                Some(0.5),
                Some(0.75),
                Some(0.75),
                None,
                None,
                None
            ]
        );
        let mut pipeline_rgb = Vec::new();
        let output = stream_frames_pipelined(
            make(backend, true),
            range,
            &mut pipeline_rgb,
            Some(&expected),
            &package.watch,
            None,
            false,
            true,
        )
        .unwrap_or_else(|error| panic!("{backend:?} pipelined pass failed: {error:#}"));
        assert_eq!(
            hash_audio_requests(&output.audio_requests).unwrap(),
            hash_audio_requests(&collect_audio_requests(&expected)).unwrap()
        );
        assert_eq!(pipeline_rgb, sequential_rgb);
        assert!(compare_frame_diagnostics(&expected, &output.diagnostics));
        let mut without_mv = Vec::new();
        stream_frames(
            make(backend, false),
            range,
            &mut without_mv,
            None,
            &package.watch,
            None,
            None,
            "test handoff",
            "test close",
            None,
            false,
        )
        .unwrap();
        let bytes = 64 * 36 * 3;
        // MV Background Policy: when MV is enabled without a decoded frame
        // (frames 0, 9, 10, 11), the SCP static background defaults to black
        // rather than showing underneath the MV, so those frames differ from
        // `without_mv`. CPU/WGPU parity is still strictly asserted below.
        for n in [0, 9, 10, 11] {
            assert_ne!(
                sequential_rgb[n * bytes..(n + 1) * bytes],
                without_mv[n * bytes..(n + 1) * bytes]
            );
        }
        assert_ne!(
            sequential_rgb[bytes..9 * bytes],
            without_mv[bytes..9 * bytes]
        );
        backend_rgbs.push(sequential_rgb);
    }
    // Catastrophic-fault check only: GPU output need not match CPU output pixel
    // for pixel, so require a small mean channel difference and few outliers.
    let (cpu_rgb, gpu_rgb) = (&backend_rgbs[0], &backend_rgbs[1]);
    assert_eq!(cpu_rgb.len(), gpu_rgb.len());
    let total_diff: u64 = cpu_rgb
        .iter()
        .zip(gpu_rgb.iter())
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum();
    let mean_diff = total_diff as f64 / cpu_rgb.len() as f64;
    let large_diffs = cpu_rgb
        .iter()
        .zip(gpu_rgb.iter())
        .filter(|(a, b)| a.abs_diff(**b) > 48)
        .count();
    let large_fraction = large_diffs as f64 / cpu_rgb.len() as f64;
    assert!(
        mean_diff <= 6.0,
        "CPU/WGPU MV composition mean channel difference: {mean_diff:.3}"
    );
    assert!(
        large_fraction < 0.01,
        "CPU/WGPU MV composition: {large_diffs} channel values differ by more than 48 ({:.3}%)",
        large_fraction * 100.0
    );
    // A closed output must cancel the bounded pipeline and release its
    // decoder, even with prepared MV snapshots still in the queue.
    let error = stream_frames_pipelined(
        make(crate::render::RenderBackend::Cpu, true),
        range,
        BrokenSink,
        None,
        &package.watch,
        None,
        false,
        false,
    )
    .err()
    .unwrap();
    assert!(error
        .chain()
        .any(|e| e.to_string().contains("simulated FFmpeg stdin closure")));
}

#[test]
fn wgpu_pipeline_matches_sequential_rgb_with_determinism_validation() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping wgpu_pipeline_matches_sequential_rgb_with_determinism_validation: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let make_session = || {
        FrameSession::new_configured(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &resources,
            defaults.get("skins").unwrap(),
            defaults.get("backgrounds").map(String::as_str),
            defaults.get("effects").map(String::as_str),
            defaults.get("particles").map(String::as_str),
            64,
            36,
            12,
            &[(1, 10.8), (22, 1.0)],
            true,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            2.0,
            crate::render::RenderBackend::Wgpu,
            false,
            false,
        )
        .unwrap()
    };
    let range = FrameRange {
        first_index: 0,
        frame_count: 24,
        fps: 12,
    };
    let mut sequential_rgb = Vec::new();
    let expected = stream_frames(
        make_session(),
        range,
        &mut sequential_rgb,
        None,
        &package.watch,
        None,
        None,
        "FFmpeg handoff",
        "FFmpeg final input flush/close",
        None,
        true,
    )
    .unwrap();
    let mut pipeline_rgb = Vec::new();
    let output = stream_frames_pipelined(
        make_session(),
        range,
        &mut pipeline_rgb,
        Some(&expected),
        &package.watch,
        None,
        false,
        true,
    )
    .unwrap();
    assert_eq!(pipeline_rgb, sequential_rgb);
    assert!(compare_frame_diagnostics(&expected, &output.diagnostics));
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|frame| frame.global_frame_index)
            .collect::<Vec<_>>(),
        (0..range.frame_count).collect::<Vec<_>>(),
    );
}

#[test]
fn bounded_pipeline_matches_sequential_hashes_and_preserves_fifo() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping bounded_pipeline_matches_sequential_hashes_and_preserves_fifo: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults.get("skins").unwrap();
    let background = defaults.get("backgrounds").map(String::as_str);
    let effects = defaults.get("effects").map(String::as_str);
    let particles = defaults.get("particles").map(String::as_str);
    let options = [(1, 10.8), (22, 1.0)];
    let make_session = |ui| {
        FrameSession::new_configured(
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
            true,
            ui,
            0.0,
            10.0,
            crate::render::RenderBackend::Cpu,
            false,
            false,
        )
        .unwrap()
    };
    let range = FrameRange {
        first_index: 0,
        frame_count: 24,
        fps: 12,
    };
    let mut sequential = make_session(crate::render_ui::RendererUiConfig::default());
    let sequential_frames: Vec<_> = (0..range.frame_count)
        .map(|local| {
            let global = range.index(local).unwrap();
            let frame = sequential.render_global_frame(global).unwrap();
            (global, hash_rgb(&frame.rgb), frame.report.vm_evaluations)
        })
        .collect();
    let mut output = Vec::new();
    let pipelined = stream_frames_pipelined(
        make_session(crate::render_ui::RendererUiConfig::default()),
        range,
        &mut output,
        None,
        &package.watch,
        None,
        false,
        true,
    )
    .unwrap();
    let pipelined_frames: Vec<_> = pipelined
        .diagnostics
        .iter()
        .map(|frame| {
            (
                frame.global_frame_index,
                frame.rgb_sha1.clone(),
                frame.vm_evaluations,
            )
        })
        .collect();
    assert_eq!(sequential_frames, pipelined_frames);
    assert_eq!(
        pipelined
            .diagnostics
            .iter()
            .map(|frame| frame.output_local_frame_index)
            .collect::<Vec<_>>(),
        (0..range.frame_count).collect::<Vec<_>>()
    );
    assert!(pipelined.stats.queue_high_water > 0);
    assert!(pipelined.stats.queue_high_water <= pipelined.stats.queue_capacity);
    assert_eq!(output.len(), 64 * 36 * 3 * range.frame_count as usize);

    let short_range = FrameRange {
        frame_count: 8,
        ..range
    };
    let slowed = stream_frames_pipelined(
        make_session(crate::render_ui::RendererUiConfig::default()),
        short_range,
        // The consumer must be slower than debug Watch evaluation for
        // this control to exercise backpressure rather than just FIFO.
        SlowSink(Duration::from_millis(200)),
        None,
        &package.watch,
        None,
        false,
        false,
    )
    .unwrap();
    assert_eq!(slowed.stats.queue_high_water, FRAME_QUEUE_CAPACITY);
    assert!(slowed.stats.producer_blocked_ms > 0.0);

    let broken = stream_frames_pipelined(
        make_session(crate::render_ui::RendererUiConfig::default()),
        short_range,
        BrokenSink,
        None,
        &package.watch,
        None,
        false,
        false,
    );
    assert!(format!("{:#}", broken.err().unwrap()).contains("simulated FFmpeg stdin closure"));

    let panicked = stream_frames_pipelined(
        make_session(crate::render_ui::RendererUiConfig::default()),
        short_range,
        PanickingSink,
        None,
        &package.watch,
        None,
        false,
        false,
    );
    assert!(panicked
        .err()
        .unwrap()
        .to_string()
        .contains("worker panicked"));

    let mut failing_ui = crate::render_ui::RendererUiConfig::default();
    failing_ui.mode = crate::render_ui::GameplayUiMode::Legacy;
    failing_ui.enabled = true;
    failing_ui.primary_metric.provider = crate::render_ui::UiValueProvider::EngineMetric {
        key: "missing".to_owned(),
    };
    let producer_failure = stream_frames_pipelined(
        make_session(failing_ui),
        FrameRange {
            frame_count: 1,
            ..range
        },
        Vec::new(),
        None,
        &package.watch,
        None,
        false,
        false,
    );
    assert!(
        format!("{:#}", producer_failure.err().unwrap()).contains("no authoritative Watch source")
    );
}

#[test]
fn baumkuchen_1080p_pipeline_matches_sequential_rgb_and_known_sfx_workload() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping baumkuchen_1080p_pipeline_matches_sequential_rgb_and_known_sfx_workload: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults.get("skins").unwrap();
    let background = defaults.get("backgrounds").map(String::as_str);
    let effects = defaults.get("effects").map(String::as_str);
    let particles = defaults.get("particles").map(String::as_str);
    let options = [(1, 10.8), (22, 1.0)];
    let range = FrameRange {
        first_index: 0,
        frame_count: 120,
        fps: 60,
    };
    let make_session = || {
        FrameSession::new_configured(
            &package.watch,
            &package.rom,
            &package.configuration,
            &level,
            &resources,
            skin,
            background,
            effects,
            particles,
            1920,
            1080,
            60,
            &options,
            true,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            2.0,
            crate::render::RenderBackend::Wgpu,
            true,
            false,
        )
        .unwrap()
    };
    let mut sequential = make_session();
    let sequential_hashes: Vec<_> = (0..range.frame_count)
        .map(|local| {
            let global = range.index(local).unwrap();
            let frame = sequential.render_global_frame(global).unwrap();
            (global, crate::offline::hash_rgb(&frame.rgb))
        })
        .collect();
    let session = make_session();
    let output = stream_frames_pipelined(
        session,
        range,
        DiscardSink,
        None,
        &package.watch,
        None,
        false,
        true,
    )
    .unwrap();
    let pipelined_hashes: Vec<_> = output
        .diagnostics
        .iter()
        .map(|frame| (frame.global_frame_index, frame.rgb_sha1.clone()))
        .collect();
    assert_eq!(pipelined_hashes, sequential_hashes);
    // Re-pinned after correcting Sonolus Pre/Post return semantics: the
    // compiled scheduler now preserves one additional loop interval.
    // Independent sequential and pipelined traversals must still agree.
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|frame| frame.runtime_frame_count)
            .sum::<u64>(),
        120
    );
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|frame| frame.callback_count as u64)
            .sum::<u64>(),
        10_890
    );
    // The earlier 12,871,006 pin predates the shared binary32 Watch
    // semantics. Keep the current interpreter count pinned and compare it
    // with the independently constructed event-only session below.
    // 12,871,108 became 12,871,120 when the host began supplying the
    // documented Runtime Environment safe area (indices 5-8); without those
    // four writes the engine takes the earlier path and the old count.
    assert_eq!(
        output
            .diagnostics
            .iter()
            .map(|frame| frame.vm_evaluations)
            .sum::<u64>(),
        12_871_120
    );

    let event_session = EventSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        &resources,
        skin,
        background,
        effects,
        particles,
        1920,
        1080,
        60,
        &options,
        true,
        true,
        false,
    )
    .unwrap();
    let events =
        collect_event_only_requests(event_session, range, true, &AtomicU8::new(0)).unwrap();
    // Loop instance ids are the random binary32 handles of Sonolus 1.1.5
    // (compatibility research), recorded as bit patterns. Check them on their
    // own, and pin the timeline with each id replaced by its order of first
    // use, which is what this hash covered when ids were sequential.
    let mut handles: Vec<i64> = Vec::new();
    let mut ordinal = |id: i64| match handles.iter().position(|seen| *seen == id) {
        Some(at) => at as i64,
        None => {
            let handle = f32::from_bits(u32::try_from(id).unwrap());
            assert!((1.0..2.0).contains(&handle), "handle {handle}");
            handles.push(id);
            handles.len() as i64 - 1
        }
    };
    let mut numbered = events.requests.clone();
    for start in &mut numbered.2 {
        start.instance_id = ordinal(start.instance_id);
    }
    for stop in &mut numbered.3 {
        stop.instance_id = ordinal(stop.instance_id);
    }
    // Every start has its own handle, and every stop names a started one.
    assert_eq!(handles.len(), events.requests.2.len());
    assert_eq!(
        hash_audio_requests(&numbered).unwrap(),
        "f4249ef11d7daa67f0b96213d09f81c847f4b14a"
    );
    assert_eq!(
        count_audio_requests(&events.requests),
        SfxEventCounts {
            audio_events: 0,
            scheduled_effects: 615,
            loop_starts: 90,
            loop_stops: 90,
        }
    );
    // The authoritative serial Watch producer supplies exactly this timeline.
    assert_eq!(
        hash_audio_requests(&output.audio_requests).unwrap(),
        hash_audio_requests(&events.requests).unwrap()
    );
    assert_eq!(
        hash_audio_requests(&collect_audio_requests(&output.diagnostics)).unwrap(),
        hash_audio_requests(&output.audio_requests).unwrap()
    );
    assert_eq!(events.runtime_frames, 120);
    assert_eq!(events.callbacks, 10_890);
    assert_eq!(events.evaluations, 12_871_120);
    assert_eq!(events.checkpoints.len(), 1);
    let checkpoint = &events.checkpoints[0];
    assert_eq!((checkpoint.watch_start, checkpoint.watch_end), (0.0, 2.0));
    assert_eq!(checkpoint.runtime_frames, 120);
    assert_eq!(checkpoint.callbacks, events.callbacks);
    assert_eq!(checkpoint.evaluations, events.evaluations);
    assert_eq!(checkpoint.sfx_events, [0, 615, 90, 90]);
    assert_eq!(
        checkpoint.callback_stages.values().sum::<u64>(),
        events.callbacks
    );
    assert!(checkpoint.draw_commands > 0);
    assert!(checkpoint.global_memory_entries > 0);
}

#[test]
fn authoritative_pipeline_baumkuchen_events_match_reference_and_sequential_frames() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
        eprintln!(
            "skipping authoritative_pipeline_baumkuchen_events_match_reference_and_sequential_frames: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let package = crate::formats::load_engine(&engine_path).unwrap();
    let level = crate::formats::load_level(&level_path).unwrap();
    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults.get("skins").unwrap();
    let background = defaults.get("backgrounds").map(String::as_str);
    let effects = defaults.get("effects").map(String::as_str);
    let particles = defaults.get("particles").map(String::as_str);
    let options = [(1, 10.8), (22, 1.0)];
    let make_event_session = || {
        EventSession::new_configured(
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
            true,
            false,
            false,
        )
        .unwrap()
    };
    let make_frame_session = || {
        FrameSession::new_configured(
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
            true,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            10.0,
            crate::render::RenderBackend::Cpu,
            false,
            false,
        )
        .unwrap()
    };
    let range = FrameRange {
        first_index: 0,
        frame_count: 120,
        fps: 12,
    };
    let sequential_events =
        collect_event_only_requests(make_event_session(), range, false, &AtomicU8::new(0)).unwrap();
    let mut sequential_session = make_frame_session();
    let sequential_hashes: Vec<_> = (0..range.frame_count)
        .map(|index| {
            let frame = sequential_session
                .render_global_frame(range.index(index).unwrap())
                .unwrap();
            hash_rgb(&frame.rgb)
        })
        .collect();

    let mut rgb = Vec::new();
    let concurrent = stream_frames_pipelined(
        make_frame_session(),
        range,
        &mut rgb,
        None,
        &package.watch,
        None,
        false,
        true,
    )
    .unwrap();
    assert_eq!(
        hash_audio_requests(&sequential_events.requests).unwrap(),
        hash_audio_requests(&concurrent.audio_requests).unwrap()
    );
    assert_eq!(
        count_audio_requests(&sequential_events.requests),
        count_audio_requests(&concurrent.audio_requests)
    );
    assert!(
        count_audio_requests(&concurrent.audio_requests).audio_events
            + count_audio_requests(&concurrent.audio_requests).scheduled_effects
            + count_audio_requests(&concurrent.audio_requests).loop_starts
            + count_audio_requests(&concurrent.audio_requests).loop_stops
            > 0
    );
    assert_eq!(
        sequential_events.runtime_frames,
        concurrent
            .diagnostics
            .iter()
            .map(|f| f.runtime_frame_count)
            .sum::<u64>()
    );
    assert_eq!(
        sequential_events.callbacks,
        concurrent
            .diagnostics
            .iter()
            .map(|f| f.callback_count as u64)
            .sum::<u64>()
    );
    assert_eq!(
        sequential_events.evaluations,
        concurrent
            .diagnostics
            .iter()
            .map(|f| f.vm_evaluations)
            .sum::<u64>()
    );
    let concurrent_hashes: Vec<_> = concurrent
        .diagnostics
        .iter()
        .map(|frame| frame.rgb_sha1.clone())
        .collect();
    assert_eq!(sequential_hashes, concurrent_hashes);
    assert_eq!(
        hash_sequence(&sequential_hashes),
        hash_sequence(&concurrent_hashes)
    );
    assert_eq!(rgb.len(), 64 * 36 * 3 * 120);
}

#[test]
fn bgm_preparation_inserts_samples_instead_of_shifting_timestamps() {
    let timeline = crate::export_timeline::ExportTimeline::new(
        0.0,
        FrameRange::new(0.0, 1.0, 12).unwrap(),
        -0.05,
    )
    .unwrap();
    let filter = timeline.bgm_filter();
    assert!(filter.contains("adelay=2205S:all=1"));
    assert!(filter.contains("apad=whole_len=44100,atrim=end_sample=44100"));
    assert!(filter.ends_with("asetpts=N/SR/TB"));
}

#[test]
fn bgm_is_mapped_alone_without_sfx_and_mixed_when_sfx_exists() {
    let without_sfx = audio_map_args(true, false).join(" ");
    assert!(without_sfx.contains("1:a:0"));
    assert!(!without_sfx.contains("atrim")); // BGM is already zero-based PCM.

    let with_sfx = audio_map_args(true, true).join(" ");
    assert!(with_sfx.contains("[1:a]"));
    assert!(with_sfx.contains("[2:a]"));
    assert!(with_sfx.contains("amix=inputs=2"));
    assert!(with_sfx.contains("normalize=0"));

    let sfx_only = audio_map_args(false, true).join(" ");
    assert!(sfx_only.contains("1:a:0"));
    assert!(!sfx_only.contains("atrim"));
    assert_eq!(audio_map_args(false, false), ["-map", "0:v:0"]);
}

#[test]
fn validate_probe_allows_bounded_aac_padding_and_rejects_truncation_or_overrun() {
    let make_probe = |format_dur: &str, video_dur: &str, audio_dur: Option<&str>| {
        let mut streams = vec![serde_json::json!({
            "codec_type": "video",
            "codec_name": "h264",
            "pix_fmt": "yuv420p",
            "width": 1920,
            "height": 1080,
            "nb_frames": "120",
            "avg_frame_rate": "60/1",
            "duration": video_dur,
            "start_time": "0.000000"
        })];
        if let Some(adur) = audio_dur {
            streams.push(serde_json::json!({
                "codec_type": "audio",
                "codec_name": "aac",
                "duration": adur,
                "start_time": "0.000000"
            }));
        }
        serde_json::json!({
            "streams": streams,
            "format": { "duration": format_dur }
        })
    };

    // 87 AAC frames @ 44.1 kHz = 89088 / 44100 = 2.020136 s (+20.14 ms > 1/60 = 16.67 ms).
    let with_aac_pad = make_probe("2.020136", "2.000000", Some("2.020136"));
    validate_probe(&with_aac_pad, 120, 1920, 1080, 60, 2.0, true).unwrap();

    // Video-only export stays strict at 1/fps.
    let video_only_over = make_probe("2.020136", "2.000000", None);
    assert!(validate_probe(&video_only_over, 120, 1920, 1080, 60, 2.0, false).is_err());

    // Truncation and gross overrun are still rejected.
    let truncated = make_probe("1.900000", "2.000000", Some("1.900000"));
    assert!(validate_probe(&truncated, 120, 1920, 1080, 60, 2.0, true).is_err());
    let gross_overrun = make_probe("2.500000", "2.000000", Some("2.500000"));
    assert!(validate_probe(&gross_overrun, 120, 1920, 1080, 60, 2.0, true).is_err());
}

#[test]
#[ignore = "real 4:3 1440x1080 Intro -> Chart -> Ending MP4 export; requires local TestingSuite fixtures"]
fn real_chart_presentation_4_3_1440x1080_export() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repo.join(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    if !engine.is_file() || !resources.is_file() || !level.is_file() {
        eprintln!("skipping real_chart_presentation_4_3_1440x1080_export: fixtures unavailable");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("presentation_4_3_1440x1080.mp4");
    let mut config: crate::render::RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine,
        "resources": resources,
        "level": level,
        "output": out,
        "start_time": 0.0,
        "duration": 1.0,
        "fps": 30,
        "width": 1440,
        "height": 1080,
        "layers": { "particles": false, "sfx": false, "bgm": false },
        "backend": "wgpu",
        "presentation": {
            "enabled": true,
            "intro_enabled": true,
            "results_enabled": true,
            "only_on_full_chart": false,
            "aspect_mode": "4:3",
            "intro": { "duration_seconds": 1.0, "transition_seconds": 0.25 },
            "results": { "duration_seconds": 1.0, "transition_seconds": 0.25 }
        }
    }))
    .unwrap();
    config.presentation.aspect_mode = crate::chart_presentation::AspectMode::FourThree;
    let report = export_config_with_progress(&config, Box::new(|_| {})).unwrap();
    let probe = &report.probe;
    let vstream = probe["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("video stream missing");
    let nb_frames: u64 = vstream["nb_frames"].as_str().unwrap().parse().unwrap();
    let duration: f64 = probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(vstream["width"].as_u64(), Some(1440));
    assert_eq!(vstream["height"].as_u64(), Some(1080));
    assert_eq!(nb_frames, 90, "expected 30 intro + 30 chart + 30 results");
    assert!(
        (duration - 3.0).abs() <= 0.05,
        "expected ~3.0s duration, got {duration}s (output={})",
        out.display()
    );
}

#[test]
#[ignore = "real SIGNAL live-MV combo glow frame capture; requires local SIGNAL fixture"]
fn real_signal_mv_export_combo_glow_capture() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repo.join("TestingSuite/Next Sekai Engine/levels/Signal/signal.json.gz");
    let mv =
        repo.join("TestingSuite/Next Sekai Engine/levels/Signal/SIGNAL_213beda49383667f_CFR60.mp4");
    if !engine.is_file() || !resources.is_file() || !level.is_file() || !mv.is_file() {
        eprintln!("skipping real_signal_mv_export_combo_glow_capture: SIGNAL fixtures unavailable");
        return;
    }
    let out_dir = repo.join("target/signal-glow-check");
    std::fs::create_dir_all(&out_dir).unwrap();
    let mp4_out = out_dir.join("signal_mv_t15.mp4");
    let png_out = out_dir.join("signal_live_mv_t15.png");
    let config: crate::render::RenderConfig = serde_json::from_value(serde_json::json!({
        "engine": engine,
        "resources": resources,
        "level": level,
        "mv": mv,
        "mv_enabled": true,
        "output": mp4_out,
        "start_time": 14.5,
        "duration": 1.0,
        "fps": 30,
        "width": 1280,
        "height": 720,
        "layers": { "particles": false, "sfx": false, "bgm": false },
        "backend": "wgpu"
    }))
    .unwrap();
    export_config_with_progress(&config, Box::new(|_| {})).unwrap();
    let tools = crate::export_mv::tests::tools().expect("managed FFmpeg tools");
    let status = std::process::Command::new(&tools.ffmpeg)
        .args(["-v", "error", "-y", "-ss", "0.5", "-i"])
        .arg(&mp4_out)
        .args(["-frames:v", "1"])
        .arg(&png_out)
        .status()
        .unwrap();
    assert!(status.success(), "ffmpeg frame extraction failed");
    assert!(
        png_out.is_file(),
        "expected captured frame at {}",
        png_out.display()
    );
}

#[test]
#[ignore = "full-duration AP ending audio, fade-to-black, and hold verification; requires local TestingSuite fixtures"]
fn real_chart_presentation_full_ap_ending_audio_fade_hold() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level_dir =
        repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now");
    let level = level_dir.join("Baumkuchen x Retry Now.json.gz");
    let music = level_dir.join(
        "ANIMATION_VIDIO_Baumkuchen_and_Credits_X_Retry_Now_Sub_English_and_jangan_NAKISO_amaamala_1789700599.mp3",
    );
    if !engine.is_file() || !resources.is_file() || !level.is_file() || !music.is_file() {
        eprintln!(
            "skipping real_chart_presentation_full_ap_ending_audio_fade_hold: fixtures unavailable"
        );
        return;
    }
    let tools = crate::export_mv::tests::tools()
        .expect("managed FFmpeg 8.1 pair for full AP ending acceptance test");
    let out_dir = repo.join("target/acceptance-output");
    std::fs::create_dir_all(&out_dir).unwrap();
    let output_path = out_dir.join("chart-presentation-full-ap-ending.mp4");
    let mid_png = out_dir.join("ap-ending-mid.png");
    let tail_png = out_dir.join("ap-ending-final-black.png");

    let fps = 30u32;
    let chart_duration = 1.0_f64;
    let results_duration = crate::chart_presentation::DEFAULT_AP_VIDEO_DURATION_SECONDS;
    let expected_chart_frames = (chart_duration * f64::from(fps)).round() as u64;
    let expected_results_frames = (results_duration * f64::from(fps)).round() as u64;
    let expected_total_frames = expected_chart_frames + expected_results_frames;
    let expected_total_duration = expected_total_frames as f64 / f64::from(fps);

    let mut config = RenderConfig::default();
    config.engine = engine;
    config.resources = resources;
    config.level = level;
    config.music = Some(music.clone());
    config.output = Some(output_path.clone());
    config.start_time = 0.0;
    config.duration = chart_duration;
    config.fps = fps;
    config.width = 640;
    config.height = 360;
    config.backend = crate::render::RenderBackend::Cpu;
    config.layers.particles = false;
    config.layers.sfx = false;
    config.layers.bgm = true;
    config.presentation.enabled = true;
    config.presentation.intro_enabled = false;
    config.presentation.results_enabled = true;
    config.presentation.only_on_full_chart = false;
    config.presentation.results.duration_seconds = results_duration;
    config.presentation.results.transition_seconds = 0.3;
    config.presentation.results_source = crate::chart_presentation::ResultDataMode::Manual;
    config.presentation.manual_results = Some(crate::chart_presentation::ChartResultsSummary {
        source: crate::chart_presentation::ResultDataSource::ManualOverride,
        score: 1_000_000,
        perfect: 1200,
        great: 0,
        good: 0,
        bad: 0,
        miss: 0,
        max_combo: 1200,
        is_all_perfect: true,
        is_full_combo: true,
        potentially_incomplete: false,
    });

    let tools_for_export = tools.clone();
    let report = export_using_tools(
        ExportRequest {
            engine: &config.engine,
            resources: &config.resources,
            level: &config.level,
            music: &music,
            mv: None,
            mv_background: 0.0,
            apply_engine_background_rotation: false,
            resource_overrides: &config.resource_overrides,
            output: &output_path,
            start_time: config.start_time,
            duration: config.duration,
            whole_chart: false,
            fps: config.fps,
            width: config.width,
            height: config.height,
            video_crf: config.video_crf,
            video_preset: config.video_preset,
            trace_entity_id: None,
            level_option_overrides: &[],
            skin_name: None,
            particles_enabled: false,
            sfx_enabled: false,
            sfx_volume: 0.0,
            bgm_enabled: true,
            bgm_volume: 1.0,
            playback_speed: 1.0,
            audio_speed_mode: crate::export_timeline::AudioSpeedMode::default(),
            direct_gpu_encode: false,
            hw_mv_decode: false,
            hw_video_encode: false,
            ffmpeg_filter_threads: false,
            ui: &config.ui,
            presentation: &config.presentation,
            watermark: &crate::watermark::WatermarkConfig::default(),
            backend: crate::render::RenderBackend::Cpu,
            execution_mode: crate::sono_gcc::WatchExecutionMode::Interpreter,
            watch_compatibility_policy: config.watch_compatibility_policy,
            watch_random_seed: config.watch_random_seed,
            parallel_watch_updates: false,
            watch_workers: None,
            compile_sono_gcc_on_demand: false,
            profile: false,
            profile_frames: false,
            validate_determinism: false,
            concurrent_sfx_prepass: false,
            frame_pipeline: false,
            replay_touch: &crate::replay_touch::ReplayTouchOverlayConfig::default(),
        },
        Box::new(|_| {}),
        move || Ok(tools_for_export),
    )
    .unwrap();

    let streams = report.probe["streams"].as_array().expect("streams array");
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == "video")
        .expect("video stream missing");
    let audio = streams
        .iter()
        .find(|s| s["codec_type"] == "audio")
        .expect("audio stream missing");

    let nb_frames: u64 = video["nb_frames"].as_str().unwrap().parse().unwrap();
    let video_duration: f64 = video["duration"].as_str().unwrap().parse().unwrap();
    let audio_duration: f64 = audio["duration"].as_str().unwrap().parse().unwrap();
    let format_duration: f64 = report.probe["format"]["duration"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();

    println!(
        "VIDEO: {}x{} nb_frames={} (expected {}) video_dur={:.4}s audio_dur={:.4}s format_dur={:.4}s",
        video["width"], video["height"], nb_frames, expected_total_frames, video_duration, audio_duration, format_duration
    );
    assert_eq!(nb_frames, expected_total_frames);
    assert!(
        (video_duration - expected_total_duration).abs() <= 0.1,
        "video duration {video_duration:.4}s vs expected {expected_total_duration:.4}s"
    );
    assert!(
        audio_duration + 0.1 >= expected_total_duration,
        "audio truncated early: audio_dur={audio_duration:.4}s < expected {expected_total_duration:.4}s"
    );

    // Decode AP ending audio segment (t >= 1.5s) as s16le PCM and measure RMS/peak.
    let pcm_out = std::process::Command::new(&tools.ffmpeg)
        .args(["-v", "error", "-ss", "1.5", "-i"])
        .arg(&output_path)
        .args(["-vn", "-f", "s16le", "-ac", "2", "-ar", "48000", "pipe:1"])
        .output()
        .unwrap();
    assert!(pcm_out.status.success(), "ffmpeg PCM decode failed");
    assert!(!pcm_out.stdout.is_empty(), "decoded AP ending PCM is empty");
    let mut sum_sq = 0.0_f64;
    let mut peak = 0.0_f64;
    let mut sample_count = 0_u64;
    for chunk in pcm_out.stdout.chunks_exact(2) {
        let sample = f64::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0;
        sum_sq += sample * sample;
        peak = peak.max(sample.abs());
        sample_count += 1;
    }
    let rms = (sum_sq / sample_count as f64).sqrt();
    println!("AP_AUDIO: samples={sample_count} rms={rms:.6} peak={peak:.6}");
    assert!(
        rms > 0.001 && peak > 0.01,
        "AP ending audio appears silent (rms={rms:.6}, peak={peak:.6})"
    );

    // Extract representative PNGs (mid-AP animation & final tail).
    let mid_time = format!("{:.3}", chart_duration + 3.0);
    let tail_time = format!("{:.3}", (video_duration - 0.15).max(0.0));
    for (time, path) in [(&mid_time, &mid_png), (&tail_time, &tail_png)] {
        let status = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-y", "-ss", time, "-i"])
            .arg(&output_path)
            .args(["-frames:v", "1"])
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success(), "ffmpeg extract failed at {time}s");
        assert!(path.is_file(), "missing PNG at {}", path.display());
    }

    // Measure average luma of mid-AP frame and final tail frames (fade-to-black + hold).
    let avg_luma_at = |t_sec: f64| -> f64 {
        let t_str = format!("{t_sec:.3}");
        let out = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-ss", &t_str, "-i"])
            .arg(&output_path)
            .args([
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgb24",
                "pipe:1",
            ])
            .output()
            .unwrap();
        assert!(out.status.success(), "ffmpeg raw decode failed at {t_str}s");
        assert!(!out.stdout.is_empty(), "empty frame at {t_str}s");
        let total_luma: f64 = out
            .stdout
            .chunks_exact(3)
            .map(|px| {
                0.2126 * f64::from(px[0]) + 0.7152 * f64::from(px[1]) + 0.0722 * f64::from(px[2])
            })
            .sum();
        total_luma / (out.stdout.len() / 3) as f64
    };
    let mid_luma = avg_luma_at(chart_duration + 3.0);
    let tail_early_luma = avg_luma_at((video_duration - 0.35).max(0.0));
    let tail_final_luma = avg_luma_at((video_duration - 0.08).max(0.0));
    println!(
        "LUMA: mid={mid_luma:.2} tail_early={tail_early_luma:.2} tail_final={tail_final_luma:.2}"
    );
    println!(
        "PNGS: mid={} tail={}",
        mid_png.display(),
        tail_png.display()
    );
    assert!(
        mid_luma > 5.0,
        "mid-AP frame unexpectedly dark: {mid_luma:.2}"
    );
    assert!(
        tail_final_luma < 5.0,
        "final tail frame did not fade/hold to black: {tail_final_luma:.2}"
    );
    assert!(
        tail_early_luma < 15.0,
        "tail-early frame did not approach black: {tail_early_luma:.2}"
    );
}

#[test]
#[ignore = "real arbitrary-resolution AspectMode::Auto exports (1:1, 16:10, 21:9, 9:16); requires local TestingSuite fixtures"]
fn real_arbitrary_resolution_auto_scaling_exports() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repo.join(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    if !engine.is_file() || !resources.is_file() || !level.is_file() {
        eprintln!(
            "skipping real_arbitrary_resolution_auto_scaling_exports: local TestingSuite fixtures unavailable"
        );
        return;
    }
    let tools = crate::export_mv::tests::tools()
        .expect("managed FFmpeg 8.1 pair for auto-scaling export validation");
    let out_dir = repo.join("target/acceptance-output/auto-scaling");
    std::fs::create_dir_all(&out_dir).unwrap();

    for (w, h, label) in [
        (1080u32, 1080u32, "square-1x1"),
        (1920u32, 1200u32, "16x10"),
        (2560u32, 1080u32, "ultrawide-21x9"),
        (720u32, 1280u32, "portrait-9x16"),
    ] {
        let mp4_path = out_dir.join(format!("{w}x{h}.mp4"));
        let png_path = out_dir.join(format!("{w}x{h}.png"));
        let config: crate::render::RenderConfig = serde_json::from_value(serde_json::json!({
            "engine": engine,
            "resources": resources,
            "level": level,
            "output": mp4_path,
            "start_time": 0.0,
            "duration": 0.5,
            "fps": 30,
            "width": w,
            "height": h,
            "layers": { "particles": false, "sfx": false, "bgm": false },
            "backend": "wgpu",
            "presentation": {
                "enabled": true,
                "intro_enabled": true,
                "results_enabled": false,
                "only_on_full_chart": false,
                "aspect_mode": "auto",
                "intro": { "duration_seconds": 0.5, "transition_seconds": 0.1 },
                "metadata_overrides": {
                    "title": "Baumkuchen x Retry Now",
                    "artists": "Various Artists",
                    "author": "Chart Author",
                    "difficulty": "MASTER",
                    "level": "31"
                }
            }
        }))
        .unwrap();
        assert_eq!(
            config.presentation.aspect_mode,
            crate::chart_presentation::AspectMode::Auto
        );
        let report = export_config_with_progress(&config, Box::new(|_| {})).unwrap();
        let vstream = report.probe["streams"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["codec_type"] == "video")
            .expect("video stream missing");
        let got_w = vstream["width"].as_u64().unwrap() as u32;
        let got_h = vstream["height"].as_u64().unwrap() as u32;
        let nb_frames: u64 = vstream["nb_frames"].as_str().unwrap().parse().unwrap();
        let duration: f64 = report.probe["format"]["duration"]
            .as_str()
            .unwrap()
            .parse()
            .unwrap();
        println!(
            "AUTO_SCALE[{label}]: {got_w}x{got_h} nb_frames={nb_frames} duration={duration:.4}s"
        );
        assert_eq!((got_w, got_h), (w, h));
        assert_eq!(
            nb_frames, 30,
            "{label}: expected 15 intro + 15 chart frames"
        );
        assert!(
            (duration - 1.0).abs() <= 0.1,
            "{label}: expected ~1.0s duration, got {duration:.4}s"
        );
        let status = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-y", "-ss", "0.45", "-i"])
            .arg(&mp4_path)
            .args(["-frames:v", "1"])
            .arg(&png_path)
            .status()
            .unwrap();
        assert!(status.success(), "{label}: ffmpeg frame extract failed");
        assert!(
            png_path.is_file(),
            "{label}: expected PNG at {}",
            png_path.display()
        );
        println!("AUTO_SCALE_PNG[{label}]: {}", png_path.display());
    }
}

#[test]
fn ap_ending_audio_is_stretched_and_cut_with_the_configured_length() {
    use crate::chart_presentation::render::ending_time_scale;
    let graph = |seconds: f64, fps: u32| {
        let frames = (seconds * f64::from(fps) - 1e-10).ceil() as u64;
        let samples = crate::export_timeline::sample_at_frame(frames, u64::from(fps), 1);
        let args = audio_map_args_with_ending_audio(
            false,
            false,
            true,
            1.0,
            0,
            441_000,
            4_000_000,
            samples,
            ending_time_scale(seconds),
        );
        args.join(" ")
    };
    // Reference length (380 frames at 60 FPS): no tempo change.
    for fps in [24_u32, 30, 60, 120] {
        let args = graph(380.0 / 60.0, fps);
        assert!(!args.contains("atempo"), "fps {fps}: {args}");
        assert!(
            args.contains("atrim=end_sample=279300,asetpts=N/SR/TB,adelay=441000S:all=1"),
            "fps {fps}: {args}"
        );
    }
    // Twice as long plays at half tempo; half as long at double tempo.
    assert!(graph(380.0 / 30.0, 60).contains("atempo=0.500000000,atrim=end_sample=558600"));
    assert!(graph(380.0 / 120.0, 60).contains("atempo=2.000000000,atrim=end_sample=139650"));
    // Beyond one instance's range the filter is chained.
    assert!(graph(19.0, 60).contains("atempo=0.5,atempo=0.666666667,"));
}

#[test]
fn desktop_chart_duration_probe_is_finite_and_fps_independent() {
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let level = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    if !engine.is_file() || !level.is_file() || !resources.is_file() {
        eprintln!("skipping desktop_chart_duration_probe_is_finite_and_fps_independent: local TestingSuite fixtures unavailable");
        return;
    }
    let mut config = RenderConfig::default();
    config.engine = engine;
    config.level = level;
    config.resources = resources;
    config.width = 320;
    config.height = 180;
    config.layers.particles = false;
    let mut durations = Vec::new();
    for fps in [30, 60] {
        config.fps = fps;
        let seconds = crate::video_export::probe_chart_duration(&config).unwrap();
        assert!(seconds.is_finite() && seconds > 0.0, "fps {fps}: {seconds}");
        durations.push(seconds);
    }
    assert!((durations[0] - durations[1]).abs() < 1e-9, "{durations:?}");
}

#[test]
fn export_cancelled_before_start_returns_typed_cancellation_without_io() {
    let mut config = RenderConfig::default();
    config.output = Some(std::env::temp_dir().join("sono-precancelled-export-test.mp4"));
    let control = crate::export_control::ExportControl::default();
    control.cancel();
    let error = export_config_controlled(&config, Box::new(|_| {}), control)
        .expect_err("a pre-cancelled export must not run");
    assert!(
        error.is::<crate::export_control::Cancelled>(),
        "expected typed cancellation, got: {error:#}"
    );
    let output = config.output.as_ref().unwrap();
    assert!(
        !output.exists(),
        "cancelled export must not create its output"
    );
}

/// Regression for AUD-015: the watermark mode reaches the MP4 export path.
/// Each mode is exported through `export_config_with_progress`, the same entry
/// the CLI and the GUI use, then the first decoded frame is compared.
#[test]
fn watermark_modes_reach_the_mp4_export_path() {
    use crate::watermark::WatermarkMode;
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    let engine = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
    let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
    let level = repo.join(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    if !engine.is_file() || !resources.is_file() || !level.is_file() {
        eprintln!("skipping watermark_modes_reach_the_mp4_export_path: local TestingSuite fixtures unavailable");
        return;
    }
    let Some(tools) = crate::export_mv::tests::tools() else {
        eprintln!("skipping watermark_modes_reach_the_mp4_export_path: no FFmpeg pair");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let width = 640usize;
    let height = 360usize;
    let mut frames = std::collections::BTreeMap::new();
    for mode in [
        WatermarkMode::Default,
        WatermarkMode::CustomWithDefault,
        WatermarkMode::CustomOnly,
        WatermarkMode::None,
    ] {
        let mut config = crate::render::RenderConfig::default();
        config.engine = engine.clone();
        config.resources = resources.clone();
        config.level = level.clone();
        let output = dir.path().join(format!("{}.mp4", mode.id()));
        config.output = Some(output.clone());
        config.start_time = 0.0;
        config.duration = 0.1;
        config.fps = 30;
        config.width = width as u32;
        config.height = height as u32;
        config.backend = crate::render::RenderBackend::Cpu;
        config.layers.particles = false;
        config.layers.sfx = false;
        config.layers.bgm = false;
        config.presentation.enabled = false;
        config.video_crf = 0;
        config.watermark.set_mode(mode);
        export_config_with_progress(&config, Box::new(|_| {})).unwrap();
        let decoded = std::process::Command::new(&tools.ffmpeg)
            .args(["-v", "error", "-i"])
            .arg(&output)
            .args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
            .output()
            .unwrap();
        assert!(decoded.status.success(), "decode failed for {}", mode.id());
        assert_eq!(decoded.stdout.len(), width * height * 3);
        frames.insert(mode.id(), decoded.stdout);
    }
    let differing = |a: &str, b: &str| -> Vec<(usize, usize)> {
        let (fa, fb) = (&frames[a], &frames[b]);
        let mut pixels = Vec::new();
        for y in 0..height {
            for x in 0..width {
                let i = (y * width + x) * 3;
                if fa[i..i + 3] != fb[i..i + 3] {
                    pixels.push((x, y));
                }
            }
        }
        pixels
    };
    // none removes only the fixed attribution line.
    let none_diff = differing("default", "none");
    assert!(
        !none_diff.is_empty(),
        "mode none rendered the same frame as default (AUD-015)"
    );
    // The attribution line measures x 14..403, y 322..351 at 640x360; allow
    // the bottom-left band to hold it, and nothing else. Crf 0 keeps the
    // encoder from adding differences outside the drawn text.
    assert!(
        none_diff
            .iter()
            .all(|&(x, y)| x < width * 2 / 3 && y >= height * 4 / 5),
        "mode none changed pixels outside the attribution line"
    );
    assert!(
        !differing("default", "custom_with_default").is_empty(),
        "custom_with_default drew no moving watermark (AUD-015)"
    );
    assert!(
        !differing("default", "custom_only").is_empty(),
        "custom_only matched default (AUD-015)"
    );
    assert!(
        !differing("custom_only", "none").is_empty(),
        "custom_only matched none; the moving watermark is not drawn"
    );
}

#[test]
fn output_preflight_rejects_directory_without_touching_it() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("keep.txt");
    std::fs::write(&marker, b"marker").unwrap();
    let error = preflight_output_destination(dir.path()).unwrap_err();
    assert!(
        error.to_string().contains("is a directory"),
        "unexpected error: {error:#}"
    );
    assert_eq!(std::fs::read(&marker).unwrap(), b"marker");
}

#[test]
fn output_preflight_rejects_read_only_file_and_preserves_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("locked.mp4");
    let original = b"existing-read-only-video";
    std::fs::write(&output, original).unwrap();
    let mut permissions = std::fs::metadata(&output).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&output, permissions.clone()).unwrap();

    let result = preflight_output_destination(&output);

    permissions.set_readonly(false);
    std::fs::set_permissions(&output, permissions).unwrap();
    let error = result.unwrap_err();
    assert!(
        error.to_string().contains("cannot be replaced"),
        "unexpected error: {error:#}"
    );
    assert_eq!(std::fs::read(&output).unwrap(), original);
}

#[test]
fn output_preflight_accepts_writable_existing_file_without_truncating_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("existing.mp4");
    let original = b"previous-export";
    std::fs::write(&output, original).unwrap();
    preflight_output_destination(&output).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), original);
}

#[test]
fn output_preflight_accepts_missing_file_and_does_not_create_it() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("not-yet.mp4");
    preflight_output_destination(&output).unwrap();
    assert!(!output.exists());
    let entries = std::fs::read_dir(dir.path()).unwrap().count();
    assert_eq!(entries, 0);
}

#[test]
fn preflight_rejects_default_effect_missing_from_skin_as_render_does() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nse");
    let mut config = RenderConfig::default();
    config.engine = assets.join("next-sekai-engine.zip");
    config.resources = assets.join("next-sekai-skin.scp");
    let error = preflight_selected_resources(&config).unwrap_err();
    assert!(
        format!("{error:#}").contains("resolving selected effect resource"),
        "unexpected error: {error:#}"
    );

    config.resource_overrides.effects = Some(assets.join("next-sekai-defaults.scp"));
    config.resource_overrides.particles = Some(assets.join("next-sekai-defaults.scp"));
    config.resource_overrides.background = Some(assets.join("next-sekai-defaults.scp"));
    preflight_selected_resources(&config)
        .expect("overrides that supply the selected resources must pass preflight");
}

#[test]
fn export_selects_the_overridden_effect_and_background_names() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nse/next-sekai-engine.zip");
    let package = crate::formats::load_engine(&engine).unwrap();
    let overrides = crate::render::ResourceOverrides {
        effect_name: Some("chosen-effect".into()),
        particle_name: Some("chosen-particle".into()),
        background_name: Some("chosen-background".into()),
        ..Default::default()
    };
    let selected = select_resource_names(&package, Some("chosen-skin"), &overrides).unwrap();
    assert_eq!(selected.skin, "chosen-skin");
    assert_eq!(selected.effect.as_deref(), Some("chosen-effect"));
    assert_eq!(selected.particle.as_deref(), Some("chosen-particle"));
    assert_eq!(selected.background.as_deref(), Some("chosen-background"));
}

#[test]
fn none_choice_loads_nothing_for_its_category_and_leaves_other_defaults_alone() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nse/next-sekai-engine.zip");
    let package = crate::formats::load_engine(&engine).unwrap();
    let default_particle = select_resource_names(
        &package,
        Some("chosen-skin"),
        &crate::render::ResourceOverrides::default(),
    )
    .unwrap()
    .particle;
    let overrides = crate::render::ResourceOverrides {
        effect_name: Some(crate::resource_selection::NONE_NAME.into()),
        background_name: Some(crate::resource_selection::NONE_NAME.into()),
        ..Default::default()
    };
    let selected = select_resource_names(&package, Some("chosen-skin"), &overrides).unwrap();
    // "<none>" never falls back to the engine default; an absent name still does.
    assert_eq!(selected.effect, None);
    assert_eq!(selected.background, None);
    assert_eq!(selected.particle, default_particle);
}

#[test]
fn next_sekai_default_choice_resolves_to_the_engine_default_name() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nse/next-sekai-engine.zip");
    let package = crate::formats::load_engine(&engine).unwrap();
    let defaults =
        select_resource_names(&package, None, &crate::render::ResourceOverrides::default())
            .unwrap();
    let overrides = crate::render::ResourceOverrides {
        background_name: Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME.into()),
        particle_name: Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME.into()),
        ..Default::default()
    };
    let selected = select_resource_names(
        &package,
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME),
        &overrides,
    )
    .unwrap();
    assert_eq!(selected.skin, defaults.skin);
    assert_eq!(selected.background, defaults.background);
    assert_eq!(selected.particle, defaults.particle);
}

/// Writes a ZIP with the given entry names and empty bodies.
fn write_entries_zip(path: &Path, names: &[&str]) {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    for name in names {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"{}").unwrap();
    }
    writer.finish().unwrap();
}

/// Bundled Next SEKAI files for export tests: an engine that declares `bundled-*` defaults, a skin
/// archive and a defaults archive that hold them.
fn export_bundle(dir: &Path) -> crate::resource_selection::NextSekaiBundle {
    use std::io::Write;
    let engine = dir.join("nse-engine.zip");
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&engine).unwrap());
    writer
        .start_file("engine.json", zip::write::SimpleFileOptions::default())
        .unwrap();
    writer
        .write_all(
            br#"{"skin_name":"bundled-skin","background_name":"bundled-bg","effect_name":"bundled-fx","particle_name":"bundled-p"}"#,
        )
        .unwrap();
    writer.finish().unwrap();
    let skin = dir.join("nse-skin.scp");
    write_entries_zip(&skin, &["sonolus/skins/bundled-skin"]);
    let defaults = dir.join("nse-defaults.scp");
    write_entries_zip(
        &defaults,
        &[
            "sonolus/backgrounds/bundled-bg",
            "sonolus/effects/bundled-fx",
            "sonolus/particles/bundled-p",
        ],
    );
    crate::resource_selection::NextSekaiBundle {
        engine: Some(engine),
        skin: Some(skin),
        defaults: Some(defaults),
    }
}

/// A custom engine whose own defaults differ from the bundled Next SEKAI names.
fn custom_engine_metadata() -> crate::formats::EngineMetadata {
    serde_json::from_value(serde_json::json!({
        "skin_name": "custom-skin",
        "background_name": "custom-bg",
        "effect_name": "custom-fx",
        "particle_name": "custom-p",
    }))
    .unwrap()
}

#[test]
fn next_sekai_default_names_come_from_the_bundled_engine_for_a_custom_engine() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = export_bundle(dir.path());
    let overrides = crate::render::ResourceOverrides {
        background_name: Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME.into()),
        effect_name: Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME.into()),
        particle_name: Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME.into()),
        ..Default::default()
    };
    let selected = select_resource_names_with(
        &custom_engine_metadata(),
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME),
        &overrides,
        &bundle,
    )
    .unwrap();
    assert_eq!(selected.skin, "bundled-skin");
    assert_eq!(selected.background.as_deref(), Some("bundled-bg"));
    assert_eq!(selected.effect.as_deref(), Some("bundled-fx"));
    assert_eq!(selected.particle.as_deref(), Some("bundled-p"));
}

#[test]
fn explicit_none_is_honoured_for_a_custom_engine_and_absent_names_keep_engine_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = export_bundle(dir.path());
    let overrides = crate::render::ResourceOverrides {
        effect_name: Some(crate::resource_selection::NONE_NAME.into()),
        ..Default::default()
    };
    let selected = select_resource_names_with(
        &custom_engine_metadata(),
        Some("chosen-skin"),
        &overrides,
        &bundle,
    )
    .unwrap();
    assert_eq!(selected.effect, None, "None loads nothing");
    assert_eq!(
        selected.background.as_deref(),
        Some("custom-bg"),
        "an absent name still uses the selected engine's default"
    );
}

#[test]
fn non_bundled_engine_with_scp_lacking_skin_gets_the_bundled_next_sekai_skin() {
    let dir = tempfile::tempdir().unwrap();
    let bundle = export_bundle(dir.path());
    let selected = select_resource_names_with(
        &custom_engine_metadata(),
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME),
        &crate::render::ResourceOverrides::default(),
        &bundle,
    )
    .unwrap();
    assert_eq!(
        selected.skin, "bundled-skin",
        "the selected engine's own skin name would not be in the bundled skin"
    );
}

#[test]
fn bundled_default_selection_is_unchanged_by_the_next_sekai_rules() {
    let engine = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/nse/next-sekai-engine.zip");
    let package = crate::formats::load_engine(&engine).unwrap();
    let dir = tempfile::tempdir().unwrap();
    let bundle = export_bundle(dir.path());
    let selected = select_resource_names_with(
        &package.metadata,
        None,
        &crate::render::ResourceOverrides::default(),
        &bundle,
    )
    .unwrap();
    let engine_defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    assert_eq!(
        Some(selected.skin.as_str()),
        engine_defaults.get("skins").map(String::as_str),
        "an absent skin still uses the engine default, as before"
    );
    assert_eq!(
        selected.background.as_deref(),
        engine_defaults.get("backgrounds").map(String::as_str)
    );
}

#[test]
fn missing_bundled_file_is_an_error_for_the_next_sekai_default() {
    let dir = tempfile::tempdir().unwrap();
    let mut bundle = export_bundle(dir.path());
    bundle.skin = None;
    let error = select_resource_names_with(
        &custom_engine_metadata(),
        Some(crate::resource_selection::NEXT_SEKAI_DEFAULT_NAME),
        &crate::render::ResourceOverrides::default(),
        &bundle,
    )
    .err()
    .expect("a missing bundled file must fail");
    let message = format!("{error:#}");
    assert!(message.contains("missing or unreadable"), "{message}");
}

#[test]
fn intro_presentation_frames_are_emitted_in_order_at_full_frame_size() {
    let config = crate::chart_presentation::ChartPresentationConfig::default();
    let metadata = crate::chart_presentation::ResolvedChartMetadata::default();
    let (width, height) = (64u32, 36u32);
    let mut seen = Vec::new();
    write_intro_presentation_frames(
        &mut |idx, rgb| {
            seen.push((idx, rgb.len()));
            Ok(())
        },
        width,
        height,
        30,
        4,
        &config,
        &metadata,
        None,
        None,
        false,
    )
    .unwrap();
    let frame_bytes = width as usize * height as usize * 3;
    assert_eq!(
        seen,
        (0..4u64).map(|i| (i, frame_bytes)).collect::<Vec<_>>()
    );
}

#[test]
fn presentation_emit_failure_stops_the_screen_with_frame_context() {
    let config = crate::chart_presentation::ChartPresentationConfig::default();
    let metadata = crate::chart_presentation::ResolvedChartMetadata::default();
    let mut calls = 0u64;
    let error = write_intro_presentation_frames(
        &mut |idx, _| {
            calls += 1;
            if idx == 2 {
                anyhow::bail!("sink closed");
            }
            Ok(())
        },
        64,
        36,
        30,
        10,
        &config,
        &metadata,
        None,
        None,
        false,
    )
    .unwrap_err();
    assert_eq!(calls, 3);
    let text = format!("{error:#}");
    assert!(text.contains("presentation intro frame 2"), "{text}");
    assert!(text.contains("sink closed"), "{text}");
}

/// A process that never exits on its own, for stall tests.
fn hung_process() -> std::process::Child {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("ping");
        command.args(["-n", "60", "127.0.0.1"]);
        command
    } else {
        let mut command = Command::new("sleep");
        command.arg("60");
        command
    };
    crate::export_control::hide_child_window(&mut command);
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("spawning the hung test process")
}

#[test]
fn hung_finalization_is_a_stall_and_the_child_is_reaped() {
    let mut child = hung_process();
    let control = crate::export_control::ExportControl::default();
    let started = Instant::now();
    let error = wait_for_finalization(|| child.try_wait(), Duration::from_millis(300), &control)
        .expect_err("a child that never exits must stall finalization");
    assert_eq!(stall_stage(&error), Some(StallStage::VideoEncoder));
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(reap(&mut child));
}

#[test]
fn cancelled_finalization_is_cancellation_not_a_stall() {
    let mut child = hung_process();
    let control = crate::export_control::ExportControl::default();
    control.cancel();
    let started = Instant::now();
    let error = wait_for_finalization(|| child.try_wait(), Duration::from_secs(120), &control)
        .expect_err("cancelled finalization must stop");
    assert!(error.is::<crate::export_control::Cancelled>());
    assert_eq!(stall_stage(&error), None);
    assert!(started.elapsed() < Duration::from_secs(20));
    assert!(reap(&mut child));
}

#[test]
fn finalization_that_completes_within_the_limit_is_not_stalled() {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("cmd");
        command.args(["/C", "exit 0"]);
        command
    } else {
        Command::new("true")
    };
    crate::export_control::hide_child_window(&mut command);
    let mut child = command.spawn().expect("spawning a trivial process");
    let control = crate::export_control::ExportControl::default();
    let status = wait_for_finalization(|| child.try_wait(), Duration::from_secs(30), &control)
        .expect("a child that exits must not be a stall");
    assert!(status.success());
}

#[test]
fn a_watchdog_stall_never_reports_success_or_cancellation() {
    let control = crate::export_control::ExportControl::default();
    let stall = crate::stall_watchdog::WatchdogStall {
        job: "job".into(),
        phase: crate::stall_watchdog::Phase::Encoding,
        backend: crate::stall_watchdog::Backend::Cpu,
        reason: crate::stall_watchdog::StallReason::NoProgress,
        elapsed_ms: 40_000,
        last_progress_ms: 5_000,
        expected_ms: 20_000,
        recovery: crate::stall_watchdog::RecoveryAction::GracefulCancel,
    };
    control.inject_watchdog_stall_for_tests(stall);
    // Even a result that looks successful is replaced by the stall.
    let error = settle_watched(Ok(()), &control).expect_err("stalled export must fail");
    assert!(error
        .downcast_ref::<crate::stall_watchdog::WatchdogStall>()
        .is_some());
    assert!(!error.is::<crate::export_control::Cancelled>());

    let healthy = crate::export_control::ExportControl::default();
    assert!(settle_watched(Ok(7), &healthy).is_ok());
    let cancelled: Result<()> = Err(crate::export_control::Cancelled.into());
    assert!(settle_watched(cancelled, &healthy)
        .unwrap_err()
        .is::<crate::export_control::Cancelled>());
}

#[test]
fn publish_moves_staged_export_over_existing_output_and_removes_stage() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("final.mp4");
    std::fs::write(&output, b"old").unwrap();
    let mut staged = staged_export_file(dir.path()).unwrap();
    std::io::Write::write_all(&mut staged, b"new-render").unwrap();
    let stage_path = staged.path().to_path_buf();
    publish_validated_export(staged, &output).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), b"new-render");
    assert!(!stage_path.exists());
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;
        let attributes = std::fs::metadata(&output).unwrap().file_attributes();
        assert_eq!(attributes & FILE_ATTRIBUTE_TEMPORARY, 0);
    }
}

#[test]
fn publish_accepts_output_paths_longer_than_max_path() {
    // Regression: the long destination made the final persist fail after a
    // complete render (Windows MAX_PATH), so the export was lost.
    let dir = tempfile::tempdir().unwrap();
    let long_dir = dir.path().join("d".repeat(120));
    std::fs::create_dir_all(&long_dir).unwrap();
    let output = long_dir.join(format!("{}.mp4", "l".repeat(180)));
    assert!(output.as_os_str().len() > 260 || !cfg!(windows));
    let mut staged = staged_export_file(&long_dir).unwrap();
    std::io::Write::write_all(&mut staged, b"long-path-render").unwrap();
    publish_validated_export(staged, &output).unwrap();
    assert_eq!(std::fs::read(&output).unwrap(), b"long-path-render");
}

/// A config whose engine, level and resources exist, so only the case under test varies.
/// Background music is disabled unless a test enables it.
fn input_phase_config(dir: &Path) -> RenderConfig {
    let engine = dir.join("engine.zip");
    let level = dir.join("level.sus");
    let resources = dir.join("resources.scp");
    fs::write(&engine, b"engine").unwrap();
    fs::write(&level, b"level").unwrap();
    fs::write(&resources, b"resources").unwrap();
    let mut config = RenderConfig::default();
    config.engine = engine;
    config.level = level;
    config.resources = resources;
    config.output = Some(dir.join("out.mp4"));
    config.layers.bgm = false;
    config
}

/// Runs the config export with a tool resolver that must never be reached: an
/// input failure has to stop before tools, archives or rendering are touched.
fn export_failure_for(config: &RenderConfig) -> anyhow::Error {
    export_config_with_tools_controlled(
        config,
        Box::new(|_| {}),
        || panic!("tools must not be resolved for an input failure"),
        crate::export_control::ExportControl::default(),
    )
    .expect_err("an input failure must fail the export")
}

#[test]
fn missing_resource_archive_reports_input_validation_phase() {
    let dir = tempfile::tempdir().unwrap();
    let config = input_phase_config(dir.path());
    fs::remove_file(&config.resources).unwrap();

    let error = export_failure_for(&config);

    assert_eq!(
        crate::render_diagnostics::failure_phase_label(&error, None).as_deref(),
        Some("input validation"),
        "a missing resource file must not report an unknown phase: {error:#}"
    );
    let text = format!("{error:#}");
    assert!(
        text.contains("resources input is missing or not a file"),
        "{text}"
    );
    assert!(!text.contains("os error"), "{text}");
}

#[test]
fn missing_engine_level_and_music_report_input_validation_phase() {
    let dir = tempfile::tempdir().unwrap();
    let mut missing_engine = input_phase_config(dir.path());
    missing_engine.engine = dir.path().join("absent-engine.zip");
    let mut missing_level = input_phase_config(dir.path());
    missing_level.level = dir.path().join("absent-level.sus");
    let mut missing_music = input_phase_config(dir.path());
    missing_music.layers.bgm = true;
    missing_music.music = Some(dir.path().join("absent-music.mp3"));

    for (case, config, expected) in [
        (
            "engine",
            &missing_engine,
            "engine input is missing or not a file",
        ),
        (
            "level",
            &missing_level,
            "level input is missing or not a file",
        ),
        (
            "music",
            &missing_music,
            "music input is missing or not a file",
        ),
    ] {
        let error = export_failure_for(config);
        assert_eq!(
            crate::render_diagnostics::failure_phase_label(&error, None).as_deref(),
            Some("input validation"),
            "{case} input failure must name input validation"
        );
        assert!(format!("{error:#}").contains(expected), "{case}: {error:#}");
    }
}

#[test]
fn unreadable_resource_file_reports_input_validation_phase() {
    // A file that exists but cannot be opened for reading. Windows-only: an
    // exclusive open with no share mode blocks the reader's `File::open`.
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let config = input_phase_config(dir.path());
        fs::write(&config.resources, b"locked").unwrap();
        let _exclusive = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&config.resources)
            .unwrap();

        let error = export_failure_for(&config);

        assert_eq!(
            crate::render_diagnostics::failure_phase_label(&error, None).as_deref(),
            Some("input validation"),
            "an unreadable resource file must name input validation: {error:#}"
        );
        assert!(
            format!("{error:#}").contains("resources input is not readable"),
            "{error:#}"
        );
    }
}
