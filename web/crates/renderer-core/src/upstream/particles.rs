//! Deterministic evaluator for Sonolus particle resource timelines.

use crate::{formats, runtime::ParticleEffectInstance};
use anyhow::{bail, Result};
use std::collections::BTreeMap;

/// Experimental particle blending mode.
///
/// `Normal` preserves official Sonolus straight-alpha source-over compositing.
/// `Additive` is an opt-in experimental mode (`Additive` / `FullExperimental`
/// VM modes only) matching GPU `SrcAlpha` / `One` / `Add` blending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParticleBlendMode {
    #[default]
    Normal,
    Additive,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParticleSpriteDraw {
    pub sprite_id: usize,
    pub corners: [[f64; 2]; 4],
    pub color: [u8; 3],
    pub alpha: f64,
    pub order: (i64, usize, u32, usize),
    pub blend_mode: ParticleBlendMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticleDrawComponentHashes {
    pub corners_sha1: String,
    pub alpha_sha1: String,
    pub sprite_color_sha1: String,
    pub order_sha1: String,
}

pub fn hash_particle_draw_components(draws: &[ParticleSpriteDraw]) -> ParticleDrawComponentHashes {
    use sha1::{Digest, Sha1};

    let mut corners = Sha1::new();
    let mut alpha = Sha1::new();
    let mut sprite_color = Sha1::new();
    let mut order = Sha1::new();
    let count = (draws.len() as u64).to_le_bytes();
    for digest in [&mut corners, &mut alpha, &mut sprite_color, &mut order] {
        digest.update(count);
    }
    for draw in draws {
        for coordinate in draw.corners.iter().flatten() {
            corners.update(coordinate.to_bits().to_le_bytes());
        }
        alpha.update(draw.alpha.to_bits().to_le_bytes());
        sprite_color.update((draw.sprite_id as u64).to_le_bytes());
        sprite_color.update(draw.color);
        order.update(draw.order.0.to_le_bytes());
        order.update((draw.order.1 as u64).to_le_bytes());
        order.update(draw.order.2.to_le_bytes());
        order.update((draw.order.3 as u64).to_le_bytes());
        if draw.blend_mode == ParticleBlendMode::Additive {
            sprite_color.update(b"additive");
        }
    }
    ParticleDrawComponentHashes {
        corners_sha1: hex::encode(corners.finalize()),
        alpha_sha1: hex::encode(alpha.finalize()),
        sprite_color_sha1: hex::encode(sprite_color.finalize()),
        order_sha1: hex::encode(order.finalize()),
    }
}

pub fn hash_particle_draws(draws: &[ParticleSpriteDraw]) -> String {
    use sha1::{Digest, Sha1};

    let mut digest = Sha1::new();
    digest.update((draws.len() as u64).to_le_bytes());
    for draw in draws {
        digest.update((draw.sprite_id as u64).to_le_bytes());
        for coordinate in draw.corners.iter().flatten() {
            digest.update(coordinate.to_bits().to_le_bytes());
        }
        digest.update(draw.color);
        digest.update(draw.alpha.to_bits().to_le_bytes());
        digest.update(draw.order.0.to_le_bytes());
        digest.update((draw.order.1 as u64).to_le_bytes());
        digest.update(draw.order.2.to_le_bytes());
        digest.update((draw.order.3 as u64).to_le_bytes());
    }
    hex::encode(digest.finalize())
}

pub fn render_instances(
    assets: &formats::ParticleAssets,
    effect_bindings: &BTreeMap<i64, String>,
    instances: &[ParticleEffectInstance],
    time: f64,
) -> Result<Vec<ParticleSpriteDraw>> {
    render_instances_traced(assets, effect_bindings, instances, time, None, None)
}

/// Observe the production evaluator without replaying Watch or changing random state.
pub fn render_instances_traced(
    assets: &formats::ParticleAssets,
    effect_bindings: &BTreeMap<i64, String>,
    instances: &[ParticleEffectInstance],
    time: f64,
    trace: Option<&crate::watch_diagnostics::SharedWatchTrace>,
    viewport: Option<(u32, u32, &[f64; 16])>,
) -> Result<Vec<ParticleSpriteDraw>> {
    if !time.is_finite() {
        bail!("particle render time must be finite");
    }
    let mut draws = Vec::new();
    let mut effect_meta_cache: std::collections::HashMap<&str, (f64, Vec<Vec<[u8; 3]>>)> =
        std::collections::HashMap::new();
    for instance in instances {
        let Some(effect_name) = effect_bindings.get(&instance.effect_id) else {
            trace_instance(
                trace,
                instance,
                time,
                "EffectSuppressed",
                || serde_json::json!({"reason":"unbound effect ID"}),
            )?;
            continue;
        };
        let Some(effect) = assets.effects.get(effect_name) else {
            trace_instance(
                trace,
                instance,
                time,
                "EffectSuppressed",
                || serde_json::json!({"reason":"missing effect resource","resource":effect_name}),
            )?;
            continue;
        };
        if !instance.duration.is_finite() || instance.duration <= 0.0 {
            trace_instance(
                trace,
                instance,
                time,
                "EffectSuppressed",
                || serde_json::json!({"reason":"invalid duration","duration":instance.duration}),
            )?;
            continue;
        }
        let age = (time - instance.spawned_at).max(0.0);
        let (last_end_unit, parsed_colors) = match effect_meta_cache.entry(effect_name.as_str()) {
            std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
            std::collections::hash_map::Entry::Vacant(entry) => {
                let mut last_end = 0.0_f64;
                let mut colors = Vec::with_capacity(effect.groups.len());
                for group in &effect.groups {
                    let mut group_colors = Vec::with_capacity(group.particles.len());
                    for particle in &group.particles {
                        last_end = last_end.max(particle.start + particle.duration);
                        let [red, green, blue, _] =
                            formats::parse_background_color(&particle.color, false)?;
                        group_colors.push([red, green, blue]);
                    }
                    colors.push(group_colors);
                }
                entry.insert((last_end, colors))
            }
        };
        let last_end = *last_end_unit * instance.duration;
        if !instance.is_looped && age >= last_end {
            trace_instance(
                trace,
                instance,
                time,
                "EffectSuppressed",
                || serde_json::json!({"reason":"expired","age":age,"duration":instance.duration}),
            )?;
            continue;
        }
        let effect_time = (age / instance.duration).fract();
        let mut transform_rng = Rng::new(instance.instance_id as u64 ^ 0x9e3779b97f4a7c15);
        let effect_random = std::array::from_fn(|_| transform_rng.next());
        let effect_corners = transform_corners(effect, instance.corners, &effect_random);
        if let Some(trace) = trace {
            trace.lock().map_err(|_|anyhow::anyhow!("particle trace lock poisoned"))?.record_particle(instance,time,"EffectEvaluation",
                serde_json::json!({"resource":effect_name,"definition":effect,"instance":instance,"age":age,"effect_time":effect_time,
                    "effect_seed":instance.instance_id as u64 ^ 0x9e3779b97f4a7c15,"effect_random":effect_random,"resource_corners":effect_corners}));
        }
        for (group_index, group) in effect.groups.iter().enumerate() {
            let group_colors = &parsed_colors[group_index];
            for copy in 0..group.count {
                let seed = (instance.instance_id as u64).wrapping_mul(0xd6e8feb86659fd93)
                    ^ ((group_index as u64) << 32)
                    ^ u64::from(copy);
                let mut rng = Rng::new(seed);
                let mut randoms: Option<[f64; 8]> = None;
                let mut random_vars: Option<RandomVars> = None;
                for (particle_index, particle) in group.particles.iter().enumerate() {
                    let Some(timing) =
                        particle_timing(instance, time, particle.start, particle.duration)
                    else {
                        trace_instance(
                            trace,
                            instance,
                            time,
                            "ParticleSuppressed",
                            || serde_json::json!({"particle":[group_index,copy,particle_index],"reason":"outside particle lifetime","effect_time":effect_time,"start":particle.start,"duration":particle.duration}),
                        )?;
                        continue;
                    };
                    let raw_randoms =
                        randoms.get_or_insert_with(|| std::array::from_fn(|_| rng.next()));
                    let vars = random_vars.get_or_insert_with(|| RandomVars::new(raw_randoms));
                    let progress = timing.progress;
                    let [x, y, width, height, rotation, alpha] = [
                        property_with_vars(&particle.x, progress, vars),
                        property_with_vars(&particle.y, progress, vars),
                        property_with_vars(&particle.w, progress, vars),
                        property_with_vars(&particle.h, progress, vars),
                        property_with_vars(&particle.r, progress, vars),
                        property_with_vars(&particle.a, progress, vars),
                    ];
                    if ![x, y, width, height, rotation, alpha]
                        .iter()
                        .all(|value| value.is_finite())
                    {
                        continue;
                    }
                    let [red, green, blue] = group_colors[particle_index];
                    let corners = particle_corners(effect_corners, x, y, width, height, rotation);
                    if let Some(trace) = trace {
                        let local = particle_corners(
                            [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
                            x,
                            y,
                            width,
                            height,
                            rotation,
                        );
                        let final_corners = viewport.map(|(_, _, m)| {
                            crate::runtime::gpu_transform_particle_corners(
                                &ParticleSpriteDraw {
                                    sprite_id: particle.sprite,
                                    corners,
                                    color: [red, green, blue],
                                    alpha,
                                    order: (
                                        instance.instance_id,
                                        group_index,
                                        copy,
                                        particle_index,
                                    ),
                                    blend_mode: ParticleBlendMode::Normal,
                                },
                                m,
                            )
                        });
                        let pixels = viewport.zip(final_corners).map(|((w, h, _), q)| {
                            q.map(|[x, y]| {
                                [
                                    (x / (f64::from(w) / f64::from(h)) + 1.0) * 0.5 * f64::from(w),
                                    (1.0 - y) * 0.5 * f64::from(h),
                                ]
                            })
                        });
                        let atlas_uvs = assets.sprites.get(particle.sprite).map(|s| {
                            let left = f64::from(s.x) / f64::from(assets.width);
                            let right = f64::from(s.x + s.width) / f64::from(assets.width);
                            let top = f64::from(s.y) / f64::from(assets.height);
                            let bottom = f64::from(s.y + s.height) / f64::from(assets.height);
                            [[left, bottom], [left, top], [right, top], [right, bottom]]
                        });
                        trace.lock().map_err(|_|anyhow::anyhow!("particle trace lock poisoned"))?.record_particle(instance,time,"ParticleEvaluation",
                            serde_json::json!({"particle":[group_index,copy,particle_index],"group_count":group.count,"entry":particle,
                                "seed":seed,"randoms":*raw_randoms,"spawn_time":timing.spawn_time,
                                "lifetime":timing.lifetime,"age":timing.age,
                                "progress":progress,"properties":{"x":x,"y":y,"width":width,"height":height,"rotation":rotation,"alpha":alpha},
                                "local_corners":local,"effect_corners":corners,"runtime_matrix":viewport.map(|(_,_,m)|m),"final_corners":final_corners,"pixels":pixels,
                                "sprite":assets.sprites.get(particle.sprite),"sprite_id":particle.sprite,"atlas_dimensions":[assets.width,assets.height],
                                "uvs":[[0,0],[0,1],[1,1],[1,0]],"atlas_uvs_top_origin":atlas_uvs,"order":[instance.instance_id,group_index as i64,copy as i64,particle_index as i64],
                                "color":[red,green,blue],"interpolation":assets.interpolation,"blend":"straight-alpha source-over", "uv_interpolation":"inverse bilinear"}));
                    }
                    draws.push(ParticleSpriteDraw {
                        sprite_id: particle.sprite,
                        corners,
                        color: [red, green, blue],
                        alpha: alpha.clamp(0.0, 1.0),
                        order: (instance.instance_id, group_index, copy, particle_index),
                        blend_mode: ParticleBlendMode::Normal,
                    });
                }
            }
        }
    }
    draws.sort_by_key(|draw| draw.order);
    Ok(draws)
}

struct ParticleTiming {
    spawn_time: f64,
    lifetime: f64,
    age: f64,
    progress: f64,
}

/// A resource entry has its own birth and lifetime; effect duration sets the
/// loop interval, not a clipping plane for delayed particle tails.
fn particle_timing(
    instance: &ParticleEffectInstance,
    time: f64,
    start: f64,
    duration: f64,
) -> Option<ParticleTiming> {
    let birth = instance.spawned_at + start * instance.duration;
    let lifetime = duration * instance.duration;
    if duration <= 0.0 || time < birth {
        return None;
    }
    let elapsed = time - birth;
    let age = if instance.is_looped {
        elapsed % instance.duration
    } else {
        elapsed
    };
    if (instance.is_looped && age > lifetime) || (!instance.is_looped && age >= lifetime) {
        return None;
    }
    Some(ParticleTiming {
        spawn_time: time - age,
        lifetime,
        age,
        progress: age / lifetime,
    })
}

fn trace_instance(
    trace: Option<&crate::watch_diagnostics::SharedWatchTrace>,
    instance: &ParticleEffectInstance,
    time: f64,
    operation: &str,
    data: impl FnOnce() -> serde_json::Value,
) -> Result<()> {
    if let Some(trace) = trace {
        trace
            .lock()
            .map_err(|_| anyhow::anyhow!("particle trace lock poisoned"))?
            .record_particle(instance, time, operation, data());
    }
    Ok(())
}

struct RandomVars {
    r: [f64; 8],
    sinr: [f64; 8],
    cosr: [f64; 8],
}

impl RandomVars {
    #[inline]
    fn new(randoms: &[f64; 8]) -> Self {
        Self {
            r: *randoms,
            sinr: std::array::from_fn(|i| libm::sin(std::f64::consts::TAU * randoms[i])),
            cosr: std::array::from_fn(|i| libm::cos(std::f64::consts::TAU * randoms[i])),
        }
    }

    #[inline]
    fn get_index(suffix: &str) -> Option<usize> {
        match suffix {
            "1" => Some(0),
            "2" => Some(1),
            "3" => Some(2),
            "4" => Some(3),
            "5" => Some(4),
            "6" => Some(5),
            "7" => Some(6),
            "8" => Some(7),
            _ => None,
        }
    }

    #[inline]
    fn get(&self, name: &str) -> f64 {
        if name == "c" {
            return 1.0;
        }
        if let Some(rest) = name.strip_prefix("sinr") {
            return Self::get_index(rest).map_or(0.0, |idx| self.sinr[idx]);
        }
        if let Some(rest) = name.strip_prefix("cosr") {
            return Self::get_index(rest).map_or(0.0, |idx| self.cosr[idx]);
        }
        if let Some(rest) = name.strip_prefix('r') {
            return Self::get_index(rest).map_or(0.0, |idx| self.r[idx]);
        }
        0.0
    }

    #[inline]
    fn get_with_corners(&self, name: &str, corners: &[[f64; 2]; 4]) -> f64 {
        match name {
            "x1" => corners[0][0],
            "y1" => corners[0][1],
            "x2" => corners[1][0],
            "y2" => corners[1][1],
            "x3" => corners[2][0],
            "y3" => corners[2][1],
            "x4" => corners[3][0],
            "y4" => corners[3][1],
            other => self.get(other),
        }
    }
}

#[inline]
fn evaluate_expression_with(
    expression: Option<&BTreeMap<String, f64>>,
    lookup: impl Fn(&str) -> f64,
) -> f64 {
    expression
        .into_iter()
        .flat_map(|values| values.iter())
        .map(|(name, coefficient)| coefficient * lookup(name))
        .sum()
}

fn transform_corners(
    effect: &formats::ParticleEffectData,
    input: [[f64; 2]; 4],
    randoms: &[f64; 8],
) -> [[f64; 2]; 4] {
    const X_KEYS: [&str; 4] = ["x1", "x2", "x3", "x4"];
    const Y_KEYS: [&str; 4] = ["y1", "y2", "y3", "y4"];
    let vars = RandomVars::new(randoms);
    std::array::from_fn(|corner| {
        [
            evaluate_expression_with(effect.transform.get(X_KEYS[corner]), |name| {
                vars.get_with_corners(name, &input)
            }),
            evaluate_expression_with(effect.transform.get(Y_KEYS[corner]), |name| {
                vars.get_with_corners(name, &input)
            }),
        ]
    })
}

fn property_with_vars(property: &formats::ParticleProperty, time: f64, vars: &RandomVars) -> f64 {
    let from = evaluate_expression_with(Some(&property.from), |name| vars.get(name));
    let to = evaluate_expression_with(Some(&property.to), |name| vars.get(name));
    let eased = ease_particle_property(property.ease.as_deref().unwrap_or("linear"), time);
    from + (to - from) * eased
}

#[cfg(test)]
fn property(property: &formats::ParticleProperty, time: f64, randoms: &[f64; 8]) -> f64 {
    let vars = RandomVars::new(randoms);
    property_with_vars(property, time, &vars)
}

#[inline]
fn ease_particle_property(ease: &str, time: f64) -> f64 {
    match ease {
        "linear" => time,
        "none" => {
            if time == 1.0 {
                1.0
            } else {
                0.0
            }
        }
        name => {
            let (direction, family) = [
                ("inOut", "InOut"),
                ("outIn", "OutIn"),
                ("in", "In"),
                ("out", "Out"),
            ]
            .into_iter()
            .find_map(|(prefix, direction)| {
                let family = name.strip_prefix(prefix)?;
                (!family.is_empty()).then_some((direction, family))
            })
            .unwrap_or(("In", "Linear"));
            crate::runtime::ease_curve(family, direction, time)
        }
    }
}

#[cfg(test)]
fn evaluate_expression(
    expression: Option<&BTreeMap<String, f64>>,
    variables: &BTreeMap<String, f64>,
) -> f64 {
    evaluate_expression_with(expression, |name| {
        variables.get(name).copied().unwrap_or(0.0)
    })
}

#[cfg(test)]
fn add_random_variables(variables: &mut BTreeMap<String, f64>, randoms: &[f64; 8]) {
    for (index, random) in randoms.iter().copied().enumerate() {
        let suffix = index + 1;
        variables.insert(format!("r{suffix}"), random);
        variables.insert(
            format!("sinr{suffix}"),
            libm::sin(std::f64::consts::TAU * random),
        );
        variables.insert(
            format!("cosr{suffix}"),
            libm::cos(std::f64::consts::TAU * random),
        );
    }
}

fn particle_corners(
    quad: [[f64; 2]; 4],
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    rotation: f64,
) -> [[f64; 2]; 4] {
    let local = [
        [x - width, y - height],
        [x - width, y + height],
        [x + width, y + height],
        [x + width, y - height],
    ];
    let sin = libm::sin(rotation);
    let cos = libm::cos(rotation);
    local.map(|[px, py]| {
        let dx = px - x;
        let dy = py - y;
        let u = (x + dx * cos - dy * sin + 1.0) * 0.5;
        let v = (y + dx * sin + dy * cos + 1.0) * 0.5;
        bilinear(quad, u, v)
    })
}

fn bilinear(quad: [[f64; 2]; 4], u: f64, v: f64) -> [f64; 2] {
    let weights = [(1.0 - u) * (1.0 - v), (1.0 - u) * v, u * v, u * (1.0 - v)];
    std::array::from_fn(|axis| {
        (0..4)
            .map(|corner| quad[corner][axis] * weights[corner])
            .sum()
    })
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed ^ 0xa0761d6478bd642f)
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut value = self.0;
        value = (value ^ (value >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94d049bb133111eb);
        value ^= value >> 31;
        (value >> 11) as f64 / ((1_u64 << 53) as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particle_draw_component_hashes_isolate_geometry_alpha_identity_and_order() {
        let original = ParticleSpriteDraw {
            sprite_id: 7,
            corners: [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]],
            color: [12, 34, 56],
            alpha: 0.75,
            order: (3, 2, 1, 0),
            blend_mode: ParticleBlendMode::Normal,
        };
        let base = hash_particle_draw_components(std::slice::from_ref(&original));

        let mut changed = original.clone();
        changed.corners[0][0] = 0.25;
        let corners = hash_particle_draw_components(&[changed]);
        assert_ne!(corners.corners_sha1, base.corners_sha1);
        assert_eq!(corners.alpha_sha1, base.alpha_sha1);
        assert_eq!(corners.sprite_color_sha1, base.sprite_color_sha1);

        let mut additive = original.clone();
        additive.blend_mode = ParticleBlendMode::Additive;
        let additive_hash = hash_particle_draw_components(&[additive]);
        assert_ne!(additive_hash.sprite_color_sha1, base.sprite_color_sha1);
        assert_eq!(additive_hash.corners_sha1, base.corners_sha1);
        assert_eq!(additive_hash.alpha_sha1, base.alpha_sha1);
        assert_eq!(additive_hash.order_sha1, base.order_sha1);
        assert_eq!(corners.order_sha1, base.order_sha1);

        let mut changed = original.clone();
        changed.alpha = 0.5;
        let alpha = hash_particle_draw_components(&[changed]);
        assert_eq!(alpha.corners_sha1, base.corners_sha1);
        assert_ne!(alpha.alpha_sha1, base.alpha_sha1);
        assert_eq!(alpha.sprite_color_sha1, base.sprite_color_sha1);
        assert_eq!(alpha.order_sha1, base.order_sha1);

        let mut changed = original.clone();
        changed.sprite_id = 8;
        changed.color = [13, 34, 56];
        let style = hash_particle_draw_components(&[changed]);
        assert_eq!(style.corners_sha1, base.corners_sha1);
        assert_eq!(style.alpha_sha1, base.alpha_sha1);
        assert_ne!(style.sprite_color_sha1, base.sprite_color_sha1);
        assert_eq!(style.order_sha1, base.order_sha1);

        let mut changed = original;
        changed.order.2 = 9;
        let order = hash_particle_draw_components(&[changed]);
        assert_eq!(order.corners_sha1, base.corners_sha1);
        assert_eq!(order.alpha_sha1, base.alpha_sha1);
        assert_eq!(order.sprite_color_sha1, base.sprite_color_sha1);
        assert_ne!(order.order_sha1, base.order_sha1);
    }

    #[test]
    fn particle_random_inputs_follow_documented_sine_cosine_definitions() {
        let randoms = [0.0, 0.25, 0.5, 0.75, 0.125, 0.375, 0.625, 0.875];
        let mut variables = BTreeMap::new();
        add_random_variables(&mut variables, &randoms);

        for (index, random) in randoms.into_iter().enumerate() {
            let suffix = index + 1;
            assert_eq!(variables[&format!("r{suffix}")], random);
            let angle = std::f64::consts::TAU * random;
            assert!((variables[&format!("sinr{suffix}")] - angle.sin()).abs() < 1e-15);
            assert!((variables[&format!("cosr{suffix}")] - angle.cos()).abs() < 1e-15);
        }
        assert_eq!(variables["sinr1"], 0.0);
        assert_eq!(variables["cosr1"], 1.0);
        assert!((variables["sinr2"] - 1.0).abs() < 1e-15);
        assert!(variables["cosr2"].abs() < 1e-15);
        assert!(variables["sinr4"] + 1.0 < 1e-15);
    }

    #[test]
    fn particle_property_expression_sums_weighted_random_inputs() {
        let randoms = [0.25; 8];
        let mut variables = BTreeMap::new();
        variables.insert("c".to_owned(), 1.0);
        add_random_variables(&mut variables, &randoms);
        let expression = [
            ("c".to_owned(), 2.0),
            ("r1".to_owned(), 4.0),
            ("sinr1".to_owned(), 3.0),
            ("cosr1".to_owned(), 7.0),
        ]
        .into();

        let actual = evaluate_expression(Some(&expression), &variables);
        assert!((actual - 6.0).abs() < 1e-15);
    }

    #[test]
    fn particles_in_one_group_instance_share_random_inputs() {
        let identity_transform = (1..=4)
            .flat_map(|index| {
                [
                    (format!("x{index}"), [(format!("x{index}"), 1.0)].into()),
                    (format!("y{index}"), [(format!("y{index}"), 1.0)].into()),
                ]
            })
            .collect();
        let random_x = formats::ParticleProperty {
            from: [("r1".to_owned(), 1.0)].into(),
            to: [("r1".to_owned(), 1.0)].into(),
            ease: Some("linear".to_owned()),
        };
        let fixed = |value| formats::ParticleProperty {
            from: [("c".to_owned(), value)].into(),
            to: [("c".to_owned(), value)].into(),
            ease: Some("linear".to_owned()),
        };
        let particle = formats::ParticleDataEntry {
            sprite: 0,
            color: "#ffffff".to_owned(),
            start: 0.0,
            duration: 1.0,
            x: random_x,
            y: fixed(0.0),
            w: fixed(0.1),
            h: fixed(0.1),
            r: fixed(0.0),
            a: fixed(1.0),
        };
        let effect = formats::ParticleEffectData {
            name: "shared-randoms".to_owned(),
            transform: identity_transform,
            groups: vec![formats::ParticleGroupData {
                count: 1,
                particles: vec![particle.clone(), particle],
            }],
        };
        let assets = formats::ParticleAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![255; 4],
            sprites: vec![formats::ParticleSpriteAsset {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }],
            effects: [("shared-randoms".to_owned(), effect)].into(),
            warnings: vec![],
        };
        let bindings = [(7, "shared-randoms".to_owned())].into();
        let instances = [ParticleEffectInstance {
            instance_id: 3,
            effect_id: 7,
            corners: [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
            duration: 1.0,
            is_looped: false,
            spawned_at: 0.0,
        }];

        let draws = render_instances(&assets, &bindings, &instances, 0.5).unwrap();
        assert_eq!(draws.len(), 2);
        assert_eq!(draws[0].corners, draws[1].corners);
        assert_eq!(draws[0].alpha, draws[1].alpha);
    }

    #[test]
    fn particle_size_spans_the_effect_quad_at_unit_size() {
        let quad = [[-0.8, -0.6], [-0.8, 0.6], [0.8, 0.6], [0.8, -0.6]];
        assert_eq!(particle_corners(quad, 0.0, 0.0, 1.0, 1.0, 0.0), quad);
    }

    #[test]
    fn none_easing_holds_from_until_the_exact_endpoint() {
        let mut p = property(2.0, 6.0);
        p.ease = Some("none".into());
        for t in [0.0, 0.25, 0.5, 0.999, 1.001] {
            assert_eq!(super::property(&p, t, &[0.0; 8]), 2.0);
        }
        assert_eq!(super::property(&p, 1.0, &[0.0; 8]), 6.0);
    }

    #[test]
    fn delayed_particle_lifetime_can_cross_the_effect_interval() {
        let mut instance = ParticleEffectInstance {
            instance_id: 0,
            effect_id: 0,
            corners: [[0.0; 2]; 4],
            spawned_at: 2.0,
            duration: 1.0,
            is_looped: false,
        };
        assert!(particle_timing(&instance, 2.7, 0.75, 0.5).is_none());
        let timing = particle_timing(&instance, 3.125, 0.75, 0.5).unwrap();
        assert_eq!(timing.spawn_time, 2.75);
        assert_eq!(timing.age, 0.375);
        assert_eq!(timing.progress, 0.75);
        assert!(particle_timing(&instance, 3.25, 0.75, 0.5).is_none());
        instance.is_looped = true;
        let timing = particle_timing(&instance, 4.125, 0.75, 0.5).unwrap();
        assert_eq!(timing.spawn_time, 3.75);
        assert_eq!(timing.progress, 0.75);
        assert!(particle_timing(&instance, 3.625, 0.75, 0.5).is_none());
    }

    #[test]
    fn looping_particle_includes_its_property_endpoint_but_nonlooping_particle_expires() {
        let mut instance = ParticleEffectInstance {
            instance_id: 0,
            effect_id: 0,
            corners: [[0.0; 2]; 4],
            spawned_at: 0.0,
            duration: 2.0,
            is_looped: true,
        };
        assert_eq!(
            particle_timing(&instance, 0.5, 0.125, 0.125)
                .unwrap()
                .progress,
            1.0
        );
        assert!(particle_timing(&instance, 0.501, 0.125, 0.125).is_none());
        instance.is_looped = false;
        assert!(particle_timing(&instance, 0.5, 0.125, 0.125).is_none());
        assert!(particle_timing(&instance, -1.0, 0.0, 1.0).is_none());
    }

    #[test]
    fn particle_size_rotation_and_pivot_are_applied_before_effect_mapping() {
        let quad = [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]];
        let actual = particle_corners(quad, 0.2, -0.3, 0.4, 0.1, std::f64::consts::FRAC_PI_2);
        let expected = [[0.3, -0.7], [0.1, -0.7], [0.1, 0.1], [0.3, 0.1]];
        for (a, e) in actual.into_iter().zip(expected) {
            for axis in 0..2 {
                assert!((a[axis] - e[axis]).abs() < 1e-12);
            }
        }
    }

    fn property(from: f64, to: f64) -> formats::ParticleProperty {
        formats::ParticleProperty {
            from: [("c".to_owned(), from)].into(),
            to: [("c".to_owned(), to)].into(),
            ease: Some("linear".to_owned()),
        }
    }

    #[test]
    fn active_particle_uses_lifecycle_progress_and_composites_to_frame() {
        let effect = formats::ParticleEffectData {
            name: "one".into(),
            transform: (1..=4)
                .flat_map(|i| {
                    [
                        (format!("x{i}"), [(format!("x{i}"), 1.0)].into()),
                        (format!("y{i}"), [(format!("y{i}"), 1.0)].into()),
                    ]
                })
                .collect(),
            groups: vec![formats::ParticleGroupData {
                count: 1,
                particles: vec![formats::ParticleDataEntry {
                    sprite: 0,
                    color: "#ffffff".into(),
                    start: 0.0,
                    duration: 1.0,
                    x: property(0.0, 0.0),
                    y: property(0.0, 0.0),
                    w: property(1.0, 1.0),
                    h: property(1.0, 1.0),
                    r: property(0.0, 0.0),
                    a: property(1.0, 1.0),
                }],
            }],
        };
        let assets = formats::ParticleAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![255, 0, 0, 255],
            sprites: vec![formats::ParticleSpriteAsset {
                x: 0,
                y: 0,
                width: 1,
                height: 1,
            }],
            effects: [("one".into(), effect)].into(),
            warnings: vec![],
        };
        let instance = ParticleEffectInstance {
            instance_id: 3,
            effect_id: 7,
            corners: [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
            duration: 2.0,
            is_looped: false,
            spawned_at: 0.0,
        };
        let instances = vec![instance];
        let draws =
            render_instances(&assets, &[(7, "one".into())].into(), &instances, 1.0).unwrap();
        assert_eq!(draws.len(), 1);
        assert_eq!(draws[0].alpha, 1.0);
        let trace = crate::watch_diagnostics::WatchTrace::new(Default::default()).unwrap();
        assert_eq!(
            render_instances_traced(
                &assets,
                &[(7, "one".into())].into(),
                &instances,
                1.0,
                Some(&trace),
                None
            )
            .unwrap(),
            draws
        );
        let mut rgb = vec![0, 0, 0];
        crate::runtime::DisplayList::composite_particle_sprites(
            &mut rgb,
            1,
            1,
            1.0,
            &assets,
            &draws,
            &[
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        )
        .unwrap();
        assert_eq!(rgb, [255, 0, 0]);
        assert!(
            render_instances(&assets, &[(7, "one".into())].into(), &instances, 3.0)
                .unwrap()
                .is_empty()
        );
        let mut looped = instances[0].clone();
        looped.is_looped = true;
        assert_eq!(
            render_instances(&assets, &[(7, "one".into())].into(), &[looped], 3.0).unwrap(),
            draws
        );
    }
}
