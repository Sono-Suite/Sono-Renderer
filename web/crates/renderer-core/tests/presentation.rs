use renderer_core::{render_ui::*, BrowserRenderer};
use std::{collections::BTreeMap, fs, path::PathBuf};

fn package(manifest: serde_json::Value) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    zip.start_file(
        "presentation-pack.json",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(&serde_json::to_vec(&manifest).unwrap())
        .unwrap();
    zip.finish().unwrap().into_inner()
}

#[test]
fn presentation_zip_rejects_traversal_duplicates_and_unknown_schema() {
    let mut renderer = BrowserRenderer::new();
    renderer.load_level(br#"{"entities":[]}"#).unwrap();
    for (assets, version, expected) in [
        (
            serde_json::json!([{"id":"image","source":"../escape.png","kind":"image"}]),
            1,
            "unsafe",
        ),
        (
            serde_json::json!([{"id":"image","source":"a.png","kind":"image"},{"id":"image","source":"b.png","kind":"image"}]),
            1,
            "duplicate",
        ),
        (serde_json::json!([]), 2, "version"),
    ] {
        let bytes = package(
            serde_json::json!({"format":"sono-renderer-presentation-asset-pack","schema_version":version,"id":"fixture","name":"Fixture","assets":assets}),
        );
        let error = renderer.load_presentation(&bytes).unwrap_err().to_string();
        assert!(
            error.contains(expected),
            "expected {expected:?} in {error:?}"
        );
    }
}

#[test]
fn source_score_transition_preserves_authoritative_state_and_replays() {
    let mut config = RendererUiConfig::default();
    config.animate_score_count = true;
    config.events_file = Some("events.json".into());
    config.scoring = Some(UiScoringConfig {
        source: UiScoringSource::EventTrack,
        rules: vec![UiScoreRule {
            event: "hit".into(),
            score: 200.0,
            judgement: "PERFECT".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    config
        .set_browser_data(
            BTreeMap::new(),
            vec![UiGameplayEvent {
                time: 1.0,
                event: "hit".into(),
                ..Default::default()
            }],
        )
        .unwrap();
    for fps in [30.0, 60.0] {
        for (age, displayed) in [(0.0, 0.0), (15.0 / fps, 175.0), (30.0 / fps, 200.0)] {
            let state = config
                .gameplay_state_at_with_frame_rate(1.0 + age, fps)
                .unwrap()
                .unwrap();
            assert_eq!(state.score, 200.0);
            assert_eq!(state.combo, 1);
            assert_eq!(state.variables["display_score_count"], displayed);
        }
        let replay = config
            .gameplay_state_at_with_frame_rate(1.0, fps)
            .unwrap()
            .unwrap();
        assert_eq!(replay.variables["display_score_count"], 0.0);
    }
}

#[test]
#[ignore = "requires the local Horizon fixture and genuine desktop HUD reference"]
fn presentation_package_matches_genuine_desktop_pixels() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let fixture = root.join("../TestingSuite/Horizon");
    let mut renderer = BrowserRenderer::new();
    renderer
        .load_engine(&fs::read(fixture.join("Horizon.zip")).unwrap())
        .unwrap();
    renderer
        .load_level(&fs::read(fixture.join("dreamer.json.gz")).unwrap())
        .unwrap();
    renderer
        .load_resources(&fs::read(fixture.join("project(1).scp")).unwrap())
        .unwrap();
    renderer
        .load_presentation(&fs::read(root.join("artifacts/horizon-presentation.zip")).unwrap())
        .unwrap();
    renderer.set_presentation_options(true, true, 12.0).unwrap();
    let reference_root = root.join("artifacts/desktop-horizon-hud");
    let reference: serde_json::Value =
        serde_json::from_slice(&fs::read(reference_root.join("reference.json")).unwrap()).unwrap();
    for checkpoint in reference["modes"][0]["frames"].as_array().unwrap() {
        let index = checkpoint["frame_index"].as_u64().unwrap() as u32;
        let frame = renderer.render_frame(index, 60, 320, 180).unwrap();
        let expected = image::open(reference_root.join(checkpoint["png_file"].as_str().unwrap()))
            .unwrap()
            .to_rgb8()
            .into_raw();
        let mismatches = frame
            .rgb
            .iter()
            .zip(&expected)
            .filter(|(a, b)| a != b)
            .count();
        println!(
            "HUD frame {index}: {mismatches} mismatched channels; state {:?}",
            frame
                .packet
                .ui_state
                .as_ref()
                .and_then(|s| s.gameplay.as_ref())
                .map(|s| (
                    s.score,
                    s.combo,
                    s.life,
                    s.variables.get("display_score_count")
                ))
        );
        assert_eq!(mismatches, 0, "desktop HUD mismatch at frame {index}");
    }
}
