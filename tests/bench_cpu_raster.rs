use renderer::{
    formats, runtime::render_background_ppm, skin_render_mode::SkinRenderMode,
    watch_runtime::WatchRuntime,
};
use sha1::{Digest, Sha1};
use std::{collections::BTreeMap, path::Path, time::Instant};

fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn skin_bindings(watch: &renderer::watch::WatchData) -> BTreeMap<u32, String> {
    watch
        .skin
        .get("sprites")
        .and_then(serde_json::Value::as_array)
        .expect("skin sprites")
        .iter()
        .map(|binding| {
            let name = binding["name"].as_str().expect("name").to_owned();
            let id = u32::try_from(binding["id"].as_u64().expect("id")).expect("u32 id");
            (id, name)
        })
        .collect()
}

fn setup_runtime<'a>(
    package: &'a formats::EnginePackage,
    level: &formats::LevelData,
    resources_path: &Path,
    width: u32,
    height: u32,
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

#[derive(Default)]
struct QuadStats {
    total: usize,
    aabb_rect: usize,
    exact_para: usize,
    near_para: usize,
    trapezoid_h: usize,
    general: usize,
}

fn classify_quad(corners: [[f64; 2]; 4], stats: &mut QuadStats) {
    stats.total += 1;
    let p00 = corners[0];
    let p01 = corners[1];
    let p11 = corners[2];
    let p10 = corners[3];
    let cross = [
        p11[0] - p10[0] - p01[0] + p00[0],
        p11[1] - p10[1] - p01[1] + p00[1],
    ];
    let is_para_exact = cross[0] == 0.0 && cross[1] == 0.0;
    let is_aabb = is_para_exact && p10[1] == p00[1] && p01[0] == p00[0];
    if is_aabb {
        stats.aabb_rect += 1;
    } else if is_para_exact {
        stats.exact_para += 1;
    } else if cross[0].abs().max(cross[1].abs()) <= 1e-12 {
        stats.near_para += 1;
    } else if p10[1] == p00[1] && p11[1] == p01[1] {
        stats.trapezoid_h += 1;
    } else {
        stats.general += 1;
    }
}

#[test]
#[ignore]
fn bench_cpu_raster_baumkuchen() {
    let engine_path = Path::new("TestingSuite/Next Sekai Engine/engine/Next Sekai Engine.zip");
    let resources_path =
        Path::new("TestingSuite/Next Sekai Engine/levels/larp 64x/ProSeka Faithful 0.8.4.scp");
    let level_path = Path::new(
        "TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz",
    );
    let width = 1920u32;
    let height = 1080u32;
    let aspect = f64::from(width) / f64::from(height);
    let fps = 60.0_f64;

    let package = formats::load_engine(engine_path).expect("load engine");
    let level = formats::load_level(level_path).expect("load level");
    let defaults: BTreeMap<_, _> = package.metadata.resource_defaults().into_iter().collect();
    let skin_name = defaults
        .get("skins")
        .map(String::as_str)
        .or(package.metadata.skin_name.as_deref())
        .expect("skin");
    let bg_name = defaults
        .get("backgrounds")
        .map(String::as_str)
        .or(package.metadata.background_name.as_deref());
    let skin = formats::load_skin_assets(resources_path, skin_name).expect("load skin");
    let bg = bg_name.map(|name| formats::load_background_assets(resources_path, name).expect("bg"));
    let bindings = skin_bindings(&package.watch);

    let mut rt = setup_runtime(&package, &level, resources_path, width, height);
    rt.preprocess().expect("preprocess");

    let checkpoints: &[u64] = &[600, 1200, 1260, 1320, 1800, 2700];
    let mut full_times = Vec::new();
    let mut bg_times = Vec::new();
    let mut sprite_only_times = Vec::new();
    let mut stats = QuadStats::default();
    let mut bg_stats = QuadStats::default();

    for &f in checkpoints {
        let report = rt.frame(f as f64 / fps).expect("frame");
        let bg_quad: [[f64; 2]; 4] = std::array::from_fn(|i| {
            [
                report.runtime_background_quad[i * 2],
                report.runtime_background_quad[i * 2 + 1],
            ]
        });
        classify_quad(bg_quad, &mut bg_stats);
        for d in &report.display_list.sprites {
            classify_quad(d.corners, &mut stats);
        }

        let background = bg.as_ref().map(|assets| (assets, bg_quad));
        let t0 = Instant::now();
        let rgb = report
            .display_list
            .render_skin_rgb_with_mode(
                width,
                height,
                aspect,
                &skin,
                &bindings,
                &report.runtime_skin_transform,
                background,
                SkinRenderMode::Standard,
            )
            .expect("render full");
        let full_ms = t0.elapsed().as_secs_f64() * 1000.0;
        full_times.push(full_ms);

        let bg_ms = if let Some(assets) = bg.as_ref() {
            let tb = Instant::now();
            let _bg_ppm =
                render_background_ppm(width, height, aspect, assets, bg_quad).expect("render bg");
            tb.elapsed().as_secs_f64() * 1000.0
        } else {
            0.0
        };
        bg_times.push(bg_ms);

        let ts = Instant::now();
        let rgb_no_bg = report
            .display_list
            .render_skin_rgb_with_mode(
                width,
                height,
                aspect,
                &skin,
                &bindings,
                &report.runtime_skin_transform,
                None,
                SkinRenderMode::Standard,
            )
            .expect("render sprites");
        let spr_ms = ts.elapsed().as_secs_f64() * 1000.0;
        sprite_only_times.push(spr_ms);

        println!(
            "f{f}: full={full_ms:.2}ms bg={bg_ms:.2}ms sprites_only={spr_ms:.2}ms | full_sha1={} spr_sha1={} n={}",
            sha1_hex(&rgb),
            sha1_hex(&rgb_no_bg),
            report.display_list.sprites.len()
        );
    }

    let avg = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    println!(
        "AVG (1920x1080 Standard): full={:.2}ms ({:.2} FPS) | bg={:.2}ms | sprites_only={:.2}ms",
        avg(&full_times),
        1000.0 / avg(&full_times),
        avg(&bg_times),
        avg(&sprite_only_times)
    );
    println!(
        "BG quads: total={} aabb={} exact_para={} near_para={} trap_h={} general={}",
        bg_stats.total,
        bg_stats.aabb_rect,
        bg_stats.exact_para,
        bg_stats.near_para,
        bg_stats.trapezoid_h,
        bg_stats.general
    );
    println!(
        "Sprite quads: total={} aabb={} exact_para={} near_para={} trap_h={} general={}",
        stats.total,
        stats.aabb_rect,
        stats.exact_para,
        stats.near_para,
        stats.trapezoid_h,
        stats.general
    );
}
