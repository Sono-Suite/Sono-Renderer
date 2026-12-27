//! Variable-weight `Noto Sans JP` typography powered by `skrifa` with a
//! deterministic pure-Rust antialiased outline rasterizer (4x vertical
//! supersampled nonzero-winding scanline coverage) and in-memory glyph cache.
//!
//! No CDN, no system fonts, and no pixel-font fallback. Supports Japanese
//! (kanji/hiragana/katakana), Latin, punctuation, and mixed-language metadata.

use skrifa::{
    instance::{LocationRef, Size},
    outline::{DrawSettings, OutlinePen},
    FontRef, MetadataProvider, Tag,
};
use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
    sync::{Mutex, OnceLock},
};

/// Desktop builds embed the font. `wasm32` builds cannot afford the 9.6 MB
/// embed, so they receive the same bytes at runtime via `install_runtime_font`.
#[cfg(not(target_arch = "wasm32"))]
const NOTO_SANS_JP_VF: &[u8] = include_bytes!("../../assets/fonts/NotoSansJP-VF.ttf");
#[cfg(target_arch = "wasm32")]
static RUNTIME_FONT: OnceLock<&'static [u8]> = OnceLock::new();
const SUPERSAMPLE_Y: usize = 4;

pub const MAX_GLYPH_CACHE_ENTRIES: usize = 4096;
pub const MAX_MEASURE_CACHE_ENTRIES: usize = 1024;

/// Hit/miss and occupancy snapshot for typography glyph and measurement caches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TypographyCacheStats {
    pub glyph_entries: usize,
    pub glyph_hits: u64,
    pub glyph_misses: u64,
    pub measure_entries: usize,
    pub measure_hits: u64,
    pub measure_misses: u64,
}

/// Variable `wght` axis presets matching `Sono-Overlay` Rodin NTLG weights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontWeight {
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Black,
}

impl FontWeight {
    pub const fn wght(self) -> f32 {
        match self {
            Self::Medium => 500.0,
            Self::SemiBold => 600.0,
            Self::Bold => 700.0,
            Self::ExtraBold => 800.0,
            Self::Black => 900.0,
        }
    }
}

#[derive(Clone)]
struct CachedGlyph {
    min_x: i32,
    min_y: i32,
    width: usize,
    height: usize,
    advance: f64,
    alpha: Vec<u8>,
}

type GlyphCacheKey = (char, u32, FontWeight);
type MeasureCacheKey = (String, u32, FontWeight);

struct BoundedCache<K, V> {
    map: HashMap<K, V>,
    order: VecDeque<K>,
    max_entries: usize,
    hits: u64,
    misses: u64,
}

impl<K: Eq + Hash + Clone, V> BoundedCache<K, V> {
    fn new(max_entries: usize) -> Self {
        Self {
            map: HashMap::new(),
            order: VecDeque::new(),
            max_entries: max_entries.max(1),
            hits: 0,
            misses: 0,
        }
    }

    fn get(&mut self, key: &K) -> Option<&V> {
        if self.map.contains_key(key) {
            self.hits += 1;
            self.map.get(key)
        } else {
            self.misses += 1;
            None
        }
    }

    fn insert(&mut self, key: K, value: V) {
        if self.map.contains_key(&key) {
            self.map.insert(key, value);
            return;
        }
        while self.map.len() >= self.max_entries {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value);
    }

    fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
        self.hits = 0;
        self.misses = 0;
    }
}

struct TypographyCaches {
    glyphs: BoundedCache<GlyphCacheKey, CachedGlyph>,
    measures: BoundedCache<MeasureCacheKey, f64>,
}

impl TypographyCaches {
    fn new() -> Self {
        Self {
            glyphs: BoundedCache::new(MAX_GLYPH_CACHE_ENTRIES),
            measures: BoundedCache::new(MAX_MEASURE_CACHE_ENTRIES),
        }
    }
}

#[cfg(not(test))]
fn caches() -> &'static Mutex<TypographyCaches> {
    static CACHES: OnceLock<Mutex<TypographyCaches>> = OnceLock::new();
    CACHES.get_or_init(|| Mutex::new(TypographyCaches::new()))
}

/// Test builds give every test thread its own cache. The production cache is
/// process-global, and other unit tests (render, watermark) render text without
/// coordinating with this module's tests, so a shared cache lets their inserts
/// land between `clear_caches()` and the exact `cache_stats()` assertions.
/// The cache logic under test is identical; only the storage scope differs.
#[cfg(test)]
fn caches() -> &'static Mutex<TypographyCaches> {
    thread_local! {
        static CACHES: &'static Mutex<TypographyCaches> =
            Box::leak(Box::new(Mutex::new(TypographyCaches::new())));
    }
    CACHES.with(|caches| *caches)
}

/// Snapshot current typography cache occupancy and hit/miss counters.
pub fn cache_stats() -> TypographyCacheStats {
    let guard = caches().lock().unwrap_or_else(|e| e.into_inner());
    TypographyCacheStats {
        glyph_entries: guard.glyphs.map.len(),
        glyph_hits: guard.glyphs.hits,
        glyph_misses: guard.glyphs.misses,
        measure_entries: guard.measures.map.len(),
        measure_hits: guard.measures.hits,
        measure_misses: guard.measures.misses,
    }
}

/// Clear both glyph and measurement caches and reset hit/miss counters to zero.
pub fn clear_caches() {
    let mut guard = caches().lock().unwrap_or_else(|e| e.into_inner());
    guard.glyphs.clear();
    guard.measures.clear();
}

fn font_bytes() -> Option<&'static [u8]> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        Some(NOTO_SANS_JP_VF)
    }
    #[cfg(target_arch = "wasm32")]
    {
        RUNTIME_FONT.get().copied()
    }
}

/// True when glyphs can be shaped: always on desktop, and on `wasm32` only after
/// `install_runtime_font` has accepted a font.
pub fn font_available() -> bool {
    font_bytes().is_some()
}

/// Install the Noto Sans JP variable font on `wasm32` builds. The bytes are
/// validated as a font; the first accepted font is kept for the process.
#[cfg(target_arch = "wasm32")]
pub fn install_runtime_font(bytes: Vec<u8>) -> Result<(), String> {
    FontRef::new(&bytes).map_err(|error| format!("invalid chart presentation font: {error:?}"))?;
    if RUNTIME_FONT.get().is_none() {
        let _ = RUNTIME_FONT.set(Box::leak(bytes.into_boxed_slice()));
    }
    Ok(())
}

fn parsed_font() -> Option<FontRef<'static>> {
    FontRef::new(font_bytes()?).ok()
}

#[derive(Default)]
struct FlatteningPen {
    segments: Vec<(f64, f64, f64, f64)>,
    start: (f64, f64),
    current: (f64, f64),
    has_contour: bool,
}

impl FlatteningPen {
    fn push_segment(&mut self, p0: (f64, f64), p1: (f64, f64)) {
        if (p1.0 - p0.0).abs() > 1e-6 || (p1.1 - p0.1).abs() > 1e-6 {
            self.segments.push((p0.0, p0.1, p1.0, p1.1));
        }
    }
}

impl OutlinePen for FlatteningPen {
    fn move_to(&mut self, x: f32, y: f32) {
        if self.has_contour {
            self.close();
        }
        // Flip Y from font coordinates (Y-up) to raster coordinates (Y-down).
        let pt = (f64::from(x), -f64::from(y));
        self.start = pt;
        self.current = pt;
        self.has_contour = true;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let pt = (f64::from(x), -f64::from(y));
        self.push_segment(self.current, pt);
        self.current = pt;
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        let p0 = self.current;
        let p1 = (f64::from(cx0), -f64::from(cy0));
        let p2 = (f64::from(x), -f64::from(y));
        let chord =
            ((p1.0 - p0.0).hypot(p1.1 - p0.1) + (p2.0 - p1.0).hypot(p2.1 - p1.1)).clamp(1.0, 200.0);
        let steps = (chord * 0.5).ceil().clamp(4.0, 16.0) as usize;
        let mut prev = p0;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let mt = 1.0 - t;
            let px = mt * mt * p0.0 + 2.0 * mt * t * p1.0 + t * t * p2.0;
            let py = mt * mt * p0.1 + 2.0 * mt * t * p1.1 + t * t * p2.1;
            let next = (px, py);
            self.push_segment(prev, next);
            prev = next;
        }
        self.current = p2;
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        let p0 = self.current;
        let p1 = (f64::from(cx0), -f64::from(cy0));
        let p2 = (f64::from(cx1), -f64::from(cy1));
        let p3 = (f64::from(x), -f64::from(y));
        let chord = ((p1.0 - p0.0).hypot(p1.1 - p0.1)
            + (p2.0 - p1.0).hypot(p2.1 - p1.1)
            + (p3.0 - p2.0).hypot(p3.1 - p2.1))
        .clamp(1.0, 300.0);
        let steps = (chord * 0.5).ceil().clamp(6.0, 20.0) as usize;
        let mut prev = p0;
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let mt = 1.0 - t;
            let mt2 = mt * mt;
            let t2 = t * t;
            let px = mt2 * mt * p0.0 + 3.0 * mt2 * t * p1.0 + 3.0 * mt * t2 * p2.0 + t2 * t * p3.0;
            let py = mt2 * mt * p0.1 + 3.0 * mt2 * t * p1.1 + 3.0 * mt * t2 * p2.1 + t2 * t * p3.1;
            let next = (px, py);
            self.push_segment(prev, next);
            prev = next;
        }
        self.current = p3;
    }

    fn close(&mut self) {
        if self.has_contour {
            self.push_segment(self.current, self.start);
            self.current = self.start;
            self.has_contour = false;
        }
    }
}

fn rasterize_segments(segments: &[(f64, f64, f64, f64)], advance: f64) -> CachedGlyph {
    if segments.is_empty() {
        return CachedGlyph {
            min_x: 0,
            min_y: 0,
            width: 0,
            height: 0,
            advance,
            alpha: Vec::new(),
        };
    }

    let mut fmin_x = f64::INFINITY;
    let mut fmin_y = f64::INFINITY;
    let mut fmax_x = f64::NEG_INFINITY;
    let mut fmax_y = f64::NEG_INFINITY;
    for &(x0, y0, x1, y1) in segments {
        fmin_x = fmin_x.min(x0).min(x1);
        fmin_y = fmin_y.min(y0).min(y1);
        fmax_x = fmax_x.max(x0).max(x1);
        fmax_y = fmax_y.max(y0).max(y1);
    }

    let min_x = fmin_x.floor() as i32 - 1;
    let min_y = fmin_y.floor() as i32 - 1;
    let max_x = fmax_x.ceil() as i32 + 1;
    let max_y = fmax_y.ceil() as i32 + 1;
    let width = (max_x - min_x).max(0) as usize;
    let height = (max_y - min_y).max(0) as usize;
    if width == 0 || height == 0 || width > 2048 || height > 2048 {
        return CachedGlyph {
            min_x: 0,
            min_y: 0,
            width: 0,
            height: 0,
            advance,
            alpha: Vec::new(),
        };
    }

    let mut accum = vec![0.0_f64; width * height];
    let mut crossings: Vec<(f64, i32)> = Vec::with_capacity(32);
    let inv_sub = 1.0 / SUPERSAMPLE_Y as f64;

    for row in 0..height {
        let base_y = f64::from(min_y + row as i32);
        let row_offset = row * width;
        for sub in 0..SUPERSAMPLE_Y {
            let sy = base_y + (sub as f64 + 0.5) * inv_sub;
            crossings.clear();
            for &(x0, y0, x1, y1) in segments {
                let (ya, yb, xa, xb, dir) = if y0 <= y1 {
                    (y0, y1, x0, x1, 1)
                } else {
                    (y1, y0, x1, x0, -1)
                };
                if sy >= ya && sy < yb && (yb - ya) > 1e-12 {
                    let t = (sy - ya) / (yb - ya);
                    let x_int = xa + t * (xb - xa);
                    crossings.push((x_int, dir));
                }
            }
            if crossings.len() < 2 {
                continue;
            }
            crossings.sort_by(|a, b| a.0.total_cmp(&b.0));

            let mut winding = 0_i32;
            let mut span_start = 0.0_f64;
            for &(x_int, dir) in &crossings {
                let prev = winding;
                winding += dir;
                if prev == 0 && winding != 0 {
                    span_start = x_int;
                } else if prev != 0 && winding == 0 {
                    let lx0 = span_start - f64::from(min_x);
                    let lx1 = x_int - f64::from(min_x);
                    if lx1 > lx0 {
                        let px_start = lx0.floor().max(0.0) as usize;
                        let px_end = lx1.ceil().min(width as f64).max(0.0) as usize;
                        for px in px_start..px_end {
                            let cov = (lx1.min((px + 1) as f64) - lx0.max(px as f64)).max(0.0);
                            accum[row_offset + px] += cov * inv_sub;
                        }
                    }
                }
            }
        }
    }

    let alpha = accum
        .into_iter()
        .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect();

    CachedGlyph {
        min_x,
        min_y,
        width,
        height,
        advance,
        alpha,
    }
}

fn glyph_for(ch: char, size_tenths: u32, weight: FontWeight) -> CachedGlyph {
    let key = (ch, size_tenths, weight);
    if let Some(entry) = caches()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .glyphs
        .get(&key)
        .cloned()
    {
        return entry;
    }

    // Without a font nothing is shaped. Return uncached so a later font install is honored.
    let Some(font) = parsed_font() else {
        return CachedGlyph {
            min_x: 0,
            min_y: 0,
            width: 0,
            height: 0,
            advance: f64::from(size_tenths as f32 * 0.1) * 0.5,
            alpha: Vec::new(),
        };
    };
    let size_px = (size_tenths as f32) * 0.1;
    let size = Size::new(size_px);
    let location = font.axes().location([(Tag::new(b"wght"), weight.wght())]);
    let loc_ref = LocationRef::from(&location);
    let gid = font.charmap().map(ch);
    let glyph = if let Some(glyph_id) = gid {
        let advance = font
            .glyph_metrics(size, loc_ref)
            .advance_width(glyph_id)
            .unwrap_or(size_px * 0.5) as f64;
        let mut pen = FlatteningPen::default();
        if let Some(outline) = font.outline_glyphs().get(glyph_id) {
            let _ = outline.draw(DrawSettings::unhinted(size, loc_ref), &mut pen);
            pen.close();
        }
        rasterize_segments(&pen.segments, advance)
    } else {
        CachedGlyph {
            min_x: 0,
            min_y: 0,
            width: 0,
            height: 0,
            advance: f64::from(size_px) * 0.5,
            alpha: Vec::new(),
        }
    };

    caches()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .glyphs
        .insert(key, glyph.clone());
    glyph
}

fn vertical_center_to_baseline(y_center: f64, font_size: f64, weight: FontWeight) -> f64 {
    let Some(font) = parsed_font() else {
        return y_center;
    };
    let size = Size::new(font_size as f32);
    let location = font.axes().location([(Tag::new(b"wght"), weight.wght())]);
    let loc_ref = LocationRef::from(&location);
    let metrics = font.metrics(size, loc_ref);
    let asc = f64::from(metrics.ascent);
    let desc = f64::from(metrics.descent); // negative in font coordinates
    y_center + (asc + desc) * 0.5
}

/// Measure horizontal advance width of `text` in pixels at `font_size` / `weight`.
pub fn measure_text(text: &str, font_size: f64, weight: FontWeight) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() || !font_available() {
        return 0.0;
    }
    let size_tenths = (font_size.max(6.0) * 10.0).round() as u32;
    let key = (trimmed.to_owned(), size_tenths, weight);
    if let Some(&width) = caches()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .measures
        .get(&key)
    {
        return width;
    }
    let width = trimmed
        .chars()
        .map(|ch| glyph_for(ch, size_tenths, weight).advance)
        .sum();
    caches()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .measures
        .insert(key, width);
    width
}

fn blit_glyph(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    glyph: &CachedGlyph,
    pen_x: f64,
    baseline_y: f64,
    color: [u8; 4],
    opacity: f64,
) {
    if glyph.width == 0 || glyph.height == 0 {
        return;
    }
    let base_alpha = (opacity * f64::from(color[3]) / 255.0).clamp(0.0, 1.0);
    if base_alpha <= 0.0 {
        return;
    }
    let origin_x = pen_x.round() as i32 + glyph.min_x;
    let origin_y = baseline_y.round() as i32 + glyph.min_y;
    let stride = (width as usize).saturating_mul(3);
    let w_i32 = width as i32;
    let h_i32 = height as i32;

    for gy in 0..glyph.height {
        let dy = origin_y + gy as i32;
        if dy < 0 || dy >= h_i32 {
            continue;
        }
        let row_dst = (dy as usize).saturating_mul(stride);
        let row_src = gy * glyph.width;
        for gx in 0..glyph.width {
            let cov = glyph.alpha[row_src + gx];
            if cov == 0 {
                continue;
            }
            let dx = origin_x + gx as i32;
            if dx < 0 || dx >= w_i32 {
                continue;
            }
            let a = base_alpha * (f64::from(cov) / 255.0);
            let inv = 1.0 - a;
            let idx = row_dst + (dx as usize) * 3;
            if idx + 2 < rgb.len() {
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
        }
    }
}

/// Draw left-aligned variable-weight `Noto Sans JP` text into an RGB24 buffer.
/// Automatically scales down if wider than `max_width`.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_left(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    weight: FontWeight,
    x: f64,
    y_center: f64,
    max_width: f64,
    opacity: f64,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_width <= 4.0 || opacity <= 0.0 {
        return;
    }
    let mut size = font_size.max(6.0);
    let raw_w = measure_text(trimmed, size, weight);
    if raw_w > max_width && raw_w > 0.0 {
        size = (size * (max_width / raw_w)).max(6.0);
    }
    let size_tenths = (size * 10.0).round() as u32;
    let baseline_y = vertical_center_to_baseline(y_center, size, weight);
    let mut pen_x = x;
    for ch in trimmed.chars() {
        let glyph = glyph_for(ch, size_tenths, weight);
        blit_glyph(
            rgb, width, height, &glyph, pen_x, baseline_y, color, opacity,
        );
        pen_x += glyph.advance;
    }
}

/// Draw horizontally and vertically centered variable-weight `Noto Sans JP` text
/// into an RGB24 buffer. Automatically scales down if wider than `max_width`.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_centered(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    text: &str,
    color: [u8; 4],
    font_size: f64,
    weight: FontWeight,
    x_center: f64,
    y_center: f64,
    max_width: f64,
    opacity: f64,
) {
    let trimmed = text.trim();
    if trimmed.is_empty() || max_width <= 4.0 || opacity <= 0.0 {
        return;
    }
    let mut size = font_size.max(6.0);
    let raw_w = measure_text(trimmed, size, weight);
    if raw_w > max_width && raw_w > 0.0 {
        size = (size * (max_width / raw_w)).max(6.0);
    }
    let final_w = measure_text(trimmed, size, weight);
    let size_tenths = (size * 10.0).round() as u32;
    let baseline_y = vertical_center_to_baseline(y_center, size, weight);
    let mut pen_x = x_center - final_w * 0.5;
    for ch in trimmed.chars() {
        let glyph = glyph_for(ch, size_tenths, weight);
        blit_glyph(
            rgb, width, height, &glyph, pen_x, baseline_y, color, opacity,
        );
        pen_x += glyph.advance;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_antialiased_coverage(rgb: &[u8]) -> bool {
        rgb.chunks_exact(3).any(|px| px[0] > 0 && px[0] < 255)
    }

    fn test_cache_lock() -> std::sync::MutexGuard<'static, ()> {
        static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        LOCK.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn multilingual_and_punctuation_render_antialiased_glyphs() {
        let _serial = test_cache_lock();
        let samples = [
            "千本桜",
            "初音ミク",
            "Baumkuchen x Retry Now",
            "プロジェクトセカイ / MASTER 31!",
            "!※「」",
        ];
        let (w, h) = (640u32, 96u32);
        for sample in samples {
            let mut rgb = vec![0u8; (w * h * 3) as usize];
            draw_text_left(
                &mut rgb,
                w,
                h,
                sample,
                [255, 255, 255, 255],
                36.0,
                FontWeight::ExtraBold,
                16.0,
                48.0,
                608.0,
                1.0,
            );
            assert!(
                rgb.iter().any(|&v| v > 0),
                "expected non-empty pixels for {sample:?}"
            );
            assert!(
                has_antialiased_coverage(&rgb),
                "expected antialiased coverage (0 < alpha < 255) for {sample:?}"
            );
            assert!(measure_text(sample, 36.0, FontWeight::ExtraBold) > 0.0);
        }
    }

    #[test]
    fn extrabold_differs_from_semibold_on_same_glyph() {
        let _serial = test_cache_lock();
        let (w, h) = (96u32, 96u32);
        let mut semi = vec![0u8; (w * h * 3) as usize];
        let mut extra = vec![0u8; (w * h * 3) as usize];
        draw_text_centered(
            &mut semi,
            w,
            h,
            "M",
            [255, 255, 255, 255],
            56.0,
            FontWeight::SemiBold,
            48.0,
            48.0,
            80.0,
            1.0,
        );
        draw_text_centered(
            &mut extra,
            w,
            h,
            "M",
            [255, 255, 255, 255],
            56.0,
            FontWeight::ExtraBold,
            48.0,
            48.0,
            80.0,
            1.0,
        );
        assert_ne!(semi, extra, "wght=800 must differ visually from wght=600");
        let sum_semi: u64 = semi.iter().map(|&v| u64::from(v)).sum();
        let sum_extra: u64 = extra.iter().map(|&v| u64::from(v)).sum();
        assert!(
            sum_extra > sum_semi,
            "ExtraBold ({sum_extra}) should have greater ink coverage than SemiBold ({sum_semi})"
        );
    }

    #[test]
    fn bounded_cache_evicts_fifo_and_respects_max_capacity() {
        let mut cache = BoundedCache::new(3);
        cache.insert(1, "a");
        cache.insert(2, "b");
        cache.insert(3, "c");
        assert_eq!(cache.map.len(), 3);

        // Inserting a 4th distinct key evicts the oldest (1).
        cache.insert(4, "d");
        assert_eq!(cache.map.len(), 3);
        assert_eq!(cache.get(&1), None);
        assert_eq!(cache.get(&2), Some(&"b"));
        assert_eq!(cache.hits, 1);
        assert_eq!(cache.misses, 1);

        // Updating an existing key does not grow the cache or duplicate order entries.
        cache.insert(2, "b2");
        assert_eq!(cache.map.len(), 3);
        assert_eq!(cache.order.len(), 3);
        assert_eq!(cache.get(&2), Some(&"b2"));

        cache.clear();
        assert_eq!(cache.map.len(), 0);
        assert_eq!(cache.order.len(), 0);
        assert_eq!(cache.hits, 0);
        assert_eq!(cache.misses, 0);
    }

    #[test]
    fn global_caches_hit_warm_produce_identical_pixels_and_clear_cleanly() {
        let _serial = test_cache_lock();

        clear_caches();
        assert_eq!(cache_stats(), TypographyCacheStats::default());

        let (w, h) = (320u32, 64u32);
        let text = "CACHE TEST 千本桜!";
        let mut cold = vec![0u8; (w * h * 3) as usize];
        draw_text_left(
            &mut cold,
            w,
            h,
            text,
            [255, 255, 255, 255],
            28.0,
            FontWeight::Bold,
            12.0,
            32.0,
            296.0,
            1.0,
        );
        let after_cold = cache_stats();
        assert!(after_cold.glyph_misses > 0);
        assert!(after_cold.glyph_entries > 0);
        assert!(after_cold.glyph_entries <= MAX_GLYPH_CACHE_ENTRIES);
        assert!(after_cold.measure_misses > 0);
        assert!(after_cold.measure_entries > 0);
        assert!(after_cold.measure_entries <= MAX_MEASURE_CACHE_ENTRIES);

        let mut warm = vec![0u8; (w * h * 3) as usize];
        draw_text_left(
            &mut warm,
            w,
            h,
            text,
            [255, 255, 255, 255],
            28.0,
            FontWeight::Bold,
            12.0,
            32.0,
            296.0,
            1.0,
        );
        let after_warm = cache_stats();
        assert_eq!(cold, warm, "warm cache render must be bit-identical");
        assert!(after_warm.glyph_hits > after_cold.glyph_hits);
        assert!(after_warm.measure_hits > after_cold.measure_hits);
        assert!(after_warm.glyph_entries <= MAX_GLYPH_CACHE_ENTRIES);
        assert!(after_warm.measure_entries <= MAX_MEASURE_CACHE_ENTRIES);

        clear_caches();
        assert_eq!(cache_stats(), TypographyCacheStats::default());
        let mut repop = vec![0u8; (w * h * 3) as usize];
        draw_text_left(
            &mut repop,
            w,
            h,
            text,
            [255, 255, 255, 255],
            28.0,
            FontWeight::Bold,
            12.0,
            32.0,
            296.0,
            1.0,
        );
        assert_eq!(cold, repop);
        assert!(cache_stats().glyph_misses > 0);
    }
}
