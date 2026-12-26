//! Deterministic CPU RGB24 visual renderer for unified chart presentation
//! screens, porting the `Sono-Overlay` `main2_16-9_1920x1080.object` layout
//! and embedded UI pack assets (`start_grad.png`, `*_bg.png`).
//!
//! Coordinate convention matches `Sono-Overlay` (1920x1080 centered at `(960, 540)`):
//! `px = (960.0 + ox) * (width / 1920.0)`, `py = (540.0 + oy) * (height / 1080.0)`.
//!
//! Reuses `crate::render_ui::{measure_watermark_text, render_watermark_text,
//! render_watermark_image, UiBitmap}` and caches decoded embedded PNGs with
//! `OnceLock` so zero repeated PNG decoding happens per frame.

use super::{
    ChartPresentationConfig, ChartResultsSummary, PresentationAnimationPreset,
    ResolvedChartMetadata, ResultDataSource,
};
use crate::render_ui::{
    measure_watermark_text, render_watermark_image, render_watermark_text, UiBitmap, UiBitmapFont,
};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

fn smoothstep(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Quadratic deceleration easing: `1 - (1 - t)^2` (matches `Sono-Overlay`).
fn decel(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    let inv = 1.0 - x;
    1.0 - inv * inv
}

/// Convert `Sono-Overlay` center-origin 1920x1080 coordinates to buffer pixels.
#[inline]
fn overlay_to_px(ox: f64, oy: f64, width: u32, height: u32) -> [f64; 2] {
    [
        (960.0 + ox) * (f64::from(width) / 1920.0),
        (540.0 + oy) * (f64::from(height) / 1080.0),
    ]
}

/// Smooth-step eased transition alpha in `0.0..=1.0`.
///
/// - For Intro (`fade_in == false`): holds `1.0`, then eases `1.0 -> 0.0` over
///   the final `transition_seconds` (for blending over chart frame 0).
/// - For Results (`fade_in == true`): eases `0.0 -> 1.0` over the first
///   `transition_seconds` (for blending from the last chart frame), then holds `1.0`.
pub fn transition_alpha(
    local_seconds: f64,
    total_seconds: f64,
    transition_seconds: f64,
    fade_in: bool,
) -> f64 {
    if !total_seconds.is_finite() || total_seconds <= 0.0 {
        return 0.0;
    }
    if !transition_seconds.is_finite() || transition_seconds <= 0.0 {
        return 1.0;
    }
    let t = local_seconds.clamp(0.0, total_seconds);
    let tr = transition_seconds.min(total_seconds);
    if fade_in {
        if t >= tr {
            1.0
        } else {
            smoothstep(t / tr)
        }
    } else {
        let fade_start = total_seconds - tr;
        if t <= fade_start {
            1.0
        } else {
            smoothstep((total_seconds - t) / tr)
        }
    }
}

/// Deterministic per-channel RGB24 alpha blend: `dst = dst * (1 - a) + src * a`.
pub fn blend_rgb24(dst: &mut [u8], src: &[u8], alpha: f64) {
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    if a <= 0.0 {
        return;
    }
    if a >= 1.0 {
        let len = dst.len().min(src.len());
        dst[..len].copy_from_slice(&src[..len]);
        return;
    }
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        let blended = f64::from(*d) * inv + f64::from(*s) * a;
        *d = blended.round().clamp(0.0, 255.0) as u8;
    }
}

/// Deterministic per-channel RGB24 screen blend for compositing `assets/ap.mp4`
/// over the dimmed results frame (`screen(d, s) = 1 - (1 - d) * (1 - s)`).
pub fn screen_blend_rgb24(dst: &mut [u8], src: &[u8], opacity: f64) {
    let op = opacity.clamp(0.0, 1.0);
    if op <= 0.0 {
        return;
    }
    for (d, s) in dst.iter_mut().zip(src.iter()) {
        let dn = f64::from(*d) / 255.0;
        let sn = f64::from(*s) / 255.0;
        let screened = 1.0 - (1.0 - dn) * (1.0 - sn);
        let out = dn + (screened - dn) * op;
        *d = (out * 255.0).round().clamp(0.0, 255.0) as u8;
    }
}

/// Dim an RGB24 buffer in-place by blending toward `tint` at `opacity`.
fn dim_rgb24(rgb: &mut [u8], tint: [u8; 3], opacity: f64) {
    let a = opacity.clamp(0.0, 1.0);
    if a <= 0.0 {
        return;
    }
    let inv = 1.0 - a;
    let tr = f64::from(tint[0]) * a;
    let tg = f64::from(tint[1]) * a;
    let tb = f64::from(tint[2]) * a;
    for px in rgb.chunks_exact_mut(3) {
        px[0] = (f64::from(px[0]) * inv + tr).round().clamp(0.0, 255.0) as u8;
        px[1] = (f64::from(px[1]) * inv + tg).round().clamp(0.0, 255.0) as u8;
        px[2] = (f64::from(px[2]) * inv + tb).round().clamp(0.0, 255.0) as u8;
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn decode_embedded_png(member: &str) -> Option<UiBitmap> {
    let bytes = crate::presentation_assets::read_embedded_pack_member(member)?;
    let img = image::load_from_memory(&bytes).ok()?;
    let rgba = img.to_rgba8();
    Some(UiBitmap {
        width: rgba.width(),
        height: rgba.height(),
        rgba: Arc::new(rgba.into_raw()),
    })
}

#[cfg(target_arch = "wasm32")]
fn decode_embedded_png(_member: &str) -> Option<UiBitmap> {
    None
}

fn cached_start_grad() -> Option<&'static UiBitmap> {
    static CACHE: OnceLock<Option<UiBitmap>> = OnceLock::new();
    CACHE
        .get_or_init(|| decode_embedded_png("assets/start_grad.png"))
        .as_ref()
}

fn cached_difficulty_bg(difficulty: Option<&str>) -> Option<&'static UiBitmap> {
    static EASY: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static NORMAL: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static HARD: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static EXPERT: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static MASTER: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static APPEND: OnceLock<Option<UiBitmap>> = OnceLock::new();
    static ETERNAL: OnceLock<Option<UiBitmap>> = OnceLock::new();

    match difficulty.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("easy") => EASY
            .get_or_init(|| decode_embedded_png("assets/easy_bg.png"))
            .as_ref(),
        Some("normal") => NORMAL
            .get_or_init(|| decode_embedded_png("assets/normal_bg.png"))
            .as_ref(),
        Some("hard") => HARD
            .get_or_init(|| decode_embedded_png("assets/hard_bg.png"))
            .as_ref(),
        Some("expert") => EXPERT
            .get_or_init(|| decode_embedded_png("assets/expert_bg.png"))
            .as_ref(),
        Some("master") => MASTER
            .get_or_init(|| decode_embedded_png("assets/master_bg.png"))
            .as_ref(),
        Some("append") => APPEND
            .get_or_init(|| decode_embedded_png("assets/append_bg.png"))
            .as_ref(),
        Some("eternal") => ETERNAL
            .get_or_init(|| decode_embedded_png("assets/eternal_bg.png"))
            .as_ref(),
        _ => None,
    }
}

#[inline]
fn blend_pixel(rgb: &mut [u8], idx: usize, color: [u8; 4], alpha: f64) {
    let a = (alpha * f64::from(color[3]) / 255.0).clamp(0.0, 1.0);
    if a <= 0.0 || idx + 2 >= rgb.len() {
        return;
    }
    if a >= 1.0 {
        rgb[idx] = color[0];
        rgb[idx + 1] = color[1];
        rgb[idx + 2] = color[2];
        return;
    }
    let inv = 1.0 - a;
    rgb[idx] = (f64::from(rgb[idx]) * inv + f64::from(color[0]) * a)
        .round()
        .clamp(0.0, 255.0) as u8;
    rgb[idx + 1] = (f64::from(rgb[idx + 1]) * inv + f64::from(color[1]) * a)
        .round()
        .clamp(0.0, 255.0) as u8;
    rgb[idx + 2] = (f64::from(rgb[idx + 2]) * inv + f64::from(color[2]) * a)
        .round()
        .clamp(0.0, 255.0) as u8;
}

fn rounded_rect_sdf(px: f64, py: f64, x: f64, y: f64, w: f64, h: f64, r: f64) -> f64 {
    let hw = w * 0.5;
    let hh = h * 0.5;
    let cx = x + hw;
    let cy = y + hh;
    let radius = r.min(hw).min(hh).max(0.0);
    let qx = (px - cx).abs() - (hw - radius);
    let qy = (py - cy).abs() - (hh - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

#[allow(clippy::too_many_arguments)]
fn fill_rounded_rect_rgba(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    color: [u8; 4],
) {
    if w <= 0.0 || h <= 0.0 || color[3] == 0 {
        return;
    }
    let min_x = (x - 1.0).floor().max(0.0) as u32;
    let min_y = (y - 1.0).floor().max(0.0) as u32;
    let max_x = (x + w + 1.0).ceil().min(f64::from(width)) as u32;
    let max_y = (y + h + 1.0).ceil().min(f64::from(height)) as u32;
    let stride = (width as usize).saturating_mul(3);
    for py in min_y..max_y {
        let row_offset = (py as usize).saturating_mul(stride);
        for px in min_x..max_x {
            let d = rounded_rect_sdf(f64::from(px) + 0.5, f64::from(py) + 0.5, x, y, w, h, radius);
            if d < 1.0 {
                let coverage = (0.5 - d).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    blend_pixel(rgb, row_offset + (px as usize) * 3, color, coverage);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn stroke_rounded_rect_rgba(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    radius: f64,
    thickness: f64,
    color: [u8; 4],
) {
    if w <= 0.0 || h <= 0.0 || thickness <= 0.0 || color[3] == 0 {
        return;
    }
    let min_x = (x - thickness - 1.0).floor().max(0.0) as u32;
    let min_y = (y - thickness - 1.0).floor().max(0.0) as u32;
    let max_x = (x + w + thickness + 1.0).ceil().min(f64::from(width)) as u32;
    let max_y = (y + h + thickness + 1.0).ceil().min(f64::from(height)) as u32;
    let half = thickness * 0.5;
    let stride = (width as usize).saturating_mul(3);
    for py in min_y..max_y {
        let row_offset = (py as usize).saturating_mul(stride);
        for px in min_x..max_x {
            let d = rounded_rect_sdf(f64::from(px) + 0.5, f64::from(py) + 0.5, x, y, w, h, radius);
            let edge = d.abs() - half;
            if edge < 1.0 {
                let coverage = (0.5 - edge).clamp(0.0, 1.0);
                if coverage > 0.0 {
                    blend_pixel(rgb, row_offset + (px as usize) * 3, color, coverage);
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_text_left(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    x: f64,
    y_center: f64,
    max_width: f64,
    opacity: f64,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_width <= 4.0 || opacity <= 0.0 {
        return;
    }
    let fonts: BTreeMap<String, UiBitmapFont> = BTreeMap::new();
    let assets: BTreeMap<String, Arc<UiBitmap>> = BTreeMap::new();
    let size = font_size.max(6.0);
    let measured = measure_watermark_text(trimmed, size, None, &fonts, &assets);
    let scale = if measured[0] > max_width && measured[0] > 0.0 {
        (max_width / measured[0]).clamp(0.35, 1.0)
    } else {
        1.0
    };
    let center = [x + (measured[0] * scale) * 0.5, y_center];
    render_watermark_text(
        rgb, width, height, trimmed, color, size, None, &fonts, &assets, measured, center, scale,
        0.0, opacity,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_text_centered(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    x_center: f64,
    y_center: f64,
    max_width: f64,
    opacity: f64,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_width <= 4.0 || opacity <= 0.0 {
        return;
    }
    let fonts: BTreeMap<String, UiBitmapFont> = BTreeMap::new();
    let assets: BTreeMap<String, Arc<UiBitmap>> = BTreeMap::new();
    let size = font_size.max(6.0);
    let measured = measure_watermark_text(trimmed, size, None, &fonts, &assets);
    let scale = if measured[0] > max_width && measured[0] > 0.0 {
        (max_width / measured[0]).clamp(0.35, 1.0)
    } else {
        1.0
    };
    render_watermark_text(
        rgb,
        width,
        height,
        trimmed,
        color,
        size,
        None,
        &fonts,
        &assets,
        measured,
        [x_center, y_center],
        scale,
        0.0,
        opacity,
    );
}

fn difficulty_pill_color(difficulty: Option<&str>, fallback: [u8; 4]) -> [u8; 4] {
    match difficulty.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("easy") => [96, 214, 132, 255],
        Some("normal") => [86, 176, 255, 255],
        Some("hard") => [255, 196, 68, 255],
        Some("expert") => [242, 92, 126, 255],
        Some("master") => [186, 114, 255, 255],
        Some("append") => [255, 124, 212, 255],
        Some("eternal") => [146, 128, 255, 255],
        _ => fallback,
    }
}

/// Draw the shared `Sono-Overlay` bottom-left song card (difficulty backing,
/// jacket cover, difficulty label, subtitle, title, artists, chart author).
#[allow(clippy::too_many_arguments)]
fn draw_overlay_song_block(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &ChartPresentationConfig,
    metadata: &ResolvedChartMetadata,
    jacket: Option<&UiBitmap>,
    local_seconds: f64,
    total_seconds: f64,
    opacity: f64,
    include_author: bool,
) {
    let sx = f64::from(width) / 1920.0;
    let sy = f64::from(height) / 1080.0;
    let unit = sy.max(0.25);
    let accent = config.style.accent_color;
    let text_color = config.style.text_color;

    // Subtle `Sono-Overlay` cover slide-in: X +43 -> 0, Y -43 -> 0 (decel).
    let slide_dur = (1.85_f64).min(total_seconds.max(0.45) * 0.85).max(0.25);
    let ease = match config.style.animation_preset {
        PresentationAnimationPreset::None => 1.0,
        PresentationAnimationPreset::Fade => decel(local_seconds / 0.45),
        PresentationAnimationPreset::Slide => decel(local_seconds / slide_dur),
    };
    let cover_dx = if config.style.animation_preset == PresentationAnimationPreset::Slide {
        43.0 * (1.0 - ease)
    } else {
        0.0
    };
    let cover_dy = if config.style.animation_preset == PresentationAnimationPreset::Slide {
        -43.0 * (1.0 - ease)
    } else {
        0.0
    };

    let diff_color = difficulty_pill_color(metadata.difficulty.as_deref(), accent);

    // Difficulty backing PNG at Sono-Overlay (-661.5, +288.0).
    let diff_center = overlay_to_px(-661.5, 288.0, width, height);
    let cover_size = (0.26 * f64::from(height)).max(48.0);
    if let Some(bg_bmp) = cached_difficulty_bg(metadata.difficulty.as_deref()) {
        let scale = (cover_size * 1.18) / f64::from(bg_bmp.height.max(1));
        let draw_w = f64::from(bg_bmp.width) * scale;
        let draw_h = f64::from(bg_bmp.height) * scale;
        render_watermark_image(
            rgb,
            width,
            height,
            bg_bmp,
            [0, 0, bg_bmp.width, bg_bmp.height],
            [255, 255, 255, 255],
            diff_center,
            [draw_w, draw_h],
            0.0,
            opacity * 0.96,
        );
    } else {
        let bg_w = cover_size * 1.08;
        let bg_h = cover_size * 1.08;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            diff_center[0] - bg_w * 0.5,
            diff_center[1] - bg_h * 0.5,
            bg_w,
            bg_h,
            10.0 * unit,
            [
                diff_color[0],
                diff_color[1],
                diff_color[2],
                (210.0 * opacity).round() as u8,
            ],
        );
    }

    // Cover artwork at Sono-Overlay (-618.0, +245.0) + slide-in.
    let cover_center = overlay_to_px(-618.0 + cover_dx, 245.0 + cover_dy, width, height);
    let cover_x = cover_center[0] - cover_size * 0.5;
    let cover_y = cover_center[1] - cover_size * 0.5;
    let cover_r = (cover_size * 0.04).max(3.0);

    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        cover_x + 4.0 * unit,
        cover_y + 5.0 * unit,
        cover_size,
        cover_size,
        cover_r,
        [0, 0, 0, (128.0 * opacity).round() as u8],
    );
    if let Some(bitmap) = jacket {
        render_watermark_image(
            rgb,
            width,
            height,
            bitmap,
            [0, 0, bitmap.width, bitmap.height],
            [255, 255, 255, 255],
            cover_center,
            [cover_size, cover_size],
            0.0,
            opacity,
        );
    } else {
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            cover_x,
            cover_y,
            cover_size,
            cover_size,
            cover_r,
            [22, 26, 38, (235.0 * opacity).round() as u8],
        );
        stroke_rounded_rect_rgba(
            rgb,
            width,
            height,
            cover_x,
            cover_y,
            cover_size,
            cover_size,
            cover_r,
            (2.0 * unit).max(1.0),
            [
                diff_color[0],
                diff_color[1],
                diff_color[2],
                (210.0 * opacity).round() as u8,
            ],
        );
        draw_text_centered(
            rgb,
            width,
            height,
            "SONO",
            [diff_color[0], diff_color[1], diff_color[2], 255],
            (cover_size * 0.16).max(10.0),
            cover_center[0],
            cover_center[1],
            cover_size * 0.72,
            opacity,
        );
    }
    stroke_rounded_rect_rgba(
        rgb,
        width,
        height,
        cover_x,
        cover_y,
        cover_size,
        cover_size,
        cover_r,
        (2.0 * unit).max(1.0),
        [255, 255, 255, (185.0 * opacity).round() as u8],
    );

    // Difficulty label centered inside bottom edge of Sono-Overlay difficulty backing.
    let diff_pos = overlay_to_px(-845.0, 422.0, width, height);
    let diff_text = match (metadata.difficulty.as_deref(), metadata.level.as_deref()) {
        (Some(d), Some(l)) => format!("{}  {}", d.to_ascii_uppercase(), l),
        (Some(d), None) => d.to_ascii_uppercase(),
        (None, Some(l)) => format!("LV.{l}"),
        (None, None) => String::new(),
    };
    if !diff_text.is_empty() {
        draw_text_left(
            rgb,
            width,
            height,
            &diff_text,
            [255, 255, 255, 255],
            (34.0 * sy).max(11.0),
            diff_pos[0],
            diff_pos[1],
            520.0 * sx,
            opacity,
        );
    }

    // Text column right of cover matching Sono-Overlay exact coordinates.
    let text_max_w =
        (f64::from(width) - overlay_to_px(-380.0, 0.0, width, height)[0] - 48.0 * sx).max(120.0);

    // Subtitle/extra line at (-380.0, +200.0).
    if let Some(subtitle) = metadata.subtitle.as_deref() {
        let pos = overlay_to_px(-380.0, 200.0, width, height);
        draw_text_left(
            rgb,
            width,
            height,
            subtitle,
            [accent[0], accent[1], accent[2], 235],
            (28.0 * sy).max(10.0),
            pos[0],
            pos[1],
            text_max_w,
            opacity,
        );
    }

    // Song title at (-378.5, +274.0).
    let title_pos = overlay_to_px(-378.5, 274.0, width, height);
    let title = metadata.title.as_deref().unwrap_or("UNTITLED CHART");
    let title_size = (config.style.font_size * sy * 1.18).clamp(14.0, 88.0);
    draw_text_left(
        rgb,
        width,
        height,
        title,
        text_color,
        title_size,
        title_pos[0],
        title_pos[1],
        text_max_w,
        opacity,
    );

    // Artists / composer (`description-1`) at (-380.0, +364.5).
    if let Some(artists) = metadata.artists.as_deref() {
        let pos = overlay_to_px(-380.0, 364.5, width, height);
        draw_text_left(
            rgb,
            width,
            height,
            artists,
            [text_color[0], text_color[1], text_color[2], 220],
            (32.0 * sy).max(10.0),
            pos[0],
            pos[1],
            text_max_w,
            opacity,
        );
    }

    // Chart author (`description-2`) at (-380.0, +413.0).
    if include_author {
        if let Some(author) = metadata.author.as_deref() {
            let pos = overlay_to_px(-380.0, 413.0, width, height);
            let label = format!("CHART: {author}");
            draw_text_left(
                rgb,
                width,
                height,
                &label,
                [text_color[0], text_color[1], text_color[2], 195],
                (26.0 * sy).max(9.0),
                pos[0],
                pos[1],
                text_max_w,
                opacity,
            );
        }
    }
}

/// Render the pre-chart song info / intro frame into an RGB24 buffer using the
/// exact `Sono-Overlay` `main2_16-9_1920x1080.object` layout.
#[allow(clippy::too_many_arguments)]
pub fn render_intro_frame(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &ChartPresentationConfig,
    metadata: &ResolvedChartMetadata,
    jacket: Option<&UiBitmap>,
    local_seconds: f64,
    total_seconds: f64,
) {
    if width == 0 || height == 0 || rgb.len() < (width as usize * height as usize * 3) {
        return;
    }
    let bg = config.style.background_color;
    let accent = config.style.accent_color;
    let progress = if total_seconds.is_finite() && total_seconds > 0.0 {
        (local_seconds / total_seconds).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let entry_alpha = match config.style.animation_preset {
        PresentationAnimationPreset::None => 1.0,
        PresentationAnimationPreset::Fade | PresentationAnimationPreset::Slide => {
            decel(local_seconds / 0.35)
        }
    };

    // 1. Dark dimmed background (~80% opacity over existing chart frame if present).
    dim_rgb24(rgb, [bg[0], bg[1], bg[2]], 0.80);

    // 2. Embedded `assets/start_grad.png` sweep: X=0, Y: 1500 -> 0 (decel), scale 150%, opacity 10%.
    if let Some(grad) = cached_start_grad() {
        let sweep_t = decel((local_seconds / total_seconds.max(0.5).min(2.0)).clamp(0.0, 1.0));
        let oy = 1500.0 * (1.0 - sweep_t);
        let center = overlay_to_px(0.0, oy, width, height);
        let draw_w = f64::from(width) * 1.5;
        let draw_h = f64::from(height) * 1.5;
        render_watermark_image(
            rgb,
            width,
            height,
            grad,
            [0, 0, grad.width, grad.height],
            [255, 255, 255, 255],
            center,
            [draw_w, draw_h],
            0.0,
            0.10 * entry_alpha,
        );
    } else {
        // Soft fallback sweep line.
        let sweep_y = f64::from(height) * (1.0 - decel(progress));
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            0.0,
            sweep_y - f64::from(height) * 0.12,
            f64::from(width),
            f64::from(height) * 0.24,
            0.0,
            [
                accent[0],
                accent[1],
                accent[2],
                (24.0 * entry_alpha).round() as u8,
            ],
        );
    }

    // 3. Exact Sono-Overlay bottom-left cover + difficulty + metadata layout.
    draw_overlay_song_block(
        rgb,
        width,
        height,
        config,
        metadata,
        jacket,
        local_seconds,
        total_seconds,
        entry_alpha,
        true,
    );

    // Subtle bottom accent progress hairline.
    let bar_h = (f64::from(height) / 1080.0 * 4.0).max(2.0);
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        0.0,
        f64::from(height) - bar_h,
        f64::from(width) * progress,
        bar_h,
        0.0,
        [
            accent[0],
            accent[1],
            accent[2],
            (210.0 * entry_alpha).round() as u8,
        ],
    );
}

fn results_status_banner(
    results: &ChartResultsSummary,
    fallback_accent: [u8; 4],
) -> (&'static str, [u8; 4]) {
    if results.is_all_perfect {
        ("ALL PERFECT", [255, 224, 118, 255])
    } else if results.is_full_combo {
        ("FULL COMBO", [255, 118, 206, 255])
    } else {
        ("STAGE CLEAR", fallback_accent)
    }
}

fn provenance_label(source: ResultDataSource) -> &'static str {
    match source {
        ResultDataSource::AutoplayForecast => "AUTOPLAY FORECAST",
        ResultDataSource::ReplayData => "REPLAY",
        ResultDataSource::ManualOverride => "MANUAL",
    }
}

/// Render the post-chart results screen into an RGB24 buffer using the exact
/// `Sono-Overlay` 50% dim + bottom-left song/difficulty/cover geometry +
/// stylized status banner + provenance badge + score/judgment breakdown.
#[allow(clippy::too_many_arguments)]
pub fn render_results_frame(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &ChartPresentationConfig,
    metadata: &ResolvedChartMetadata,
    results: &ChartResultsSummary,
    jacket: Option<&UiBitmap>,
    local_seconds: f64,
    total_seconds: f64,
) {
    render_results_frame_with_video(
        rgb,
        width,
        height,
        config,
        metadata,
        results,
        jacket,
        local_seconds,
        total_seconds,
        false,
    );
}

/// Render the post-chart results screen. Set `ap_video_active` when decoded
/// `assets/ap.mp4` / `assets/ap_43.mp4` frames are being screen-blended on top,
/// so the fallback bitmap AP banner is omitted.
#[allow(clippy::too_many_arguments)]
pub fn render_results_frame_with_video(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &ChartPresentationConfig,
    metadata: &ResolvedChartMetadata,
    results: &ChartResultsSummary,
    jacket: Option<&UiBitmap>,
    local_seconds: f64,
    total_seconds: f64,
    ap_video_active: bool,
) {
    if width == 0 || height == 0 || rgb.len() < (width as usize * height as usize * 3) {
        return;
    }
    let sx = f64::from(width) / 1920.0;
    let sy = f64::from(height) / 1080.0;
    let unit = sy.max(0.25);
    let accent = config.style.accent_color;
    let text_color = config.style.text_color;
    let entry_alpha = match config.style.animation_preset {
        PresentationAnimationPreset::None => 1.0,
        PresentationAnimationPreset::Fade | PresentationAnimationPreset::Slide => {
            decel(local_seconds / 0.35)
        }
    };
    let (status_text, status_color) = results_status_banner(results, accent);

    // 1. Dim base by 50% (exact Sono-Overlay main2 layer 13: black shape 透明度=50.00).
    dim_rgb24(rgb, [0, 0, 0], 0.50);

    // 2. Centered stylized banner with rainbow-tinted glow bar for AP (omitted when real ap.mp4 video is composited).
    if !ap_video_active {
        let banner_center = overlay_to_px(0.0, -145.0, width, height);
        let banner_w = (f64::from(width) * 0.72).max(200.0);
        let banner_h = (150.0 * sy).max(40.0);
        let banner_x = banner_center[0] - banner_w * 0.5;
        let banner_y = banner_center[1] - banner_h * 0.5;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            banner_x,
            banner_y,
            banner_w,
            banner_h,
            16.0 * unit,
            [10, 12, 22, (165.0 * entry_alpha).round() as u8],
        );
        if results.is_all_perfect {
            // Subtle rainbow accent strip along bottom of AP banner.
            let rainbow: [[u8; 4]; 5] = [
                [118, 228, 255, (235.0 * entry_alpha).round() as u8],
                [168, 255, 196, (235.0 * entry_alpha).round() as u8],
                [255, 232, 118, (235.0 * entry_alpha).round() as u8],
                [255, 148, 214, (235.0 * entry_alpha).round() as u8],
                [184, 138, 255, (235.0 * entry_alpha).round() as u8],
            ];
            let seg_w = banner_w / rainbow.len() as f64;
            let strip_h = (6.0 * unit).max(3.0);
            for (i, col) in rainbow.iter().enumerate() {
                fill_rounded_rect_rgba(
                    rgb,
                    width,
                    height,
                    banner_x + seg_w * i as f64,
                    banner_y + banner_h - strip_h,
                    seg_w + 1.0,
                    strip_h,
                    0.0,
                    *col,
                );
            }
        } else {
            stroke_rounded_rect_rgba(
                rgb,
                width,
                height,
                banner_x,
                banner_y,
                banner_w,
                banner_h,
                16.0 * unit,
                (2.5 * unit).max(1.0),
                [
                    status_color[0],
                    status_color[1],
                    status_color[2],
                    (215.0 * entry_alpha).round() as u8,
                ],
            );
        }
        draw_text_centered(
            rgb,
            width,
            height,
            status_text,
            status_color,
            (96.0 * sy).max(20.0),
            banner_center[0],
            banner_center[1],
            banner_w - 40.0 * sx,
            entry_alpha,
        );
    }

    // 3. Compact provenance badge (top-right) + incomplete forecast warning if needed.
    let prov_w = (320.0 * sx).max(130.0);
    let prov_h = (38.0 * sy).max(18.0);
    let prov_x = f64::from(width) - prov_w - 42.0 * sx;
    let prov_y = 34.0 * sy;
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        prov_x,
        prov_y,
        prov_w,
        prov_h,
        prov_h * 0.5,
        [24, 30, 46, (225.0 * entry_alpha).round() as u8],
    );
    draw_text_centered(
        rgb,
        width,
        height,
        provenance_label(results.source),
        text_color,
        (prov_h * 0.48).max(8.0),
        prov_x + prov_w * 0.5,
        prov_y + prov_h * 0.5,
        prov_w - 18.0 * sx,
        entry_alpha,
    );
    if results.potentially_incomplete {
        let warn_y = prov_y + prov_h + 10.0 * sy;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            prov_x,
            warn_y,
            prov_w,
            prov_h,
            prov_h * 0.5,
            [184, 92, 24, (235.0 * entry_alpha).round() as u8],
        );
        draw_text_centered(
            rgb,
            width,
            height,
            "INCOMPLETE FORECAST",
            [255, 245, 224, 255],
            (prov_h * 0.44).max(8.0),
            prov_x + prov_w * 0.5,
            warn_y + prov_h * 0.5,
            prov_w - 16.0 * sx,
            entry_alpha,
        );
    }

    // 4. Exact Sono-Overlay bottom-left song/difficulty/cover block.
    draw_overlay_song_block(
        rgb,
        width,
        height,
        config,
        metadata,
        jacket,
        local_seconds,
        total_seconds,
        entry_alpha,
        false,
    );

    // 5. Compact top-right score/combo/judgment readout (clear of bottom-left song title).
    let panel_w = (540.0 * sx).max(160.0);
    let panel_h = (300.0 * sy).max(104.0);
    let panel_x = f64::from(width) - panel_w - 42.0 * sx;
    let panel_y = prov_y
        + prov_h
        + if results.potentially_incomplete {
            prov_h + 24.0 * sy
        } else {
            14.0 * sy
        };
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        panel_x,
        panel_y,
        panel_w,
        panel_h,
        14.0 * unit,
        [10, 14, 24, (190.0 * entry_alpha).round() as u8],
    );
    let pad = 20.0 * unit;
    draw_text_left(
        rgb,
        width,
        height,
        &format!("SCORE  {}", results.score),
        text_color,
        (36.0 * sy).max(11.0),
        panel_x + pad,
        panel_y + pad + 18.0 * sy,
        panel_w - pad * 2.0,
        entry_alpha,
    );
    draw_text_left(
        rgb,
        width,
        height,
        &format!("MAX COMBO  {}", results.max_combo),
        status_color,
        (28.0 * sy).max(10.0),
        panel_x + pad,
        panel_y + pad + 58.0 * sy,
        panel_w - pad * 2.0,
        entry_alpha,
    );

    let rows: [(&str, u64, [u8; 4]); 5] = [
        ("PERFECT", results.perfect, [255, 224, 102, 255]),
        ("GREAT", results.great, [255, 132, 206, 255]),
        ("GOOD", results.good, [96, 204, 255, 255]),
        ("BAD", results.bad, [118, 224, 146, 255]),
        ("MISS", results.miss, [238, 118, 118, 255]),
    ];
    let grid_top = panel_y + pad + 92.0 * sy;
    let grid_h = (panel_y + panel_h - pad - grid_top).max(40.0);
    let row_h = grid_h / 5.0;
    for (i, (label, count, color)) in rows.iter().enumerate() {
        let ry = grid_top + row_h * (i as f64 + 0.5);
        draw_text_left(
            rgb,
            width,
            height,
            label,
            *color,
            (row_h * 0.56).max(8.0),
            panel_x + pad,
            ry,
            panel_w * 0.50,
            entry_alpha,
        );
        draw_text_centered(
            rgb,
            width,
            height,
            &count.to_string(),
            text_color,
            (row_h * 0.60).max(8.0),
            panel_x + panel_w - pad - 60.0 * sx,
            ry,
            panel_w * 0.36,
            entry_alpha,
        );
    }
}

/// Load a jacket/cover bitmap from an explicit path or from a `.zip` level
/// archive / directory. Returns `None` if missing or unreadable.
#[cfg(not(target_arch = "wasm32"))]
pub fn load_jacket_bitmap(
    cover_path: Option<&std::path::Path>,
    level_path: Option<&std::path::Path>,
) -> Option<UiBitmap> {
    const CANDIDATES: &[&str] = &["cover", "cover.png", "cover.jpg", "jacket.png"];
    const MAX_DIM: u32 = 1024;

    let decode_bytes = |bytes: &[u8]| -> Option<UiBitmap> {
        let img = image::load_from_memory(bytes).ok()?;
        let resized = if img.width() > MAX_DIM || img.height() > MAX_DIM {
            img.resize(MAX_DIM, MAX_DIM, image::imageops::FilterType::Triangle)
        } else {
            img
        };
        let rgba = resized.to_rgba8();
        Some(UiBitmap {
            width: rgba.width(),
            height: rgba.height(),
            rgba: Arc::new(rgba.into_raw()),
        })
    };

    if let Some(path) = cover_path {
        if let Ok(bytes) = std::fs::read(path) {
            if let Some(bitmap) = decode_bytes(&bytes) {
                return Some(bitmap);
            }
        }
    }

    let level = level_path?;
    if level.is_dir() {
        for candidate in CANDIDATES {
            let p = level.join(candidate);
            if let Ok(bytes) = std::fs::read(p) {
                if let Some(bitmap) = decode_bytes(&bytes) {
                    return Some(bitmap);
                }
            }
        }
        return None;
    }

    let file = std::fs::File::open(level).ok()?;
    let mut zip = zip::ZipArchive::new(file).ok()?;
    let idx = crate::zip_member::select_index(&mut zip, CANDIDATES, "level cover")
        .ok()
        .flatten()?;
    let mut entry = zip.by_index(idx).ok()?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut bytes).ok()?;
    decode_bytes(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart_presentation::{ChartMetadataOverrides, StageTiming};

    fn sample_config() -> ChartPresentationConfig {
        ChartPresentationConfig {
            enabled: true,
            intro_enabled: true,
            results_enabled: true,
            only_on_full_chart: true,
            intro: StageTiming {
                duration_seconds: 2.0,
                transition_seconds: 0.5,
            },
            results: StageTiming {
                duration_seconds: 3.0,
                transition_seconds: 0.5,
            },
            metadata_overrides: ChartMetadataOverrides::default(),
            ..Default::default()
        }
    }

    fn sample_metadata() -> ResolvedChartMetadata {
        ResolvedChartMetadata {
            title: Some("TEST SONG".into()),
            artists: Some("COMPOSER".into()),
            author: Some("CHARTER".into()),
            difficulty: Some("MASTER".into()),
            level: Some("32".into()),
            subtitle: Some("PRESENTATION".into()),
            cover_path: None,
        }
    }

    fn sample_jacket() -> UiBitmap {
        let mut rgba = vec![0u8; 4 * 4 * 4];
        for i in 0..16 {
            rgba[i * 4] = (i as u8) * 16;
            rgba[i * 4 + 1] = 180;
            rgba[i * 4 + 2] = 255 - (i as u8) * 12;
            rgba[i * 4 + 3] = 255;
        }
        UiBitmap {
            width: 4,
            height: 4,
            rgba: Arc::new(rgba),
        }
    }

    fn is_non_uniform(rgb: &[u8]) -> bool {
        if rgb.len() < 6 {
            return false;
        }
        let first = &rgb[0..3];
        rgb.chunks_exact(3).any(|px| px != first)
    }

    #[test]
    fn transition_alpha_endpoints_and_monotonicity() {
        assert!((transition_alpha(0.0, 2.0, 0.5, true) - 0.0).abs() < 1e-9);
        assert!((transition_alpha(0.5, 2.0, 0.5, true) - 1.0).abs() < 1e-9);
        assert!((transition_alpha(2.0, 2.0, 0.5, true) - 1.0).abs() < 1e-9);
        let a0 = transition_alpha(0.1, 2.0, 0.5, true);
        let a1 = transition_alpha(0.25, 2.0, 0.5, true);
        let a2 = transition_alpha(0.4, 2.0, 0.5, true);
        assert!(a0 <= a1 && a1 <= a2);

        assert!((transition_alpha(0.0, 2.0, 0.5, false) - 1.0).abs() < 1e-9);
        assert!((transition_alpha(1.5, 2.0, 0.5, false) - 1.0).abs() < 1e-9);
        assert!((transition_alpha(2.0, 2.0, 0.5, false) - 0.0).abs() < 1e-9);
        let b0 = transition_alpha(1.6, 2.0, 0.5, false);
        let b1 = transition_alpha(1.75, 2.0, 0.5, false);
        let b2 = transition_alpha(1.9, 2.0, 0.5, false);
        assert!(b0 >= b1 && b1 >= b2);

        assert_eq!(transition_alpha(0.5, 0.0, 0.5, true), 0.0);
        assert_eq!(transition_alpha(0.5, 2.0, 0.0, true), 1.0);
    }

    #[test]
    fn blend_rgb24_handles_zero_half_and_one() {
        let mut dst = vec![10, 20, 30, 40, 50, 60];
        let src = vec![210, 220, 230, 240, 250, 100];

        let mut out0 = dst.clone();
        blend_rgb24(&mut out0, &src, 0.0);
        assert_eq!(out0, dst);

        let mut out1 = dst.clone();
        blend_rgb24(&mut out1, &src, 1.0);
        assert_eq!(out1, src);

        blend_rgb24(&mut dst, &src, 0.5);
        assert_eq!(dst, vec![110, 120, 130, 140, 150, 80]);
    }

    #[test]
    fn screen_blend_rgb24_matches_exact_formula() {
        let base = vec![0u8, 128, 255];
        let src = vec![100u8, 128, 200];

        let mut out0 = base.clone();
        screen_blend_rgb24(&mut out0, &src, 0.0);
        assert_eq!(out0, base);

        let mut out1 = base.clone();
        screen_blend_rgb24(&mut out1, &src, 1.0);
        // 0 screen 100 = 100; 128 screen 128 = ~192; 255 screen 200 = 255.
        assert_eq!(out1[0], 100);
        assert!(out1[1].abs_diff(192) <= 1);
        assert_eq!(out1[2], 255);
    }

    #[test]
    fn intro_and_results_render_non_uniform_buffers_with_and_without_jacket() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let jacket = sample_jacket();
        let results = ChartResultsSummary {
            source: ResultDataSource::AutoplayForecast,
            score: 1_000_000,
            perfect: 500,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 500,
            is_all_perfect: true,
            is_full_combo: true,
            potentially_incomplete: false,
        };

        for (w, h) in [(640u32, 360u32), (1280u32, 720u32)] {
            let mut intro_no_jacket = vec![40u8; (w * h * 3) as usize];
            render_intro_frame(&mut intro_no_jacket, w, h, &cfg, &meta, None, 0.8, 2.0);
            assert!(is_non_uniform(&intro_no_jacket));

            let mut intro_with_jacket = vec![40u8; (w * h * 3) as usize];
            render_intro_frame(
                &mut intro_with_jacket,
                w,
                h,
                &cfg,
                &meta,
                Some(&jacket),
                0.8,
                2.0,
            );
            assert!(is_non_uniform(&intro_with_jacket));
            assert_ne!(intro_no_jacket, intro_with_jacket);

            let mut res_no_jacket = vec![80u8; (w * h * 3) as usize];
            render_results_frame(
                &mut res_no_jacket,
                w,
                h,
                &cfg,
                &meta,
                &results,
                None,
                1.0,
                3.0,
            );
            assert!(is_non_uniform(&res_no_jacket));

            let mut res_with_jacket = vec![80u8; (w * h * 3) as usize];
            render_results_frame(
                &mut res_with_jacket,
                w,
                h,
                &cfg,
                &meta,
                &results,
                Some(&jacket),
                1.0,
                3.0,
            );
            assert!(is_non_uniform(&res_with_jacket));
            assert_ne!(res_no_jacket, res_with_jacket);
        }
    }

    #[test]
    fn results_status_banners_and_incomplete_warning_produce_distinct_outputs() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let (w, h) = (640u32, 360u32);

        let ap = ChartResultsSummary {
            source: ResultDataSource::AutoplayForecast,
            score: 1_000_000,
            perfect: 100,
            great: 0,
            good: 0,
            bad: 0,
            miss: 0,
            max_combo: 100,
            is_all_perfect: true,
            is_full_combo: true,
            potentially_incomplete: false,
        };
        let fc = ChartResultsSummary {
            great: 2,
            perfect: 98,
            is_all_perfect: false,
            ..ap.clone()
        };
        let clear = ChartResultsSummary {
            miss: 1,
            perfect: 97,
            is_all_perfect: false,
            is_full_combo: false,
            ..fc.clone()
        };
        let incomplete = ChartResultsSummary {
            potentially_incomplete: true,
            ..clear.clone()
        };

        let mut buf_ap = vec![60u8; (w * h * 3) as usize];
        let mut buf_fc = vec![60u8; (w * h * 3) as usize];
        let mut buf_clear = vec![60u8; (w * h * 3) as usize];
        let mut buf_inc = vec![60u8; (w * h * 3) as usize];
        render_results_frame(&mut buf_ap, w, h, &cfg, &meta, &ap, None, 1.0, 3.0);
        render_results_frame(&mut buf_fc, w, h, &cfg, &meta, &fc, None, 1.0, 3.0);
        render_results_frame(&mut buf_clear, w, h, &cfg, &meta, &clear, None, 1.0, 3.0);
        render_results_frame(&mut buf_inc, w, h, &cfg, &meta, &incomplete, None, 1.0, 3.0);

        assert_ne!(buf_ap, buf_fc);
        assert_ne!(buf_fc, buf_clear);
        assert_ne!(buf_ap, buf_clear);
        assert_ne!(buf_clear, buf_inc);
    }
}
