//! Opt-in differential test: browser seeks that restore Watch checkpoints must
//! reproduce uninterrupted playback exactly (draw hashes, particle hashes,
//! skin draw counts, and the target frame's audio events).
//!
//! Run from the repository root:
//! `cargo test --locked --manifest-path web/Cargo.toml -p renderer-core --test checkpoint_seek_differential -- --ignored --nocapture`
//!
//! Uses the same fixture defaults and SONO_BENCH_* overrides as
//! `checkpoint_seek_bench`.

use renderer_core::BrowserRenderer;
use std::{fs, path::PathBuf};

const FPS: u32 = 60;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;
/// Matches the checkpoint store's default interval, so restores are exercised.
const CHECKPOINT_INTERVAL: u32 = 300;
const LAST_FRAME: u32 = 1800;

fn fixture(env_name: &str, repo_relative: &str) -> PathBuf {
    std::env::var_os(env_name)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../..")
                .join(repo_relative)
        })
}

#[derive(Debug, PartialEq)]
struct FrameOutput {
    draw_sha1: String,
    particle_draw_sha1: String,
    particle_instance_sha1: String,
    skin_draws: usize,
    particle_draws: usize,
    audio: String,
}

fn load_renderer() -> BrowserRenderer {
    let engine = fs::read(fixture(
        "SONO_BENCH_ENGINE",
        "TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip",
    ))
    .expect("read engine fixture");
    let level = fs::read(fixture(
        "SONO_BENCH_LEVEL",
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    ))
    .expect("read level fixture");
    let resources = fs::read(fixture(
        "SONO_BENCH_RESOURCES",
        "TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    ))
    .expect("read resource fixture");
    let mut renderer = BrowserRenderer::new();
    renderer.set_diagnostics_enabled(true);
    renderer.load_engine(&engine).expect("decode engine");
    renderer.load_level(&level).expect("decode level");
    renderer
        .load_resources(&resources)
        .expect("decode resources");
    renderer
}

fn render_frame(renderer: &mut BrowserRenderer, frame: u32) -> FrameOutput {
    renderer
        .evaluate_frame(frame, FPS, WIDTH, HEIGHT)
        .unwrap_or_else(|error| panic!("evaluate frame {frame}: {error:#}"));
    let summary = renderer.last_summary().expect("frame summary");
    FrameOutput {
        draw_sha1: summary.draw_sha1.clone(),
        particle_draw_sha1: summary.particle_draw_sha1.clone(),
        particle_instance_sha1: summary.particle_instance_sha1.clone(),
        skin_draws: summary.skin_draws,
        particle_draws: summary.particle_draws,
        // The target frame's audio entry. A forward multi-frame jump also
        // reports skipped frames, and a restored backward seek reports only
        // the target, as a replay from zero does; the target is comparable.
        audio: serde_json::to_string(&renderer.last_audio_events().last()).expect("audio json"),
    }
}

#[test]
#[ignore = "requires local TestingSuite fixtures; release recommended"]
fn checkpoint_seeks_match_uninterrupted_playback() {
    let mut reference_renderer = load_renderer();
    let reference: Vec<FrameOutput> = (0..=LAST_FRAME)
        .map(|frame| render_frame(&mut reference_renderer, frame))
        .collect();

    // Forward playback with the same renderer instance populates checkpoints.
    let mut renderer = load_renderer();
    for frame in 0..=LAST_FRAME {
        assert_eq!(
            render_frame(&mut renderer, frame),
            reference[frame as usize],
            "forward frame {frame}"
        );
    }
    let stats = renderer.checkpoint_stats();
    println!(
        "DIFF after forward: checkpoints={:?} bytes={} restores={}",
        stats.frames, stats.bytes, stats.restores
    );
    assert!(
        stats.entries > 0,
        "forward playback should capture checkpoints"
    );

    // Backward and repeated seeks, including targets that sit directly on,
    // just before, and just after checkpoint boundaries.
    let targets = [
        1500,
        700,
        CHECKPOINT_INTERVAL + 1,
        1200,
        1200,
        150,
        CHECKPOINT_INTERVAL,
        1799,
        1800,
        600,
    ];
    let mut last = LAST_FRAME;
    for target in targets {
        let before = renderer.checkpoint_stats();
        let output = render_frame(&mut renderer, target);
        assert_eq!(output, reference[target as usize], "seek to frame {target}");
        // A restore is expected exactly when the seek is backward and a
        // retained checkpoint lies strictly before the target. Frame 0 is
        // never stored, so otherwise replay from zero is the fallback.
        let after = renderer.checkpoint_stats();
        let expects_restore = target <= last && before.frames.iter().any(|&frame| frame < target);
        let restored = after.restores > before.restores;
        assert_eq!(
            restored, expects_restore,
            "restore expectation for seek to {target} (previous {last}, retained {:?})",
            before.frames
        );
        last = target;
    }

    // Forward continuation from the last backward seek must also match.
    for frame in 601..=LAST_FRAME {
        assert_eq!(
            render_frame(&mut renderer, frame),
            reference[frame as usize],
            "forward continuation frame {frame}"
        );
    }
}
