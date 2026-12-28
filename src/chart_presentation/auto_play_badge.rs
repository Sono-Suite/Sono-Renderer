//! AUTO-PLAY badge for gameplay frames (NF-06).
//!
//! Opt-in (`ChartPresentationConfig::auto_play_badge`, default off). When off, no
//! function here draws anything, so output stays identical to earlier profiles.
//!
//! Placement and timing follow the Sono-Overlay reference (compatibility
//! research; records are kept in the local TestingSuite workspace). The badge
//! centre is `(744.5, 456.0)` from the frame centre, on a 60 FPS timeline the
//! reference shows at frames 300..4000 (5.0 s to 66.67 s). The EN overlay uses
//! the English badge. The fade is not documented by the reference, so the 0.5 s
//! linear in and out fades are an assumption, and the window is measured from the
//! gameplay timeline start.
//!
//! Wasm-clean: pure data plus the embedded pack PNG, shared by desktop and browser.

use std::sync::{Arc, Mutex};

use crate::chart_presentation::render::{effective_overlay_layout, overlay_to_px_for_mode};
use crate::chart_presentation::AspectMode;
use crate::render_ui::{UiBitmap, UiGpuPlan};

/// Embedded presentation-pack member for the English badge (330x74 at 1080p).
pub const AUTO_PLAY_BADGE_MEMBER: &str = "assets/autolive-en.png";
/// Badge centre in Sono-Overlay object coordinates (origin at frame centre).
pub const AUTO_PLAY_BADGE_CENTER: [f64; 2] = [744.5, 456.0];
/// Badge size in pixels at a 1080 px height (scaled with the output).
pub const AUTO_PLAY_BADGE_SIZE: [f64; 2] = [330.0, 74.0];
/// Reference object window: frames 300..4000 at 60 FPS.
pub const AUTO_PLAY_BADGE_START_SECONDS: f64 = 300.0 / 60.0;
pub const AUTO_PLAY_BADGE_END_SECONDS: f64 = 4000.0 / 60.0;
/// Assumed fade length in and out (seconds); see the module note.
pub const AUTO_PLAY_BADGE_FADE_SECONDS: f64 = 0.5;

/// Badge opacity in `0.0..=1.0` at gameplay time `time` (seconds).
pub fn auto_play_badge_opacity(time: f64) -> f64 {
    if !time.is_finite()
        || time < AUTO_PLAY_BADGE_START_SECONDS
        || time >= AUTO_PLAY_BADGE_END_SECONDS
    {
        return 0.0;
    }
    let fade_in =
        ((time - AUTO_PLAY_BADGE_START_SECONDS) / AUTO_PLAY_BADGE_FADE_SECONDS).clamp(0.0, 1.0);
    let fade_out =
        ((AUTO_PLAY_BADGE_END_SECONDS - time) / AUTO_PLAY_BADGE_FADE_SECONDS).clamp(0.0, 1.0);
    fade_in.min(fade_out)
}

/// Badge centre and drawn size in output pixels for a canvas and aspect mode.
pub fn auto_play_badge_layout(width: u32, height: u32, mode: AspectMode) -> ([f64; 2], [f64; 2]) {
    let center = overlay_to_px_for_mode(
        AUTO_PLAY_BADGE_CENTER[0],
        AUTO_PLAY_BADGE_CENTER[1],
        width,
        height,
        mode,
    );
    let scale = effective_overlay_layout(width, height, mode).scale;
    (
        center,
        [
            AUTO_PLAY_BADGE_SIZE[0] * scale,
            AUTO_PLAY_BADGE_SIZE[1] * scale,
        ],
    )
}

fn decode_badge() -> Option<UiBitmap> {
    let bytes = crate::presentation_assets::read_embedded_pack_member(AUTO_PLAY_BADGE_MEMBER)?;
    let rgba = image::load_from_memory(&bytes).ok()?.to_rgba8();
    Some(UiBitmap {
        width: rgba.width(),
        height: rgba.height(),
        rgba: Arc::new(rgba.into_raw()),
    })
}

/// Decoded badge, cached per presentation-pack generation (wasm can swap packs).
/// Each pack generation leaks one decoded bitmap, matching the chart bitmap cache.
pub(crate) fn badge_bitmap() -> Option<&'static UiBitmap> {
    static SLOT: Mutex<Option<(u64, Option<&'static UiBitmap>)>> = Mutex::new(None);
    let generation = badge_generation();
    let mut guard = SLOT.lock().unwrap_or_else(|error| error.into_inner());
    if let Some((cached, bitmap)) = *guard {
        if cached == generation {
            return bitmap;
        }
    }
    let bitmap = decode_badge().map(|decoded| &*Box::leak(Box::new(decoded)));
    *guard = Some((generation, bitmap));
    bitmap
}

fn badge_generation() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        crate::presentation_assets::chart_members_generation()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        0
    }
}

/// Draw the badge over a gameplay RGB24 frame. No-op when the opacity is zero.
pub fn render_auto_play_badge(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    mode: AspectMode,
    time: f64,
) {
    let opacity = auto_play_badge_opacity(time);
    if opacity <= 0.0 {
        return;
    }
    let Some(bitmap) = badge_bitmap() else {
        return;
    };
    let (center, size) = auto_play_badge_layout(width, height, mode);
    let source = [0, 0, bitmap.width, bitmap.height];
    crate::render_ui::render_watermark_image(
        rgb, width, height, bitmap, source, [255; 4], center, size, 0.0, opacity,
    );
}

/// Append the badge to a GPU UI draw plan. No-op when the opacity is zero.
pub fn append_auto_play_badge_gpu_plan(plan: &mut UiGpuPlan, mode: AspectMode, time: f64) {
    let opacity = auto_play_badge_opacity(time);
    if opacity <= 0.0 {
        return;
    }
    let Some(bitmap) = badge_bitmap() else {
        return;
    };
    let (center, size) = auto_play_badge_layout(plan.width, plan.height, mode);
    let source = [0, 0, bitmap.width, bitmap.height];
    plan.append_watermark_image(bitmap, source, [255; 4], center, size, 0.0, opacity);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_follows_reference_window_with_assumed_fades() {
        assert_eq!(auto_play_badge_opacity(0.0), 0.0);
        assert_eq!(auto_play_badge_opacity(AUTO_PLAY_BADGE_START_SECONDS), 0.0);
        assert!((auto_play_badge_opacity(5.25) - 0.5).abs() < 1e-9);
        assert_eq!(auto_play_badge_opacity(30.0), 1.0);
        let fade_out_point = AUTO_PLAY_BADGE_END_SECONDS - 0.2;
        assert!(
            (auto_play_badge_opacity(fade_out_point) - 0.2 / AUTO_PLAY_BADGE_FADE_SECONDS).abs()
                < 1e-9
        );
        assert_eq!(auto_play_badge_opacity(AUTO_PLAY_BADGE_END_SECONDS), 0.0);
        assert_eq!(auto_play_badge_opacity(f64::NAN), 0.0);
    }

    #[test]
    fn layout_scales_with_output_and_stays_bottom_right() {
        let (center, size) = auto_play_badge_layout(1920, 1080, AspectMode::SixteenNine);
        assert_eq!(size, AUTO_PLAY_BADGE_SIZE);
        assert!((center[0] - (960.0 + 744.5)).abs() < 1e-9);
        assert!((center[1] - (540.0 + 456.0)).abs() < 1e-9);
        let (_, half) = auto_play_badge_layout(960, 540, AspectMode::SixteenNine);
        assert!((half[0] - 165.0).abs() < 1e-9);
    }

    #[test]
    fn badge_draws_only_inside_its_window() {
        let (w, h) = (320u32, 180u32);
        let base = vec![0u8; (w * h * 3) as usize];
        let mut off = base.clone();
        render_auto_play_badge(&mut off, w, h, AspectMode::SixteenNine, 0.0);
        assert_eq!(off, base);
        // The browser build loads pack members at runtime, so the desktop embedded
        // pack is only guaranteed on the desktop test build.
        #[cfg(not(feature = "browser-core"))]
        {
            let mut on = base.clone();
            render_auto_play_badge(&mut on, w, h, AspectMode::SixteenNine, 30.0);
            assert_ne!(
                on, base,
                "badge must draw inside its window when the bitmap loads"
            );
        }
    }
}
