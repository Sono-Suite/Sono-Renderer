//! Opt-in release benchmark: the slowest frames of continuous Watch playback.
//! Uses the same fixtures and SONO_BENCH_* overrides as `checkpoint_seek_bench`.

use renderer_core::BrowserRenderer;
use std::{fs, path::PathBuf, time::Instant};

fn fixture(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(std::env::var_os(name).expect(name))).expect("read fixture")
}

#[test]
#[ignore = "release benchmark; requires local fixtures"]
fn playback_frame_times() {
    let (engine, level, resources) = (
        fixture("SONO_BENCH_ENGINE"),
        fixture("SONO_BENCH_LEVEL"),
        fixture("SONO_BENCH_RESOURCES"),
    );
    for rep in 0..=3 {
        let mut renderer = BrowserRenderer::new();
        renderer.load_engine(&engine).expect("engine");
        renderer.load_level(&level).expect("level");
        renderer.load_resources(&resources).expect("resources");
        let mut times = Vec::with_capacity(7201);
        for frame in 0..=7200 {
            let start = Instant::now();
            renderer.evaluate_frame(frame, 60, 320, 180).expect("frame");
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        if rep > 0 {
            println!(
                "FRAMES rep={rep} median={:.3} p99={:.3} worst1pct_mean={:.3} p999={:.3} max={:.3}",
                times[times.len() / 2],
                times[times.len() * 99 / 100],
                mean(&times[times.len() * 99 / 100..]),
                times[times.len() * 999 / 1000],
                times[times.len() - 1],
            );
        }
    }
}
