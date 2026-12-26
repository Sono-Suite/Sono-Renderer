//! Draw preparation adapted from Sono-Renderer src/gpu_render.rs (AGPL-3.0-or-later; see LICENSE and LICENSE-EXCEPTIONS.md).
//! Uses the same evaluated FramePacket as CPU; performs no Watch execution.
use crate::{
    browser_formats::BrowserAssets,
    formats, runtime,
    skin_render_mode::{self, SkinRenderMode},
    FramePacket,
};
use anyhow::{ensure, Context, Result};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct PreparedGpuFrame {
    pub width: u32,
    pub height: u32,
    pub base: [u8; 3],
    pub draws: Vec<PreparedGpuDraw>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_background_ui: Option<PreparedGpuUi>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_background_end_draw: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ui: Option<PreparedGpuUi>,
}
#[derive(Serialize)]
pub struct PreparedGpuUi {
    /// Maps each `plan.textures[i]` index to its stable global texture ID in `BrowserRenderer::texture_info()`.
    pub texture_ids: Vec<u32>,
    pub plan: crate::render_ui::UiGpuPlan,
}
#[derive(Default, Serialize)]
pub struct PreparedGpuDraw {
    pub texture: u32,
    pub params: Vec<f32>,
    #[serde(default)]
    pub blend_mode: u32,
}
#[derive(Serialize)]
pub struct TextureInfo {
    pub id: u32,
    pub width: u32,
    pub height: u32,
    /// Changes whenever the browser-supplied MV background frame changes.
    pub revision: u64,
}

fn draw(
    texture: u32,
    corners: [[f64; 2]; 4],
    rect: [u32; 4],
    uv: [f64; 4],
    alpha: f64,
    tint: [f64; 4],
    interpolation: bool,
    background: bool,
    mask: bool,
    mode: SkinRenderMode,
    width: u32,
    height: u32,
    blend_mode: u32,
) -> PreparedGpuDraw {
    let weights = if mode == SkinRenderMode::Lightweight {
        skin_render_mode::projective_weights(&corners)
    } else {
        [0.0; 4]
    };
    let mut params = Vec::with_capacity(36);
    for i in 0..4 {
        params.extend([
            corners[i][0] as f32,
            corners[i][1] as f32,
            weights[i] as f32,
            0.0,
        ]);
    }
    params.extend(rect.map(|n| n as f32));
    params.extend(uv.map(|n| n as f32));
    params.extend([
        width as f32,
        height as f32,
        width as f32 / height as f32,
        alpha as f32,
    ]);
    params.extend(tint.map(|n| n as f32));
    params.extend([
        if interpolation || background {
            1.0
        } else {
            0.0
        },
        if background { 1.0 } else { 0.0 },
        if mask { 1.0 } else { 0.0 },
        if mode == SkinRenderMode::Lightweight {
            1.0
        } else {
            0.0
        },
    ]);
    PreparedGpuDraw {
        texture,
        params,
        blend_mode,
    }
}

pub(crate) fn prepare(
    packet: &FramePacket,
    assets: &BrowserAssets,
    bindings: &BTreeMap<u32, String>,
    mode: SkinRenderMode,
    width: u32,
    height: u32,
    background: Option<(&formats::BackgroundAssets, [[f64; 2]; 4])>,
) -> Result<PreparedGpuFrame> {
    let aspect = f64::from(width) / f64::from(height);
    let mut result = PreparedGpuFrame {
        width,
        height,
        base: [0; 3],
        draws: Vec::new(),
        after_background_ui: None,
        after_background_end_draw: None,
        ui: None,
    };
    if let Some((bg, quad)) = background {
        ensure!(
            bg.configuration.blur == 0.0,
            "nonzero background blur is unsupported by both current pixel backends"
        );
        let color = formats::parse_background_color(&bg.data.color, false)?;
        let mask = formats::parse_background_color(&bg.configuration.mask, true)?;
        result.base.copy_from_slice(&color[..3]);
        result.draws.push(draw(
            1,
            quad,
            [0, 0, bg.width, bg.height],
            [0.0, 0.0, 1.0, 1.0],
            1.0,
            [1.0; 4],
            true,
            true,
            false,
            SkinRenderMode::Standard,
            width,
            height,
            0,
        ));
        result.draws.push(draw(
            0,
            [
                [-aspect, -1.0],
                [-aspect, 1.0],
                [aspect, 1.0],
                [aspect, -1.0],
            ],
            [0, 0, 1, 1],
            [0.0, 0.0, 1.0, 1.0],
            f64::from(mask[3]) / 255.0,
            [
                f64::from(mask[0]) / 255.0,
                f64::from(mask[1]) / 255.0,
                f64::from(mask[2]) / 255.0,
                1.0,
            ],
            false,
            false,
            true,
            SkinRenderMode::Standard,
            width,
            height,
            0,
        ));
    }
    let after_background_end_draw = result.draws.len() as u32;
    if after_background_end_draw > 0 {
        result.after_background_end_draw = Some(after_background_end_draw);
    }
    for resolved in runtime::resolve_skin_draws(&packet.display_list, &assets.skin, bindings)? {
        let d = resolved.draw;
        let s = resolved.sprite;
        let corners = runtime::gpu_transform_skin_corners(d, &packet.runtime_skin_transform, s);
        if !corners.iter().flatten().all(|n| n.is_finite())
            || !d.alpha.is_finite()
            || !d.z.iter().all(|n| n.is_finite())
            || !runtime::valid_source_uv(d.source_uv)
            || d.alpha <= 0.0
        {
            continue;
        }
        result.draws.push(draw(
            0,
            corners,
            [s.x, s.y, s.width, s.height],
            d.source_uv,
            d.alpha.clamp(0.0, 1.0),
            [1.0; 4],
            assets.skin.interpolation,
            false,
            false,
            mode,
            width,
            height,
            0,
        ));
    }
    if let Some(assets) = &assets.particles {
        for d in &packet.particle_draws {
            if d.alpha <= 0.0
                || !d.alpha.is_finite()
                || !d.corners.iter().flatten().all(|n| n.is_finite())
            {
                continue;
            }
            let s = assets
                .sprites
                .get(d.sprite_id)
                .context("missing GPU particle sprite")?;
            ensure!(
                s.width > 0
                    && s.height > 0
                    && s.x.checked_add(s.width).is_some_and(|n| n <= assets.width)
                    && s.y
                        .checked_add(s.height)
                        .is_some_and(|n| n <= assets.height),
                "invalid particle atlas rectangle"
            );
            let blend_mode = particle_blend_mode_code(d.blend_mode);
            result.draws.push(draw(
                2,
                runtime::gpu_transform_particle_corners(d, &packet.runtime_particle_transform),
                [s.x, s.y, s.width, s.height],
                [0.0, 0.0, 1.0, 1.0],
                d.alpha.clamp(0.0, 1.0),
                [
                    f64::from(d.color[0]) / 255.0,
                    f64::from(d.color[1]) / 255.0,
                    f64::from(d.color[2]) / 255.0,
                    1.0,
                ],
                assets.interpolation,
                false,
                false,
                SkinRenderMode::Standard,
                width,
                height,
                blend_mode,
            ));
        }
    }
    ensure!(
        result.draws.len() <= 100_000,
        "GPU draw count exceeds memory limit"
    );
    Ok(result)
}

fn particle_blend_mode_code(mode: crate::particles::ParticleBlendMode) -> u32 {
    match mode {
        crate::particles::ParticleBlendMode::Additive => 1,
        crate::particles::ParticleBlendMode::Normal => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::particles::ParticleBlendMode;

    #[test]
    fn prepared_gpu_draw_forwards_blend_mode_and_defaults_to_normal() {
        assert_eq!(PreparedGpuDraw::default().blend_mode, 0);
        assert_eq!(particle_blend_mode_code(ParticleBlendMode::Normal), 0);
        assert_eq!(particle_blend_mode_code(ParticleBlendMode::Additive), 1);

        let quad = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let skin = draw(
            0,
            quad,
            [0, 0, 1, 1],
            [0.0, 0.0, 1.0, 1.0],
            1.0,
            [1.0; 4],
            false,
            false,
            false,
            SkinRenderMode::Standard,
            1280,
            720,
            0,
        );
        let additive_particle = draw(
            2,
            quad,
            [0, 0, 1, 1],
            [0.0, 0.0, 1.0, 1.0],
            1.0,
            [1.0; 4],
            false,
            false,
            false,
            SkinRenderMode::Standard,
            1280,
            720,
            particle_blend_mode_code(ParticleBlendMode::Additive),
        );
        assert_eq!(skin.blend_mode, 0);
        assert_eq!(additive_particle.blend_mode, 1);
    }
}
