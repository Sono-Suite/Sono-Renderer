//! Display-list, skin, background, particle-draw, and quad-inverse rendering
//! primitives extracted from `runtime`.
//!
//! This module isolates rendering and asset-dependent logic (`formats`,
//! `particles`, `skin_render_mode`) from the Watch VM interpreter.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpriteDraw {
    pub sprite_id: u32,
    /// Sonolus order: bottom-left, top-left, top-right, bottom-right.
    pub corners: [[f64; 2]; 4],
    pub z: [f64; 4],
    pub alpha: f64,
    /// Normalized source sprite region, with vertical coordinate zero at the
    /// bottom. Curved Draw is represented as ordered atlas-preserving patches.
    #[serde(default = "full_source_uv", skip_serializing_if = "source_uv_is_full")]
    pub source_uv: [f64; 4],
    #[serde(default)]
    pub provenance: Option<DrawProvenance>,
    #[serde(default)]
    pub trace: Option<DrawTrace>,
}

pub(crate) fn full_source_uv() -> [f64; 4] {
    [0.0, 0.0, 1.0, 1.0]
}

fn source_uv_is_full(source_uv: &[f64; 4]) -> bool {
    *source_uv == full_source_uv()
}

fn map_source_uv(draw: &SpriteDraw, u: f64, v: f64) -> (f64, f64) {
    let [u0, v0, u1, v1] = draw.source_uv;
    let u = u.clamp(0.0, 1.0);
    let v = v.clamp(0.0, 1.0);
    (u0 + u * (u1 - u0), v0 + v * (v1 - v0))
}

pub(crate) fn valid_source_uv([u0, v0, u1, v1]: [f64; 4]) -> bool {
    [u0, v0, u1, v1].iter().all(|value| value.is_finite())
        && 0.0 <= u0
        && u0 <= u1
        && u1 <= 1.0
        && 0.0 <= v0
        && v0 <= v1
        && v1 <= 1.0
}

/// Tessellate the curved edges used by Sonolus DrawCurved operations into
/// ordered quads. Watch's `p` and `q` control values address a point on the
/// bilinear surface of the original BL, TL, TR, BR quad.
pub(crate) fn curved_sprite_patches(
    name: &str,
    corners: [[f64; 2]; 4],
    controls: [[f64; 2]; 2],
    segments: usize,
) -> Vec<([[f64; 2]; 4], [f64; 4])> {
    let point = |u: f64, v: f64| {
        let [bl, tl, tr, br] = corners;
        let lerp =
            |a: [f64; 2], b: [f64; 2], t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
        lerp(lerp(bl, br, u), lerp(tl, tr, u), v)
    };
    let control_point = |[p, q]: [f64; 2]| point((p + 1.0) * 0.5, (q + 1.0) * 0.5);
    let bezier = |start: [f64; 2], control: [f64; 2], end: [f64; 2], t: f64| {
        let one_minus_t = 1.0 - t;
        [
            one_minus_t * one_minus_t * start[0]
                + 2.0 * one_minus_t * t * control[0]
                + t * t * end[0],
            one_minus_t * one_minus_t * start[1]
                + 2.0 * one_minus_t * t * control[1]
                + t * t * end[1],
        ]
    };
    let horizontal = matches!(name, "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedT");
    (0..segments)
        .map(|index| {
            let t0 = index as f64 / segments as f64;
            let t1 = (index + 1) as f64 / segments as f64;
            if horizontal {
                let bottom = |t| {
                    if matches!(name, "DrawCurvedB" | "DrawCurvedBT") {
                        bezier(corners[0], control_point(controls[0]), corners[3], t)
                    } else {
                        point(t, 0.0)
                    }
                };
                let top = |t| {
                    if matches!(name, "DrawCurvedT") {
                        bezier(corners[1], control_point(controls[0]), corners[2], t)
                    } else if name == "DrawCurvedBT" {
                        bezier(corners[1], control_point(controls[1]), corners[2], t)
                    } else {
                        point(t, 1.0)
                    }
                };
                (
                    [bottom(t0), top(t0), top(t1), bottom(t1)],
                    [t0, 0.0, t1, 1.0],
                )
            } else {
                let left = |t| {
                    if matches!(name, "DrawCurvedL" | "DrawCurvedLR") {
                        bezier(corners[0], control_point(controls[0]), corners[1], t)
                    } else {
                        point(0.0, t)
                    }
                };
                let right = |t| {
                    if name == "DrawCurvedR" {
                        bezier(corners[3], control_point(controls[0]), corners[2], t)
                    } else if name == "DrawCurvedLR" {
                        bezier(corners[3], control_point(controls[1]), corners[2], t)
                    } else {
                        point(1.0, t)
                    }
                };
                (
                    [left(t0), left(t1), right(t1), right(t0)],
                    [0.0, t0, 1.0, t1],
                )
            }
        })
        .collect()
}

#[cfg(test)]
mod curved_draw_tests {
    use super::curved_sprite_patches;

    const RECT: [[f64; 2]; 4] = [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]];

    #[test]
    fn straight_control_points_preserve_edges_and_cover_source_once() {
        let patches = curved_sprite_patches("DrawCurvedB", RECT, [[0.0, -1.0], [0.0, 0.0]], 4);
        assert_eq!(patches.len(), 4);
        for (index, (corners, source_uv)) in patches.iter().enumerate() {
            let t0 = index as f64 / 4.0;
            let t1 = (index + 1) as f64 / 4.0;
            assert_eq!(corners[0], [t0, 0.0]);
            assert_eq!(corners[3], [t1, 0.0]);
            assert_eq!(*source_uv, [t0, 0.0, t1, 1.0]);
        }
        assert_eq!(patches.first().unwrap().0[0], RECT[0]);
        assert_eq!(patches.last().unwrap().0[3], RECT[3]);
    }

    #[test]
    fn curved_edges_follow_quadratic_control_point_and_keep_opposite_edge() {
        let bottom = curved_sprite_patches("DrawCurvedB", RECT, [[0.0, 1.0], [0.0, 0.0]], 2);
        assert_eq!(bottom[0].0[3], [0.5, 0.5]);
        assert_eq!(bottom[1].0[0], [0.5, 0.5]);
        assert_eq!(bottom[0].0[1], [0.0, 1.0]);

        let left = curved_sprite_patches("DrawCurvedL", RECT, [[1.0, 0.0], [0.0, 0.0]], 2);
        assert_eq!(left[0].0[1], [0.5, 0.5]);
        assert_eq!(left[1].0[0], [0.5, 0.5]);
        assert_eq!(left[0].0[3], [1.0, 0.0]);
        assert_eq!(left[0].1, [0.0, 0.0, 1.0, 0.5]);
    }

    #[test]
    fn all_curved_draw_variants_tessellate_the_documented_edges() {
        for name in ["DrawCurvedB", "DrawCurvedBT", "DrawCurvedT"] {
            let controls = if name == "DrawCurvedBT" {
                [[0.0, 1.0], [0.0, -1.0]]
            } else {
                [[0.0, 1.0], [0.0, 0.0]]
            };
            let patches = curved_sprite_patches(name, RECT, controls, 3);
            assert_eq!(patches.len(), 3, "{name}");
            assert_eq!(patches[0].1[0], 0.0, "{name}");
            assert_eq!(patches[2].1[2], 1.0, "{name}");
        }
        for name in ["DrawCurvedL", "DrawCurvedLR", "DrawCurvedR"] {
            let controls = if name == "DrawCurvedLR" {
                [[1.0, 0.0], [-1.0, 0.0]]
            } else {
                [[1.0, 0.0], [0.0, 0.0]]
            };
            let patches = curved_sprite_patches(name, RECT, controls, 3);
            assert_eq!(patches.len(), 3, "{name}");
            assert_eq!(patches[0].1[1], 0.0, "{name}");
            assert_eq!(patches[2].1[3], 1.0, "{name}");
        }
    }

    fn reference_bilinear(corners: [[f64; 2]; 4], u: f64, v: f64) -> [f64; 2] {
        let [bl, tl, tr, br] = corners;
        let weights = [(1.0 - u) * (1.0 - v), (1.0 - u) * v, u * v, u * (1.0 - v)];
        std::array::from_fn(|axis| {
            weights[0] * bl[axis]
                + weights[1] * tl[axis]
                + weights[2] * tr[axis]
                + weights[3] * br[axis]
        })
    }

    fn reference_bezier(start: [f64; 2], control: [f64; 2], end: [f64; 2], t: f64) -> [f64; 2] {
        let inverse = 1.0 - t;
        std::array::from_fn(|axis| {
            inverse * inverse * start[axis] + 2.0 * inverse * t * control[axis] + t * t * end[axis]
        })
    }

    fn reference_control(corners: [[f64; 2]; 4], control: [f64; 2]) -> [f64; 2] {
        reference_bilinear(corners, (control[0] + 1.0) * 0.5, (control[1] + 1.0) * 0.5)
    }

    fn assert_close_point(actual: [f64; 2], expected: [f64; 2], name: &str) {
        for axis in 0..2 {
            assert!(
                (actual[axis] - expected[axis]).abs() <= 1e-12,
                "{name} axis {axis}: expected {}, got {}",
                expected[axis],
                actual[axis]
            );
        }
    }

    #[test]
    fn every_curved_variant_matches_documented_bilinear_control_and_bezier_sampling() {
        // This skew quad makes bilinear (p, q) placement distinguishable from
        // applying p/q as raw Cartesian coordinates or lerping only one edge.
        let corners = [[-2.0, -1.0], [-3.0, 2.0], [2.0, 3.0], [4.0, -2.0]];
        let controls = [[0.25, -0.5], [-0.5, 0.75]];
        let segments = 4;

        for name in [
            "DrawCurvedB",
            "DrawCurvedBT",
            "DrawCurvedL",
            "DrawCurvedLR",
            "DrawCurvedR",
            "DrawCurvedT",
        ] {
            let horizontal = matches!(name, "DrawCurvedB" | "DrawCurvedBT" | "DrawCurvedT");
            let edge = |edge: &str, t: f64| {
                let (start, end, control_index) = match edge {
                    "bottom" if matches!(name, "DrawCurvedB" | "DrawCurvedBT") => {
                        (corners[0], corners[3], Some(0))
                    }
                    "top" if matches!(name, "DrawCurvedT") => (corners[1], corners[2], Some(0)),
                    "top" if name == "DrawCurvedBT" => (corners[1], corners[2], Some(1)),
                    "left" if matches!(name, "DrawCurvedL" | "DrawCurvedLR") => {
                        (corners[0], corners[1], Some(0))
                    }
                    "right" if name == "DrawCurvedR" => (corners[3], corners[2], Some(0)),
                    "right" if name == "DrawCurvedLR" => (corners[3], corners[2], Some(1)),
                    _ => {
                        let (u, v) = match edge {
                            "bottom" => (t, 0.0),
                            "top" => (t, 1.0),
                            "left" => (0.0, t),
                            "right" => (1.0, t),
                            _ => unreachable!(),
                        };
                        return reference_bilinear(corners, u, v);
                    }
                };
                reference_bezier(
                    start,
                    reference_control(corners, controls[control_index.unwrap()]),
                    end,
                    t,
                )
            };

            let patches = curved_sprite_patches(name, corners, controls, segments);
            assert_eq!(patches.len(), segments, "{name}");
            for (index, (actual_corners, actual_uv)) in patches.iter().enumerate() {
                let t0 = index as f64 / segments as f64;
                let t1 = (index + 1) as f64 / segments as f64;
                let expected_corners = if horizontal {
                    [
                        edge("bottom", t0),
                        edge("top", t0),
                        edge("top", t1),
                        edge("bottom", t1),
                    ]
                } else {
                    [
                        edge("left", t0),
                        edge("left", t1),
                        edge("right", t1),
                        edge("right", t0),
                    ]
                };
                for corner in 0..4 {
                    assert_close_point(actual_corners[corner], expected_corners[corner], name);
                }
                let expected_uv = if horizontal {
                    [t0, 0.0, t1, 1.0]
                } else {
                    [0.0, t0, 1.0, t1]
                };
                assert_eq!(*actual_uv, expected_uv, "{name} patch {index} UV");
            }
        }
    }

    #[test]
    fn ordinary_draw_json_keeps_legacy_shape_and_defaults_to_full_source() {
        let draw: super::SpriteDraw = serde_json::from_value(serde_json::json!({
            "sprite_id":0,
            "corners":[[0.0,0.0],[0.0,1.0],[1.0,1.0],[1.0,0.0]],
            "z":[0.0,0.0,0.0,0.0],
            "alpha":1.0
        }))
        .unwrap();
        assert_eq!(draw.source_uv, [0.0, 0.0, 1.0, 1.0]);
        let encoded = serde_json::to_value(draw).unwrap();
        assert!(encoded.get("source_uv").is_none());
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DrawTrace {
    /// WatchData node IDs corresponding positionally to the Draw arguments.
    pub argument_nodes: Vec<usize>,
    /// Values observed while evaluating the executed argument graph.
    pub node_values: BTreeMap<usize, f64>,
    /// Text form preserves NaN and infinities, which JSON numbers cannot encode.
    #[serde(default)]
    pub node_value_texts: BTreeMap<usize, String>,
    /// Memory reads performed while evaluating the Draw arguments, including
    /// the most recent in-callback write to the same block/index when known.
    pub memory_reads: Vec<MemoryReadTrace>,
    /// Latest writes to memory locations at the point this Draw executes.
    pub memory_writes: Vec<MemoryWriteTrace>,
    /// Compound memory operations with their old value, operand, and result.
    #[serde(default)]
    pub memory_operations: Vec<MemoryOperationTrace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryOperationTrace {
    pub node: usize,
    pub function: String,
    pub block: i64,
    pub index: usize,
    pub old_value: String,
    pub operand: String,
    pub result: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryReadTrace {
    pub node: usize,
    pub block: i64,
    pub index: usize,
    pub value: f64,
    pub last_write: Option<(usize, f64)>,
    #[serde(default)]
    pub value_text: String,
    #[serde(default)]
    pub last_write_value_text: Option<String>,
    #[serde(default)]
    pub last_write_origin: Option<MemoryWriteOrigin>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryWriteOrigin {
    pub node: usize,
    pub entity_id: Option<usize>,
    pub archetype: Option<String>,
    pub callback: Option<String>,
    pub callback_node: Option<usize>,
    pub value: String,
    #[serde(default)]
    pub operation: Option<MemoryOperationTrace>,
    #[serde(default)]
    pub expression_values: BTreeMap<usize, String>,
    #[serde(default)]
    pub expression_reads: Vec<MemoryReadTrace>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MemoryWriteTrace {
    pub node: usize,
    pub block: i64,
    pub index: usize,
    pub value: f64,
    #[serde(default)]
    pub value_text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct DrawProvenance {
    pub entity_id: Option<usize>,
    pub archetype: Option<String>,
    pub callback: Option<String>,
    pub callback_node: Option<usize>,
    pub draw_node: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct DisplayList {
    pub sprites: Vec<SpriteDraw>,
}

impl DisplayList {
    /// Stable fingerprint of Watch Draw commands, shared by native and browser diagnostics.
    pub fn draw_sha1(&self) -> String {
        use sha1::{Digest, Sha1};

        let mut digest = Sha1::new();
        digest.update((self.sprites.len() as u64).to_le_bytes());
        for draw in &self.sprites {
            digest.update(draw.sprite_id.to_le_bytes());
            for coordinate in draw.corners.iter().flatten().chain(draw.z.iter()) {
                digest.update(coordinate.to_bits().to_le_bytes());
            }
            if draw.source_uv != [0.0, 0.0, 1.0, 1.0] {
                digest.update(b"source-uv");
                for coordinate in draw.source_uv {
                    digest.update(coordinate.to_bits().to_le_bytes());
                }
            }
            digest.update(draw.alpha.to_bits().to_le_bytes());
            if let Some(source) = &draw.provenance {
                digest.update(
                    source
                        .entity_id
                        .map(|id| id as u64)
                        .unwrap_or(u64::MAX)
                        .to_le_bytes(),
                );
                digest.update((source.draw_node as u64).to_le_bytes());
                for text in [source.archetype.as_deref(), source.callback.as_deref()] {
                    if let Some(text) = text {
                        digest.update((text.len() as u64).to_le_bytes());
                        digest.update(text.as_bytes());
                    }
                }
            }
        }
        hex::encode(digest.finalize())
    }
}

pub(crate) struct ResolvedSkinDraw<'draw, 'skin> {
    pub display_list_index: usize,
    pub render_order: usize,
    pub draw: &'draw SpriteDraw,
    pub sprite_name: &'skin str,
    pub sprite: &'skin crate::formats::SkinSpriteAsset,
}

/// Per-command observations for auditing the skin-backed rendering pipeline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkinDrawDiagnostic {
    pub display_list_index: usize,
    pub render_order: usize,
    pub provenance: Option<DrawProvenance>,
    pub sprite_id: u32,
    pub sprite_name: String,
    pub atlas_size: [u32; 2],
    pub atlas_interpolation: bool,
    /// 8x8 linear transform supplied by this skin sprite's SkinData entry.
    pub sprite_transform: [[f64; 8]; 8],
    pub atlas_nontransparent_pixels: u32,
    pub atlas_alpha_range: [u8; 2],
    pub input_corners: [[f64; 2]; 4],
    /// Corners after Runtime Skin Transform and before the sprite Skin Data transform.
    #[serde(default)]
    pub runtime_transformed_corners: [[f64; 2]; 4],
    pub transformed_corners: [[f64; 2]; 4],
    pub screen_pixel_corners: [[f64; 2]; 4],
    pub atlas_rect: [u32; 4],
    /// Atlas positions corresponding to input BL, TL, TR, BR after UV mapping.
    pub atlas_corner_samples: [[f64; 2]; 4],
    pub z: [f64; 4],
    /// Full tuple used by the renderer's painter ordering. The observed
    /// Sonolus behavior establishes lexicographic ordering for ordinary
    /// finite unequal tuples; exceptional float values and exact ties remain
    /// implementation-defined here.
    pub z_order_key: [f64; 4],
    pub alpha: f64,
    pub unclipped_pixel_bounds: [i64; 4],
    pub clipped_pixel_bounds: [i64; 4],
    /// Pixel centers inside the bilinear destination quad and with sampled
    /// nonzero sprite alpha, independent of the sprite's RGB color.
    pub nontransparent_quad_pixels: u64,
    pub sampled_alpha_range: Option<[u8; 2]>,
    pub sampled_rgb_range: Option<[[u8; 2]; 3]>,
}

impl DisplayList {
    /// Explain the same geometry, resource, UV, screen, and painter-order
    /// conversions used by `render_skin_ppm`, without altering any command.
    pub fn skin_render_diagnostics(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
    ) -> Result<Vec<SkinDrawDiagnostic>> {
        self.skin_render_diagnostics_with_runtime_transform(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            &identity_skin_transform(),
        )
    }

    pub fn skin_render_diagnostics_with_runtime_transform(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
    ) -> Result<Vec<SkinDrawDiagnostic>> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        let expected_texture_bytes = (skin.width as usize)
            .checked_mul(skin.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .context("skin texture dimensions overflow address space")?;
        if skin.width == 0 || skin.height == 0 || skin.rgba.len() != expected_texture_bytes {
            bail!("skin atlas dimensions do not match its RGBA pixel buffer");
        }
        let resolved = resolve_skin_draws(self, skin, bindings)?;
        let mut diagnostics = Vec::with_capacity(resolved.len());
        for resolved in resolved {
            let display_list_index = resolved.display_list_index;
            let render_order = resolved.render_order;
            let draw = resolved.draw;
            let sprite_name = resolved.sprite_name;
            let sprite = resolved.sprite;
            let right = sprite.x + sprite.width;
            let bottom = sprite.y + sprite.height;
            let runtime_transformed_corners =
                transform_runtime_skin_corners(draw, runtime_transform);
            let transformed_corners = transform_skin_corners(runtime_transformed_corners, sprite);
            let screen_pixel_corners = transformed_corners.map(|[x, y]| {
                [
                    ((x / aspect_ratio + 1.0) * 0.5) * f64::from(width),
                    ((1.0 - y) * 0.5) * f64::from(height),
                ]
            });
            let min_x = screen_pixel_corners
                .iter()
                .map(|p| p[0])
                .fold(f64::INFINITY, f64::min);
            let max_x = screen_pixel_corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let min_y = screen_pixel_corners
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            let max_y = screen_pixel_corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let unclipped_pixel_bounds = [
                min_x.floor() as i64,
                min_y.floor() as i64,
                max_x.ceil() as i64,
                max_y.ceil() as i64,
            ];
            let clipped_pixel_bounds = [
                unclipped_pixel_bounds[0].clamp(0, i64::from(width)),
                unclipped_pixel_bounds[1].clamp(0, i64::from(height)),
                unclipped_pixel_bounds[2].clamp(0, i64::from(width)),
                unclipped_pixel_bounds[3].clamp(0, i64::from(height)),
            ];
            let mut atlas_nontransparent_pixels = 0u32;
            let mut min_alpha = u8::MAX;
            let mut max_alpha = u8::MIN;
            for y in sprite.y..bottom {
                for x in sprite.x..right {
                    let offset = (y as usize * skin.width as usize + x as usize) * 4;
                    let alpha = skin.rgba.get(offset + 3).copied().unwrap_or(0);
                    min_alpha = min_alpha.min(alpha);
                    max_alpha = max_alpha.max(alpha);
                    atlas_nontransparent_pixels += u32::from(alpha > 0);
                }
            }
            let mut nontransparent_quad_pixels = 0u64;
            let mut sampled_alpha_min = u8::MAX;
            let mut sampled_alpha_max = u8::MIN;
            let mut sampled_rgb_min = [u8::MAX; 3];
            let mut sampled_rgb_max = [u8::MIN; 3];
            let mut covered_quad_pixels = 0u64;
            let quad_inv = QuadInverse::new(&transformed_corners);
            let inv_w = 1.0 / f64::from(width);
            let inv_h = 1.0 / f64::from(height);
            for py in clipped_pixel_bounds[1]..clipped_pixel_bounds[3] {
                let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                    continue;
                };
                for px in clipped_pixel_bounds[0]..clipped_pixel_bounds[2] {
                    let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                    let Some((u, v)) = row.eval(target_x) else {
                        continue;
                    };
                    if !(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v) {
                        continue;
                    }
                    let (u, v) = map_source_uv(draw, u, v);
                    let tex_x = f64::from(sprite.x) + u * f64::from(sprite.width) - 0.5;
                    let tex_y = f64::from(sprite.y) + (1.0 - v) * f64::from(sprite.height) - 0.5;
                    let sample = sample_skin(skin, sprite, tex_x, tex_y);
                    let sample_alpha = sample[3];
                    sampled_alpha_min = sampled_alpha_min.min(sample_alpha);
                    sampled_alpha_max = sampled_alpha_max.max(sample_alpha);
                    for channel in 0..3 {
                        sampled_rgb_min[channel] = sampled_rgb_min[channel].min(sample[channel]);
                        sampled_rgb_max[channel] = sampled_rgb_max[channel].max(sample[channel]);
                    }
                    covered_quad_pixels += 1;
                    nontransparent_quad_pixels += u64::from(sample_alpha > 0);
                }
            }
            diagnostics.push(SkinDrawDiagnostic {
                display_list_index,
                render_order,
                provenance: draw.provenance.clone(),
                sprite_id: draw.sprite_id,
                sprite_name: sprite_name.to_owned(),
                atlas_size: [skin.width, skin.height],
                atlas_interpolation: skin.interpolation,
                sprite_transform: sprite.transform,
                atlas_nontransparent_pixels,
                atlas_alpha_range: [min_alpha, max_alpha],
                input_corners: draw.corners,
                runtime_transformed_corners,
                transformed_corners,
                screen_pixel_corners,
                atlas_rect: [sprite.x, sprite.y, sprite.width, sprite.height],
                atlas_corner_samples: [
                    [f64::from(sprite.x) - 0.5, f64::from(bottom) - 0.5],
                    [f64::from(sprite.x) - 0.5, f64::from(sprite.y) - 0.5],
                    [f64::from(right) - 0.5, f64::from(sprite.y) - 0.5],
                    [f64::from(right) - 0.5, f64::from(bottom) - 0.5],
                ],
                z: draw.z,
                z_order_key: draw.z,
                alpha: draw.alpha,
                unclipped_pixel_bounds,
                clipped_pixel_bounds,
                nontransparent_quad_pixels,
                sampled_alpha_range: (covered_quad_pixels > 0)
                    .then_some([sampled_alpha_min, sampled_alpha_max]),
                sampled_rgb_range: (covered_quad_pixels > 0).then(|| {
                    std::array::from_fn(|channel| {
                        [sampled_rgb_min[channel], sampled_rgb_max[channel]]
                    })
                }),
            });
        }
        Ok(diagnostics)
    }

    /// Rasterize the current abstract sprites to a portable RGB PPM frame.
    /// This simple color-ID rasterizer is a diagnostic boundary; it is not yet
    /// a Sonolus skin atlas renderer.
    pub fn render_ppm(&self, width: u32, height: u32) -> Result<Vec<u8>> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        let pixels = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(3))
            .context("frame dimensions overflow address space")?;
        let mut rgb = vec![0u8; pixels];
        let mut order: Vec<_> = self.sprites.iter().collect();
        order.sort_by(|a, b| compare_z_tuples(&a.z, &b.z));
        for sprite in order {
            let left = sprite
                .corners
                .iter()
                .map(|p| p[0])
                .fold(f64::INFINITY, f64::min);
            let right = sprite
                .corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = sprite
                .corners
                .iter()
                .map(|p| p[1])
                .fold(f64::INFINITY, f64::min);
            let top = sprite
                .corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            if ![left, right, bottom, top, sprite.alpha]
                .iter()
                .all(|x| x.is_finite())
            {
                continue;
            }
            let x0 = (((left + 1.0) * 0.5 * width as f64).floor() as i64).clamp(0, width as i64);
            let x1 = (((right + 1.0) * 0.5 * width as f64).ceil() as i64).clamp(0, width as i64);
            let y0 = (((1.0 - top) * 0.5 * height as f64).floor() as i64).clamp(0, height as i64);
            let y1 = (((1.0 - bottom) * 0.5 * height as f64).ceil() as i64).clamp(0, height as i64);
            let alpha = sprite.alpha.clamp(0.0, 1.0);
            let color = sprite_color(sprite.sprite_id);
            for y in y0..y1 {
                for x in x0..x1 {
                    let offset = (y as usize * width as usize + x as usize) * 3;
                    for channel in 0..3 {
                        rgb[offset + channel] = (rgb[offset + channel] as f64 * (1.0 - alpha)
                            + color[channel] as f64 * alpha)
                            .round() as u8;
                    }
                }
            }
        }
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        ppm.extend_from_slice(&rgb);
        Ok(ppm)
    }

    /// Rasterize sprites by sampling their actual skin atlas rectangles.
    /// Geometry follows Sonolus' BL, TL, TR, BR quad corner order.
    pub fn render_skin_ppm(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_background(width, height, aspect_ratio, skin, bindings, None)
    }

    /// Render the Sonolus background first, then the unchanged skin display
    /// list using the existing geometry, sampling, alpha, and painter rules.
    pub fn render_skin_ppm_with_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_runtime_transform_and_background(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            &identity_skin_transform(),
            background,
        )
    }

    pub fn render_skin_ppm_with_runtime_transform_and_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_ppm_with_runtime_transform_background_and_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            crate::skin_render_mode::SkinRenderMode::Standard,
        )
    }

    pub fn render_skin_ppm_with_runtime_transform_background_and_mode(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
        mode: crate::skin_render_mode::SkinRenderMode,
    ) -> Result<Vec<u8>> {
        let rgb = self.render_skin_rgb_with_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            mode,
        )?;
        Ok(rgb_to_ppm(&rgb, width, height))
    }

    /// Rasterize the skin and background directly to tightly packed RGB24.
    /// Call the PPM API when a serialized P6 image is part of the output contract.
    pub fn render_skin_rgb_with_runtime_transform_and_background(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
    ) -> Result<Vec<u8>> {
        self.render_skin_rgb_with_mode(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            crate::skin_render_mode::SkinRenderMode::Standard,
        )
    }

    pub fn render_skin_rgb_with_mode(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
        mode: crate::skin_render_mode::SkinRenderMode,
    ) -> Result<Vec<u8>> {
        self.render_skin_rgb_with_mode_and_after_background(
            width,
            height,
            aspect_ratio,
            skin,
            bindings,
            runtime_transform,
            background,
            mode,
            None::<fn(&mut [u8]) -> Result<()>>,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn render_skin_rgb_with_mode_and_after_background<F>(
        &self,
        width: u32,
        height: u32,
        aspect_ratio: f64,
        skin: &crate::formats::SkinAssets,
        bindings: &BTreeMap<u32, String>,
        runtime_transform: &[f64; 16],
        background: Option<(&crate::formats::BackgroundAssets, [[f64; 2]; 4])>,
        mode: crate::skin_render_mode::SkinRenderMode,
        after_background: Option<F>,
    ) -> Result<Vec<u8>>
    where
        F: FnOnce(&mut [u8]) -> Result<()>,
    {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("screen aspect ratio must be finite and positive");
        }
        let expected_texture_bytes = (skin.width as usize)
            .checked_mul(skin.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .context("skin texture dimensions overflow address space")?;
        if skin.width == 0 || skin.height == 0 || skin.rgba.len() != expected_texture_bytes {
            bail!("skin atlas dimensions do not match its RGBA pixel buffer");
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .context("frame dimensions overflow address space")?;
        let byte_count = pixel_count
            .checked_mul(3)
            .context("frame dimensions overflow address space")?;
        let mut rgb = vec![0u8; byte_count];
        if let Some((background, quad)) = background {
            render_background(&mut rgb, width, height, aspect_ratio, background, quad)?;
        }
        if let Some(hook) = after_background {
            hook(&mut rgb)?;
        }
        for resolved in resolve_skin_draws(self, skin, bindings)? {
            let draw = resolved.draw;
            let sprite = resolved.sprite;
            if !draw.alpha.is_finite()
                || !draw.corners.iter().flatten().all(|value| value.is_finite())
                || !draw.z.iter().all(|value| value.is_finite())
                || !valid_source_uv(draw.source_uv)
            {
                continue;
            }
            let runtime_corners = transform_runtime_skin_corners(draw, runtime_transform);
            let corners = transform_skin_corners(runtime_corners, sprite);
            let projective_weights = if mode == crate::skin_render_mode::SkinRenderMode::Lightweight
            {
                crate::skin_render_mode::projective_weights(&corners)
            } else {
                [0.0; 4]
            };
            if !corners.iter().flatten().all(|value| value.is_finite()) {
                continue;
            }
            let left = corners.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
            let right = corners
                .iter()
                .map(|p| p[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = corners.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let top = corners
                .iter()
                .map(|p| p[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let x0 = (((left / aspect_ratio + 1.0) * 0.5 * width as f64).floor() as i64)
                .clamp(0, width as i64);
            let x1 = (((right / aspect_ratio + 1.0) * 0.5 * width as f64).ceil() as i64)
                .clamp(0, width as i64);
            let y0 = (((1.0 - top) * 0.5 * height as f64).floor() as i64).clamp(0, height as i64);
            let y1 = (((1.0 - bottom) * 0.5 * height as f64).ceil() as i64).clamp(0, height as i64);
            let alpha = draw.alpha.clamp(0.0, 1.0);
            if alpha == 0.0 || x0 >= x1 || y0 >= y1 {
                continue;
            }
            let width_usize = width as usize;
            let inv_w = 1.0 / width as f64;
            let inv_h = 1.0 / height as f64;
            let x_step = 2.0 * aspect_ratio * inv_w;
            let sprite_x = sprite.x as f64;
            let sprite_y = sprite.y as f64;
            let sprite_w = sprite.width as f64;
            let sprite_h = sprite.height as f64;
            let alpha_over_255 = alpha / 255.0;
            let [src_u0, src_v0, src_u1, src_v1] = draw.source_uv;
            let src_du = src_u1 - src_u0;
            let src_dv = src_v1 - src_v0;
            let full_uv = source_uv_is_full(&draw.source_uv);
            match mode {
                crate::skin_render_mode::SkinRenderMode::Standard => {
                    let quad_inv = QuadInverse::new(&corners);
                    for py in y0..y1 {
                        let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                        let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                            continue;
                        };
                        let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
                        let (px_start, px_end) =
                            row.clip_px_range(x0, x1, x_origin, x_step, -1e-7, 1.0000001);
                        if px_start >= px_end {
                            continue;
                        }
                        let row_offset = py as usize * width_usize;
                        for px in px_start..px_end {
                            let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                            let Some((u, v)) = row.eval(target_x) else {
                                continue;
                            };
                            if !(-1e-7..=1.0000001).contains(&u)
                                || !(-1e-7..=1.0000001).contains(&v)
                            {
                                continue;
                            }
                            let cu = u.clamp(0.0, 1.0);
                            let cv = v.clamp(0.0, 1.0);
                            let (mu, mv) = if full_uv {
                                (cu, cv)
                            } else {
                                (src_u0 + cu * src_du, src_v0 + cv * src_dv)
                            };
                            let tex_x = sprite_x + mu * sprite_w - 0.5;
                            let tex_y = sprite_y + (1.0 - mv) * sprite_h - 0.5;
                            let sample = sample_skin(skin, sprite, tex_x, tex_y);
                            if sample[3] == 0 {
                                continue;
                            }
                            let offset = (row_offset + px as usize) * 3;
                            if alpha == 1.0 && sample[3] == 255 {
                                rgb[offset] = sample[0];
                                rgb[offset + 1] = sample[1];
                                rgb[offset + 2] = sample[2];
                            } else {
                                let source_alpha = f64::from(sample[3]) * alpha_over_255;
                                let inv_alpha = 1.0 - source_alpha;
                                rgb[offset] = round_u8_nonneg(
                                    f64::from(rgb[offset]) * inv_alpha
                                        + f64::from(sample[0]) * source_alpha,
                                );
                                rgb[offset + 1] = round_u8_nonneg(
                                    f64::from(rgb[offset + 1]) * inv_alpha
                                        + f64::from(sample[1]) * source_alpha,
                                );
                                rgb[offset + 2] = round_u8_nonneg(
                                    f64::from(rgb[offset + 2]) * inv_alpha
                                        + f64::from(sample[2]) * source_alpha,
                                );
                            }
                        }
                    }
                }
                crate::skin_render_mode::SkinRenderMode::Lightweight => {
                    for py in y0..y1 {
                        let ty = f64::from(1.0 - ((py as f32 + 0.5) / height as f32) * 2.0);
                        let row_offset = py as usize * width_usize;
                        for px in x0..x1 {
                            let tx = f64::from(
                                (((px as f32 + 0.5) / width as f32) * 2.0 - 1.0)
                                    * aspect_ratio as f32,
                            );
                            // Lightweight coverage was already decided in triangle space.
                            // Re-testing projective UV amplifies tiny edge errors by q.
                            let Some((u, v)) = crate::skin_render_mode::projective_uv(
                                &corners,
                                &projective_weights,
                                [tx, ty],
                            ) else {
                                continue;
                            };
                            let (u, v) = map_source_uv(draw, u, v);
                            let tex_x = sprite_x + u * sprite_w - 0.5;
                            let tex_y = sprite_y + (1.0 - v) * sprite_h - 0.5;
                            let sample = sample_skin(skin, sprite, tex_x, tex_y);
                            if sample[3] == 0 {
                                continue;
                            }
                            let offset = (row_offset + px as usize) * 3;
                            if alpha == 1.0 && sample[3] == 255 {
                                rgb[offset] = sample[0];
                                rgb[offset + 1] = sample[1];
                                rgb[offset + 2] = sample[2];
                            } else {
                                let source_alpha = f64::from(sample[3]) * alpha_over_255;
                                let inv_alpha = 1.0 - source_alpha;
                                rgb[offset] = round_u8_nonneg(
                                    f64::from(rgb[offset]) * inv_alpha
                                        + f64::from(sample[0]) * source_alpha,
                                );
                                rgb[offset + 1] = round_u8_nonneg(
                                    f64::from(rgb[offset + 1]) * inv_alpha
                                        + f64::from(sample[1]) * source_alpha,
                                );
                                rgb[offset + 2] = round_u8_nonneg(
                                    f64::from(rgb[offset + 2]) * inv_alpha
                                        + f64::from(sample[2]) * source_alpha,
                                );
                            }
                        }
                    }
                }
            }
        }
        Ok(rgb)
    }

    /// Composite particle atlas sprites above an already rendered RGB frame.
    pub fn composite_particle_sprites(
        rgb: &mut [u8],
        width: u32,
        height: u32,
        aspect_ratio: f64,
        assets: &crate::formats::ParticleAssets,
        draws: &[crate::particles::ParticleSpriteDraw],
        runtime_transform: &[f64; 16],
    ) -> Result<()> {
        if width == 0 || height == 0 || !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
            bail!("particle render dimensions and aspect ratio must be positive");
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|pixels| pixels.checked_mul(3))
            .context("particle target frame size overflows")?;
        if rgb.len() != expected {
            bail!("particle target frame has an invalid RGB buffer length");
        }
        if assets.width == 0
            || assets.height == 0
            || assets.rgba.len()
                != (assets.width as usize)
                    .checked_mul(assets.height as usize)
                    .and_then(|pixels| pixels.checked_mul(4))
                    .context("particle atlas size overflows")?
        {
            bail!("particle atlas dimensions do not match its pixel buffer");
        }
        for draw in draws {
            let sprite = assets.sprites.get(draw.sprite_id).with_context(|| {
                format!("particle references missing sprite {}", draw.sprite_id)
            })?;
            if draw.alpha <= 0.0
                || !draw.alpha.is_finite()
                || !draw.corners.iter().flatten().all(|value| value.is_finite())
            {
                continue;
            }
            let corners = transform_runtime_skin_corners(
                &SpriteDraw {
                    sprite_id: 0,
                    corners: draw.corners,
                    z: [0.0; 4],
                    alpha: draw.alpha,
                    source_uv: full_source_uv(),
                    provenance: None,
                    trace: None,
                },
                runtime_transform,
            );
            let left = corners
                .iter()
                .map(|point| point[0])
                .fold(f64::INFINITY, f64::min);
            let right = corners
                .iter()
                .map(|point| point[0])
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = corners
                .iter()
                .map(|point| point[1])
                .fold(f64::INFINITY, f64::min);
            let top = corners
                .iter()
                .map(|point| point[1])
                .fold(f64::NEG_INFINITY, f64::max);
            let x0 = (((left / aspect_ratio + 1.0) * 0.5 * f64::from(width)).floor() as i64)
                .clamp(0, i64::from(width));
            let x1 = (((right / aspect_ratio + 1.0) * 0.5 * f64::from(width)).ceil() as i64)
                .clamp(0, i64::from(width));
            let y0 = (((1.0 - top) * 0.5 * f64::from(height)).floor() as i64)
                .clamp(0, i64::from(height));
            let y1 = (((1.0 - bottom) * 0.5 * f64::from(height)).ceil() as i64)
                .clamp(0, i64::from(height));
            if x0 >= x1 || y0 >= y1 {
                continue;
            }
            let quad_inv = QuadInverse::new(&corners);
            let inv_w = 1.0 / f64::from(width);
            let inv_h = 1.0 / f64::from(height);
            let x_step = 2.0 * aspect_ratio * inv_w;
            let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
            let alpha_over_255 = draw.alpha.clamp(0.0, 1.0) / 255.0;
            let tint = [
                f64::from(draw.color[0]) / 255.0,
                f64::from(draw.color[1]) / 255.0,
                f64::from(draw.color[2]) / 255.0,
            ];
            let sprite_x = f64::from(sprite.x);
            let sprite_y = f64::from(sprite.y);
            let sprite_w = f64::from(sprite.width);
            let sprite_h = f64::from(sprite.height);
            let width_usize = width as usize;
            for py in y0..y1 {
                let target_y = 1.0 - ((py as f64 + 0.5) * inv_h) * 2.0;
                let Some(row) = quad_inv.row(target_y, -1e-7, 1.0000001) else {
                    continue;
                };
                let (px_start, px_end) =
                    row.clip_px_range(x0, x1, x_origin, x_step, -1e-7, 1.0000001);
                if px_start >= px_end {
                    continue;
                }
                let row_offset = py as usize * width_usize;
                for px in px_start..px_end {
                    let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
                    let Some((u, v)) = row.eval(target_x) else {
                        continue;
                    };
                    if !(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v) {
                        continue;
                    }
                    let tex_x = sprite_x + u.clamp(0.0, 1.0) * sprite_w - 0.5;
                    let tex_y = sprite_y + (1.0 - v.clamp(0.0, 1.0)) * sprite_h - 0.5;
                    let sample = sample_particle_sprite(assets, sprite, tex_x, tex_y);
                    if sample[3] == 0 {
                        continue;
                    }
                    let source_alpha = f64::from(sample[3]) * alpha_over_255;
                    let inv_alpha = 1.0 - source_alpha;
                    let offset = (row_offset + px as usize) * 3;
                    for channel in 0..3 {
                        let tinted = f64::from(sample[channel]) * tint[channel];
                        let blended = match draw.blend_mode {
                            crate::particles::ParticleBlendMode::Normal => {
                                f64::from(rgb[offset + channel]) * inv_alpha + tinted * source_alpha
                            }
                            crate::particles::ParticleBlendMode::Additive => {
                                (f64::from(rgb[offset + channel]) + tinted * source_alpha)
                                    .clamp(0.0, 255.0)
                            }
                        };
                        rgb[offset + channel] = round_u8_nonneg(blended);
                    }
                }
            }
        }
        Ok(())
    }
}

/// Resolve the EngineWatchData sprite identifier against the selected skin.
/// Sonolus 1.1.4's Draw interpreter uses `TryGetValue` and jumps past the draw
/// when no Sprite is available; absent identifiers and absent SkinData names
/// therefore contribute no draw, while malformed present atlas entries fail.
pub(crate) fn resolve_skin_draws<'draw, 'skin>(
    display_list: &'draw DisplayList,
    skin: &'skin crate::formats::SkinAssets,
    bindings: &'skin BTreeMap<u32, String>,
) -> Result<Vec<ResolvedSkinDraw<'draw, 'skin>>> {
    let mut order: Vec<_> = display_list.sprites.iter().enumerate().collect();
    order.sort_by(|(_, left), (_, right)| compare_z_tuples(&left.z, &right.z));
    let mut resolved = Vec::with_capacity(order.len());
    for (render_order, (display_list_index, draw)) in order.into_iter().enumerate() {
        let Some(sprite_name) = bindings.get(&draw.sprite_id) else {
            continue;
        };
        let Some(sprite) = skin.sprites.get(sprite_name) else {
            continue;
        };
        let right = sprite
            .x
            .checked_add(sprite.width)
            .context("sprite x range overflow")?;
        let bottom = sprite
            .y
            .checked_add(sprite.height)
            .context("sprite y range overflow")?;
        if sprite.width == 0 || sprite.height == 0 || right > skin.width || bottom > skin.height {
            bail!("skin sprite {sprite_name:?} has an invalid atlas rectangle");
        }
        resolved.push(ResolvedSkinDraw {
            display_list_index,
            render_order,
            draw,
            sprite_name,
            sprite,
        });
    }
    Ok(resolved)
}

#[cfg(test)]
mod skin_sprite_availability_tests {
    use super::{resolve_skin_draws, DisplayList, SpriteDraw};
    use crate::formats::{SkinAssets, SkinSpriteAsset};
    use std::collections::BTreeMap;

    fn skin() -> SkinAssets {
        SkinAssets {
            width: 1,
            height: 1,
            interpolation: false,
            rgba: vec![220, 30, 10, 255],
            sprites: BTreeMap::from([(
                "Present".to_owned(),
                SkinSpriteAsset {
                    x: 0,
                    y: 0,
                    width: 1,
                    height: 1,
                    transform: std::array::from_fn(|row| {
                        std::array::from_fn(|column| if row == column { 1.0 } else { 0.0 })
                    }),
                },
            )]),
        }
    }

    fn draw(sprite_id: u32, z: f64) -> SpriteDraw {
        SpriteDraw {
            sprite_id,
            corners: [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]],
            z: [z; 4],
            alpha: 1.0,
            source_uv: [0.0, 0.0, 1.0, 1.0],
            provenance: None,
            trace: None,
        }
    }

    #[test]
    fn unavailable_draw_sprites_are_skipped_and_later_draws_remain_renderable() {
        let skin = skin();
        let bindings = BTreeMap::from([
            (0, "Present".to_owned()),
            (1, "Absent From SkinData".to_owned()),
        ]);
        let display_list = DisplayList {
            sprites: vec![draw(1, 0.0), draw(99, 1.0), draw(0, 2.0)],
        };
        let resolved = resolve_skin_draws(&display_list, &skin, &bindings).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(resolved[0].display_list_index, 2);
        assert_eq!(resolved[0].render_order, 2);
        assert_eq!(resolved[0].sprite_name, "Present");

        let actual = display_list
            .render_skin_rgb_with_runtime_transform_and_background(
                2,
                2,
                1.0,
                &skin,
                &bindings,
                &super::identity_skin_transform(),
                None,
            )
            .unwrap();
        assert_eq!(actual, [220, 30, 10].repeat(4));

        let diagnostics = display_list
            .skin_render_diagnostics(2, 2, 1.0, &skin, &bindings)
            .unwrap();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].display_list_index, 2);
        assert_eq!(diagnostics[0].sprite_name, "Present");
    }

    #[test]
    fn malformed_present_skin_sprites_remain_errors() {
        let mut skin = skin();
        skin.sprites.get_mut("Present").unwrap().width = 0;
        let bindings = BTreeMap::from([(0, "Present".to_owned())]);
        let display_list = DisplayList {
            sprites: vec![draw(0, 0.0)],
        };

        let error = resolve_skin_draws(&display_list, &skin, &bindings)
            .err()
            .expect("malformed present sprite should be rejected");
        assert!(error.to_string().contains("invalid atlas rectangle"));
    }
}

#[inline(always)]
fn round_u8_nonneg(v: f64) -> u8 {
    // Exact IEEE-754 round-half-away-from-zero for finite v in [0.0, 255.0],
    // avoiding libm `round()` calls on baseline x86-64 (SSE2 without SSE4.1).
    let i = v as u32;
    (i + u32::from(v - f64::from(i) >= 0.5)) as u8
}

#[inline(always)]
fn floor_to_i64(v: f64) -> i64 {
    if v >= 0.0 {
        v as i64
    } else {
        v.floor() as i64
    }
}

#[inline(always)]
fn sample_particle_sprite(
    assets: &crate::formats::ParticleAssets,
    sprite: &crate::formats::ParticleSpriteAsset,
    x: f64,
    y: f64,
) -> [u8; 4] {
    let min_x = sprite.x as i64;
    let max_x = (sprite.x + sprite.width - 1) as i64;
    let min_y = sprite.y as i64;
    let max_y = (sprite.y + sprite.height - 1) as i64;
    let w = assets.width as usize;
    if !assets.interpolation {
        let px = floor_to_i64(x + 0.5).clamp(min_x, max_x) as usize;
        let py = floor_to_i64(y + 0.5).clamp(min_y, max_y) as usize;
        let offset = (py * w + px) * 4;
        return assets.rgba[offset..offset + 4].try_into().unwrap_or([0; 4]);
    }
    let x0_i = floor_to_i64(x);
    let y0_i = floor_to_i64(y);
    let fx = x - x0_i as f64;
    let fy = y - y0_i as f64;
    let (x0, x1, y0, y1) = if x0_i >= min_x && x0_i < max_x && y0_i >= min_y && y0_i < max_y {
        (
            x0_i as usize,
            (x0_i + 1) as usize,
            y0_i as usize,
            (y0_i + 1) as usize,
        )
    } else {
        (
            x0_i.clamp(min_x, max_x) as usize,
            (x0_i + 1).clamp(min_x, max_x) as usize,
            y0_i.clamp(min_y, max_y) as usize,
            (y0_i + 1).clamp(min_y, max_y) as usize,
        )
    };
    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;
    let rgba = &assets.rgba;
    if (rgba[i00 + 3] | rgba[i10 + 3] | rgba[i01 + 3] | rgba[i11 + 3]) == 0 {
        return [0, 0, 0, 0];
    }
    let one_minus_fx = 1.0 - fx;
    let one_minus_fy = 1.0 - fy;
    let w00 = one_minus_fx * one_minus_fy;
    let w10 = fx * one_minus_fy;
    let w01 = one_minus_fx * fy;
    let w11 = fx * fy;
    [
        round_u8_nonneg(
            f64::from(rgba[i00]) * w00
                + f64::from(rgba[i10]) * w10
                + f64::from(rgba[i01]) * w01
                + f64::from(rgba[i11]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 1]) * w00
                + f64::from(rgba[i10 + 1]) * w10
                + f64::from(rgba[i01 + 1]) * w01
                + f64::from(rgba[i11 + 1]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 2]) * w00
                + f64::from(rgba[i10 + 2]) * w10
                + f64::from(rgba[i01 + 2]) * w01
                + f64::from(rgba[i11 + 2]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 3]) * w00
                + f64::from(rgba[i10 + 3]) * w10
                + f64::from(rgba[i01 + 3]) * w01
                + f64::from(rgba[i11 + 3]) * w11,
        ),
    ]
}

fn render_background(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    aspect_ratio: f64,
    background: &crate::formats::BackgroundAssets,
    quad: [[f64; 2]; 4],
) -> Result<()> {
    if background.width == 0 || background.height == 0 {
        bail!("background image dimensions must be positive");
    }
    let expected = (background.width as usize)
        .checked_mul(background.height as usize)
        .and_then(|count| count.checked_mul(4))
        .context("background image dimensions overflow address space")?;
    if background.rgba.len() != expected {
        bail!("background image dimensions do not match its RGBA pixel buffer");
    }
    if background.configuration.blur != 0.0 {
        bail!("nonzero Sonolus background blur is not yet supported");
    }
    if !quad
        .iter()
        .flatten()
        .all(|coordinate| coordinate.is_finite())
    {
        bail!("Runtime Background quad contains a non-finite coordinate");
    }
    let base = crate::formats::parse_background_color(&background.data.color, false)?;
    let mask = crate::formats::parse_background_color(&background.configuration.mask, true)?;
    let mask_alpha = f64::from(mask[3]) / 255.0;
    let apply_mask = mask[3] != 0;
    let mut outside_rgb = [base[0], base[1], base[2]];
    if apply_mask {
        blend_rgb(&mut outside_rgb, mask, mask_alpha);
    }
    let left = quad.iter().map(|p| p[0]).fold(f64::INFINITY, f64::min);
    let right = quad.iter().map(|p| p[0]).fold(f64::NEG_INFINITY, f64::max);
    let bottom = quad.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    let top = quad.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
    let x0 = (((left / aspect_ratio + 1.0) * 0.5 * f64::from(width)).floor() as i64)
        .clamp(0, i64::from(width)) as u32;
    let x1 = (((right / aspect_ratio + 1.0) * 0.5 * f64::from(width)).ceil() as i64)
        .clamp(0, i64::from(width)) as u32;
    let y0 =
        (((1.0 - top) * 0.5 * f64::from(height)).floor() as i64).clamp(0, i64::from(height)) as u32;
    let y1 = (((1.0 - bottom) * 0.5 * f64::from(height)).ceil() as i64).clamp(0, i64::from(height))
        as u32;

    // Fast single-pass fill for pixels outside the background quad bounds.
    let width_usize = width as usize;
    let bg_max_x = f64::from(background.width - 1);
    let bg_max_y = f64::from(background.height - 1);
    let inv_w = 1.0 / f64::from(width);
    let inv_h = 1.0 / f64::from(height);
    let x_step = 2.0 * aspect_ratio * inv_w;
    let x_origin = (0.5 * inv_w * 2.0 - 1.0) * aspect_ratio;
    let quad_inv = QuadInverse::new(&quad);

    for py in 0..height {
        let row_slice = &mut rgb[py as usize * width_usize * 3..][..width_usize * 3];
        if py < y0 || py >= y1 || x0 >= x1 {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        }
        let target_y = 1.0 - ((f64::from(py) + 0.5) * inv_h) * 2.0;
        let Some(row) = quad_inv.row(target_y, 0.0, 1.0) else {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        };
        let (px_start_i, px_end_i) =
            row.clip_px_range(i64::from(x0), i64::from(x1), x_origin, x_step, 0.0, 1.0);
        let px_start = px_start_i as usize;
        let px_end = px_end_i as usize;
        if px_start >= px_end {
            for pixel in row_slice.chunks_exact_mut(3) {
                pixel.copy_from_slice(&outside_rgb);
            }
            continue;
        }
        for pixel in row_slice[..px_start * 3].chunks_exact_mut(3) {
            pixel.copy_from_slice(&outside_rgb);
        }
        for px in px_start..px_end {
            let target_x = (((px as f64 + 0.5) * inv_w) * 2.0 - 1.0) * aspect_ratio;
            let pixel = &mut row_slice[px * 3..px * 3 + 3];
            let Some((u, v)) = row.eval(target_x) else {
                pixel.copy_from_slice(&outside_rgb);
                continue;
            };
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                pixel.copy_from_slice(&outside_rgb);
                continue;
            }
            let sample = sample_rgba_bilinear(
                &background.rgba,
                background.width,
                background.height,
                u * bg_max_x,
                (1.0 - v) * bg_max_y,
            );
            if sample[3] == 255 {
                pixel[0] = sample[0];
                pixel[1] = sample[1];
                pixel[2] = sample[2];
                if apply_mask {
                    blend_rgb(pixel, mask, mask_alpha);
                }
            } else if sample[3] == 0 {
                pixel.copy_from_slice(&outside_rgb);
            } else {
                pixel[0] = base[0];
                pixel[1] = base[1];
                pixel[2] = base[2];
                blend_rgb(pixel, sample, f64::from(sample[3]) / 255.0);
                if apply_mask {
                    blend_rgb(pixel, mask, mask_alpha);
                }
            }
        }
        for pixel in row_slice[px_end * 3..].chunks_exact_mut(3) {
            pixel.copy_from_slice(&outside_rgb);
        }
    }
    Ok(())
}

/// Rasterize only the Sonolus background layer, using the same quad sampling
/// path as gameplay frame composition. Useful for deterministic diagnostics.
pub fn render_background_ppm(
    width: u32,
    height: u32,
    aspect_ratio: f64,
    background: &crate::formats::BackgroundAssets,
    quad: [[f64; 2]; 4],
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        bail!("frame dimensions must be in 1..=8192");
    }
    if !aspect_ratio.is_finite() || aspect_ratio <= 0.0 {
        bail!("screen aspect ratio must be finite and positive");
    }
    let byte_count = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .context("frame dimensions overflow address space")?;
    let mut rgb = vec![0u8; byte_count];
    render_background(&mut rgb, width, height, aspect_ratio, background, quad)?;
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend_from_slice(&rgb);
    Ok(ppm)
}

fn rgb_to_ppm(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
    ppm.extend_from_slice(rgb);
    ppm
}

#[inline(always)]
fn sample_rgba_bilinear(rgba: &[u8], width: u32, height: u32, x: f64, y: f64) -> [u8; 4] {
    let max_x = width - 1;
    let max_y = height - 1;
    let x0_i = floor_to_i64(x).clamp(0, i64::from(max_x));
    let y0_i = floor_to_i64(y).clamp(0, i64::from(max_y));
    let x0 = x0_i as u32;
    let y0 = y0_i as u32;
    let x1 = (x0 + 1).min(max_x);
    let y1 = (y0 + 1).min(max_y);
    let tx = x - x0_i as f64;
    let ty = y - y0_i as f64;
    let one_minus_tx = 1.0 - tx;
    let one_minus_ty = 1.0 - ty;
    let w = width as usize;
    let row0 = y0 as usize * w;
    let row1 = y1 as usize * w;
    let i00 = (row0 + x0 as usize) * 4;
    let i10 = (row0 + x1 as usize) * 4;
    let i01 = (row1 + x0 as usize) * 4;
    let i11 = (row1 + x1 as usize) * 4;
    let top0 = f64::from(rgba[i00]) * one_minus_tx + f64::from(rgba[i10]) * tx;
    let bot0 = f64::from(rgba[i01]) * one_minus_tx + f64::from(rgba[i11]) * tx;
    let top1 = f64::from(rgba[i00 + 1]) * one_minus_tx + f64::from(rgba[i10 + 1]) * tx;
    let bot1 = f64::from(rgba[i01 + 1]) * one_minus_tx + f64::from(rgba[i11 + 1]) * tx;
    let top2 = f64::from(rgba[i00 + 2]) * one_minus_tx + f64::from(rgba[i10 + 2]) * tx;
    let bot2 = f64::from(rgba[i01 + 2]) * one_minus_tx + f64::from(rgba[i11 + 2]) * tx;
    let top3 = f64::from(rgba[i00 + 3]) * one_minus_tx + f64::from(rgba[i10 + 3]) * tx;
    let bot3 = f64::from(rgba[i01 + 3]) * one_minus_tx + f64::from(rgba[i11 + 3]) * tx;
    [
        round_u8_nonneg(top0 * one_minus_ty + bot0 * ty),
        round_u8_nonneg(top1 * one_minus_ty + bot1 * ty),
        round_u8_nonneg(top2 * one_minus_ty + bot2 * ty),
        round_u8_nonneg(top3 * one_minus_ty + bot3 * ty),
    ]
}

// Reuse the actual CPU sampler for focused compositing diagnostics.
#[cfg(test)]
pub(crate) fn skin_sample_at_pixel(
    draw: &SpriteDraw,
    skin: &crate::formats::SkinAssets,
    name: &str,
    matrix: &[f64; 16],
    width: u32,
    height: u32,
    px: u32,
    py: u32,
) -> Option<[u8; 4]> {
    skin_sample_at_pixel_in_mode(
        draw,
        skin,
        name,
        matrix,
        width,
        height,
        px,
        py,
        crate::skin_render_mode::SkinRenderMode::Standard,
    )
}

#[cfg(test)]
pub(crate) fn skin_sample_at_pixel_in_mode(
    draw: &SpriteDraw,
    skin: &crate::formats::SkinAssets,
    name: &str,
    matrix: &[f64; 16],
    width: u32,
    height: u32,
    px: u32,
    py: u32,
    mode: crate::skin_render_mode::SkinRenderMode,
) -> Option<[u8; 4]> {
    let sprite = &skin.sprites[name];
    let corners = transform_skin_corners(transform_runtime_skin_corners(draw, matrix), sprite);
    let coord = [
        ((f64::from(px) + 0.5) / f64::from(width) * 2.0 - 1.0) * f64::from(width)
            / f64::from(height),
        1.0 - (f64::from(py) + 0.5) / f64::from(height) * 2.0,
    ];
    let coord = if mode == crate::skin_render_mode::SkinRenderMode::Lightweight {
        [
            f64::from(
                (((px as f32 + 0.5) / width as f32) * 2.0 - 1.0)
                    * (width as f64 / height as f64) as f32,
            ),
            f64::from(1.0 - ((py as f32 + 0.5) / height as f32) * 2.0),
        ]
    } else {
        coord
    };
    let (u, v) = match mode {
        crate::skin_render_mode::SkinRenderMode::Standard => inverse_bilinear(&corners, coord),
        crate::skin_render_mode::SkinRenderMode::Lightweight => {
            crate::skin_render_mode::projective_uv(
                &corners,
                &crate::skin_render_mode::projective_weights(&corners),
                coord,
            )
        }
    }?;
    if mode == crate::skin_render_mode::SkinRenderMode::Standard
        && (!(-1e-7..=1.0000001).contains(&u) || !(-1e-7..=1.0000001).contains(&v))
    {
        return None;
    }
    let (u, v) = map_source_uv(draw, u, v);
    Some(sample_skin(
        skin,
        sprite,
        f64::from(sprite.x) + u * f64::from(sprite.width) - 0.5,
        f64::from(sprite.y) + (1.0 - v) * f64::from(sprite.height) - 0.5,
    ))
}

#[inline(always)]
fn blend_rgb(target: &mut [u8], source: [u8; 4], alpha: f64) {
    let inv_alpha = 1.0 - alpha;
    target[0] = round_u8_nonneg(f64::from(target[0]) * inv_alpha + f64::from(source[0]) * alpha);
    target[1] = round_u8_nonneg(f64::from(target[1]) * inv_alpha + f64::from(source[1]) * alpha);
    target[2] = round_u8_nonneg(f64::from(target[2]) * inv_alpha + f64::from(source[2]) * alpha);
}

/// Compare Draw z tuples in component order. `total_cmp` gives the Rust
/// renderer a deterministic ordering for all f64 bit patterns; the real-client
/// conformance observations establish the larger-first-difference behavior
/// only for ordinary finite, unequal tuples. Exact ties remain equal so the
/// stable `sort_by` calls preserve Draw submission order.
pub fn compare_z_tuples(left: &[f64; 4], right: &[f64; 4]) -> std::cmp::Ordering {
    for (left, right) in left.iter().zip(right.iter()) {
        let ordering = left.total_cmp(right);
        if ordering != std::cmp::Ordering::Equal {
            return ordering;
        }
    }
    std::cmp::Ordering::Equal
}

fn identity_skin_transform() -> [f64; 16] {
    std::array::from_fn(|index| if index % 5 == 0 { 1.0 } else { 0.0 })
}

/// Transfer the affine transform emitted for Sonolus' Runtime Background
/// quad to another background quad, such as selected MV footage. Corners use
/// Sonolus BL, TL, TR, BR order. This reads the transform from Watch output;
/// it does not infer camera behavior from chart data.
pub fn transfer_runtime_background_transform(
    reference: [[f64; 2]; 4],
    transformed: [[f64; 2]; 4],
    target: [[f64; 2]; 4],
) -> Result<[[f64; 2]; 4]> {
    if !reference
        .iter()
        .chain(transformed.iter())
        .chain(target.iter())
        .flatten()
        .all(|value| value.is_finite())
    {
        bail!("background transform contains a non-finite coordinate");
    }

    fn is_affine_quad(quad: [[f64; 2]; 4]) -> bool {
        let expected = [
            quad[1][0] + quad[3][0] - quad[0][0],
            quad[1][1] + quad[3][1] - quad[0][1],
        ];
        let scale = quad
            .iter()
            .flatten()
            .map(|value| value.abs())
            .fold(1.0_f64, f64::max);
        (expected[0] - quad[2][0]).abs() <= scale * 1e-8
            && (expected[1] - quad[2][1]).abs() <= scale * 1e-8
    }

    if !is_affine_quad(reference) || !is_affine_quad(transformed) {
        bail!("Runtime Background transform is not an affine quad");
    }

    let reference_x = [
        reference[3][0] - reference[0][0],
        reference[3][1] - reference[0][1],
    ];
    let reference_y = [
        reference[1][0] - reference[0][0],
        reference[1][1] - reference[0][1],
    ];
    let determinant = reference_x[0] * reference_y[1] - reference_x[1] * reference_y[0];
    if !determinant.is_finite() || determinant.abs() <= 1e-12 {
        bail!("initial Runtime Background quad is degenerate");
    }

    let transformed_x = [
        transformed[3][0] - transformed[0][0],
        transformed[3][1] - transformed[0][1],
    ];
    let transformed_y = [
        transformed[1][0] - transformed[0][0],
        transformed[1][1] - transformed[0][1],
    ];

    // The option transfers engine-driven background rotation. Some engines
    // update the Runtime Background quad for non-rotational layout purposes
    // (for example, a uniform cover-scale adjustment). Those updates must not
    // change a custom MV merely because rotation-following is enabled. Extract
    // the 2D affine transform's rotational component relative to the original
    // quad and leave the target untouched when that component is identity.
    let a00 = (transformed_x[0] * reference_y[1] - transformed_y[0] * reference_x[1]) / determinant;
    let a01 =
        (-transformed_x[0] * reference_y[0] + transformed_y[0] * reference_x[0]) / determinant;
    let a10 = (transformed_x[1] * reference_y[1] - transformed_y[1] * reference_x[1]) / determinant;
    let a11 =
        (-transformed_x[1] * reference_y[0] + transformed_y[1] * reference_x[0]) / determinant;
    let rotation_sine = a10 - a01;
    let rotation_cosine = a00 + a11;
    if rotation_sine.hypot(rotation_cosine) > 1e-12
        && rotation_sine.atan2(rotation_cosine).abs() <= 1e-8
    {
        return Ok(target);
    }

    Ok(std::array::from_fn(|index| {
        let offset = [
            target[index][0] - reference[0][0],
            target[index][1] - reference[0][1],
        ];
        let u = (offset[0] * reference_y[1] - offset[1] * reference_y[0]) / determinant;
        let v = (reference_x[0] * offset[1] - reference_x[1] * offset[0]) / determinant;
        [
            transformed[0][0] + u * transformed_x[0] + v * transformed_y[0],
            transformed[0][1] + u * transformed_x[1] + v * transformed_y[1],
        ]
    }))
}

fn transform_runtime_skin_corners(draw: &SpriteDraw, matrix: &[f64; 16]) -> [[f64; 2]; 4] {
    // Watch Draw corners are 2D screen positions; the Z tuple remains the
    // painter-order input. Apply the first two rows of Runtime Skin Transform
    // to each XY corner before the per-sprite Skin Data transform.
    std::array::from_fn(|corner| {
        let [x, y] = draw.corners[corner];
        [
            x * matrix[0] + y * matrix[1] + matrix[2] + matrix[3],
            x * matrix[4] + y * matrix[5] + matrix[6] + matrix[7],
        ]
    })
}

pub(crate) fn gpu_transform_skin_corners(
    draw: &SpriteDraw,
    matrix: &[f64; 16],
    sprite: &crate::formats::SkinSpriteAsset,
) -> [[f64; 2]; 4] {
    transform_skin_corners(transform_runtime_skin_corners(draw, matrix), sprite)
}

pub(crate) fn gpu_transform_particle_corners(
    draw: &crate::particles::ParticleSpriteDraw,
    matrix: &[f64; 16],
) -> [[f64; 2]; 4] {
    transform_runtime_skin_corners(
        &SpriteDraw {
            sprite_id: 0,
            corners: draw.corners,
            z: [0.0; 4],
            alpha: draw.alpha,
            source_uv: full_source_uv(),
            provenance: None,
            trace: None,
        },
        matrix,
    )
}

fn transform_skin_corners(
    input_corners: [[f64; 2]; 4],
    sprite: &crate::formats::SkinSpriteAsset,
) -> [[f64; 2]; 4] {
    let input = [
        input_corners[0][0],
        input_corners[0][1],
        input_corners[1][0],
        input_corners[1][1],
        input_corners[2][0],
        input_corners[2][1],
        input_corners[3][0],
        input_corners[3][1],
    ];
    std::array::from_fn(|vertex| {
        [
            dot8(&sprite.transform[vertex * 2], &input),
            dot8(&sprite.transform[vertex * 2 + 1], &input),
        ]
    })
}

fn dot8(coefficients: &[f64; 8], values: &[f64; 8]) -> f64 {
    coefficients.iter().zip(values).map(|(a, b)| a * b).sum()
}

/// Precomputed closed-form inverse mapping for common quad shapes, falling
/// back to Newton `inverse_bilinear` for general perspective quads.
#[derive(Clone, Copy)]
enum QuadInverse {
    /// Exact axis-aligned rectangle: `p10.y == p00.y && p01.x == p00.x && cross == [0, 0]`.
    AxisAligned {
        x0: f64,
        y0: f64,
        w: f64,
        h: f64,
        inv_w: f64,
        inv_h: f64,
    },
    /// Exact parallelogram: `cross == [0, 0]`.
    Parallelogram {
        p00: [f64; 2],
        e1: [f64; 2],
        e2: [f64; 2],
        inv_det: f64,
    },
    /// Exact horizontal trapezoid: `p10.y == p00.y && p11.y == p01.y` (`cross.y == 0`).
    HorizontalTrapezoid {
        p00: [f64; 2],
        e1x: f64,
        e2x: f64,
        e2y: f64,
        inv_e2y: f64,
        cross_x: f64,
    },
    /// Degenerate exact-affine or exact-trapezoid quad (determinant < 1e-12).
    Degenerate,
    /// General bilinear quad requiring Newton iteration.
    General { corners: [[f64; 2]; 4] },
}

#[derive(Clone, Copy)]
enum QuadInverseRow {
    AxisAligned {
        x0: f64,
        inv_w: f64,
        v: f64,
    },
    Parallelogram {
        p00x: f64,
        u_base: f64,
        du_dx: f64,
        v_base: f64,
        dv_dx: f64,
    },
    General {
        corners: [[f64; 2]; 4],
        target_y: f64,
    },
}

impl QuadInverse {
    fn new(corners: &[[f64; 2]; 4]) -> Self {
        let p00 = corners[0];
        let p01 = corners[1];
        let p11 = corners[2];
        let p10 = corners[3];
        let cross = [
            p11[0] - p10[0] - p01[0] + p00[0],
            p11[1] - p10[1] - p01[1] + p00[1],
        ];
        if cross[0] == 0.0 && cross[1] == 0.0 {
            let e1 = [p10[0] - p00[0], p10[1] - p00[1]];
            let e2 = [p01[0] - p00[0], p01[1] - p00[1]];
            let det = e1[0] * e2[1] - e2[0] * e1[1];
            if !det.is_finite() || det.abs() < 1e-12 {
                return Self::Degenerate;
            }
            if e1[1] == 0.0 && e2[0] == 0.0 {
                return Self::AxisAligned {
                    x0: p00[0],
                    y0: p00[1],
                    w: e1[0],
                    h: e2[1],
                    inv_w: 1.0 / e1[0],
                    inv_h: 1.0 / e2[1],
                };
            }
            return Self::Parallelogram {
                p00,
                e1,
                e2,
                inv_det: 1.0 / det,
            };
        }
        if p10[1] == p00[1] && p11[1] == p01[1] {
            let e2y = p01[1] - p00[1];
            if !e2y.is_finite() || e2y == 0.0 {
                return Self::Degenerate;
            }
            return Self::HorizontalTrapezoid {
                p00,
                e1x: p10[0] - p00[0],
                e2x: p01[0] - p00[0],
                e2y,
                inv_e2y: 1.0 / e2y,
                cross_x: cross[0],
            };
        }
        Self::General { corners: *corners }
    }

    #[inline(always)]
    fn row(&self, target_y: f64, v_min: f64, v_max: f64) -> Option<QuadInverseRow> {
        match *self {
            Self::Degenerate => None,
            Self::AxisAligned {
                x0,
                y0,
                w,
                h,
                inv_w,
                inv_h,
            } => {
                let v = (target_y - y0) * inv_h;
                if !(v_min..=v_max).contains(&v) || !(w * h).is_finite() {
                    return None;
                }
                Some(QuadInverseRow::AxisAligned { x0, inv_w, v })
            }
            Self::Parallelogram {
                p00,
                e1,
                e2,
                inv_det,
            } => {
                let dpy = target_y - p00[1];
                Some(QuadInverseRow::Parallelogram {
                    p00x: p00[0],
                    u_base: -e2[0] * dpy * inv_det,
                    du_dx: e2[1] * inv_det,
                    v_base: e1[0] * dpy * inv_det,
                    dv_dx: -e1[1] * inv_det,
                })
            }
            Self::HorizontalTrapezoid {
                p00,
                e1x,
                e2x,
                e2y,
                inv_e2y,
                cross_x,
            } => {
                let v = (target_y - p00[1]) * inv_e2y;
                if !(v_min..=v_max).contains(&v) {
                    return None;
                }
                let row_w = e1x + v * cross_x;
                if !row_w.is_finite() || (row_w * e2y).abs() < 1e-12 {
                    return None;
                }
                Some(QuadInverseRow::AxisAligned {
                    x0: p00[0] + v * e2x,
                    inv_w: 1.0 / row_w,
                    v,
                })
            }
            Self::General { corners } => Some(QuadInverseRow::General { corners, target_y }),
        }
    }
}

impl QuadInverseRow {
    #[inline(always)]
    fn eval(&self, target_x: f64) -> Option<(f64, f64)> {
        match *self {
            Self::AxisAligned { x0, inv_w, v } => Some(((target_x - x0) * inv_w, v)),
            Self::Parallelogram {
                p00x,
                u_base,
                du_dx,
                v_base,
                dv_dx,
            } => {
                let dpx = target_x - p00x;
                Some((u_base + dpx * du_dx, v_base + dpx * dv_dx))
            }
            Self::General { corners, target_y } => inverse_bilinear(&corners, [target_x, target_y]),
        }
    }

    #[inline(always)]
    fn clip_px_range(
        &self,
        x0: i64,
        x1: i64,
        x_origin: f64,
        x_step: f64,
        u_min: f64,
        u_max: f64,
    ) -> (i64, i64) {
        match *self {
            Self::AxisAligned {
                x0: quad_x0, inv_w, ..
            } => {
                // Convert u in [u_min, u_max] to x span with a small 1-pixel guard so
                // endpoint rounding matches per-pixel evaluation exactly.
                let w = 1.0 / inv_w;
                let xa = quad_x0 + u_min * w;
                let xb = quad_x0 + u_max * w;
                let (x_lo, x_hi) = if xa <= xb { (xa, xb) } else { (xb, xa) };
                let lo = ((x_lo - x_origin) / x_step).floor() as i64 - 1;
                let hi = ((x_hi - x_origin) / x_step).ceil() as i64 + 1;
                (lo.max(x0), hi.min(x1))
            }
            Self::Parallelogram { .. } | Self::General { .. } => (x0, x1),
        }
    }
}

fn inverse_bilinear(corners: &[[f64; 2]; 4], target: [f64; 2]) -> Option<(f64, f64)> {
    // Sonolus corner order is bottom-left, top-left, top-right, bottom-right.
    let p00 = corners[0];
    let p10 = corners[3];
    let p01 = corners[1];
    let p11 = corners[2];
    let cross = [
        p11[0] - p10[0] - p01[0] + p00[0],
        p11[1] - p10[1] - p01[1] + p00[1],
    ];
    let mut u = 0.5;
    let mut v = 0.5;
    for _ in 0..12 {
        let point = [
            p00[0] + u * (p10[0] - p00[0]) + v * (p01[0] - p00[0]) + u * v * cross[0],
            p00[1] + u * (p10[1] - p00[1]) + v * (p01[1] - p00[1]) + u * v * cross[1],
        ];
        let error = [point[0] - target[0], point[1] - target[1]];
        if error[0].abs().max(error[1].abs()) < 1e-7 {
            return Some((u, v));
        }
        let du = [
            p10[0] - p00[0] + v * cross[0],
            p10[1] - p00[1] + v * cross[1],
        ];
        let dv = [
            p01[0] - p00[0] + u * cross[0],
            p01[1] - p00[1] + u * cross[1],
        ];
        let determinant = du[0] * dv[1] - dv[0] * du[1];
        if determinant.abs() < 1e-12 {
            return None;
        }
        u -= (error[0] * dv[1] - dv[0] * error[1]) / determinant;
        v -= (du[0] * error[1] - error[0] * du[1]) / determinant;
    }
    let point = [
        p00[0] + u * (p10[0] - p00[0]) + v * (p01[0] - p00[0]) + u * v * cross[0],
        p00[1] + u * (p10[1] - p00[1]) + v * (p01[1] - p00[1]) + u * v * cross[1],
    ];
    ((point[0] - target[0])
        .abs()
        .max((point[1] - target[1]).abs())
        < 1e-5)
        .then_some((u, v))
}

#[inline(always)]
fn sample_skin(
    skin: &crate::formats::SkinAssets,
    sprite: &crate::formats::SkinSpriteAsset,
    x: f64,
    y: f64,
) -> [u8; 4] {
    let min_x = sprite.x as i64;
    let max_x = (sprite.x + sprite.width - 1) as i64;
    let min_y = sprite.y as i64;
    let max_y = (sprite.y + sprite.height - 1) as i64;
    let w = skin.width as usize;
    if !skin.interpolation {
        let px = floor_to_i64(x + 0.5).clamp(min_x, max_x) as usize;
        let py = floor_to_i64(y + 0.5).clamp(min_y, max_y) as usize;
        let offset = (py * w + px) * 4;
        return skin.rgba[offset..offset + 4]
            .try_into()
            .unwrap_or([0, 0, 0, 0]);
    }
    let x0_i = floor_to_i64(x);
    let y0_i = floor_to_i64(y);
    let fx = x - x0_i as f64;
    let fy = y - y0_i as f64;
    let (x0, x1, y0, y1) = if x0_i >= min_x && x0_i < max_x && y0_i >= min_y && y0_i < max_y {
        (
            x0_i as usize,
            (x0_i + 1) as usize,
            y0_i as usize,
            (y0_i + 1) as usize,
        )
    } else {
        (
            x0_i.clamp(min_x, max_x) as usize,
            (x0_i + 1).clamp(min_x, max_x) as usize,
            y0_i.clamp(min_y, max_y) as usize,
            (y0_i + 1).clamp(min_y, max_y) as usize,
        )
    };
    let row0 = y0 * w;
    let row1 = y1 * w;
    let i00 = (row0 + x0) * 4;
    let i10 = (row0 + x1) * 4;
    let i01 = (row1 + x0) * 4;
    let i11 = (row1 + x1) * 4;
    let rgba = &skin.rgba;
    // Fast skip for fully transparent 2x2 neighborhoods (common in sprite borders).
    if (rgba[i00 + 3] | rgba[i10 + 3] | rgba[i01 + 3] | rgba[i11 + 3]) == 0 {
        return [0, 0, 0, 0];
    }
    let one_minus_fx = 1.0 - fx;
    let one_minus_fy = 1.0 - fy;
    let w00 = one_minus_fx * one_minus_fy;
    let w10 = fx * one_minus_fy;
    let w01 = one_minus_fx * fy;
    let w11 = fx * fy;
    [
        round_u8_nonneg(
            f64::from(rgba[i00]) * w00
                + f64::from(rgba[i10]) * w10
                + f64::from(rgba[i01]) * w01
                + f64::from(rgba[i11]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 1]) * w00
                + f64::from(rgba[i10 + 1]) * w10
                + f64::from(rgba[i01 + 1]) * w01
                + f64::from(rgba[i11 + 1]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 2]) * w00
                + f64::from(rgba[i10 + 2]) * w10
                + f64::from(rgba[i01 + 2]) * w01
                + f64::from(rgba[i11 + 2]) * w11,
        ),
        round_u8_nonneg(
            f64::from(rgba[i00 + 3]) * w00
                + f64::from(rgba[i10 + 3]) * w10
                + f64::from(rgba[i01 + 3]) * w01
                + f64::from(rgba[i11 + 3]) * w11,
        ),
    ]
}

fn sprite_color(id: u32) -> [u8; 3] {
    let value = id.wrapping_mul(0x9e3779b9);
    [
        64 + ((value >> 16) as u8 & 0xbf),
        64 + ((value >> 8) as u8 & 0xbf),
        64 + (value as u8 & 0xbf),
    ]
}
