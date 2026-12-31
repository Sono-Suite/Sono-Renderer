//! Opt-in release benchmark for browser Watch seeking.
//!
//! Measures forward playback to the end of a real chart, then a sequence of
//! backward seeks (plus one forward continuation) from that end point. Each
//! repetition builds a fresh renderer; repetition zero is a discarded warmup.
//!
//! Run from the repository root:
//! `cargo test --release --manifest-path web/Cargo.toml -p renderer-core --test checkpoint_seek_bench -- --ignored --nocapture`
//!
//! Optional environment overrides: SONO_BENCH_ENGINE, SONO_BENCH_LEVEL,
//! SONO_BENCH_RESOURCES (local paths), SONO_BENCH_SECONDS (playback length,
//! default 120), SONO_BENCH_REPS (measured repetitions, default 5).

use renderer_core::BrowserRenderer;
use std::{fs, path::PathBuf, time::Instant};

const FPS: u32 = 60;
const WIDTH: u32 = 320;
const HEIGHT: u32 = 180;

fn fixture(env_name: &str, repo_relative: &str) -> PathBuf {
    std::env::var_os(env_name)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../..")
                .join(repo_relative)
        })
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mid = sorted.len() / 2;
    if sorted.len() % 2 == 0 {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    }
}

#[test]
#[ignore = "release benchmark; requires local TestingSuite fixtures"]
fn checkpoint_seek_benchmark() {
    let engine_path = fixture(
        "SONO_BENCH_ENGINE",
        "TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip",
    );
    let level_path = fixture(
        "SONO_BENCH_LEVEL",
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    let resources_path = fixture(
        "SONO_BENCH_RESOURCES",
        "TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp",
    );
    let engine = fs::read(&engine_path).expect("read engine fixture");
    let level = fs::read(&level_path).expect("read level fixture");
    let resources = fs::read(&resources_path).expect("read resource fixture");
    let seconds: f64 = std::env::var("SONO_BENCH_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(120.0);
    let reps: usize = std::env::var("SONO_BENCH_REPS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(5);
    let last_frame = (seconds * f64::from(FPS)) as u32;
    let at = |fraction: f64| (f64::from(last_frame) * fraction) as u32;

    // (label, target frame). Every seek after the first is backward except
    // `fwd_0.75`, which continues forward from `back_0.10`.
    let seeks = [
        ("back_0.90", at(0.90)),
        ("back_0.50", at(0.50)),
        ("back_0.25", at(0.25)),
        ("back_0.50_repeat", at(0.50)),
        ("back_0.10", at(0.10)),
        ("fwd_0.75", at(0.75)),
        ("same_frame", at(0.75)),
        ("back_10_frames", at(0.75) - 10),
    ];

    println!(
        "BENCH setup fps={FPS} resolution={WIDTH}x{HEIGHT} playback_frames={} seconds={seconds} reps={reps} (rep 0 = warmup)",
        last_frame + 1
    );
    let mut forward_ms = Vec::new();
    let mut seek_ms: Vec<Vec<f64>> = vec![Vec::new(); seeks.len()];
    let mut cold_ms = Vec::new();
    let mut worst_ms = Vec::new();
    for rep in 0..=reps {
        let mut renderer = BrowserRenderer::new();
        renderer.load_engine(&engine).expect("decode engine");
        renderer.load_level(&level).expect("decode level");
        renderer
            .load_resources(&resources)
            .expect("decode resources");

        let start = Instant::now();
        for frame in 0..=last_frame {
            renderer
                .evaluate_frame(frame, FPS, WIDTH, HEIGHT)
                .expect("forward playback frame");
        }
        let forward = start.elapsed().as_secs_f64() * 1000.0;
        let full = renderer.checkpoint_stats();
        println!(
            "BENCH rep={rep} after_playback entries={} bytes={} frames={:?}",
            full.entries, full.bytes, full.frames
        );

        let loaded = renderer.checkpoint_stats().frames;
        let latest_gap_end = loaded.last().copied().unwrap_or(last_frame);
        for (label, target) in [
            ("latest_frame", last_frame),
            ("latest_full_gap", latest_gap_end),
        ] {
            renderer
                .evaluate_frame(1, FPS, WIDTH, HEIGHT)
                .expect("go to the start");
            let start = Instant::now();
            renderer
                .evaluate_frame(target, FPS, WIDTH, HEIGHT)
                .expect("latest point");
            println!(
                "BENCH rep={rep} {label}_from_start_ms={:.3}",
                start.elapsed().as_secs_f64() * 1000.0
            );
        }

        let mut per_seek = Vec::new();
        for (label, target) in seeks {
            let start = Instant::now();
            renderer
                .evaluate_frame(target, FPS, WIDTH, HEIGHT)
                .unwrap_or_else(|error| panic!("seek {label} to {target}: {error:#}"));
            per_seek.push((label, start.elapsed().as_secs_f64() * 1000.0));
        }

        // Cold forward jump from a fresh renderer (no prior history).
        let mut cold = BrowserRenderer::new();
        cold.load_engine(&engine).expect("decode engine");
        cold.load_level(&level).expect("decode level");
        cold.load_resources(&resources).expect("decode resources");
        let start = Instant::now();
        cold.evaluate_frame(at(0.50), FPS, WIDTH, HEIGHT)
            .expect("cold forward jump");
        let cold_jump = start.elapsed().as_secs_f64() * 1000.0;

        // Worst case: seek to the far end of the widest stretch without a checkpoint,
        // which forces the most frames to be stepped again.
        renderer
            .evaluate_frame(last_frame, FPS, WIDTH, HEIGHT)
            .expect("return to the end");
        let mut previous = 0;
        let mut widest = (0, 0);
        for frame in renderer.checkpoint_stats().frames {
            if frame - previous > widest.0 {
                widest = (frame - previous, frame);
            }
            previous = frame;
        }
        let start = Instant::now();
        renderer
            .evaluate_frame(widest.1, FPS, WIDTH, HEIGHT)
            .expect("worst case seek");
        let worst = start.elapsed().as_secs_f64() * 1000.0;

        let stats = renderer.checkpoint_stats();
        println!(
            "BENCH rep={rep} worst_case stepped={} ms={worst:.3}",
            widest.0
        );
        println!(
            "BENCH rep={rep} checkpoints entries={} bytes={} restores={}",
            stats.entries, stats.bytes, stats.restores
        );
        if rep == 0 {
            continue;
        }
        forward_ms.push(forward);
        cold_ms.push(cold_jump);
        worst_ms.push(worst);
        for (index, (_, ms)) in per_seek.iter().enumerate() {
            seek_ms[index].push(*ms);
        }
        println!(
            "BENCH rep={rep} forward_ms={forward:.3} cold_fwd_0.50_ms={cold_jump:.3} {}",
            per_seek
                .iter()
                .map(|(label, ms)| format!("{label}_ms={ms:.3}"))
                .collect::<Vec<_>>()
                .join(" ")
        );
    }

    let summary = |label: &str, values: &[f64]| {
        let min = values.iter().copied().fold(f64::INFINITY, f64::min);
        let max = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        println!(
            "BENCH summary {label} median_ms={:.3} min_ms={min:.3} max_ms={max:.3} n={}",
            median(values),
            values.len()
        );
    };
    summary("forward_playback", &forward_ms);
    summary("cold_fwd_0.50", &cold_ms);
    summary("worst_case_seek", &worst_ms);
    for (index, (label, _)) in seeks.iter().enumerate() {
        summary(label, &seek_ms[index]);
    }
}
