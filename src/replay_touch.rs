//! Native replay touch visualization overlay (`wasm32`-compatible).
//!
//! Decodes authentic Sonolus 1.1.5 replay touch input (`playArea` + `touches`)
//! and renders antialiased semi-transparent grey circular outlines with
//! transparent centers. Never fabricates touch points from note locations.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

/// Hard safety cap on decoded replay touch records.
pub const MAX_REPLAY_TOUCH_ENTRIES: usize = 1_000_000;

/// Hard safety cap on decompressed gzipped replay JSON payload size (64 MiB),
/// matching `watch_runtime::replay` against gzip bombs.
const MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;

/// Grey outline RGB color used for rendered replay touch rings.
const TOUCH_RING_COLOR: [u8; 3] = [192, 192, 192];

/// Visual configuration for the optional replay touch overlay.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplayTouchOverlayConfig {
    pub enabled: bool,
    pub opacity: f64,
    pub radius: f64,
    pub thickness: f64,
}

impl Default for ReplayTouchOverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            opacity: 0.65,
            radius: 28.0,
            thickness: 4.0,
        }
    }
}

impl ReplayTouchOverlayConfig {
    /// Validate overlay settings before rendering.
    pub fn validate(&self) -> Result<()> {
        if !self.opacity.is_finite() || !(0.0..=1.0).contains(&self.opacity) {
            bail!(
                "replay touch overlay opacity must be finite and within [0.0, 1.0], got {}",
                self.opacity
            );
        }
        if !self.radius.is_finite() || self.radius <= 0.0 || self.radius > 1024.0 {
            bail!(
                "replay touch overlay radius must be finite and within (0.0, 1024.0], got {}",
                self.radius
            );
        }
        if !self.thickness.is_finite() || self.thickness <= 0.0 || self.thickness > 256.0 {
            bail!(
                "replay touch overlay thickness must be finite and within (0.0, 256.0], got {}",
                self.thickness
            );
        }
        Ok(())
    }
}

/// Sonolus replay coordinate space (`width` × `height`, origin at center, +Y up).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlayArea {
    pub width: f64,
    pub height: f64,
}

impl Default for PlayArea {
    fn default() -> Self {
        Self {
            width: 16.0,
            height: 9.0,
        }
    }
}

/// A single decoded Sonolus replay touch sample.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayTouch {
    pub start_time: f64,
    pub lifetime: f64,
    pub x: f64,
    pub y: f64,
}

/// Decoded replay touch timeline paired with its source [`PlayArea`].
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplayTouchTrack {
    pub play_area: PlayArea,
    pub touches: Vec<ReplayTouch>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawReplayData {
    #[serde(default)]
    play_area: Option<RawPlayArea>,
    #[serde(default)]
    touches: Option<RawTouches>,
}

#[derive(Deserialize)]
struct RawPlayArea {
    width: f64,
    height: f64,
}

#[derive(Deserialize)]
struct RawTouches {
    l: Vec<f64>,
    t: Vec<f64>,
    x: Vec<f64>,
    y: Vec<f64>,
}

impl ReplayTouchTrack {
    /// Decode gzip-compressed Sonolus 1.1.5 Replay Data JSON (`playArea` + `touches`).
    /// Decompression is bounded against gzip bombs via
    /// `MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES`.
    pub fn from_replay_gzip(bytes: &[u8]) -> Result<Self> {
        use std::io::Read;
        if !bytes.starts_with(&[0x1f, 0x8b]) {
            bail!("replay touch data must be gzip-compressed JSON");
        }
        let mut decoder = flate2::read::GzDecoder::new(bytes);
        let mut json = Vec::new();
        decoder
            .by_ref()
            .take((MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES as u64) + 1)
            .read_to_end(&mut json)
            .context("decompressing Sonolus replay JSON")?;
        if json.len() > MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES {
            bail!(
                "decompressed replay touch JSON exceeds {MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES}-byte safety limit"
            );
        }
        Self::from_replay_json(&json)
    }

    /// Decode Sonolus 1.1.5 Replay Data JSON (`playArea` + `touches`).
    ///
    /// In Sonolus Replay Data, `t`, `x`, and `y` are delta-encoded and `l` is
    /// the raw touch lifetime in seconds. When `touches` is absent, returns an
    /// empty track rather than synthesizing touches from note locations.
    pub fn from_replay_json(bytes: &[u8]) -> Result<Self> {
        let raw: RawReplayData =
            serde_json::from_slice(bytes).context("decoding Sonolus replay JSON")?;
        let play_area = match raw.play_area {
            Some(pa) => {
                if !pa.width.is_finite()
                    || !pa.height.is_finite()
                    || pa.width <= 0.0
                    || pa.height <= 0.0
                {
                    bail!(
                        "replay playArea dimensions must be finite and positive, got {}x{}",
                        pa.width,
                        pa.height
                    );
                }
                PlayArea {
                    width: pa.width,
                    height: pa.height,
                }
            }
            None => PlayArea::default(),
        };

        let Some(raw_touches) = raw.touches else {
            return Ok(Self {
                play_area,
                touches: Vec::new(),
            });
        };

        let count = raw_touches.l.len();
        if raw_touches.t.len() != count
            || raw_touches.x.len() != count
            || raw_touches.y.len() != count
        {
            bail!(
                "replay touches array lengths mismatch: l={}, t={}, x={}, y={}",
                raw_touches.l.len(),
                raw_touches.t.len(),
                raw_touches.x.len(),
                raw_touches.y.len()
            );
        }
        if count > MAX_REPLAY_TOUCH_ENTRIES {
            bail!(
                "replay contains {count} touch entries, exceeding MAX_REPLAY_TOUCH_ENTRIES ({MAX_REPLAY_TOUCH_ENTRIES})"
            );
        }

        let mut touches = Vec::with_capacity(count);
        let mut t = 0.0;
        let mut x = 0.0;
        let mut y = 0.0;
        for i in 0..count {
            let lifetime = raw_touches.l[i];
            let dt = raw_touches.t[i];
            let dx = raw_touches.x[i];
            let dy = raw_touches.y[i];
            if !lifetime.is_finite() || lifetime < 0.0 {
                bail!("replay touch {i} has invalid lifetime {lifetime}");
            }
            if !dt.is_finite() || !dx.is_finite() || !dy.is_finite() {
                bail!("replay touch {i} contains a non-finite delta");
            }
            t += dt;
            x += dx;
            y += dy;
            if !t.is_finite() || !x.is_finite() || !y.is_finite() {
                bail!("replay touch {i} delta accumulation overflowed");
            }
            touches.push(ReplayTouch {
                start_time: t,
                lifetime,
                x,
                y,
            });
        }

        Ok(Self { play_area, touches })
    }

    /// Return all touches active at `time` (`start_time <= time <= start_time + lifetime`).
    pub fn active_touches_at(&self, time: f64) -> Vec<&ReplayTouch> {
        if !time.is_finite() {
            return Vec::new();
        }
        self.touches
            .iter()
            .filter(|touch| time >= touch.start_time && time <= touch.start_time + touch.lifetime)
            .collect()
    }
}

/// Map a Sonolus replay touch coordinate (origin at center, +Y up) into target
/// pixel coordinates (origin at top-left, +Y down) using centered
/// aspect-ratio-preserving scaling.
pub fn map_touch_to_px(
    touch: &ReplayTouch,
    play_area: PlayArea,
    width: u32,
    height: u32,
) -> [f64; 2] {
    if width == 0
        || height == 0
        || !play_area.width.is_finite()
        || !play_area.height.is_finite()
        || play_area.width <= 0.0
        || play_area.height <= 0.0
    {
        return [0.0, 0.0];
    }
    let w = f64::from(width);
    let h = f64::from(height);
    let scale = (w / play_area.width).min(h / play_area.height);
    let px_x = w * 0.5 + touch.x * scale;
    let px_y = h * 0.5 - touch.y * scale;
    [px_x, px_y]
}

/// Composite antialiased semi-transparent grey circular outlines with
/// transparent centers for all touches active at `time`.
///
/// Strict no-op when `!config.enabled` or `config.opacity <= 0.0`.
pub fn render_replay_touches_rgb24(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    track: &ReplayTouchTrack,
    time: f64,
    config: &ReplayTouchOverlayConfig,
) {
    if !config.enabled || config.opacity <= 0.0 || width == 0 || height == 0 {
        return;
    }
    if config.validate().is_err() {
        return;
    }
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(3);
    if rgb.len() < expected {
        return;
    }

    let active = track.active_touches_at(time);
    if active.is_empty() {
        return;
    }

    let radius = config.radius;
    let half_thickness = config.thickness * 0.5;
    let max_dist = radius + half_thickness + 1.0;
    let w_i64 = i64::from(width);
    let h_i64 = i64::from(height);
    let base_alpha = config.opacity.clamp(0.0, 1.0);

    for touch in active {
        let [cx, cy] = map_touch_to_px(touch, track.play_area, width, height);
        if !cx.is_finite() || !cy.is_finite() {
            continue;
        }
        let min_x = (cx - max_dist).floor().max(0.0) as i64;
        let max_x = (cx + max_dist).ceil().min((w_i64 - 1) as f64) as i64;
        let min_y = (cy - max_dist).floor().max(0.0) as i64;
        let max_y = (cy + max_dist).ceil().min((h_i64 - 1) as f64) as i64;
        if min_x > max_x || min_y > max_y {
            continue;
        }

        for py in min_y..=max_y {
            let dy = (py as f64 + 0.5) - cy;
            let row_offset = (py as usize) * (width as usize) * 3;
            for px in min_x..=max_x {
                let dx = (px as f64 + 0.5) - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                let ring_dist = (dist - radius).abs() - half_thickness;
                // 1px smooth antialiasing ramp at ring inner and outer edges.
                let coverage = (0.5 - ring_dist).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let alpha = base_alpha * coverage;
                let inv = 1.0 - alpha;
                let idx = row_offset + (px as usize) * 3;
                for c in 0..3 {
                    let dst = f64::from(rgb[idx + c]);
                    let src = f64::from(TOUCH_RING_COLOR[c]);
                    rgb[idx + c] = (dst * inv + src * alpha).round().clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_delta_encoded_touches_and_handles_missing_touches() {
        let json = br#"{
            "playArea": { "width": 16.0, "height": 9.0 },
            "touches": {
                "l": [0.25, 0.5, 0.1],
                "t": [1.0, 0.0, 0.5],
                "x": [-2.0, 4.0, -1.0],
                "y": [1.5, -3.0, 0.5]
            }
        }"#;
        let track = ReplayTouchTrack::from_replay_json(json).unwrap();
        assert_eq!(
            track.play_area,
            PlayArea {
                width: 16.0,
                height: 9.0
            }
        );
        assert_eq!(track.touches.len(), 3);
        assert_eq!(
            track.touches[0],
            ReplayTouch {
                start_time: 1.0,
                lifetime: 0.25,
                x: -2.0,
                y: 1.5
            }
        );
        // Simultaneous touch at t=1.0 with accumulated x=2.0, y=-1.5
        assert_eq!(
            track.touches[1],
            ReplayTouch {
                start_time: 1.0,
                lifetime: 0.5,
                x: 2.0,
                y: -1.5
            }
        );
        assert_eq!(
            track.touches[2],
            ReplayTouch {
                start_time: 1.5,
                lifetime: 0.1,
                x: 1.0,
                y: -1.0
            }
        );

        // Missing touches yields empty track (never fabricates from notes).
        let empty =
            ReplayTouchTrack::from_replay_json(br#"{"playArea":{"width":16,"height":9}}"#).unwrap();
        assert!(empty.touches.is_empty());

        // Mismatched lengths are rejected.
        let bad = br#"{"touches":{"l":[0.2],"t":[1.0,2.0],"x":[0.0],"y":[0.0]}}"#;
        assert!(ReplayTouchTrack::from_replay_json(bad).is_err());

        // Invalid lifetime is rejected.
        let neg_life = br#"{"touches":{"l":[-0.1],"t":[1.0],"x":[0.0],"y":[0.0]}}"#;
        assert!(ReplayTouchTrack::from_replay_json(neg_life).is_err());
    }

    #[test]
    fn active_touches_respect_boundaries_simultaneity_and_seeking() {
        let track = ReplayTouchTrack {
            play_area: PlayArea::default(),
            touches: vec![
                ReplayTouch {
                    start_time: 1.0,
                    lifetime: 0.25,
                    x: -1.0,
                    y: 0.0,
                },
                ReplayTouch {
                    start_time: 1.0,
                    lifetime: 0.5,
                    x: 1.0,
                    y: 0.0,
                },
            ],
        };

        assert_eq!(track.active_touches_at(0.99).len(), 0);
        assert_eq!(track.active_touches_at(1.0).len(), 2); // exact start inclusive
        assert_eq!(track.active_touches_at(1.25).len(), 2); // exact end inclusive for first
        assert_eq!(track.active_touches_at(1.26).len(), 1); // only second remains
        assert_eq!(track.active_touches_at(1.5).len(), 1); // exact end inclusive for second
        assert_eq!(track.active_touches_at(1.51).len(), 0);
        // Seek backward reproduces identical state.
        assert_eq!(track.active_touches_at(1.0).len(), 2);
    }

    #[test]
    fn maps_coordinates_with_centered_aspect_ratio_preservation() {
        let pa = PlayArea {
            width: 16.0,
            height: 9.0,
        };
        let center = ReplayTouch {
            start_time: 0.0,
            lifetime: 0.1,
            x: 0.0,
            y: 0.0,
        };
        assert_eq!(map_touch_to_px(&center, pa, 1920, 1080), [960.0, 540.0]);

        // +Y up in playArea maps to smaller pixel Y (top half).
        let top_right = ReplayTouch {
            start_time: 0.0,
            lifetime: 0.1,
            x: 8.0,
            y: 4.5,
        };
        assert_eq!(map_touch_to_px(&top_right, pa, 1920, 1080), [1920.0, 0.0]);

        // Narrower viewport letterboxes vertically (scale limited by width).
        let [px_x, px_y] = map_touch_to_px(&top_right, pa, 800, 800);
        assert!((px_x - 800.0).abs() < 1e-6);
        assert!((px_y - 175.0).abs() < 1e-6);
    }

    #[test]
    fn render_is_strict_noop_when_disabled_or_zero_opacity() {
        let track = ReplayTouchTrack {
            play_area: PlayArea::default(),
            touches: vec![ReplayTouch {
                start_time: 0.0,
                lifetime: 1.0,
                x: 0.0,
                y: 0.0,
            }],
        };
        let base = vec![10u8; 128 * 128 * 3];

        let mut disabled_buf = base.clone();
        render_replay_touches_rgb24(
            &mut disabled_buf,
            128,
            128,
            &track,
            0.5,
            &ReplayTouchOverlayConfig::default(),
        );
        assert_eq!(disabled_buf, base);

        let mut zero_opacity_buf = base.clone();
        let zero_cfg = ReplayTouchOverlayConfig {
            enabled: true,
            opacity: 0.0,
            ..Default::default()
        };
        render_replay_touches_rgb24(&mut zero_opacity_buf, 128, 128, &track, 0.5, &zero_cfg);
        assert_eq!(zero_opacity_buf, base);
    }

    #[test]
    fn renders_antialiased_grey_ring_with_transparent_center() {
        let width = 128u32;
        let height = 128u32;
        let mut rgb = vec![0u8; (width * height * 3) as usize];
        let track = ReplayTouchTrack {
            play_area: PlayArea {
                width: 16.0,
                height: 16.0,
            },
            touches: vec![ReplayTouch {
                start_time: 1.0,
                lifetime: 0.5,
                x: 0.0,
                y: 0.0,
            }],
        };
        let cfg = ReplayTouchOverlayConfig {
            enabled: true,
            opacity: 0.65,
            radius: 28.0,
            thickness: 4.0,
        };
        cfg.validate().unwrap();
        render_replay_touches_rgb24(&mut rgb, width, height, &track, 1.25, &cfg);

        let pixel = |x: u32, y: u32| -> [u8; 3] {
            let idx = ((y * width + x) * 3) as usize;
            [rgb[idx], rgb[idx + 1], rgb[idx + 2]]
        };

        // Center remains completely untouched (transparent center).
        assert_eq!(pixel(64, 64), [0, 0, 0]);
        // Far corner remains completely untouched.
        assert_eq!(pixel(0, 0), [0, 0, 0]);

        // Ring perimeter at radius 28 from center (64, 64) -> (92, 64) is blended grey (~125).
        let on_ring = pixel(92, 64);
        assert_eq!(on_ring[0], on_ring[1]);
        assert_eq!(on_ring[1], on_ring[2]);
        assert!((on_ring[0] as i32 - 125).abs() <= 2, "got {on_ring:?}");

        // Edge pixel exhibits intermediate antialiased blending (0 < val < full ring).
        let has_aa_pixel = (88..=96)
            .map(|x| pixel(x, 64)[0])
            .any(|v| v > 0 && v < on_ring[0]);
        assert!(has_aa_pixel, "expected antialiased edge pixels along ring");
    }

    #[test]
    fn from_replay_gzip_roundtrips_and_rejects_corrupt_input() {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write;

        let raw = br#"{
            "playArea": { "width": 16.0, "height": 9.0 },
            "touches": {
                "l": [0.25, 0.4],
                "t": [1.0, 0.5],
                "x": [-2.0, 4.0],
                "y": [1.0, -2.0]
            }
        }"#;
        let expected = ReplayTouchTrack::from_replay_json(raw).unwrap();

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw).unwrap();
        let gz = encoder.finish().unwrap();

        let decoded = ReplayTouchTrack::from_replay_gzip(&gz).unwrap();
        assert_eq!(decoded, expected);

        // Rejects non-gzip bytes and truncated/corrupted gzip streams.
        assert!(ReplayTouchTrack::from_replay_gzip(raw).is_err());
        assert!(ReplayTouchTrack::from_replay_gzip(&gz[..gz.len() / 2]).is_err());
        assert!(ReplayTouchTrack::from_replay_gzip(b"").is_err());
    }
}
