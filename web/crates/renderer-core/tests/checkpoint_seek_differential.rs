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
const CHECKPOINT_INTERVAL: u32 = 120;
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

/// Renders one frame on a fresh renderer under the given configuration: the
/// oracle that a checkpoint-served seek must match after an input change.
fn fresh_output(frame: u32, fps: u32, width: u32, height: u32) -> FrameOutput {
    let mut renderer = load_renderer();
    renderer
        .evaluate_frame(frame, fps, width, height)
        .unwrap_or_else(|error| panic!("fresh frame {frame}: {error:#}"));
    output_of(&renderer)
}

fn output_of(renderer: &BrowserRenderer) -> FrameOutput {
    let summary = renderer.last_summary().expect("frame summary");
    FrameOutput {
        draw_sha1: summary.draw_sha1.clone(),
        particle_draw_sha1: summary.particle_draw_sha1.clone(),
        particle_instance_sha1: summary.particle_instance_sha1.clone(),
        skin_draws: summary.skin_draws,
        particle_draws: summary.particle_draws,
        audio: serde_json::to_string(&renderer.last_audio_events().last()).expect("audio json"),
    }
}

/// Each runtime-affecting input must drop every checkpoint, and a seek after
/// it must match a fresh renderer under the new input (not the old history).
#[test]
#[ignore = "requires local TestingSuite fixtures; release recommended"]
fn checkpoint_store_is_invalidated_by_runtime_inputs() {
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
    const SEEK: u32 = 450;
    const NARROW: (u32, u32) = (240, 180);

    // Aspect ratio change: a backward seek after the change must match a
    // fresh renderer at the new aspect, not the old checkpoints.
    let mut renderer = load_renderer();
    for frame in 0..=LAST_FRAME {
        render_frame(&mut renderer, frame);
    }
    assert!(renderer.checkpoint_stats().entries > 0);
    renderer
        .evaluate_frame(SEEK, FPS, NARROW.0, NARROW.1)
        .expect("aspect change");
    assert_eq!(
        output_of(&renderer),
        fresh_output(SEEK, FPS, NARROW.0, NARROW.1),
        "frame after aspect change"
    );
    renderer
        .evaluate_frame(300, FPS, NARROW.0, NARROW.1)
        .expect("backward seek");
    assert_eq!(
        output_of(&renderer),
        fresh_output(300, FPS, NARROW.0, NARROW.1),
        "backward seek after aspect change"
    );

    // Frame-rate change at the same aspect.
    let mut renderer = load_renderer();
    for frame in 0..=LAST_FRAME {
        render_frame(&mut renderer, frame);
    }
    renderer
        .evaluate_frame(SEEK, 30, WIDTH, HEIGHT)
        .expect("fps change");
    assert_eq!(
        output_of(&renderer),
        fresh_output(SEEK, 30, WIDTH, HEIGHT),
        "frame after fps change"
    );

    // Engine option overrides, level, engine, and resource reloads each drop
    // the whole store.
    let mut renderer = load_renderer();
    for frame in 0..=LAST_FRAME {
        render_frame(&mut renderer, frame);
    }
    renderer
        .set_engine_option_overrides(Vec::new())
        .expect("option overrides");
    assert_eq!(renderer.checkpoint_stats().entries, 0, "option overrides");
    renderer.load_level(&level).expect("reload level");
    assert_eq!(renderer.checkpoint_stats().entries, 0, "level reload");
    renderer
        .load_resources(&resources)
        .expect("reload resources");
    assert_eq!(renderer.checkpoint_stats().entries, 0, "resource reload");
    renderer.load_engine(&engine).expect("reload engine");
    assert_eq!(renderer.checkpoint_stats().entries, 0, "engine reload");
    renderer.load_level(&level).expect("level after engine");
    renderer
        .load_resources(&resources)
        .expect("resources after engine");
    render_frame(&mut renderer, LAST_FRAME);
    assert_eq!(
        output_of(&renderer),
        fresh_output(LAST_FRAME, FPS, WIDTH, HEIGHT),
        "frame after full reload"
    );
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
        // A restore is expected exactly when a retained checkpoint lies strictly
        // before the target and leaves fewer frames to step than the frame held:
        // every backward seek past one, and forward seeks that skip over one.
        // Asking for the frame already held steps and restores nothing.
        let after = renderer.checkpoint_stats();
        let nearest = before
            .frames
            .iter()
            .copied()
            .filter(|&frame| frame < target)
            .max();
        let expects_restore =
            target != last && nearest.is_some_and(|frame| target < last || frame > last);
        let restored = after.restores > before.restores;
        assert_eq!(
            restored, expects_restore,
            "restore expectation for seek to {target} (previous {last}, retained {:?})",
            before.frames
        );
        last = target;
    }

    // Before every checkpoint: the starting state is restored and the checkpoints
    // survive, so the forward jump after it can use them.
    let held = renderer.checkpoint_stats().entries;
    assert_eq!(
        render_frame(&mut renderer, 10),
        reference[10],
        "rewind to 10"
    );
    assert_eq!(
        renderer.checkpoint_stats().entries,
        held,
        "rewind kept them"
    );
    assert_eq!(
        render_frame(&mut renderer, 1750),
        reference[1750],
        "jump ahead"
    );

    // The resume point gives back the paused frame after the runtime moved away.
    assert!(renderer.save_resume_point().expect("save"));
    assert_eq!(render_frame(&mut renderer, 20), reference[20], "move away");
    assert_eq!(render_frame(&mut renderer, 1750), reference[1750], "resume");
    assert_eq!(
        render_frame(&mut renderer, 1751),
        reference[1751],
        "carry on"
    );
    assert_eq!(render_frame(&mut renderer, 600), reference[600], "back");

    // Forward continuation from the last backward seek must also match.
    for frame in 601..=LAST_FRAME {
        assert_eq!(
            render_frame(&mut renderer, frame),
            reference[frame as usize],
            "forward continuation frame {frame}"
        );
    }
}
