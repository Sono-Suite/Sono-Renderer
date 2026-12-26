//! Deterministic CPU RGB24 visual renderer for unified chart presentation
//! screens (pre-chart intro card and post-chart AP/results screen).
//!
//! Zero new dependencies and zero proprietary assets. Reuses the built-in
//! `crate::render_ui` bitmap text and image helpers so rendering is `wasm32`-clean
//! (except `load_jacket_bitmap`) and strictly deterministic.

use super::{
    ChartPresentationConfig, ChartResultsSummary, PresentationAnimationPreset,
    ResolvedChartMetadata, ResultDataSource,
};
use crate::render_ui::{
    measure_watermark_text, render_watermark_image, render_watermark_text, UiBitmap, UiBitmapFont,
};
use std::{collections::BTreeMap, sync::Arc};

fn smoothstep(t: f64) -> f64 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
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

#[inline]
fn mix_u8(a: u8, b: u8, t: f64) -> u8 {
    let x = t.clamp(0.0, 1.0);
    (f64::from(a) * (1.0 - x) + f64::from(b) * x)
        .round()
        .clamp(0.0, 255.0) as u8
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

fn fill_gradient_backdrop(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    bg: [u8; 4],
    accent: [u8; 4],
    local_seconds: f64,
    total_seconds: f64,
) {
    let w = f64::from(width.max(1));
    let h = f64::from(height.max(1));
    let progress = if total_seconds.is_finite() && total_seconds > 0.0 {
        (local_seconds / total_seconds).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dark = [
        (f64::from(bg[0]) * 0.52).round() as u8,
        (f64::from(bg[1]) * 0.54).round() as u8,
        (f64::from(bg[2]) * 0.62).round() as u8,
    ];
    let stride = (width as usize).saturating_mul(3);
    for y in 0..height {
        let ny = f64::from(y) / h;
        let row_offset = (y as usize).saturating_mul(stride);
        for x in 0..width {
            let nx = f64::from(x) / w;
            let diag = (nx * 0.6 + ny * 0.4).clamp(0.0, 1.0);
            let mut r = mix_u8(bg[0], dark[0], diag);
            let mut g = mix_u8(bg[1], dark[1], diag);
            let mut b = mix_u8(bg[2], dark[2], diag);

            // Subtle upper-right radial accent glow.
            let dx = nx - (0.82 - progress * 0.04);
            let dy = ny - 0.18;
            let glow = (1.0 - (dx * dx + dy * dy).sqrt() / 0.65).clamp(0.0, 1.0);
            let glow_strength = glow * glow * 0.24;
            r = mix_u8(r, accent[0], glow_strength);
            g = mix_u8(g, accent[1], glow_strength);
            b = mix_u8(b, accent[2], glow_strength);

            // Soft diagonal graphic ribbon bands.
            let band = ((nx * 1.15 - ny * 0.55) + 0.12 * progress).rem_euclid(1.0);
            if (0.14..0.19).contains(&band) || (0.68..0.705).contains(&band) {
                r = mix_u8(r, accent[0], 0.08);
                g = mix_u8(g, accent[1], 0.08);
                b = mix_u8(b, accent[2], 0.08);
            }

            let idx = row_offset + (x as usize).saturating_mul(3);
            if idx + 2 < rgb.len() {
                rgb[idx] = r;
                rgb[idx + 1] = g;
                rgb[idx + 2] = b;
            }
        }
    }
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
    let mut measured = measure_watermark_text(trimmed, size, None, &fonts, &assets);
    let mut scale = 1.0;
    if measured[0] > max_width && measured[0] > 0.0 {
        scale = (max_width / measured[0]).clamp(0.35, 1.0);
        measured = [measured[0], measured[1]];
    }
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

#[allow(clippy::too_many_arguments)]
fn draw_jacket_or_placeholder(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    x: f64,
    y: f64,
    size: f64,
    jacket: Option<&UiBitmap>,
    accent: [u8; 4],
    opacity: f64,
) {
    let r = (size * 0.05).max(4.0);
    // Subtle drop plate behind jacket.
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        x + 4.0,
        y + 5.0,
        size,
        size,
        r,
        [0, 0, 0, (120.0 * opacity).round() as u8],
    );
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        x,
        y,
        size,
        size,
        r,
        [24, 28, 42, (235.0 * opacity).round() as u8],
    );
    if let Some(bitmap) = jacket {
        let inset = (size * 0.03).max(2.0);
        let draw_size = (size - inset * 2.0).max(1.0);
        render_watermark_image(
            rgb,
            width,
            height,
            bitmap,
            [0, 0, bitmap.width, bitmap.height],
            [255, 255, 255, 255],
            [x + size * 0.5, y + size * 0.5],
            [draw_size, draw_size],
            0.0,
            opacity,
        );
    } else {
        // Clean geometric placeholder.
        let cx = x + size * 0.5;
        let cy = y + size * 0.5;
        let inner = size * 0.44;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            cx - inner * 0.5,
            cy - inner * 0.5,
            inner,
            inner,
            inner * 0.18,
            [
                accent[0],
                accent[1],
                accent[2],
                (48.0 * opacity).round() as u8,
            ],
        );
        stroke_rounded_rect_rgba(
            rgb,
            width,
            height,
            cx - inner * 0.5,
            cy - inner * 0.5,
            inner,
            inner,
            inner * 0.18,
            (size * 0.02).max(1.5),
            [
                accent[0],
                accent[1],
                accent[2],
                (200.0 * opacity).round() as u8,
            ],
        );
        draw_text_centered(
            rgb,
            width,
            height,
            "SONO",
            [accent[0], accent[1], accent[2], 255],
            (size * 0.14).max(10.0),
            cx,
            cy,
            size * 0.72,
            opacity,
        );
    }
    stroke_rounded_rect_rgba(
        rgb,
        width,
        height,
        x,
        y,
        size,
        size,
        r,
        (size * 0.015).max(1.5),
        [
            accent[0],
            accent[1],
            accent[2],
            (210.0 * opacity).round() as u8,
        ],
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
        _ => fallback,
    }
}

fn entry_motion(preset: PresentationAnimationPreset, local_seconds: f64, scale: f64) -> (f64, f64) {
    let ease = smoothstep(local_seconds / 0.45);
    match preset {
        PresentationAnimationPreset::None => (1.0, 0.0),
        PresentationAnimationPreset::Fade => (ease, 0.0),
        PresentationAnimationPreset::Slide => (ease, (1.0 - ease) * 32.0 * scale),
    }
}

/// Render the pre-chart song info / intro frame into an RGB24 buffer.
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
    let w = f64::from(width);
    let h = f64::from(height);
    let unit = (h / 720.0).max(0.25);
    let bg = config.style.background_color;
    let accent = config.style.accent_color;
    let text_color = config.style.text_color;
    let (entry_alpha, slide_y) = entry_motion(config.style.animation_preset, local_seconds, unit);

    fill_gradient_backdrop(rgb, width, height, bg, accent, local_seconds, total_seconds);

    let card_w = (w * 0.84).min(h * 1.56);
    let card_h = (h * 0.60).min(card_w * 0.48);
    let card_x = (w - card_w) * 0.5;
    let card_y = (h - card_h) * 0.5 + slide_y;
    let radius = 22.0 * unit;

    // Glass card fill + border.
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        card_x,
        card_y,
        card_w,
        card_h,
        radius,
        [10, 12, 20, (205.0 * entry_alpha).round() as u8],
    );
    stroke_rounded_rect_rgba(
        rgb,
        width,
        height,
        card_x,
        card_y,
        card_w,
        card_h,
        radius,
        (2.5 * unit).max(1.0),
        [
            accent[0],
            accent[1],
            accent[2],
            (190.0 * entry_alpha).round() as u8,
        ],
    );

    // Top accent bar.
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        card_x + 28.0 * unit,
        card_y + 18.0 * unit,
        card_w - 56.0 * unit,
        4.0 * unit,
        2.0 * unit,
        [
            accent[0],
            accent[1],
            accent[2],
            (210.0 * entry_alpha).round() as u8,
        ],
    );

    // Jacket artwork on the left.
    let pad = card_h * 0.11;
    let jacket_size = (card_h - pad * 2.0 - 10.0 * unit).max(24.0);
    let jacket_x = card_x + pad;
    let jacket_y = card_y + (card_h - jacket_size) * 0.5;
    draw_jacket_or_placeholder(
        rgb,
        width,
        height,
        jacket_x,
        jacket_y,
        jacket_size,
        jacket,
        accent,
        entry_alpha,
    );

    // Right metadata column.
    let col_x = jacket_x + jacket_size + pad * 0.85;
    let col_w = (card_x + card_w - pad - col_x).max(24.0);
    let base_font = (config.style.font_size * unit).clamp(12.0, 96.0);

    // Difficulty pill + level badge.
    let mut cursor_y = jacket_y + 18.0 * unit;
    if metadata.difficulty.is_some() || metadata.level.is_some() {
        let pill_color = difficulty_pill_color(metadata.difficulty.as_deref(), accent);
        let pill_text = match (metadata.difficulty.as_deref(), metadata.level.as_deref()) {
            (Some(d), Some(l)) => format!("{}  LV.{}", d.to_ascii_uppercase(), l),
            (Some(d), None) => d.to_ascii_uppercase(),
            (None, Some(l)) => format!("LV.{l}"),
            (None, None) => String::new(),
        };
        let pill_h = (32.0 * unit).max(16.0);
        let pill_w = (col_w * 0.62).min((pill_text.len() as f64) * pill_h * 0.52 + 28.0 * unit);
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            col_x,
            cursor_y,
            pill_w,
            pill_h,
            pill_h * 0.5,
            [
                pill_color[0],
                pill_color[1],
                pill_color[2],
                (235.0 * entry_alpha).round() as u8,
            ],
        );
        draw_text_centered(
            rgb,
            width,
            height,
            &pill_text,
            [12, 14, 22, 255],
            (pill_h * 0.48).max(8.0),
            col_x + pill_w * 0.5,
            cursor_y + pill_h * 0.5,
            pill_w - 16.0 * unit,
            entry_alpha,
        );
        cursor_y += pill_h + 24.0 * unit;
    }

    let title = metadata.title.as_deref().unwrap_or("UNTITLED CHART");
    draw_text_left(
        rgb,
        width,
        height,
        title,
        text_color,
        base_font * 0.85,
        col_x,
        cursor_y + base_font * 0.42,
        col_w,
        entry_alpha,
    );
    cursor_y += base_font * 1.12;

    if let Some(artists) = metadata.artists.as_deref() {
        draw_text_left(
            rgb,
            width,
            height,
            artists,
            [text_color[0], text_color[1], text_color[2], 215],
            base_font * 0.44,
            col_x,
            cursor_y + base_font * 0.22,
            col_w,
            entry_alpha,
        );
        cursor_y += base_font * 0.68;
    }

    if let Some(author) = metadata.author.as_deref() {
        let label = format!("CHART: {author}");
        draw_text_left(
            rgb,
            width,
            height,
            &label,
            [accent[0], accent[1], accent[2], 235],
            base_font * 0.36,
            col_x,
            cursor_y + base_font * 0.18,
            col_w,
            entry_alpha,
        );
        cursor_y += base_font * 0.56;
    }

    if let Some(subtitle) = metadata.subtitle.as_deref() {
        draw_text_left(
            rgb,
            width,
            height,
            subtitle,
            [text_color[0], text_color[1], text_color[2], 180],
            base_font * 0.34,
            col_x,
            cursor_y + base_font * 0.18,
            col_w,
            entry_alpha,
        );
    }

    // Animated bottom progress bar inside the card.
    let progress = if total_seconds.is_finite() && total_seconds > 0.0 {
        (local_seconds / total_seconds).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let bar_x = card_x + 28.0 * unit;
    let bar_y = card_y + card_h - 24.0 * unit;
    let bar_w = card_w - 56.0 * unit;
    let bar_h = (6.0 * unit).max(3.0);
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        bar_x,
        bar_y,
        bar_w,
        bar_h,
        bar_h * 0.5,
        [255, 255, 255, (42.0 * entry_alpha).round() as u8],
    );
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        bar_x,
        bar_y,
        (bar_w * progress).max(bar_h),
        bar_h,
        bar_h * 0.5,
        [
            accent[0],
            accent[1],
            accent[2],
            (235.0 * entry_alpha).round() as u8,
        ],
    );
}

fn results_status_banner(
    results: &ChartResultsSummary,
    fallback_accent: [u8; 4],
) -> (&'static str, [u8; 4]) {
    if results.is_all_perfect {
        ("ALL PERFECT", [255, 214, 96, 255])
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

/// Render the post-chart AP/results screen into an RGB24 buffer.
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
    if width == 0 || height == 0 || rgb.len() < (width as usize * height as usize * 3) {
        return;
    }
    let w = f64::from(width);
    let h = f64::from(height);
    let unit = (h / 720.0).max(0.25);
    let bg = config.style.background_color;
    let accent = config.style.accent_color;
    let text_color = config.style.text_color;
    let (entry_alpha, slide_y) = entry_motion(config.style.animation_preset, local_seconds, unit);
    let (status_text, status_color) = results_status_banner(results, accent);

    fill_gradient_backdrop(
        rgb,
        width,
        height,
        bg,
        status_color,
        local_seconds,
        total_seconds,
    );

    let card_w = (w * 0.86).min(h * 1.56);
    let card_h = (h * 0.80).min(card_w * 0.62);
    let card_x = (w - card_w) * 0.5;
    let card_y = (h - card_h) * 0.5 + slide_y;
    let pad = 28.0 * unit;
    let radius = 22.0 * unit;

    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        card_x,
        card_y,
        card_w,
        card_h,
        radius,
        [10, 12, 20, (212.0 * entry_alpha).round() as u8],
    );
    stroke_rounded_rect_rgba(
        rgb,
        width,
        height,
        card_x,
        card_y,
        card_w,
        card_h,
        radius,
        (2.5 * unit).max(1.0),
        [
            status_color[0],
            status_color[1],
            status_color[2],
            (200.0 * entry_alpha).round() as u8,
        ],
    );

    // Header row: small jacket + title/artists + provenance pill.
    let small_jacket = (card_h * 0.19).max(32.0);
    let header_x = card_x + pad;
    let header_y = card_y + pad;
    draw_jacket_or_placeholder(
        rgb,
        width,
        height,
        header_x,
        header_y,
        small_jacket,
        jacket,
        status_color,
        entry_alpha,
    );

    let info_x = header_x + small_jacket + 20.0 * unit;
    let prov_w = (230.0 * unit).min(card_w * 0.30);
    let info_w = (card_x + card_w - pad - prov_w - 16.0 * unit - info_x).max(40.0);
    let base_font = (config.style.font_size * unit).clamp(12.0, 72.0);

    let title = metadata.title.as_deref().unwrap_or("UNTITLED CHART");
    draw_text_left(
        rgb,
        width,
        height,
        title,
        text_color,
        base_font * 0.62,
        info_x,
        header_y + small_jacket * 0.34,
        info_w,
        entry_alpha,
    );
    if let Some(artists) = metadata.artists.as_deref() {
        draw_text_left(
            rgb,
            width,
            height,
            artists,
            [text_color[0], text_color[1], text_color[2], 200],
            base_font * 0.36,
            info_x,
            header_y + small_jacket * 0.72,
            info_w,
            entry_alpha,
        );
    }

    // Provenance pill (top-right).
    let prov_x = card_x + card_w - pad - prov_w;
    let prov_h = (30.0 * unit).max(16.0);
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        prov_x,
        header_y + 4.0 * unit,
        prov_w,
        prov_h,
        prov_h * 0.5,
        [44, 52, 74, (235.0 * entry_alpha).round() as u8],
    );
    draw_text_centered(
        rgb,
        width,
        height,
        provenance_label(results.source),
        text_color,
        (prov_h * 0.44).max(8.0),
        prov_x + prov_w * 0.5,
        header_y + 4.0 * unit + prov_h * 0.5,
        prov_w - 16.0 * unit,
        entry_alpha,
    );

    if results.potentially_incomplete {
        let warn_y = header_y + 4.0 * unit + prov_h + 8.0 * unit;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            prov_x,
            warn_y,
            prov_w,
            prov_h,
            prov_h * 0.5,
            [180, 92, 24, (235.0 * entry_alpha).round() as u8],
        );
        draw_text_centered(
            rgb,
            width,
            height,
            "INCOMPLETE FORECAST",
            [255, 245, 224, 255],
            (prov_h * 0.40).max(8.0),
            prov_x + prov_w * 0.5,
            warn_y + prov_h * 0.5,
            prov_w - 14.0 * unit,
            entry_alpha,
        );
    }

    // Status banner.
    let banner_y = header_y + small_jacket + 22.0 * unit;
    let banner_h = (card_h * 0.14).max(28.0);
    let banner_w = card_w - pad * 2.0;
    fill_rounded_rect_rgba(
        rgb,
        width,
        height,
        header_x,
        banner_y,
        banner_w,
        banner_h,
        12.0 * unit,
        [
            status_color[0],
            status_color[1],
            status_color[2],
            (46.0 * entry_alpha).round() as u8,
        ],
    );
    stroke_rounded_rect_rgba(
        rgb,
        width,
        height,
        header_x,
        banner_y,
        banner_w,
        banner_h,
        12.0 * unit,
        (2.0 * unit).max(1.0),
        [
            status_color[0],
            status_color[1],
            status_color[2],
            (215.0 * entry_alpha).round() as u8,
        ],
    );
    draw_text_centered(
        rgb,
        width,
        height,
        status_text,
        status_color,
        (banner_h * 0.56).max(12.0),
        card_x + card_w * 0.5,
        banner_y + banner_h * 0.5,
        banner_w - 32.0 * unit,
        entry_alpha,
    );

    // Body split: Left (Score + Max Combo), Right (5-row Judgment Breakdown).
    let body_y = banner_y + banner_h + 24.0 * unit;
    let body_h = (card_y + card_h - pad - body_y).max(40.0);
    let left_w = banner_w * 0.44;
    let right_x = header_x + left_w + 24.0 * unit;
    let right_w = (banner_w - left_w - 24.0 * unit).max(40.0);

    // Left panel: Score & Max Combo.
    draw_text_left(
        rgb,
        width,
        height,
        "SCORE",
        [accent[0], accent[1], accent[2], 235],
        base_font * 0.34,
        header_x,
        body_y + 18.0 * unit,
        left_w,
        entry_alpha,
    );
    draw_text_left(
        rgb,
        width,
        height,
        &results.score.to_string(),
        text_color,
        base_font * 0.96,
        header_x,
        body_y + 66.0 * unit,
        left_w,
        entry_alpha,
    );

    let combo_y = body_y + body_h * 0.54;
    draw_text_left(
        rgb,
        width,
        height,
        "MAX COMBO",
        [accent[0], accent[1], accent[2], 235],
        base_font * 0.34,
        header_x,
        combo_y + 16.0 * unit,
        left_w,
        entry_alpha,
    );
    draw_text_left(
        rgb,
        width,
        height,
        &results.max_combo.to_string(),
        status_color,
        base_font * 0.72,
        header_x,
        combo_y + 56.0 * unit,
        left_w,
        entry_alpha,
    );

    // Right panel: 5-row judgment breakdown.
    let rows: [(&str, u64, [u8; 4]); 5] = [
        ("PERFECT", results.perfect, [255, 224, 102, 255]),
        ("GREAT", results.great, [255, 132, 206, 255]),
        ("GOOD", results.good, [96, 204, 255, 255]),
        ("BAD", results.bad, [118, 224, 146, 255]),
        ("MISS", results.miss, [238, 118, 118, 255]),
    ];
    let row_gap = 8.0 * unit;
    let row_h = ((body_h - row_gap * 4.0) / 5.0).max(12.0);
    for (i, (label, count, color)) in rows.iter().enumerate() {
        let ry = body_y + (row_h + row_gap) * i as f64;
        fill_rounded_rect_rgba(
            rgb,
            width,
            height,
            right_x,
            ry,
            right_w,
            row_h,
            (row_h * 0.25).min(8.0 * unit),
            [26, 30, 44, (200.0 * entry_alpha).round() as u8],
        );
        draw_text_left(
            rgb,
            width,
            height,
            label,
            *color,
            (row_h * 0.48).max(8.0),
            right_x + 16.0 * unit,
            ry + row_h * 0.5,
            right_w * 0.55,
            entry_alpha,
        );
        draw_text_centered(
            rgb,
            width,
            height,
            &count.to_string(),
            text_color,
            (row_h * 0.52).max(8.0),
            right_x + right_w - 44.0 * unit,
            ry + row_h * 0.5,
            right_w * 0.36,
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
        // Fade-in (Results).
        assert!((transition_alpha(0.0, 2.0, 0.5, true) - 0.0).abs() < 1e-9);
        assert!((transition_alpha(0.5, 2.0, 0.5, true) - 1.0).abs() < 1e-9);
        assert!((transition_alpha(2.0, 2.0, 0.5, true) - 1.0).abs() < 1e-9);
        let a0 = transition_alpha(0.1, 2.0, 0.5, true);
        let a1 = transition_alpha(0.25, 2.0, 0.5, true);
        let a2 = transition_alpha(0.4, 2.0, 0.5, true);
        assert!(a0 <= a1 && a1 <= a2);

        // Fade-out (Intro).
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
            let mut intro_no_jacket = vec![0u8; (w * h * 3) as usize];
            render_intro_frame(&mut intro_no_jacket, w, h, &cfg, &meta, None, 0.8, 2.0);
            assert!(is_non_uniform(&intro_no_jacket));

            let mut intro_with_jacket = vec![0u8; (w * h * 3) as usize];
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

            let mut res_no_jacket = vec![0u8; (w * h * 3) as usize];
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

            let mut res_with_jacket = vec![0u8; (w * h * 3) as usize];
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
    fn results_status_banners_produce_distinct_outputs() {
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

        let mut buf_ap = vec![0u8; (w * h * 3) as usize];
        let mut buf_fc = vec![0u8; (w * h * 3) as usize];
        let mut buf_clear = vec![0u8; (w * h * 3) as usize];
        render_results_frame(&mut buf_ap, w, h, &cfg, &meta, &ap, None, 1.0, 3.0);
        render_results_frame(&mut buf_fc, w, h, &cfg, &meta, &fc, None, 1.0, 3.0);
        render_results_frame(&mut buf_clear, w, h, &cfg, &meta, &clear, None, 1.0, 3.0);

        assert_ne!(buf_ap, buf_fc);
        assert_ne!(buf_fc, buf_clear);
        assert_ne!(buf_ap, buf_clear);
    }
}
