//! Deterministic CPU RGB24 visual renderer for unified chart presentation
//! screens, porting the `Sono-Overlay` `main2_16-9_1920x1080.object` layout
//! and embedded UI pack assets (`start_grad.png`, `*_bg.png`).
//!
//! Coordinate convention matches `Sono-Overlay` (1920x1080 centered at `(960, 540)`):
//! `px = (960.0 + ox) * (width / 1920.0)`, `py = (540.0 + oy) * (height / 1080.0)`.
//!
//! Reuses `crate::render_ui::{render_watermark_image, UiBitmap}` and
//! `super::typography` (variable-weight `Noto Sans JP` via `skrifa`) and caches
//! decoded embedded PNGs in per-member slots so zero repeated PNG decoding happens
//! per frame.

use super::{
    typography::{draw_text_centered, draw_text_left, FontWeight},
    ChartPresentationConfig, ChartResultsSummary, PresentationAnimationPreset,
    ResolvedChartMetadata,
};
use crate::render_ui::{render_watermark_image, UiBitmap};
use std::sync::{Arc, Mutex};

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

/// Returns `true` for 4:3 (or narrower) canvases (`width * 3 <= height * 4`).
#[inline]
pub fn is_4_3(width: u32, height: u32) -> bool {
    width.saturating_mul(3) <= height.saturating_mul(4)
}

/// Resolved presentation coordinate layout for a target canvas and `AspectMode`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayLayout {
    pub origin_x: f64,
    pub origin_y: f64,
    pub offset_y: f64,
    pub scale: f64,
    pub is_four_three: bool,
}

/// Compute presentation overlay layout matching `web/src/lib/renderer/aspect-mode.ts`:
/// - `SixteenNine` (default): exact `16:9` path (falling back to `4:3` only when the
///   canvas itself is explicitly `4:3`, preserving legacy coordinate-test behavior).
/// - `FourThree`: explicit `main2_4-3_1440x1080.object` layout (`Y=+135`, `scale=0.75`).
/// - `Auto`: uniform-scale smooth interpolation between `16:9` and `4:3` references.
pub fn effective_overlay_layout(
    width: u32,
    height: u32,
    mode: crate::chart_presentation::AspectMode,
) -> OverlayLayout {
    use crate::chart_presentation::AspectMode;
    let w = f64::from(width.max(1));
    let h = f64::from(height.max(1));
    match mode {
        AspectMode::SixteenNine => {
            if is_4_3(width, height) {
                OverlayLayout {
                    origin_x: w * 0.5,
                    origin_y: h * 0.5,
                    offset_y: 135.0,
                    scale: (h / 1080.0) * 0.75,
                    is_four_three: true,
                }
            } else {
                OverlayLayout {
                    origin_x: w * 0.5,
                    origin_y: h * 0.5,
                    offset_y: 0.0,
                    scale: h / 1080.0,
                    is_four_three: false,
                }
            }
        }
        AspectMode::FourThree => {
            let fit = (w / 1440.0).min(h / 1080.0);
            OverlayLayout {
                origin_x: w * 0.5,
                origin_y: h * 0.5,
                offset_y: 135.0,
                scale: fit * 0.75,
                is_four_three: true,
            }
        }
        AspectMode::Auto => {
            const ASPECT_16_9: f64 = 16.0 / 9.0;
            const ASPECT_4_3: f64 = 4.0 / 3.0;
            let aspect = w / h;
            let t = ((ASPECT_16_9 - aspect) / (ASPECT_16_9 - ASPECT_4_3)).clamp(0.0, 1.0);
            let ref_w = 1920.0 + (1440.0 - 1920.0) * t;
            let offset_y = 135.0 * t;
            let base_scale = 1.0 + (0.75 - 1.0) * t;
            let fit = (w / ref_w).min(h / 1080.0);
            OverlayLayout {
                origin_x: w * 0.5,
                origin_y: h * 0.5,
                offset_y,
                scale: fit * base_scale,
                is_four_three: aspect <= ASPECT_4_3 + 1e-4,
            }
        }
    }
}

/// Convert `Sono-Overlay` center-origin coordinates to buffer pixels under `mode`.
#[inline]
pub(crate) fn overlay_to_px_for_mode(
    ox: f64,
    oy: f64,
    width: u32,
    height: u32,
    mode: crate::chart_presentation::AspectMode,
) -> [f64; 2] {
    let layout = effective_overlay_layout(width, height, mode);
    if mode == crate::chart_presentation::AspectMode::SixteenNine && !layout.is_four_three {
        [
            (960.0 + ox) * (f64::from(width) / 1920.0),
            (540.0 + oy) * (f64::from(height) / 1080.0),
        ]
    } else {
        [
            layout.origin_x + ox * layout.scale,
            layout.origin_y + (oy + layout.offset_y) * layout.scale,
        ]
    }
}

/// Convert `Sono-Overlay` center-origin coordinates to buffer pixels.
///
/// - `16:9` (`main2_16-9_1920x1080.object`): origin `(960, 540)`, scale `1.0`.
/// - `4:3` (`main2_4-3_1440x1080.object`): center origin, offset `(0, +135)`, scale `0.75`.
#[inline]
fn overlay_to_px(ox: f64, oy: f64, width: u32, height: u32) -> [f64; 2] {
    overlay_to_px_for_mode(
        ox,
        oy,
        width,
        height,
        crate::chart_presentation::AspectMode::SixteenNine,
    )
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

/// `unmult` followed by Normal blending, as on the `.object` AP video layer.
///
/// `unmult` takes alpha as the largest source channel and un-premultiplies the
/// colour; Normal compositing of that equals `src + dst * (255 - alpha) / 255`.
/// Black is transparent and a full-intensity channel makes the pixel opaque.
pub fn unmult_blend_rgb24(dst: &mut [u8], src: &[u8]) {
    for (d, s) in dst.chunks_exact_mut(3).zip(src.chunks_exact(3)) {
        let keep = 255 - u32::from(s[0].max(s[1]).max(s[2]));
        for (d, s) in d.iter_mut().zip(s) {
            let under = (u32::from(*d) * keep + 127) / 255;
            *d = (u32::from(*s) + under).min(255) as u8;
        }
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

/// One decoded-PNG cache slot. It records the chart asset generation it was
/// decoded from, so a different presentation package replaces it. Desktop
/// assets are embedded and never change, so the generation there is constant.
struct BitmapSlot(Mutex<Option<(u64, Option<&'static UiBitmap>)>>);

fn chart_asset_generation() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::presentation_assets::chart_members_generation()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

/// Return the cached bitmap for `member`, decoding it when the slot is empty or
/// was decoded from an earlier package. Each refresh leaks one decoded bitmap,
/// bounded by the eight chart members times the number of package loads.
fn cached_bitmap(slot: &BitmapSlot, member: &str) -> Option<&'static UiBitmap> {
    let generation = chart_asset_generation();
    let mut guard = slot.0.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((cached_generation, bitmap)) = *guard {
        if cached_generation == generation {
            return bitmap;
        }
    }
    let bitmap = decode_embedded_png(member).map(|decoded| &*Box::leak(Box::new(decoded)));
    *guard = Some((generation, bitmap));
    bitmap
}

pub(crate) fn cached_start_grad() -> Option<&'static UiBitmap> {
    static SLOT: BitmapSlot = BitmapSlot(Mutex::new(None));
    cached_bitmap(&SLOT, "assets/start_grad.png")
}

fn cached_difficulty_bg(difficulty: Option<&str>) -> Option<&'static UiBitmap> {
    static EASY: BitmapSlot = BitmapSlot(Mutex::new(None));
    static NORMAL: BitmapSlot = BitmapSlot(Mutex::new(None));
    static HARD: BitmapSlot = BitmapSlot(Mutex::new(None));
    static EXPERT: BitmapSlot = BitmapSlot(Mutex::new(None));
    static MASTER: BitmapSlot = BitmapSlot(Mutex::new(None));
    static APPEND: BitmapSlot = BitmapSlot(Mutex::new(None));
    static ETERNAL: BitmapSlot = BitmapSlot(Mutex::new(None));

    match difficulty.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("easy") => cached_bitmap(&EASY, "assets/easy_bg.png"),
        Some("normal") => cached_bitmap(&NORMAL, "assets/normal_bg.png"),
        Some("hard") => cached_bitmap(&HARD, "assets/hard_bg.png"),
        Some("expert") => cached_bitmap(&EXPERT, "assets/expert_bg.png"),
        Some("master") => cached_bitmap(&MASTER, "assets/master_bg.png"),
        Some("append") => cached_bitmap(&APPEND, "assets/append_bg.png"),
        Some("eternal") => cached_bitmap(&ETERNAL, "assets/eternal_bg.png"),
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
pub(crate) fn draw_overlay_song_block(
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
    let mode = config.aspect_mode;
    let layout = effective_overlay_layout(width, height, mode);
    let sx = if mode == crate::chart_presentation::AspectMode::SixteenNine && !layout.is_four_three
    {
        f64::from(width) / 1920.0
    } else {
        layout.scale
    };
    let sy = if mode == crate::chart_presentation::AspectMode::SixteenNine && !layout.is_four_three
    {
        f64::from(height) / 1080.0
    } else {
        layout.scale
    };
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
    let aspect = f64::from(width.max(1)) / f64::from(height.max(1));
    let narrow_auto = mode == crate::chart_presentation::AspectMode::Auto && aspect < 4.0 / 3.0;
    let diff_center = overlay_to_px_for_mode(-661.5, 288.0, width, height, mode);
    let cover_size = if narrow_auto {
        // Keep cover scaled to the horizontal overlay fit so narrow/square/portrait
        // canvases never clip the left edge or collide with the text column.
        (0.26 * 1080.0 * (layout.scale / 0.75)).max(48.0)
    } else {
        (0.26 * f64::from(height)).max(48.0)
    };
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
    let cover_center =
        overlay_to_px_for_mode(-618.0 + cover_dx, 245.0 + cover_dy, width, height, mode);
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
            FontWeight::ExtraBold,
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
    let four_three = layout.is_four_three;
    let diff_pos = if four_three {
        overlay_to_px_for_mode(-855.0, 511.0, width, height, mode)
    } else {
        overlay_to_px_for_mode(-845.0, 422.0, width, height, mode)
    };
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
            FontWeight::ExtraBold,
            diff_pos[0],
            diff_pos[1],
            520.0 * sx,
            opacity,
        );
    }

    // Text column right of cover matching Sono-Overlay exact coordinates.
    let text_max_w = (f64::from(width)
        - overlay_to_px_for_mode(-380.0, 0.0, width, height, mode)[0]
        - 48.0 * sx)
        .max(120.0);

    // Subtitle/extra line at (-380.0, +200.0).
    if let Some(subtitle) = metadata.subtitle.as_deref() {
        let pos = overlay_to_px_for_mode(-380.0, 200.0, width, height, mode);
        draw_text_left(
            rgb,
            width,
            height,
            subtitle,
            [accent[0], accent[1], accent[2], 235],
            (28.0 * sy).max(10.0),
            FontWeight::SemiBold,
            pos[0],
            pos[1],
            text_max_w,
            opacity,
        );
    }

    // Song title at (-378.5, +274.0) on 16:9 or (-378.5, +349.0) on 4:3.
    let title_pos = overlay_to_px_for_mode(
        -378.5,
        if four_three { 349.0 } else { 274.0 },
        width,
        height,
        mode,
    );
    let title = metadata.title.as_deref().unwrap_or("UNTITLED CHART");
    let title_size = (config.style.font_size * sy * 1.18).clamp(14.0, 88.0);
    draw_text_left(
        rgb,
        width,
        height,
        title,
        text_color,
        title_size,
        FontWeight::ExtraBold,
        title_pos[0],
        title_pos[1],
        text_max_w,
        opacity,
    );

    // Artists / composer (`description-1`) at (-380.0, +364.5).
    let artists_size = (32.0 * sy).max(10.0);
    let artists_y = if let Some(artists) = metadata.artists.as_deref() {
        let pos = overlay_to_px_for_mode(-380.0, 364.5, width, height, mode);
        let y = if narrow_auto {
            pos[1].max(title_pos[1] + title_size * 1.25)
        } else {
            pos[1]
        };
        draw_text_left(
            rgb,
            width,
            height,
            artists,
            [text_color[0], text_color[1], text_color[2], 220],
            artists_size,
            FontWeight::Bold,
            pos[0],
            y,
            text_max_w,
            opacity,
        );
        y
    } else {
        title_pos[1]
    };

    // Chart author (`description-2`) at (-380.0, +413.0) on 16:9 or (-380.0, +413.5) on 4:3.
    if include_author {
        if let Some(author) = metadata.author.as_deref() {
            let pos = overlay_to_px_for_mode(
                -380.0,
                if four_three { 413.5 } else { 413.0 },
                width,
                height,
                mode,
            );
            let y = if narrow_auto {
                pos[1].max(artists_y + artists_size * 1.25)
            } else {
                pos[1]
            };
            let label = format!("CHART: {author}");
            draw_text_left(
                rgb,
                width,
                height,
                &label,
                [text_color[0], text_color[1], text_color[2], 195],
                (26.0 * sy).max(9.0),
                FontWeight::SemiBold,
                pos[0],
                y,
                text_max_w,
                opacity,
            );
        }
    }
}

/// Authoritative 60 FPS `Sono-Overlay` `.object` timeline constants (in seconds)
/// so animation evaluation is deterministic at any export frame rate.
pub const OVERLAY_INTRO_DURATION_SECS: f64 = 300.0 / 60.0;
pub const OVERLAY_INTRO_BLACK_FADE_END_SECS: f64 = 59.0 / 60.0;
pub const OVERLAY_INTRO_SLIDE_END_SECS: f64 = 111.0 / 60.0;
#[allow(clippy::eq_op)] // frame / fps, kept in the same form as its neighbours
pub const OVERLAY_INTRO_SWEEP1_START_SECS: f64 = 60.0 / 60.0;
pub const OVERLAY_INTRO_SWEEP1_END_SECS: f64 = 179.0 / 60.0;
pub const OVERLAY_INTRO_SWEEP2_START_SECS: f64 = 180.0 / 60.0;
pub const OVERLAY_INTRO_SWEEP2_END_SECS: f64 = 299.0 / 60.0;
pub const OVERLAY_INTRO_EXIT_START_SECS: f64 = 270.0 / 60.0;
pub const OVERLAY_INTRO_EXIT_END_SECS: f64 = 299.0 / 60.0;
/// Relative to AP ending start (`frame 3620` in `main2_*.object`).
pub const OVERLAY_ENDING_FADE_START_SECS: f64 = (3891.0 - 3620.0) / 60.0;
pub const OVERLAY_ENDING_FADE_END_SECS: f64 = (3935.0 - 3620.0) / 60.0;
pub const OVERLAY_ENDING_HOLD_END_SECS: f64 = (4000.0 - 3620.0) / 60.0;

/// Frame rate of the `Sono-Overlay` `.object` timeline (frame numbers are 60 FPS).
pub const OVERLAY_OBJECT_FPS: u64 = 60;
/// Intro keyframes span object frames `0..300` (`5.0 s` reference duration).
pub const OVERLAY_INTRO_REFERENCE_FRAMES: u64 = 300;
/// AP ending hold end in object frames relative to frame `3620` (`4000 - 3620`).
pub const OVERLAY_ENDING_HOLD_END_FRAME: u64 = 380;
/// Constant 50% black dim over the frozen final gameplay frame (layer 13 `透明度=50.00`).
const AP_ENDING_DIM_OPACITY: f64 = 0.50;

/// Map an intro-local time onto the 5.0 s reference `.object` timeline.
///
/// A configured intro duration `total_seconds` scales every intro keyframe
/// (black fade, cover slide, dual sweeps, exit fade) by
/// `OVERLAY_INTRO_DURATION_SECS / total_seconds`, preserving sequencing. A
/// non-finite or non-positive total keeps the native 1:1 timeline.
pub fn intro_object_seconds(local_seconds: f64, total_seconds: f64) -> f64 {
    if !local_seconds.is_finite() || !total_seconds.is_finite() || total_seconds <= 0.0 {
        return local_seconds;
    }
    local_seconds * (OVERLAY_INTRO_DURATION_SECS / total_seconds)
}

/// Number of visible AP ending frames at `fps`: `ceil(380 * fps / 60)`.
///
/// Output frames at or after this index are black hold; the AP video and its
/// audio (`layers 14/15`, `frames 3620..4000`) do not continue past it.
pub fn ap_ending_hold_frames(fps: u32) -> u64 {
    (OVERLAY_ENDING_HOLD_END_FRAME * u64::from(fps.max(1)) + OVERLAY_OBJECT_FPS - 1)
        / OVERLAY_OBJECT_FPS
}

/// Smooth black fade-in opacity (`1.0` opaque black at `t=0` -> `0.0` at `59/60s`)
/// matching `Sono-Overlay` Layer 13 (`透明度=0.00,100.00,直線移動` where 0=opaque).
pub fn intro_black_fade_opacity(local_seconds: f64) -> f64 {
    if !local_seconds.is_finite() || local_seconds <= 0.0 {
        return 1.0;
    }
    if local_seconds >= OVERLAY_INTRO_BLACK_FADE_END_SECS {
        return 0.0;
    }
    1.0 - (local_seconds / OVERLAY_INTRO_BLACK_FADE_END_SECS)
}

/// Group exit opacity (`1.0` opaque until `270/60s` -> `0.0` at `299/60s`)
/// matching `Sono-Overlay` Layer 3 exit (`透明度=0.00,100.00,直線移動`).
pub fn intro_exit_opacity(local_seconds: f64) -> f64 {
    if !local_seconds.is_finite() || local_seconds <= OVERLAY_INTRO_EXIT_START_SECS {
        return 1.0;
    }
    if local_seconds >= OVERLAY_INTRO_EXIT_END_SECS {
        return 0.0;
    }
    1.0 - ((local_seconds - OVERLAY_INTRO_EXIT_START_SECS)
        / (OVERLAY_INTRO_EXIT_END_SECS - OVERLAY_INTRO_EXIT_START_SECS))
}

/// Vertical `start_grad.png` offset (in 1920x1080 center-origin coordinates)
/// matching `Sono-Overlay` dual sweeps: frames `60..179` and `180..299`,
/// `Y: +1500 -> 0` with quadratic deceleration. Returns `None` outside sweeps.
pub fn intro_sweep_y_offset(local_seconds: f64) -> Option<f64> {
    if local_seconds >= OVERLAY_INTRO_SWEEP1_START_SECS
        && local_seconds <= OVERLAY_INTRO_SWEEP1_END_SECS
    {
        let t = (local_seconds - OVERLAY_INTRO_SWEEP1_START_SECS)
            / (OVERLAY_INTRO_SWEEP1_END_SECS - OVERLAY_INTRO_SWEEP1_START_SECS);
        return Some(1500.0 * (1.0 - decel(t)));
    }
    if local_seconds >= OVERLAY_INTRO_SWEEP2_START_SECS
        && local_seconds <= OVERLAY_INTRO_SWEEP2_END_SECS
    {
        let t = (local_seconds - OVERLAY_INTRO_SWEEP2_START_SECS)
            / (OVERLAY_INTRO_SWEEP2_END_SECS - OVERLAY_INTRO_SWEEP2_START_SECS);
        return Some(1500.0 * (1.0 - decel(t)));
    }
    None
}

/// Final black fade-out opacity at the end of the AP ending sequence
/// (`0.0` until `271/60s` -> `1.0` at `315/60s`, held at `1.0` thereafter),
/// matching `Sono-Overlay` Layers 16/17 (`frames 3891..3935` & `3891..4000`).
pub fn ending_black_fade_opacity(local_seconds: f64) -> f64 {
    if !local_seconds.is_finite() || local_seconds <= OVERLAY_ENDING_FADE_START_SECS {
        return 0.0;
    }
    if local_seconds >= OVERLAY_ENDING_FADE_END_SECS {
        return 1.0;
    }
    (local_seconds - OVERLAY_ENDING_FADE_START_SECS)
        / (OVERLAY_ENDING_FADE_END_SECS - OVERLAY_ENDING_FADE_START_SECS)
}

/// Render the pre-chart song info / intro frame into an RGB24 buffer using the
/// exact `Sono-Overlay` `main2_16-9_1920x1080.object` / `main2_4-3_1440x1080.object`
/// 60 FPS timeline (scaled deterministically to arbitrary frame rates).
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
    // Scale the 5.0 s reference keyframes to the configured intro length.
    let object_seconds = intro_object_seconds(local_seconds, total_seconds);
    let entry_alpha = match config.style.animation_preset {
        PresentationAnimationPreset::None => 1.0,
        PresentationAnimationPreset::Fade | PresentationAnimationPreset::Slide => {
            intro_exit_opacity(object_seconds)
        }
    };

    // 1. Dark dimmed background (~80% opacity over cached first gameplay frame).
    dim_rgb24(rgb, [bg[0], bg[1], bg[2]], 0.80 * entry_alpha);

    // 2. Embedded `assets/start_grad.png` dual sweeps (frames 60..179 & 180..299):
    //    X=0, Y: +1500 -> 0 (decel), scale 150%, opacity 10% (AviUtl2 透明度=90).
    if let Some(grad) = cached_start_grad() {
        if let Some(oy) = intro_sweep_y_offset(object_seconds) {
            let center = overlay_to_px_for_mode(0.0, oy, width, height, config.aspect_mode);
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
        }
    } else if let Some(oy) = intro_sweep_y_offset(object_seconds) {
        let sweep_y = overlay_to_px_for_mode(0.0, oy, width, height, config.aspect_mode)[1];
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
        object_seconds,
        OVERLAY_INTRO_DURATION_SECS,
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

    // 4. Layer 13 black fade-in (frames 0..59: opaque black -> transparent).
    if config.style.animation_preset != PresentationAnimationPreset::None {
        let black_fade = intro_black_fade_opacity(object_seconds);
        if black_fade > 0.0 {
            dim_rgb24(rgb, [0, 0, 0], black_fade);
        }
    }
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

/// Composite an `assets/ap.mp4` / `assets/ap_43.mp4` RGB24 frame over the frozen
/// final gameplay frame using the `Sono-Overlay` 50% dim + `unmult`.
///
/// No score panel, judgment grid, song info card, placeholder jacket, or
/// provenance badge is drawn.
pub fn render_ap_ending_frame(rgb: &mut [u8], ap_rgb: &[u8], dim_opacity: f64) {
    dim_rgb24(rgb, [0, 0, 0], dim_opacity);
    unmult_blend_rgb24(rgb, ap_rgb);
}

/// Scale an RGB24 buffer toward black: `0.0` leaves it unchanged, `1.0` is black.
pub fn fade_rgb24_to_black(rgb: &mut [u8], opacity: f64) {
    if opacity <= 0.0 {
        return;
    }
    let inv = 1.0 - opacity.clamp(0.0, 1.0);
    for ch in rgb.iter_mut() {
        *ch = (f64::from(*ch) * inv).round().clamp(0.0, 255.0) as u8;
    }
}

/// Composite one ALL PERFECT ending frame on the object timeline.
///
/// `frame_index` counts output frames from the AP ending start (object frame
/// `3620`) at `fps`. `total_seconds` is the configured ending length, which
/// scales the whole 380-frame reference timeline. Frozen gameplay is dimmed 50%,
/// `ap_rgb` is composited with `unmult`, then the final black fade (`271..315`
/// object frames) is applied. Object frame `380` onwards is black.
pub fn render_ap_ending_timeline_frame(
    rgb: &mut [u8],
    ap_rgb: &[u8],
    frame_index: u64,
    fps: u32,
    total_seconds: f64,
) {
    render_ap_ending_timeline_frame_with_transition(
        rgb,
        ap_rgb,
        frame_index,
        fps,
        total_seconds,
        0.0,
    );
}

/// [`render_ap_ending_timeline_frame`] with an optional results transition.
///
/// `transition_seconds == 0.0` is the `Sono-Overlay` reference: the 50% dim is
/// applied at full strength from the first ending frame, and the output bytes
/// are unchanged. A positive value eases the dim in over that many output
/// seconds (the same `smoothstep` as the results stage), so the change from the
/// chart is no longer a cut. The black fade and hold are unaffected.
pub fn render_ap_ending_timeline_frame_with_transition(
    rgb: &mut [u8],
    ap_rgb: &[u8],
    frame_index: u64,
    fps: u32,
    total_seconds: f64,
    transition_seconds: f64,
) {
    let local_seconds =
        frame_index as f64 / f64::from(fps.max(1)) * ending_time_scale(total_seconds).recip();
    if local_seconds >= OVERLAY_ENDING_HOLD_END_SECS - 1e-9 {
        rgb.fill(0);
        return;
    }
    let output_seconds = frame_index as f64 / f64::from(fps.max(1));
    let dim = AP_ENDING_DIM_OPACITY
        * transition_alpha(output_seconds, total_seconds, transition_seconds, true);
    render_ap_ending_frame(rgb, ap_rgb, dim);
    fade_rgb24_to_black(rgb, ending_black_fade_opacity(local_seconds));
}

/// Configured AP ending length divided by the reference length: the factor that
/// stretches its video and audio. `1.0` for the reference or an unusable value.
pub fn ending_time_scale(total_seconds: f64) -> f64 {
    let scale = total_seconds / OVERLAY_ENDING_HOLD_END_SECS;
    if !scale.is_finite() || scale <= 0.0 || (scale - 1.0).abs() < 1e-9 {
        1.0
    } else {
        scale
    }
}

/// Render the post-chart ending frame over the frozen final gameplay frame.
///
/// The custom AP results dashboard (score panel, judgment grid, song info card,
/// placeholder jacket, and provenance badge) has been removed. When
/// `ap_video_active` is `true`, only the `Sono-Overlay` 50% dim is applied so
/// `assets/ap.mp4` / `assets/ap_43.mp4` can be unmult-blended cleanly on top.
/// When `ap_video_active` is `false` (non-AP fallback or preview without video
/// decode), a minimal centered status banner is drawn over the dimmed frame.
#[allow(clippy::too_many_arguments)]
pub fn render_results_frame_with_video(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    config: &ChartPresentationConfig,
    _metadata: &ResolvedChartMetadata,
    results: &ChartResultsSummary,
    _jacket: Option<&UiBitmap>,
    local_seconds: f64,
    _total_seconds: f64,
    ap_video_active: bool,
) {
    if width == 0 || height == 0 || rgb.len() < (width as usize * height as usize * 3) {
        return;
    }
    let mode = config.aspect_mode;
    let layout = effective_overlay_layout(width, height, mode);
    let sx = if mode == crate::chart_presentation::AspectMode::SixteenNine && !layout.is_four_three
    {
        f64::from(width) / 1920.0
    } else {
        layout.scale
    };
    let sy = if mode == crate::chart_presentation::AspectMode::SixteenNine && !layout.is_four_three
    {
        f64::from(height) / 1080.0
    } else {
        layout.scale
    };
    let unit = sy.max(0.25);
    let accent = config.style.accent_color;
    let entry_alpha = match config.style.animation_preset {
        PresentationAnimationPreset::None => 1.0,
        PresentationAnimationPreset::Fade | PresentationAnimationPreset::Slide => {
            decel(local_seconds / 0.35)
        }
    };

    // 1. Dim frozen final gameplay frame by 50% (exact Sono-Overlay main2 layer 13: black shape 透明度=50.00).
    dim_rgb24(rgb, [0, 0, 0], 0.50);

    // 2. When ap.mp4 is composited on top, keep the ending completely clean.
    if ap_video_active {
        return;
    }

    // 3. Fallback when no AP video frame is available: minimal centered status banner only.
    let (status_text, status_color) = results_status_banner(results, accent);
    let banner_center = overlay_to_px(0.0, 0.0, width, height);
    let banner_w = (f64::from(width) * 0.68).max(200.0);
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
    draw_text_centered(
        rgb,
        width,
        height,
        status_text,
        status_color,
        (96.0 * sy).max(20.0),
        FontWeight::Black,
        banner_center[0],
        banner_center[1],
        banner_w - 40.0 * sx,
        entry_alpha,
    );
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
    fn intro_and_ap_ending_render_over_frozen_gameplay_frames() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let jacket = sample_jacket();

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

            let frozen_base = vec![120u8; (w * h * 3) as usize];
            let ap_frame = vec![80u8; (w * h * 3) as usize];
            let mut ended = frozen_base.clone();
            render_ap_ending_frame(&mut ended, &ap_frame, 0.50);
            // 120 dimmed 50% -> 60; unmult with alpha 80: 80 + 60 * (255 - 80) / 255 = 121.
            assert!(ended[0].abs_diff(121) <= 1);
            assert_ne!(ended, frozen_base);
        }
    }

    #[test]
    fn results_video_active_dims_only_without_dashboard_overlays() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let (w, h) = (640u32, 360u32);
        let ap = ChartResultsSummary {
            source: crate::chart_presentation::ResultDataSource::AutoplayForecast,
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
        let mut buf = vec![100u8; (w * h * 3) as usize];
        render_results_frame_with_video(&mut buf, w, h, &cfg, &meta, &ap, None, 1.0, 3.0, true);
        // Every pixel must be uniformly dimmed to 50 (no score panel / badge / song card).
        assert!(buf.iter().all(|&b| b == 50));
    }

    #[test]
    fn results_fallback_banners_produce_distinct_outputs() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let (w, h) = (640u32, 360u32);

        let ap = ChartResultsSummary {
            source: crate::chart_presentation::ResultDataSource::AutoplayForecast,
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

        let mut buf_ap = vec![60u8; (w * h * 3) as usize];
        let mut buf_fc = vec![60u8; (w * h * 3) as usize];
        let mut buf_clear = vec![60u8; (w * h * 3) as usize];
        render_results_frame(&mut buf_ap, w, h, &cfg, &meta, &ap, None, 1.0, 3.0);
        render_results_frame(&mut buf_fc, w, h, &cfg, &meta, &fc, None, 1.0, 3.0);
        render_results_frame(&mut buf_clear, w, h, &cfg, &meta, &clear, None, 1.0, 3.0);

        assert_ne!(buf_ap, buf_fc);
        assert_ne!(buf_fc, buf_clear);
        assert_ne!(buf_ap, buf_clear);
    }

    #[test]
    fn overlay_timeline_boundaries_match_object_spec() {
        // Layer 13 black fade-in: frames 0..59 (AviUtl2 inverted transparency).
        assert_eq!(intro_black_fade_opacity(0.0), 1.0);
        assert!((intro_black_fade_opacity(30.0 / 60.0) - (29.0 / 59.0)).abs() < 1e-6);
        assert_eq!(intro_black_fade_opacity(59.0 / 60.0), 0.0);
        assert_eq!(intro_black_fade_opacity(2.0), 0.0);

        // Layer 2 dual sweeps: frames 60..179 and 180..299.
        assert_eq!(intro_sweep_y_offset(0.5), None);
        assert!((intro_sweep_y_offset(60.0 / 60.0).unwrap() - 1500.0).abs() < 1e-6);
        assert!((intro_sweep_y_offset(179.0 / 60.0).unwrap() - 0.0).abs() < 1e-6);
        assert!((intro_sweep_y_offset(180.0 / 60.0).unwrap() - 1500.0).abs() < 1e-6);
        assert!((intro_sweep_y_offset(299.0 / 60.0).unwrap() - 0.0).abs() < 1e-6);
        assert_eq!(intro_sweep_y_offset(5.5), None);

        // Layer 3 exit fade-out: frames 270..299.
        assert_eq!(intro_exit_opacity(2.0), 1.0);
        assert_eq!(intro_exit_opacity(270.0 / 60.0), 1.0);
        let mid = intro_exit_opacity(284.5 / 60.0);
        assert!(mid > 0.4 && mid < 0.6);
        assert_eq!(intro_exit_opacity(299.0 / 60.0), 0.0);

        // AP ending final black fade-out & hold: frames 3891..3935 & 3891..4000 (relative to 3620).
        assert_eq!(ending_black_fade_opacity(0.0), 0.0);
        assert_eq!(
            ending_black_fade_opacity(OVERLAY_ENDING_FADE_START_SECS),
            0.0
        );
        assert!(
            ending_black_fade_opacity(
                (OVERLAY_ENDING_FADE_START_SECS + OVERLAY_ENDING_FADE_END_SECS) * 0.5
            ) > 0.4
        );
        assert_eq!(ending_black_fade_opacity(OVERLAY_ENDING_FADE_END_SECS), 1.0);
        assert_eq!(ending_black_fade_opacity(OVERLAY_ENDING_HOLD_END_SECS), 1.0);
    }

    #[test]
    fn intro_timeline_is_identity_at_reference_five_seconds() {
        for step in 0..=300_u32 {
            let local = f64::from(step) / 60.0;
            assert_eq!(intro_object_seconds(local, 5.0).to_bits(), local.to_bits());
        }
        assert_eq!(intro_object_seconds(1.25, 0.0), 1.25);
        assert_eq!(intro_object_seconds(1.25, f64::NAN), 1.25);
        assert!(intro_object_seconds(f64::NAN, 5.0).is_nan());
    }

    #[test]
    fn intro_keyframes_scale_proportionally_across_durations_and_fps() {
        // (duration seconds, fps). N = duration * fps is a multiple of 10 so the
        // object keyframes 60, 180 and 270 land on exact output frame indices.
        for (duration, fps) in [
            (1.0_f64, 60_u32),
            (2.5, 24),
            (3.0, 30),
            (5.0, 24),
            (5.0, 30),
            (7.5, 60),
            (10.0, 30),
        ] {
            let n = (duration * f64::from(fps)).round() as u64;
            assert_eq!(
                n % 10,
                0,
                "fixture {duration}s@{fps}fps must give exact keyframes"
            );
            let at = |idx: u64| idx as f64 / f64::from(fps);
            let object = |idx: u64| intro_object_seconds(at(idx), duration);

            // Object frame 270 (exit fade start) -> output frame 0.9 N.
            let exit_start = 9 * n / 10;
            assert!(
                intro_exit_opacity(object(exit_start)) >= 1.0 - 1e-9,
                "{duration}s@{fps}"
            );
            assert!(
                intro_exit_opacity(object(exit_start + 1)) < 1.0 - 1e-6,
                "{duration}s@{fps}"
            );
            // Object frame 299 (exit end) is reached by the last intro frame.
            assert_eq!(intro_exit_opacity(object(n)), 0.0, "{duration}s@{fps}");

            // Object frame 60 (sweep #1 start) -> output frame N/5.
            let sweep1 = n / 5;
            assert_eq!(
                intro_sweep_y_offset(object(sweep1 - 1)),
                None,
                "{duration}s@{fps}"
            );
            let start = intro_sweep_y_offset(object(sweep1)).expect("sweep #1 start");
            assert!((start - 1500.0).abs() < 1e-6, "{duration}s@{fps}");

            // Object frame 180 (sweep #2 start) -> output frame 3N/5.
            let sweep2 = 3 * n / 5;
            // Just before object frame 180 the sweep #1 tail has settled near 0
            // (or is between sweeps); it never jumps back to the 1500 start.
            assert!(
                intro_sweep_y_offset(object(sweep2 - 1)).unwrap_or(0.0) < 100.0,
                "{duration}s@{fps}"
            );
            let start2 = intro_sweep_y_offset(object(sweep2)).expect("sweep #2 start");
            assert!((start2 - 1500.0).abs() < 1e-6, "{duration}s@{fps}");

            // Object frame 59 (black fade-in end) is reached by output frame N/5.
            assert_eq!(intro_black_fade_opacity(object(0)), 1.0);
            assert_eq!(
                intro_black_fade_opacity(object(sweep1)),
                0.0,
                "{duration}s@{fps}"
            );
        }
    }

    #[test]
    fn intro_sweep_and_exit_boundaries_follow_reference_frame_numbers_at_60_fps() {
        // At the 5.0 s reference the mapping is identity, so the object frames
        // match the .object numbers directly: 60, 180, 270, 299.
        assert_eq!(intro_sweep_y_offset(59.0 / 60.0), None);
        assert!((intro_sweep_y_offset(60.0 / 60.0).unwrap() - 1500.0).abs() < 1e-6);
        assert_eq!(intro_sweep_y_offset(179.5 / 60.0), None);
        assert!((intro_sweep_y_offset(180.0 / 60.0).unwrap() - 1500.0).abs() < 1e-6);
        assert_eq!(intro_exit_opacity(270.0 / 60.0), 1.0);
        assert_eq!(intro_exit_opacity(299.0 / 60.0), 0.0);
    }

    #[test]
    fn ap_ending_frame_numbers_match_object_timeline_across_fps() {
        for fps in [24_u32, 30, 60, 120] {
            let fps64 = u64::from(fps);
            // Hold end: object frame 380 -> ceil(380 * fps / 60) output frames.
            assert_eq!(
                ap_ending_hold_frames(fps),
                (380 * fps64 + 59) / 60,
                "fps {fps}"
            );
            // Fade starts strictly after object frame 271 and is complete by 315.
            let first_positive = 271 * fps64 / 60 + 1;
            let complete = (315 * fps64 + 59) / 60;
            let at = |idx: u64| idx as f64 / f64::from(fps);
            assert_eq!(
                ending_black_fade_opacity(at(first_positive - 1)),
                0.0,
                "fps {fps}"
            );
            assert!(
                ending_black_fade_opacity(at(first_positive)) > 0.0,
                "fps {fps}"
            );
            assert!(
                ending_black_fade_opacity(at(complete - 1)) < 1.0,
                "fps {fps}"
            );
            assert_eq!(ending_black_fade_opacity(at(complete)), 1.0, "fps {fps}");
            assert!(complete < ap_ending_hold_frames(fps), "fps {fps}");
        }
        // 60 FPS spot checks against the .object numbers (relative to 3620).
        assert_eq!(ap_ending_hold_frames(60), 380);
        assert_eq!(ending_black_fade_opacity(271.0 / 60.0), 0.0);
        assert_eq!(ending_black_fade_opacity(315.0 / 60.0), 1.0);
    }

    #[test]
    fn ap_ending_timeline_frames_dim_then_black_hold_after_object_end() {
        let (w, h) = (4_usize, 3_usize);
        let len = w * h * 3;
        let frozen = vec![200_u8; len];
        let ap_black = vec![0_u8; len];
        let ap_bright = vec![120_u8; len];
        for fps in [30_u32, 60] {
            let hold = ap_ending_hold_frames(fps);

            // Frame 0 with a black AP source is exactly the 50% dim (200 -> 100).
            let mut first = frozen.clone();
            render_ap_ending_timeline_frame(&mut first, &ap_black, 0, fps, 380.0 / 60.0);
            assert!(
                first.iter().all(|&c| (i32::from(c) - 100).abs() <= 1),
                "fps {fps}"
            );

            // Before the fade starts the bright AP is composited on the dim.
            let mut early = frozen.clone();
            render_ap_ending_timeline_frame(&mut early, &ap_bright, 0, fps, 380.0 / 60.0);
            assert!(early.iter().all(|&c| c > 100), "fps {fps}");

            // Fade is complete before the hold end; from there everything is black.
            let mut last = frozen.clone();
            render_ap_ending_timeline_frame(&mut last, &ap_bright, hold - 1, fps, 380.0 / 60.0);
            assert!(last.iter().all(|&c| c == 0), "fps {fps}");
            let mut hold_frame = frozen.clone();
            render_ap_ending_timeline_frame(&mut hold_frame, &ap_bright, hold, fps, 380.0 / 60.0);
            assert!(hold_frame.iter().all(|&c| c == 0), "fps {fps}");

            // A doubled length stretches the timeline: the reference's black
            // frame now shows the middle of the animation.
            let mut stretched = frozen.clone();
            render_ap_ending_timeline_frame(&mut stretched, &ap_bright, hold, fps, 380.0 / 30.0);
            assert!(stretched.iter().any(|&c| c > 0), "fps {fps}");
        }
    }

    #[test]
    fn unmult_blend_keeps_colour_over_non_black_gameplay() {
        // Black is transparent.
        let mut out = vec![90, 160, 30];
        unmult_blend_rgb24(&mut out, &[0, 0, 0]);
        assert_eq!(out, [90, 160, 30]);
        // alpha = max channel = 200: out = src + dst * 55 / 255.
        let mut out = vec![90, 160, 30];
        unmult_blend_rgb24(&mut out, &[200, 100, 0]);
        assert_eq!(out, [219, 135, 6]);
        // A saturated channel is opaque, so the background does not show
        // through the other channels (Screen would give [255, 160, 30]).
        let mut out = vec![90, 160, 30];
        unmult_blend_rgb24(&mut out, &[255, 0, 0]);
        assert_eq!(out, [255, 0, 0]);
    }

    #[test]
    fn ap_ending_timeline_frame_matches_unmult_formula_exactly() {
        // Frozen gameplay 200 -> 50% dim -> 100; AP pixel [200, 100, 0] has
        // alpha 200, so out = src + dst * 55 / 255 (rounded): 100 * 55 / 255 = 22.
        let frozen = vec![200_u8; 3];
        let ap = vec![200_u8, 100, 0];
        let mut out = frozen.clone();
        render_ap_ending_timeline_frame(&mut out, &ap, 0, 30, 380.0 / 60.0);
        assert_eq!(out, [222, 122, 22]);
        // Screen would give [222, 161, 100]; the green channel must differ.
        assert_ne!(out[1], 161);
    }

    #[test]
    fn four_three_overlay_coordinates_preserve_sixteen_nine_and_scale_correctly() {
        assert!(!is_4_3(1920, 1080));
        assert!(!is_4_3(1280, 720));
        assert!(is_4_3(1440, 1080));
        assert!(is_4_3(1024, 768));

        // 16:9 origin (0, 0) maps to exact center (960, 540).
        let p16 = overlay_to_px(0.0, 0.0, 1920, 1080);
        assert!((p16[0] - 960.0).abs() < 1e-9);
        assert!((p16[1] - 540.0).abs() < 1e-9);

        // 4:3 (1440x1080) origin (0, 0) applies Y=+135 * 0.75 group offset.
        let p43 = overlay_to_px(0.0, 0.0, 1440, 1080);
        assert!((p43[0] - 720.0).abs() < 1e-9);
        assert!((p43[1] - (540.0 + 135.0 * 0.75)).abs() < 1e-9);

        // Intro renders cleanly at 4:3 (1024x768) without panic/overflow.
        let cfg = sample_config();
        let meta = sample_metadata();
        let mut buf = vec![32u8; 1024 * 768 * 3];
        render_intro_frame(&mut buf, 1024, 768, &cfg, &meta, None, 1.5, 5.0);
        assert!(is_non_uniform(&buf));
    }

    #[test]
    fn intro_and_ap_ending_render_distinctly_at_4_3_and_16_9() {
        let cfg = sample_config();
        let meta = sample_metadata();
        let jacket = sample_jacket();

        // 4:3 (1440x1080) intro + AP ending.
        let (w43, h43) = (1440u32, 1080u32);
        let mut intro_43 = vec![36u8; (w43 * h43 * 3) as usize];
        render_intro_frame(
            &mut intro_43,
            w43,
            h43,
            &cfg,
            &meta,
            Some(&jacket),
            1.5,
            5.0,
        );
        assert!(is_non_uniform(&intro_43));

        let base_43 = vec![120u8; (w43 * h43 * 3) as usize];
        let ap_43 = vec![80u8; (w43 * h43 * 3) as usize];
        let mut end_43 = base_43.clone();
        render_ap_ending_frame(&mut end_43, &ap_43, 0.50);
        assert!(end_43[0].abs_diff(121) <= 1);
        assert_ne!(end_43, base_43);

        // 16:9 (1920x1080) intro + AP ending stays unaffected and distinct from 4:3.
        let (w16, h16) = (1920u32, 1080u32);
        let mut intro_16 = vec![36u8; (w16 * h16 * 3) as usize];
        render_intro_frame(
            &mut intro_16,
            w16,
            h16,
            &cfg,
            &meta,
            Some(&jacket),
            1.5,
            5.0,
        );
        assert!(is_non_uniform(&intro_16));
        assert_ne!(intro_16.len(), intro_43.len());

        let base_16 = vec![120u8; (w16 * h16 * 3) as usize];
        let ap_16 = vec![80u8; (w16 * h16 * 3) as usize];
        let mut end_16 = base_16.clone();
        render_ap_ending_frame(&mut end_16, &ap_16, 0.50);
        assert!(end_16[0].abs_diff(121) <= 1);
        assert_ne!(end_16, base_16);
    }

    #[test]
    fn auto_aspect_mode_renders_all_canonical_resolutions_cleanly() {
        let mut cfg = sample_config();
        cfg.aspect_mode = crate::chart_presentation::AspectMode::Auto;
        let meta = sample_metadata();
        let jacket = sample_jacket();

        for (w, h) in [
            (1920u32, 1080u32),
            (1440u32, 1080u32),
            (1920u32, 1200u32),
            (1080u32, 1080u32),
            (2560u32, 1080u32),
            (1080u32, 1920u32),
        ] {
            let layout = effective_overlay_layout(w, h, cfg.aspect_mode);
            assert!(layout.scale.is_finite() && layout.scale > 0.0);
            assert!(layout.offset_y.is_finite() && (0.0..=135.0).contains(&layout.offset_y));
            let mut buf = vec![32u8; (w * h * 3) as usize];
            render_intro_frame(&mut buf, w, h, &cfg, &meta, Some(&jacket), 1.5, 5.0);
            assert!(is_non_uniform(&buf), "auto intro blank at {w}x{h}");
        }
    }
}

#[cfg(test)]
mod ap_ending_transition_tests {
    use super::*;

    /// The reference ending frame, written out from its definition rather than
    /// through the function under test: dim at 50%, unmult, then the fade.
    fn reference_frame(frame_index: u64, fps: u32, total: f64, ap: &[u8], base: &[u8]) -> Vec<u8> {
        let mut rgb = base.to_vec();
        let local = frame_index as f64 / f64::from(fps) * ending_time_scale(total).recip();
        if local >= OVERLAY_ENDING_HOLD_END_SECS - 1e-9 {
            return vec![0; base.len()];
        }
        render_ap_ending_frame(&mut rgb, ap, 0.50);
        fade_rgb24_to_black(&mut rgb, ending_black_fade_opacity(local));
        rgb
    }

    fn frame(transition: f64, index: u64, total: f64, ap: &[u8], base: &[u8]) -> Vec<u8> {
        let mut rgb = base.to_vec();
        render_ap_ending_timeline_frame_with_transition(&mut rgb, ap, index, 30, total, transition);
        rgb
    }

    fn inputs() -> (Vec<u8>, Vec<u8>) {
        let base: Vec<u8> = (0..(16 * 9 * 3)).map(|i| (i * 7 % 251) as u8).collect();
        let ap: Vec<u8> = (0..(16 * 9 * 3)).map(|i| (i * 13 % 253) as u8).collect();
        (base, ap)
    }

    #[test]
    fn zero_transition_keeps_the_reference_bytes() {
        let (base, ap) = inputs();
        let total = 10.28335;
        for index in [0_u64, 1, 15, 60, 150, 250, 300] {
            assert_eq!(
                frame(0.0, index, total, &ap, &base),
                reference_frame(index, 30, total, &ap, &base),
                "frame {index}"
            );
        }
    }

    #[test]
    fn old_profile_without_a_transition_field_is_the_reference() {
        // Profiles written before the transition was honoured omit the field or
        // keep 0; both deserialize to the reference behaviour.
        let omitted: ChartPresentationConfig = serde_json::from_value(
            serde_json::json!({ "results": { "durationSeconds": 10.28335 } }),
        )
        .unwrap();
        assert_eq!(omitted.results.transition_seconds, 0.0);
        let (base, ap) = inputs();
        let t = omitted.results.transition_seconds;
        assert_eq!(
            frame(t, 0, 10.28335, &ap, &base),
            reference_frame(0, 30, 10.28335, &ap, &base)
        );
    }

    #[test]
    fn custom_transition_eases_the_dim_in_then_matches_the_reference() {
        let (base, ap) = inputs();
        let total = 10.28335;
        let first = frame(0.3, 0, total, &ap, &base);
        let reference_first = reference_frame(0, 30, total, &ap, &base);
        assert_ne!(
            first, reference_first,
            "a custom transition must change the first frame"
        );
        // At frame 0 the dim is zero, so the frame is the AP layer alone blended onto the base.
        let mut undimmed = base.clone();
        unmult_blend_rgb24(&mut undimmed, &ap);
        assert_eq!(first, undimmed);
        // Once the transition has elapsed the output equals the reference.
        for index in [9_u64, 10, 20, 60] {
            assert_eq!(
                frame(0.3, index, total, &ap, &base),
                reference_frame(index, 30, total, &ap, &base),
                "frame {index} after the transition"
            );
        }
    }
}
