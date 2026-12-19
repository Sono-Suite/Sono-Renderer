use renderer::{
    formats,
    offline::hash_draw_commands,
    watch_runtime::{FrameRuntimeProfile, WatchRuntime},
};
use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

fn percentile_ms(samples: &[f64], p: f64) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let idx = ((sorted.len().saturating_sub(1)) as f64 * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

fn setup_runtime<'a>(
    package: &'a formats::EnginePackage,
    level: &formats::LevelData,
    resources_path: &Path,
    width: u32,
    height: u32,
    profiling: bool,
) -> WatchRuntime<'a> {
    let defaults: BTreeMap<_, _> = package.metadata.resource_defaults().into_iter().collect();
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

    let mut runtime = WatchRuntime::new(&package.watch, level).expect("new runtime");
    runtime.bind_engine_rom(&package.rom).expect("rom");
    runtime
        .bind_engine_option_defaults(&package.configuration)
        .expect("options");
    runtime
        .bind_engine_ui_configuration(&package.configuration)
        .expect("ui");
    runtime.set_vm_accounting(false);
    runtime.set_profiling(profiling);
    runtime
        .set_screen_aspect_ratio(f64::from(width) / f64::from(height))
        .expect("aspect");

    let sprite_names = formats::load_skin_sprite_names(resources_path, skin).expect("skin");
    runtime
        .bind_skin_sprite_names(&sprite_names)
        .expect("bind skin");
    if let Some(name) = eff {
        if let Ok(Some(names)) = formats::load_effect_clip_names_optional(resources_path, name) {
            if package
                .watch
                .effect
                .get("clips")
                .and_then(serde_json::Value::as_array)
                .is_some()
            {
                runtime.bind_effect_clip_names(&names).expect("bind eff");
            }
        }
    }
    if let Some(name) = part {
        let names = formats::load_particle_effect_names(resources_path, name).expect("part");
        if package
            .watch
            .particle
            .get("effects")
            .and_then(serde_json::Value::as_array)
            .is_some()
        {
            runtime
                .bind_particle_effect_names(&names)
                .expect("bind part");
        }
    }
    if let Some(name) = bg {
        let quad = formats::load_background_runtime_quad(
            resources_path,
            name,
            f64::from(width) / f64::from(height),
        )
        .expect("bg");
        runtime.set_runtime_background_quad(quad).expect("bind bg");
    }
    runtime
}

fn state_hash(report: &renderer::watch_runtime::FrameReport) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |h: &mut u64, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u64::from(b);
            *h = h.wrapping_mul(0x100000001b3);
        }
    };
    let draw = hash_draw_commands(&report.display_list);
    mix(&mut h, draw.as_bytes());
    mix(
        &mut h,
        &report.timeline.unwrap_or(0.0).to_bits().to_le_bytes(),
    );
    mix(&mut h, &report.active_entity_count.to_le_bytes());
    mix(&mut h, &report.runtime_entity_count.to_le_bytes());
    for v in report.runtime_background_quad {
        mix(&mut h, &v.to_bits().to_le_bytes());
    }
    for v in report.runtime_skin_transform {
        mix(&mut h, &v.to_bits().to_le_bytes());
    }
    for v in report.runtime_particle_transform {
        mix(&mut h, &v.to_bits().to_le_bytes());
    }
    for v in report.runtime_update_after_callbacks {
        mix(&mut h, &v.to_bits().to_le_bytes());
    }
    mix(&mut h, &report.audio_events.len().to_le_bytes());
    mix(&mut h, &report.particle_events.len().to_le_bytes());
    mix(&mut h, &report.scheduled_effects.len().to_le_bytes());
    format!(
        "draw={} state={:016x} sprites={} active={} callbacks={}",
        draw,
        h,
        report.display_list.sprites.len(),
        report.active_entity_count,
        report.callbacks.len()
    )
}

#[test]
#[ignore]
fn bench_watch_baumkuchen() {
    let engine_path = Path::new("TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip");
    let resources_path =
        Path::new("TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp");
    let level_path = Path::new(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    let width = 1920u32;
    let height = 1080u32;
    let fps = 60.0_f64;

    let load_start = Instant::now();
    let package = formats::load_engine(engine_path).expect("load engine");
    let level = formats::load_level(level_path).expect("load level");
    let load_ms = load_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Loaded engine ({} nodes, {} archetypes) + level ({} entities) in {:.2} ms",
        package.watch.nodes.len(),
        package.watch.archetypes.len(),
        level.entities.len(),
        load_ms
    );

    // 1. Cold init + Watch preprocess
    let init_start = Instant::now();
    let mut rt = setup_runtime(&package, &level, resources_path, width, height, false);
    let init_ms = init_start.elapsed().as_secs_f64() * 1000.0;
    let pre_start = Instant::now();
    rt.preprocess().expect("preprocess");
    let pre_ms = pre_start.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Cold init: {:.2} ms | Preprocess: {:.2} ms | Total cold: {:.2} ms",
        init_ms,
        pre_ms,
        init_ms + pre_ms
    );

    // 2. Checkpoints via sequential forward advance (f1..=f3600) & measure f1201..=f1320
    let checkpoints: &[u64] = &[1, 600, 1200, 1260, 1320, 1800, 2700, 3600];
    let mut frame_times_120 = Vec::with_capacity(120);
    let mut cp_hashes = Vec::new();
    for f in 0..=3600u64 {
        let t = f as f64 / fps;
        let t0 = Instant::now();
        let report = rt.frame(t).expect("frame");
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        if (1201..=1320).contains(&f) {
            frame_times_120.push(ms);
        }
        if checkpoints.contains(&f) {
            cp_hashes.push((f, state_hash(&report)));
        }
    }
    let avg = frame_times_120.iter().sum::<f64>() / frame_times_120.len() as f64;
    let p50 = percentile_ms(&frame_times_120, 0.50);
    let p95 = percentile_ms(&frame_times_120, 0.95);
    println!(
        "f1201..=f1320 (profiling=false): avg={:.3} ms | p50={:.3} ms | p95={:.3} ms",
        avg, p50, p95
    );
    println!("Checkpoint hashes (sequential):");
    for (f, h) in &cp_hashes {
        println!("  f{}: {}", f, h);
    }

    // 3. Profiling breakdown over f1201..=f1320
    let mut rt_prof = setup_runtime(&package, &level, resources_path, width, height, true);
    let mut prof_accum = FrameRuntimeProfile::default();
    for f in 0..=1320u64 {
        let t = f as f64 / fps;
        let report = rt_prof.frame(t).expect("frame prof");
        if (1201..=1320).contains(&f) {
            let p = &report.runtime_profile;
            prof_accum.frame += p.frame;
            prof_accum.update_spawn += p.update_spawn;
            prof_accum.scheduling += p.scheduling;
            prof_accum.activation += p.activation;
            prof_accum.update_sequential += p.update_sequential;
            prof_accum.update_parallel += p.update_parallel;
            prof_accum.report_materialization += p.report_materialization;
            prof_accum.callback_vm_construction += p.callback_vm_construction;
            prof_accum.callback_context_setup += p.callback_context_setup;
            prof_accum.callback_memory_setup += p.callback_memory_setup;
            prof_accum.callback_execute += p.callback_execute;
            prof_accum.callback_commit += p.callback_commit;
            prof_accum.callbacks += p.callbacks;
            prof_accum.evaluations += p.evaluations;
            prof_accum.function_dispatches += p.function_dispatches;
            prof_accum.memory_entries_copied += p.memory_entries_copied;
            prof_accum.parallel_callbacks += p.parallel_callbacks;
            prof_accum.parallel_ordered_callbacks += p.parallel_ordered_callbacks;
            prof_accum.parallel_batches += p.parallel_batches;
            prof_accum.parallel_speculative_callbacks += p.parallel_speculative_callbacks;
        }
    }
    let ms = |d: Duration| d.as_secs_f64() * 1000.0 / 120.0;
    println!("Profiling breakdown avg/frame (f1201..=f1320, profiling=true):");
    println!("  total={:.3}ms update_spawn={:.3}ms sched={:.3}ms activ={:.3}ms seq={:.3}ms par={:.3}ms mat={:.3}ms",
        ms(prof_accum.frame),
        ms(prof_accum.update_spawn),
        ms(prof_accum.scheduling),
        ms(prof_accum.activation),
        ms(prof_accum.update_sequential),
        ms(prof_accum.update_parallel),
        ms(prof_accum.report_materialization),
    );
    println!("  cb_vm_new={:.3}ms cb_ctx={:.3}ms cb_mem={:.3}ms cb_exec={:.3}ms cb_commit={:.3}ms | cbs={:.1} evals={:.1} dispatches={:.1} mem_copied={:.1}",
        ms(prof_accum.callback_vm_construction),
        ms(prof_accum.callback_context_setup),
        ms(prof_accum.callback_memory_setup),
        ms(prof_accum.callback_execute),
        ms(prof_accum.callback_commit),
        prof_accum.callbacks as f64 / 120.0,
        prof_accum.evaluations as f64 / 120.0,
        prof_accum.function_dispatches as f64 / 120.0,
        prof_accum.memory_entries_copied as f64 / 120.0,
    );
    println!(
        "  parallel_cbs={:.1} ordered_cbs={:.1} batches={:.2} spec={:.1}",
        prof_accum.parallel_callbacks as f64 / 120.0,
        prof_accum.parallel_ordered_callbacks as f64 / 120.0,
        prof_accum.parallel_batches as f64 / 120.0,
        prof_accum.parallel_speculative_callbacks as f64 / 120.0,
    );

    // 4. Direct seek latency on a fresh runtime (cold jump to 10s, 20s, 30s, 45s, 60s)
    // and warm forward/backward seek latency on an already-preprocessed runtime
    println!("Timeline seek latency (fresh runtime -> preprocess -> frame(t)):");
    for &sec in &[10.0_f64, 20.0, 30.0, 45.0, 60.0] {
        let mut rts = setup_runtime(&package, &level, resources_path, width, height, false);
        let s0 = Instant::now();
        let report = rts.frame(sec).expect("cold seek");
        let seek_ms = s0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "  cold t={:.0}s: {:.2} ms | {}",
            sec,
            seek_ms,
            state_hash(&report)
        );
    }

    println!("Timeline seek latency (warm preprocessed runtime, forward & backward jumps):");
    let mut rtw = setup_runtime(&package, &level, resources_path, width, height, false);
    rtw.preprocess().expect("preprocess");
    let _ = rtw.frame(0.0).expect("warm f0");
    for &sec in &[
        10.0_f64, 20.0, 30.0, 45.0, 60.0, 30.0, 10.0, 45.0, 20.0, 60.0,
    ] {
        let s0 = Instant::now();
        let report = rtw.frame(sec).expect("warm seek");
        let seek_ms = s0.elapsed().as_secs_f64() * 1000.0;
        println!(
            "  warm t={:.0}s: {:.2} ms | {}",
            sec,
            seek_ms,
            state_hash(&report)
        );
    }

    // 5. Non-NSE engine differential check: Horizon (dreamer.json.gz)
    // Compare compiled fast path (accounting=false) vs generic VM (accounting=true)
    let h_engine_path = Path::new("TestingSuite/Horizon/Horizon.zip");
    let h_res_path = Path::new("TestingSuite/Horizon/project(1).scp");
    let h_level_path = Path::new("TestingSuite/Horizon/dreamer.json.gz");
    if h_engine_path.exists() && h_res_path.exists() && h_level_path.exists() {
        let h_pkg = formats::load_engine(h_engine_path).expect("load Horizon");
        let h_lvl = formats::load_level(h_level_path).expect("load dreamer");
        let mut h_fast = setup_runtime(&h_pkg, &h_lvl, h_res_path, width, height, false);
        let mut h_ref = setup_runtime(&h_pkg, &h_lvl, h_res_path, width, height, false);
        h_ref.set_vm_accounting(true);
        println!(
            "Horizon differential check ({} nodes, {} archetypes, {} entities):",
            h_pkg.watch.nodes.len(),
            h_pkg.watch.archetypes.len(),
            h_lvl.entities.len()
        );
        for &sec in &[0.0_f64, 10.0, 20.0, 30.0, 45.0] {
            let t0 = Instant::now();
            let rf = h_fast.frame(sec).expect("horizon fast");
            let fast_ms = t0.elapsed().as_secs_f64() * 1000.0;
            let t1 = Instant::now();
            let rr = h_ref.frame(sec).expect("horizon ref");
            let ref_ms = t1.elapsed().as_secs_f64() * 1000.0;
            let hf = state_hash(&rf);
            let hr = state_hash(&rr);
            assert_eq!(hf, hr, "Horizon fast vs generic mismatch at t={sec}s");
            println!(
                "  t={:.0}s: fast={:.2}ms vs generic={:.2}ms | MATCH {}",
                sec, fast_ms, ref_ms, hf
            );
        }
    }
}
