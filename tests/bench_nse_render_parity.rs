use renderer::{
    formats,
    offline::{hash_draw_commands, hash_rgb, FrameSession},
    render::RenderBackend,
    render_ui::{GameplayUiMode, RendererUiConfig},
};
use std::{path::Path, time::Instant};

fn percentile_ms(samples: &[f64], p: f64) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = ((sorted.len().saturating_sub(1)) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn run_backend(label: &str, backend: RenderBackend, frames_to_render: u64) {
    let engine_path = Path::new("TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip");
    let resources_path = Path::new("TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp");
    let level_path = Path::new("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
    let width = 1920u32;
    let height = 1080u32;
    let fps = 60u32;

    let cold_start = Instant::now();
    let package = formats::load_engine(engine_path).expect("load engine");
    let level = formats::load_level(level_path).expect("load level");
    let load_ms = cold_start.elapsed().as_secs_f64() * 1000.0;

    let defaults: std::collections::BTreeMap<_, _> =
        package.metadata.resource_defaults().into_iter().collect();
    let skin = defaults
        .get("skins")
        .map(String::as_str)
        .or(package.metadata.skin_name.as_deref())
        .expect("skin default");
    let bg = defaults
        .get("backgrounds")
        .map(String::as_str)
        .or(package.metadata.background_name.as_deref());
    let eff = defaults
        .get("effects")
        .map(String::as_str)
        .or(package.metadata.effect_name.as_deref());
    let part = defaults
        .get("particles")
        .map(String::as_str)
        .or(package.metadata.particle_name.as_deref());

    let mut ui = RendererUiConfig::default();
    ui.mode = GameplayUiMode::Off;
    ui.enabled = false;
    let session_start = Instant::now();
    let mut session = FrameSession::new_configured(
        &package.watch,
        &package.rom,
        &package.configuration,
        &level,
        resources_path,
        skin,
        bg,
        eff,
        part,
        width,
        height,
        fps,
        &[],
        true,
        ui,
        0.0,
        120.0,
        backend,
        true,
        false,
    )
    .expect("create session");
    let session_init_ms = session_start.elapsed().as_secs_f64() * 1000.0;

    let first_start = Instant::now();
    let first = session.render_global_frame(1).expect("first frame");
    let first_frame_ms = first_start.elapsed().as_secs_f64() * 1000.0;
    let cold_total_ms = cold_start.elapsed().as_secs_f64() * 1000.0;
    let first_prof = first.profile.as_ref().unwrap();

    println!(
        "\n=== [{label}] 1920x1080 @ {fps}fps | adapter={:?} ===",
        first_prof.adapter
    );
    println!(
        "COLD: load={load_ms:.2}ms session_init={session_init_ms:.2}ms (runtime_ctor={:.2}ms atlas_id={:.2}ms) first_frame={first_frame_ms:.2}ms (preprocess={:.2}ms vm={:.2}ms prep={:.2}ms backend={:.2}ms) total={cold_total_ms:.2}ms",
        first_prof.runtime_construction.as_secs_f64() * 1000.0,
        first_prof.atlas_identity_preparation.as_secs_f64() * 1000.0,
        first_prof.runtime.preprocess.as_secs_f64() * 1000.0,
        first_prof.vm.as_secs_f64() * 1000.0,
        first_prof.preparation.as_secs_f64() * 1000.0,
        first_prof.backend_wall.as_secs_f64() * 1000.0,
    );
    println!(
        "HASH frame=1 draw={} rgb={}",
        hash_draw_commands(&first.report.display_list),
        hash_rgb(&first.rgb)
    );

    // Seek forward to frame 1200 (20.0s)
    let seek20_start = Instant::now();
    let f600 = session.render_global_frame(600).expect("seek 10s");
    let seek10_ms = seek20_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "SEEK t=10s (f600): {seek10_ms:.2}ms draw={} rgb={}",
        hash_draw_commands(&f600.report.display_list),
        hash_rgb(&f600.rgb)
    );

    let seek20_start = Instant::now();
    let f1200 = session.render_global_frame(1200).expect("seek 20s");
    let seek20_ms = seek20_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "SEEK t=20s (f1200): {seek20_ms:.2}ms draw={} rgb={}",
        hash_draw_commands(&f1200.report.display_list),
        hash_rgb(&f1200.rgb)
    );

    // Sustained window: frames 1201..=1200+frames_to_render
    let mut frame_ms = Vec::with_capacity(frames_to_render as usize);
    let mut vm_ms = Vec::with_capacity(frames_to_render as usize);
    let mut prep_ms = Vec::with_capacity(frames_to_render as usize);
    let mut backend_ms = Vec::with_capacity(frames_to_render as usize);
    let mut draw_prep_ms = Vec::with_capacity(frames_to_render as usize);
    let mut rt_setup_ms = Vec::with_capacity(frames_to_render as usize);
    let mut atlas_up_ms = Vec::with_capacity(frames_to_render as usize);
    let mut readback_setup_ms = Vec::with_capacity(frames_to_render as usize);
    let mut encode_ms = Vec::with_capacity(frames_to_render as usize);
    let mut wait_ms = Vec::with_capacity(frames_to_render as usize);
    let mut unpack_ms = Vec::with_capacity(frames_to_render as usize);
    let mut total_draws = 0usize;
    let mut total_uploads = 0usize;

    let sustained_start = Instant::now();
    for offset in 1..=frames_to_render {
        let idx = 1200 + offset;
        let t0 = Instant::now();
        let frame = session.render_global_frame(idx).expect("sustained frame");
        let elapsed = t0.elapsed().as_secs_f64() * 1000.0;
        let p = frame.profile.as_ref().unwrap();
        frame_ms.push(elapsed);
        vm_ms.push(p.vm.as_secs_f64() * 1000.0);
        prep_ms.push(p.preparation.as_secs_f64() * 1000.0);
        backend_ms.push(p.backend_wall.as_secs_f64() * 1000.0);
        draw_prep_ms.push(p.gpu_draw_preparation.as_secs_f64() * 1000.0);
        rt_setup_ms.push(p.gpu_render_target_setup.as_secs_f64() * 1000.0);
        atlas_up_ms.push(p.gpu_atlas_cache_upload.as_secs_f64() * 1000.0);
        readback_setup_ms.push(p.gpu_readback_buffer_setup.as_secs_f64() * 1000.0);
        encode_ms.push(p.gpu_encode_submit.as_secs_f64() * 1000.0);
        wait_ms.push(p.gpu_wait_map.as_secs_f64() * 1000.0);
        unpack_ms.push(p.framebuffer_unpack.as_secs_f64() * 1000.0);
        total_draws += p.gpu_draw_calls;
        total_uploads += p.atlas_uploads;
        if offset == frames_to_render / 2 || offset == frames_to_render {
            println!(
                "HASH frame={idx} draw={} rgb={}",
                hash_draw_commands(&frame.report.display_list),
                hash_rgb(&frame.rgb)
            );
        }
    }
    let sustained_s = sustained_start.elapsed().as_secs_f64();
    let fps_sustained = frames_to_render as f64 / sustained_s;
    let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let avg_draws = total_draws as f64 / frames_to_render as f64;
    println!(
        "SUSTAINED ({frames_to_render}f, {sustained_s:.3}s): {fps_sustained:.2} FPS | frame avg={:.2}ms p50={:.2}ms p95={:.2}ms | vm={:.2}ms prep={:.2}ms backend={:.2}ms",
        avg(&frame_ms),
        percentile_ms(&frame_ms, 0.50),
        percentile_ms(&frame_ms, 0.95),
        avg(&vm_ms),
        avg(&prep_ms),
        avg(&backend_ms),
    );
    if backend == RenderBackend::Wgpu {
        println!(
            "WGPU BREAKDOWN (avg ms/frame): draw_prep={:.3} rt_setup={:.3} atlas_cache={:.3} readback_setup={:.3} encode_submit={:.3} wait_map={:.3} unpack={:.3} | avg_draws={avg_draws:.1} atlas_uploads={total_uploads}",
            avg(&draw_prep_ms),
            avg(&rt_setup_ms),
            avg(&atlas_up_ms),
            avg(&readback_setup_ms),
            avg(&encode_ms),
            avg(&wait_ms),
            avg(&unpack_ms),
        );
    }

    // Additional seek checks
    for (label_t, frame_idx) in [("30s", 1800u64), ("45s", 2700u64), ("60s", 3600u64)] {
        let s0 = Instant::now();
        let f = session.render_global_frame(frame_idx).expect("seek");
        let sms = s0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "SEEK t={label_t} (f{frame_idx}): {sms:.2}ms draw={} rgb={}",
            hash_draw_commands(&f.report.display_list),
            hash_rgb(&f.rgb)
        );
    }
}

#[test]
#[ignore]
fn bench_nse_render_parity() {
    run_backend("WGPU", RenderBackend::Wgpu, 120);
    run_backend("CPU", RenderBackend::Cpu, 120);
}
