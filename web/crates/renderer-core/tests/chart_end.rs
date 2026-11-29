use renderer_core::BrowserRenderer;
use std::{fs, path::PathBuf};

#[test]
#[ignore = "requires the existing local Horizon fixture"]
fn horizon_scaled_clock_boundary_uses_watch_schedules_without_changing_playback() {
    let fixture = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../TestingSuite/Horizon");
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
    let first = renderer.render_frame(0, 60, 320, 180).unwrap().rgb;
    let evidence = renderer.chart_end_evidence(320, 180).unwrap();
    println!("Chart evidence: {evidence}");
    assert!(evidence["finiteEntities"].as_u64().unwrap() > 1000);
    let end = evidence["scheduleEnd"].as_f64().unwrap();
    assert!(end > 0.0 && end < 600.0);
    assert_eq!(first, renderer.render_frame(0, 60, 320, 180).unwrap().rgb);
}
