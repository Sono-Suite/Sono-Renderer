//! Native replay touch visualization overlay (`wasm32`-compatible).
//!
//! Decodes authentic Sonolus 1.1.5 replay touch input (`playArea` + `touches`)
//! and renders antialiased semi-transparent grey circular outlines with
//! transparent centers. Never fabricates touch points from note locations.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Hard safety cap on decoded replay touch records.
pub const MAX_REPLAY_TOUCH_ENTRIES: usize = 1_000_000;

/// Hard safety cap on decompressed gzipped replay JSON payload size (64 MiB),
/// matching `watch_runtime::replay` against gzip bombs.
const MAX_REPLAY_TOUCH_UNCOMPRESSED_BYTES: usize = 64 * 1024 * 1024;

/// Hard safety cap on the compressed replay touch file read from disk (64 MiB).
const MAX_REPLAY_TOUCH_FILE_BYTES: u64 = 64 * 1024 * 1024;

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
    /// Optional gzip-compressed Sonolus 1.1.5 Replay Data file supplying `playArea` and `touches`.
    /// Read only when `enabled`; omitted from saved configuration when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replay_path: Option<PathBuf>,
}

impl Default for ReplayTouchOverlayConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            opacity: 0.65,
            radius: 28.0,
            thickness: 4.0,
            replay_path: None,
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

    /// True when the overlay composites onto CPU RGB frames. Paths that never
    /// read pixels back to the CPU (realtime GPU preview, direct NVENC) must
    /// step aside so the overlay is not silently dropped. Off by default.
    pub fn requires_rgb_readback(&self) -> bool {
        self.enabled
    }
}

/// Sonolus replay play area (`width` × `height`); touch positions use the same
/// units with the origin at its center and +Y up.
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

/// One visible interval of a replay touch: between two consecutive samples of a
/// stroke, shown at the later sample's position for `start_time <= time < end_time`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayTouch {
    pub start_time: f64,
    pub end_time: f64,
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

/// `Sonolus.Core.Replay.ReplayData+ReplayTouches`: four `Int32[]` arrays.
#[derive(Deserialize)]
struct RawTouches {
    l: Vec<i32>,
    t: Vec<i32>,
    x: Vec<i32>,
    y: Vec<i32>,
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
    /// Layout for 1.1.5, established by compatibility research:
    /// - `l[i]` is the number of samples in stroke `i`;
    /// - `t`, `x`, `y` concatenate the samples of all strokes, delta-encoded
    ///   with the running value reset at the start of each stroke;
    /// - `t` is milliseconds; `x`, `y` are unscaled `playArea` units.
    ///
    /// When `touches` is absent, returns an empty track rather than
    /// synthesizing touches from note locations.
    ///
    /// UNVERIFIED: no genuine client replay file has been decoded, so the JSON
    /// key spelling and the time origin are not confirmed end to end.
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
                Some(PlayArea {
                    width: pa.width,
                    height: pa.height,
                })
            }
            None => None,
        };

        let Some(raw_touches) = raw.touches else {
            return Ok(Self {
                play_area: play_area.unwrap_or_default(),
                touches: Vec::new(),
            });
        };

        let samples = raw_touches.t.len();
        if raw_touches.x.len() != samples || raw_touches.y.len() != samples {
            bail!(
                "replay touches array lengths mismatch: t={}, x={}, y={}",
                samples,
                raw_touches.x.len(),
                raw_touches.y.len()
            );
        }
        if samples > MAX_REPLAY_TOUCH_ENTRIES || raw_touches.l.len() > MAX_REPLAY_TOUCH_ENTRIES {
            bail!(
                "replay contains {samples} touch samples in {} strokes, exceeding MAX_REPLAY_TOUCH_ENTRIES ({MAX_REPLAY_TOUCH_ENTRIES})",
                raw_touches.l.len()
            );
        }
        let mut total = 0usize;
        for (stroke, &len) in raw_touches.l.iter().enumerate() {
            let len = usize::try_from(len)
                .with_context(|| format!("replay touch {stroke} has invalid sample count {len}"))?;
            total = total.saturating_add(len);
        }
        if total != samples {
            bail!("replay touches array lengths mismatch: sum(l)={total}, t={samples}");
        }
        // Positions are meaningless without the area they were recorded in.
        let Some(play_area) = play_area.or((samples == 0).then(PlayArea::default)) else {
            bail!("replay contains touches but no playArea");
        };

        let mut touches = Vec::new();
        let mut offset = 0usize;
        for &len in &raw_touches.l {
            let len = len as usize;
            let (mut t, mut x, mut y) = (0i64, 0i64, 0i64);
            let mut previous = None;
            for i in offset..offset + len {
                t += i64::from(raw_touches.t[i]);
                x += i64::from(raw_touches.x[i]);
                y += i64::from(raw_touches.y[i]);
                let time = t as f64 / 1000.0;
                if let Some(start_time) = previous.replace(time) {
                    touches.push(ReplayTouch {
                        start_time,
                        end_time: time,
                        x: x as f64,
                        y: y as f64,
                    });
                }
            }
            offset += len;
        }

        Ok(Self { play_area, touches })
    }

    /// Return all touches active at `time` (`start_time <= time < end_time`).
    pub fn active_touches_at(&self, time: f64) -> Vec<&ReplayTouch> {
        if !time.is_finite() {
            return Vec::new();
        }
        self.touches
            .iter()
            .filter(|touch| time >= touch.start_time && time < touch.end_time)
            .collect()
    }
}

/// Load the configured replay touch track once for a render session.
///
/// Returns `Ok(None)` without touching the filesystem when the overlay is
/// disabled. When enabled, a replay file must be configured and decodable;
/// touches are never synthesized from note data.
pub fn load_replay_touch_track(
    config: &ReplayTouchOverlayConfig,
) -> Result<Option<ReplayTouchTrack>> {
    if !config.enabled {
        return Ok(None);
    }
    let Some(path) = config.replay_path.as_deref() else {
        bail!("replay touch overlay is enabled but no replay file is configured (replayTouch.replayPath)");
    };
    let metadata = std::fs::metadata(path)
        .with_context(|| format!("reading replay touch file {}", path.display()))?;
    if !metadata.is_file() {
        bail!("replay touch path {} is not a file", path.display());
    }
    if metadata.len() > MAX_REPLAY_TOUCH_FILE_BYTES {
        bail!(
            "replay touch file {} exceeds the {MAX_REPLAY_TOUCH_FILE_BYTES}-byte size limit",
            path.display()
        );
    }
    let bytes = std::fs::read(path)
        .with_context(|| format!("reading replay touch file {}", path.display()))?;
    let track = ReplayTouchTrack::from_replay_gzip(&bytes)
        .with_context(|| format!("decoding replay touch file {}", path.display()))?;
    Ok(Some(track))
}

/// Map a Sonolus replay touch coordinate (origin at center, +Y up) into target
/// pixel coordinates (origin at top-left, +Y down).
///
/// As in Sonolus Watch, each axis of `playArea` is stretched independently onto
/// the screen; aspect ratio is not preserved. That the Watch target rect is the
/// whole frame is inferred, not observed.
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
    let px_x = w * 0.5 + touch.x * (w / play_area.width);
    let px_y = h * 0.5 - touch.y * (h / play_area.height);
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
    fn decodes_per_stroke_delta_samples_and_handles_missing_touches() {
        // SYNTHETIC FIXTURE: two strokes of 3 and 2 samples; deltas restart per stroke.
        let json = br#"{
            "playArea": { "width": 1600, "height": 900 },
            "touches": {
                "l": [3, 2],
                "t": [1000, 16, 17, 1010, 500],
                "x": [-200, 400, -100, 50, 5],
                "y": [150, -300, 50, -20, 0]
            }
        }"#;
        let track = ReplayTouchTrack::from_replay_json(json).unwrap();
        let interval = |start_time, end_time, x, y| ReplayTouch {
            start_time,
            end_time,
            x,
            y,
        };
        assert_eq!(
            track.touches,
            vec![
                interval(1.0, 1.016, 200.0, -150.0),
                interval(1.016, 1.033, 100.0, -100.0),
                interval(1.01, 1.51, 55.0, -20.0),
            ]
        );

        // Missing touches yields empty track (never fabricates from notes).
        let empty =
            ReplayTouchTrack::from_replay_json(br#"{"playArea":{"width":16,"height":9}}"#).unwrap();
        assert!(empty.touches.is_empty());

        // A single-sample stroke has no interval and is never shown.
        let single =
            br#"{"playArea":{"width":16,"height":9},"touches":{"l":[1],"t":[5],"x":[0],"y":[0]}}"#;
        assert!(ReplayTouchTrack::from_replay_json(single)
            .unwrap()
            .touches
            .is_empty());

        for bad in [
            // sum(l) disagrees with the sample arrays
            r#"{"playArea":{"width":16,"height":9},"touches":{"l":[2],"t":[1],"x":[0],"y":[0]}}"#,
            // sample arrays disagree with each other
            r#"{"playArea":{"width":16,"height":9},"touches":{"l":[1],"t":[1,2],"x":[0],"y":[0]}}"#,
            // negative count
            r#"{"playArea":{"width":16,"height":9},"touches":{"l":[-1],"t":[],"x":[],"y":[]}}"#,
            // not Int32
            r#"{"playArea":{"width":16,"height":9},"touches":{"l":[1],"t":[1.5],"x":[0],"y":[0]}}"#,
            // touches without the area they were recorded in
            r#"{"touches":{"l":[1],"t":[1],"x":[0],"y":[0]}}"#,
        ] {
            assert!(
                ReplayTouchTrack::from_replay_json(bad.as_bytes()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn active_touches_respect_boundaries_simultaneity_and_seeking() {
        let track = ReplayTouchTrack {
            play_area: PlayArea::default(),
            touches: vec![
                ReplayTouch {
                    start_time: 1.0,
                    end_time: 1.25,
                    x: -1.0,
                    y: 0.0,
                },
                ReplayTouch {
                    start_time: 1.0,
                    end_time: 1.5,
                    x: 1.0,
                    y: 0.0,
                },
            ],
        };

        assert_eq!(track.active_touches_at(0.99).len(), 0);
        assert_eq!(track.active_touches_at(1.0).len(), 2); // exact start inclusive
        assert_eq!(track.active_touches_at(1.249).len(), 2);
        assert_eq!(track.active_touches_at(1.25).len(), 1); // end is exclusive
        assert_eq!(track.active_touches_at(1.499).len(), 1);
        assert_eq!(track.active_touches_at(1.5).len(), 0);
        // Seek backward reproduces identical state.
        assert_eq!(track.active_touches_at(1.0).len(), 2);
    }

    #[test]
    fn maps_play_area_onto_the_frame_per_axis() {
        let pa = PlayArea {
            width: 16.0,
            height: 9.0,
        };
        let center = ReplayTouch {
            start_time: 0.0,
            end_time: 0.1,
            x: 0.0,
            y: 0.0,
        };
        assert_eq!(map_touch_to_px(&center, pa, 1920, 1080), [960.0, 540.0]);

        // +Y up in playArea maps to smaller pixel Y (top half).
        let top_right = ReplayTouch {
            start_time: 0.0,
            end_time: 0.1,
            x: 8.0,
            y: 4.5,
        };
        assert_eq!(map_touch_to_px(&top_right, pa, 1920, 1080), [1920.0, 0.0]);

        // A differently shaped frame stretches each axis independently.
        assert_eq!(map_touch_to_px(&top_right, pa, 800, 800), [800.0, 0.0]);
    }

    #[test]
    fn render_is_strict_noop_when_disabled_or_zero_opacity() {
        let track = ReplayTouchTrack {
            play_area: PlayArea::default(),
            touches: vec![ReplayTouch {
                start_time: 0.0,
                end_time: 1.0,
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
                end_time: 1.5,
                x: 0.0,
                y: 0.0,
            }],
        };
        let cfg = ReplayTouchOverlayConfig {
            enabled: true,
            opacity: 0.65,
            radius: 28.0,
            thickness: 4.0,
            replay_path: None,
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
                "l": [2],
                "t": [1000, 500],
                "x": [-2, 4],
                "y": [1, -2]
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

    #[test]
    fn replay_touch_loader_is_noop_when_disabled_and_errors_when_misconfigured() {
        // Disabled: the configured path is never read, even when it does not exist.
        let disabled = ReplayTouchOverlayConfig {
            replay_path: Some(std::path::PathBuf::from("no-such-dir/replay.json.gz")),
            ..Default::default()
        };
        assert!(load_replay_touch_track(&disabled).unwrap().is_none());

        // Enabled without a path is an explicit error, not a silent no-op.
        let no_path = ReplayTouchOverlayConfig {
            enabled: true,
            ..Default::default()
        };
        let err = load_replay_touch_track(&no_path).unwrap_err();
        assert!(err.to_string().contains("no replay file is configured"));

        // Enabled with a missing file fails and names the path.
        let missing = ReplayTouchOverlayConfig {
            enabled: true,
            replay_path: Some(std::path::PathBuf::from("no-such-dir/replay.json.gz")),
            ..Default::default()
        };
        let err = load_replay_touch_track(&missing).unwrap_err();
        assert!(format!("{err:#}").contains("no-such-dir/replay.json.gz"));
    }

    #[test]
    fn replay_touch_loader_decodes_synthetic_gzip_file_and_rejects_corrupt_file() {
        // SYNTHETIC FIXTURE (not captured from Sonolus): exercises the file loader only.
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write;

        let dir = std::env::temp_dir();
        let good_path = dir.join(format!(
            "sono-replay-touch-ok-{}.json.gz",
            std::process::id()
        ));
        let bad_path = dir.join(format!(
            "sono-replay-touch-bad-{}.json.gz",
            std::process::id()
        ));

        let raw = br#"{"playArea":{"width":16.0,"height":9.0},"touches":{"l":[2],"t":[1000,250],"x":[-2,0],"y":[1,0]}}"#;
        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(raw).unwrap();
        std::fs::write(&good_path, encoder.finish().unwrap()).unwrap();
        std::fs::write(&bad_path, b"not gzip").unwrap();

        let enabled = |path: &std::path::PathBuf| ReplayTouchOverlayConfig {
            enabled: true,
            replay_path: Some(path.clone()),
            ..Default::default()
        };
        let track = load_replay_touch_track(&enabled(&good_path))
            .unwrap()
            .unwrap();
        assert_eq!(track.touches.len(), 1);
        assert_eq!(track.touches[0].start_time, 1.0);
        let err = load_replay_touch_track(&enabled(&bad_path)).unwrap_err();
        assert!(format!("{err:#}").contains("decoding replay touch file"));

        let _ = std::fs::remove_file(&good_path);
        let _ = std::fs::remove_file(&bad_path);
    }

    #[test]
    fn replay_touch_config_omits_path_when_unset_and_roundtrips_when_set() {
        let default_json = serde_json::to_value(ReplayTouchOverlayConfig::default()).unwrap();
        assert!(default_json.get("replayPath").is_none());
        let legacy: ReplayTouchOverlayConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy, ReplayTouchOverlayConfig::default());

        let with_path = ReplayTouchOverlayConfig {
            replay_path: Some(std::path::PathBuf::from("replay.json.gz")),
            ..Default::default()
        };
        let json = serde_json::to_string(&with_path).unwrap();
        assert!(json.contains("\"replayPath\":\"replay.json.gz\""));
        let back: ReplayTouchOverlayConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(back, with_path);
    }

    /// SYNTHETIC FIXTURE (not captured from Sonolus): one stroke of three samples
    /// at 0 ms, 500 ms and 1000 ms with x deltas 0, 4, 4.
    const SYNTHETIC_TOUCH_JSON: &[u8] = br#"{"playArea":{"width":16.0,"height":9.0},"touches":{"l":[3],"t":[0,500,500],"x":[0,4,4],"y":[0,0,0]}}"#;

    fn fnv1a(bytes: &[u8]) -> u64 {
        bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &b| {
            (hash ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
        })
    }

    #[test]
    fn synthetic_replay_decodes_to_expected_intervals_and_gzip_matches_json() {
        use flate2::{write::GzEncoder, Compression};
        use std::io::Write;

        let track = ReplayTouchTrack::from_replay_json(SYNTHETIC_TOUCH_JSON).unwrap();
        assert_eq!(
            track.touches,
            vec![
                ReplayTouch {
                    start_time: 0.0,
                    end_time: 0.5,
                    x: 4.0,
                    y: 0.0
                },
                ReplayTouch {
                    start_time: 0.5,
                    end_time: 1.0,
                    x: 8.0,
                    y: 0.0
                },
            ]
        );
        assert_eq!(track.active_touches_at(0.25).len(), 1);
        assert_eq!(track.active_touches_at(1.0).len(), 0);

        let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
        encoder.write_all(SYNTHETIC_TOUCH_JSON).unwrap();
        let gz = encoder.finish().unwrap();
        assert_eq!(ReplayTouchTrack::from_replay_gzip(&gz).unwrap(), track);
    }

    #[test]
    fn synthetic_replay_overlay_changes_pixels_only_when_enabled_and_active() {
        let track = ReplayTouchTrack::from_replay_json(SYNTHETIC_TOUCH_JSON).unwrap();
        let (width, height) = (64u32, 36u32);
        let baseline = vec![0u8; (width * height * 3) as usize];
        let pixel = |buf: &[u8], x: usize, y: usize| {
            let idx = (y * width as usize + x) * 3;
            [buf[idx], buf[idx + 1], buf[idx + 2]]
        };

        // Off: the overlay is a strict no-op, so the output hash is unchanged.
        let off = ReplayTouchOverlayConfig::default();
        let mut off_buf = baseline.clone();
        render_replay_touches_rgb24(&mut off_buf, width, height, &track, 0.25, &off);
        assert_eq!(fnv1a(&off_buf), fnv1a(&baseline));

        // On, but no touch active at t = 2.0 s: still identical.
        let on = ReplayTouchOverlayConfig {
            enabled: true,
            opacity: 1.0,
            radius: 6.0,
            thickness: 2.0,
            replay_path: None,
        };
        let mut idle_buf = baseline.clone();
        render_replay_touches_rgb24(&mut idle_buf, width, height, &track, 2.0, &on);
        assert_eq!(fnv1a(&idle_buf), fnv1a(&baseline));

        // On with an active touch at x = 4 (px 48, y 18): the ring is drawn, the centre is not.
        let mut buf = baseline.clone();
        render_replay_touches_rgb24(&mut buf, width, height, &track, 0.25, &on);
        assert_ne!(fnv1a(&buf), fnv1a(&baseline));
        assert_eq!(pixel(&buf, 53, 18), [192, 192, 192]);
        assert_eq!(pixel(&buf, 48, 18), [0, 0, 0]);

        // Requires RGB readback only when enabled.
        assert!(!off.requires_rgb_readback());
        assert!(on.requires_rgb_readback());
    }
}
