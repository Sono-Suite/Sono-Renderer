//! Opt-in end-to-end smoke test for local Sonolus fixtures.
//!
//! Set SONO_ENGINE, SONO_LEVEL, and SONO_RESOURCES to local fixture paths, then
//! run `cargo test -p renderer-core --test fixture_smoke -- --ignored`.

use renderer_core::{watch_runtime::LifecycleStage, BrowserRenderer, FrameLayerKind};
use std::{fs, path::PathBuf};

fn fixture_path(name: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .unwrap_or_else(|| panic!("set {name} to a local fixture path"))
}

#[test]
#[ignore = "requires local engine, level, and SCP fixture paths"]
fn evaluates_watch_and_rasterizes_a_real_frame() {
    let engine = fs::read(fixture_path("SONO_ENGINE")).expect("read engine fixture");
    let level = fs::read(fixture_path("SONO_LEVEL")).expect("read level fixture");
    let resources = fs::read(fixture_path("SONO_RESOURCES")).expect("read resource fixture");

    let mut renderer = BrowserRenderer::new();
    renderer.load_engine(&engine).expect("decode engine");
    renderer.load_level(&level).expect("decode level");
    renderer
        .load_resources(&resources)
        .expect("decode resources");
    let effect_bindings = renderer
        .effect_clip_bindings()
        .expect("read local effect bindings");
    for binding in effect_bindings.iter().filter(|binding| binding.available) {
        assert!(
            renderer
                .effect_clip_bytes(&binding.name)
                .unwrap()
                .is_some_and(|bytes| !bytes.is_empty()),
            "available effect binding {:?} should return its local audio payload",
            binding.name
        );
    }
    println!(
        "effect clips={} with local audio={}",
        effect_bindings.len(),
        effect_bindings
            .iter()
            .filter(|binding| binding.available)
            .count()
    );
    let frame = renderer
        .render_frame(0, 60, 320, 180)
        .expect("evaluate Watch and rasterize frame zero");
    let first_pixels = frame.rgb.clone();
    let particle_draws = renderer
        .last_summary()
        .expect("frame summary")
        .particle_draws;

    println!(
        "entities={} active={} sprites={} particles={} VM evaluations={}",
        frame.packet.report.runtime_entity_count,
        frame.packet.report.active_entity_count,
        frame.packet.display_list.sprites.len(),
        particle_draws,
        frame.packet.report.vm_evaluations,
    );
    assert_eq!(frame.rgb.len(), 320 * 180 * 3);
    assert!(
        frame.packet.report.vm_evaluations > 0,
        "Watch VM should evaluate callbacks"
    );
    assert!(
        frame.packet.report.runtime_entity_count > 0,
        "level entities should enter the runtime"
    );
    assert!(
        frame.packet.report.active_entity_count > 0,
        "scheduled entities should activate"
    );
    assert!(
        frame
            .packet
            .report
            .callbacks
            .iter()
            .any(|callback| callback.stage == LifecycleStage::Initialize),
        "active entities should run Initialize callbacks"
    );
    assert!(
        !frame.packet.display_list.sprites.is_empty(),
        "Watch callbacks should emit skin draws"
    );
    assert!(
        particle_draws > 0,
        "Watch particle operations should reach the CPU particle compositor"
    );
    assert!(frame
        .packet
        .layers
        .iter()
        .any(|layer| layer.kind == FrameLayerKind::Skin));
    assert!(frame
        .packet
        .layers
        .iter()
        .any(|layer| layer.kind == FrameLayerKind::Particles));
    assert!(
        frame.rgb.chunks_exact(3).any(|pixel| pixel != [0, 0, 0]),
        "CPU rasterizer should produce image pixels"
    );
    assert_eq!(renderer.last_audio_events().len(), 1);
    assert_eq!(renderer.last_audio_events()[0].frame_index, 0);

    let sequential = renderer
        .render_frame(1, 60, 320, 180)
        .expect("advance the persistent Watch runtime sequentially");
    let mut fresh = BrowserRenderer::new();
    fresh
        .load_engine(&engine)
        .expect("decode engine for reference frame");
    fresh
        .load_level(&level)
        .expect("decode level for reference frame");
    fresh
        .load_resources(&resources)
        .expect("decode resources for reference frame");
    let reference = fresh
        .render_frame(1, 60, 320, 180)
        .expect("render frame one from a fresh Watch runtime");
    assert_eq!(
        sequential.rgb, reference.rgb,
        "forward playback should match replay from zero"
    );
    assert_eq!(renderer.last_audio_events().len(), 1);
    assert_eq!(renderer.last_audio_events()[0].frame_index, 1);

    renderer
        .render_frame(3, 60, 320, 180)
        .expect("advance across multiple Watch frames");
    assert_eq!(
        renderer
            .last_audio_events()
            .iter()
            .map(|frame| frame.frame_index)
            .collect::<Vec<_>>(),
        vec![2, 3],
        "forward frame jumps should retain audio events from every evaluated frame"
    );

    let sought = renderer
        .render_frame(0, 60, 320, 180)
        .expect("seek backward and replay frame zero");
    assert_eq!(
        sought.rgb, first_pixels,
        "backward seek should reset and reproduce frame zero"
    );
    assert_eq!(renderer.last_audio_events().len(), 1);
    assert_eq!(renderer.last_audio_events()[0].frame_index, 0);
}
