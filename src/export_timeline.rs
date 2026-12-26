//! Shared Watch, media-source, and output-relative clocks for BGM and future MV.
use crate::offline::FrameRange;
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

pub const AUDIO_RATE: u32 = 44_100;
pub const MIN_PLAYBACK_SPEED: f64 = 1.0 / 128.0;
pub const MAX_PLAYBACK_SPEED: f64 = 128.0;
pub const DEFAULT_PLAYBACK_SPEED: f64 = 1.0;
pub const PLAYBACK_SPEED_PRESETS: [f64; 7] = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0];
pub const LARGE_AUDIO_PCM_WARN_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AudioSpeedMode {
    #[default]
    PreservePitch,
    PitchShift,
    Mute,
}

pub fn validate_playback_speed(speed: f64) -> Result<f64> {
    if !speed.is_finite() || !(MIN_PLAYBACK_SPEED..=MAX_PLAYBACK_SPEED).contains(&speed) {
        bail!(
            "playback speed must be finite and in {MIN_PLAYBACK_SPEED}..={MAX_PLAYBACK_SPEED} (got {speed})"
        );
    }
    Ok(speed)
}

#[inline]
pub fn is_unity_speed(speed: f64) -> bool {
    speed.to_bits() == 1.0_f64.to_bits()
}

pub fn output_frame_count(chart_duration: f64, output_fps: u32, playback_speed: f64) -> u64 {
    if is_unity_speed(playback_speed) {
        (chart_duration * f64::from(output_fps) - 1e-10)
            .ceil()
            .max(0.0) as u64
    } else {
        ((chart_duration * f64::from(output_fps)) / playback_speed - 1e-10)
            .ceil()
            .max(0.0) as u64
    }
}

fn format_filter_number(value: f64) -> String {
    let formatted = format!("{value:.12}");
    let trimmed = formatted.trim_end_matches('0').trim_end_matches('.');
    if trimmed.is_empty() || trimmed == "-0" {
        "0".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Decompose any finite positive playback speed into chained FFmpeg `atempo`
/// stages, each strictly within `[0.5, 2.0]`.
pub fn build_atempo_chain(speed: f64) -> String {
    let mut remaining = speed;
    let mut stages = Vec::new();
    while remaining > 2.0 {
        stages.push("atempo=2".to_owned());
        remaining /= 2.0;
    }
    while remaining < 0.5 {
        stages.push("atempo=0.5".to_owned());
        remaining *= 2.0;
    }
    if (remaining - 1.0).abs() > 1e-12 || stages.is_empty() {
        stages.push(format!("atempo={}", format_filter_number(remaining)));
    }
    stages.join(",")
}

/// Build a pitch-shifting varispeed filter using an exact expression for
/// `asetrate` followed by `aresample` back to `sample_rate`, avoiding integer
/// truncation at extreme slow speeds such as `1/128×`.
pub fn build_varispeed_filter(sample_rate: u32, speed: f64) -> String {
    format!(
        "asetrate={sample_rate}*{},aresample={sample_rate}",
        format_filter_number(speed)
    )
}

/// Map the canonical Sonolus Watch clock onto the source-media clock.
/// `bgmOffset` is defined by the level format as `media = Watch + offset`.
pub(crate) fn watch_to_media_time(watch_time: f64, bgm_offset: f64) -> f64 {
    watch_time + bgm_offset
}

/// Inverse of [`watch_to_media_time`], used when a media timestamp must seek
/// the Watch runtime (for example, selecting a media-timed chart entity).
pub(crate) fn media_to_watch_time(media_time: f64, bgm_offset: f64) -> f64 {
    media_time - bgm_offset
}

pub(crate) fn sample_frames(duration: f64) -> u64 {
    (duration * f64::from(AUDIO_RATE) - 1e-8).ceil().max(0.0) as u64
}

/// Exact nearest-sample index for a cumulative video frame boundary using a
/// rational frame rate `(fps_num, fps_den)`. Prevents cumulative rounding drift
/// across integer (`30/1`, `60/1`) and NTSC fractional (`30000/1001`,
/// `60000/1001`) rates.
pub(crate) fn sample_at_frame(frame: u64, fps_num: u64, fps_den: u64) -> u64 {
    if frame == 0 || fps_num == 0 || fps_den == 0 {
        return 0;
    }
    let num = u128::from(frame) * u128::from(fps_den) * u128::from(AUDIO_RATE)
        + (u128::from(fps_num) / 2);
    (num / u128::from(fps_num)) as u64
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ExportTimeline {
    pub requested_start: f64,
    pub watch_start: f64,
    pub duration: f64,
    pub chart_duration: f64,
    pub media_offset: f64,
    pub audio_sample_frames: u64,
    pub playback_speed: f64,
    pub audio_speed_mode: AudioSpeedMode,
}

impl ExportTimeline {
    /// Preserve the renderer's existing upward alignment to the Watch frame grid.
    pub fn new(requested_start: f64, range: FrameRange, media_offset: f64) -> Result<Self> {
        if !media_offset.is_finite() {
            bail!("media offset must be finite");
        }
        let chart_duration = range.frame_count as f64 / f64::from(range.fps);
        Ok(Self {
            requested_start,
            watch_start: range.start_time(),
            duration: chart_duration,
            chart_duration,
            media_offset,
            audio_sample_frames: sample_frames(chart_duration),
            playback_speed: DEFAULT_PLAYBACK_SPEED,
            audio_speed_mode: AudioSpeedMode::default(),
        })
    }

    pub fn with_playback_speed(self, speed: f64, mode: AudioSpeedMode) -> Result<Self> {
        let speed = validate_playback_speed(speed)?;
        if is_unity_speed(speed) {
            return Ok(Self {
                duration: self.chart_duration,
                audio_sample_frames: sample_frames(self.chart_duration),
                playback_speed: DEFAULT_PLAYBACK_SPEED,
                audio_speed_mode: mode,
                ..self
            });
        }
        let output_duration = self.chart_duration / speed;
        Ok(Self {
            duration: output_duration,
            audio_sample_frames: sample_frames(output_duration),
            playback_speed: speed,
            audio_speed_mode: mode,
            ..self
        })
    }

    pub fn output_to_watch(self, output: f64) -> f64 {
        if is_unity_speed(self.playback_speed) {
            self.watch_start + output
        } else {
            self.watch_start + output * self.playback_speed
        }
    }

    pub fn watch_to_output(self, watch: f64) -> f64 {
        if is_unity_speed(self.playback_speed) {
            watch - self.watch_start
        } else {
            (watch - self.watch_start) / self.playback_speed
        }
    }

    pub fn watch_to_media(self, watch: f64) -> f64 {
        watch_to_media_time(watch, self.media_offset)
    }

    pub fn output_to_media(self, output: f64) -> f64 {
        self.watch_to_media(self.output_to_watch(output))
    }

    pub fn watch_time_for_output_frame(self, output_frame_index: u64, output_fps: u32) -> f64 {
        let watch_end = self.watch_start + self.chart_duration;
        let raw = if is_unity_speed(self.playback_speed) {
            self.watch_start + output_frame_index as f64 / f64::from(output_fps)
        } else {
            self.watch_start
                + (output_frame_index as f64) * self.playback_speed / f64::from(output_fps)
        };
        raw.min(watch_end)
    }

    pub fn projected_audio_pcm_bytes(self) -> u64 {
        if self.audio_speed_mode == AudioSpeedMode::Mute {
            0
        } else {
            self.audio_sample_frames.saturating_mul(4)
        }
    }

    /// Exact sample-domain clipping, real leading/trailing silence, zero-based PTS.
    /// The output is bounded even when the desired interval is outside the source.
    /// At unity speed (`1.0`), returns the exact legacy filter string with zero extra stages.
    pub fn bgm_filter(self) -> String {
        let start = self.output_to_media(0.0);
        let source = (start.max(0.0) * f64::from(AUDIO_RATE)).round() as u64;
        let delay =
            ((-start).max(0.0).min(self.chart_duration) * f64::from(AUDIO_RATE)).round() as u64;
        let chart_count = sample_frames(self.chart_duration);
        let source_end = source + chart_count.saturating_sub(delay);
        let base = format!(
            "aresample={AUDIO_RATE},atrim=start_sample={source}:end_sample={source_end},asetpts=PTS-STARTPTS,adelay={delay}S:all=1,apad=whole_len={chart_count},atrim=end_sample={chart_count},asetpts=N/SR/TB"
        );
        if is_unity_speed(self.playback_speed) {
            return base;
        }
        let count = self.audio_sample_frames;
        match self.audio_speed_mode {
            AudioSpeedMode::PreservePitch => format!(
                "{base},{},atrim=end_sample={count},apad=whole_len={count},asetpts=N/SR/TB",
                build_atempo_chain(self.playback_speed)
            ),
            AudioSpeedMode::PitchShift => format!(
                "{base},{},atrim=end_sample={count},apad=whole_len={count},asetpts=N/SR/TB",
                build_varispeed_filter(AUDIO_RATE, self.playback_speed)
            ),
            AudioSpeedMode::Mute => format!(
                "anullsrc=r={AUDIO_RATE}:cl=stereo,atrim=end_sample={count},asetpts=N/SR/TB"
            ),
        }
    }

    /// FFmpeg audio filter for applying the timeline's speed mode to a mixed SFX stem.
    pub fn sfx_filter(self, output_sample_frames: u64) -> String {
        if is_unity_speed(self.playback_speed) {
            return format!(
                "aresample={AUDIO_RATE},atrim=end_sample={output_sample_frames},apad=whole_len={output_sample_frames},asetpts=N/SR/TB"
            );
        }
        match self.audio_speed_mode {
            AudioSpeedMode::PreservePitch => format!(
                "aresample={AUDIO_RATE},{},atrim=end_sample={output_sample_frames},apad=whole_len={output_sample_frames},asetpts=N/SR/TB",
                build_atempo_chain(self.playback_speed)
            ),
            AudioSpeedMode::PitchShift => format!(
                "aresample={AUDIO_RATE},{},atrim=end_sample={output_sample_frames},apad=whole_len={output_sample_frames},asetpts=N/SR/TB",
                build_varispeed_filter(AUDIO_RATE, self.playback_speed)
            ),
            AudioSpeedMode::Mute => format!(
                "anullsrc=r={AUDIO_RATE}:cl=stereo,atrim=end_sample={output_sample_frames},asetpts=N/SR/TB"
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_at_frame_is_exact_without_cumulative_drift() {
        for (fps_num, fps_den) in [(30, 1), (60, 1), (30_000, 1_001), (60_000, 1_001)] {
            let intro = 90_u64;
            let chart = 3_600_u64;
            let outro = 90_u64;
            let total = intro + chart + outro;
            let s_intro = sample_at_frame(intro, fps_num, fps_den);
            let s_total = sample_at_frame(total, fps_num, fps_den);
            let expected_intro = intro as f64 * fps_den as f64 / fps_num as f64 * AUDIO_RATE as f64;
            let expected_total = total as f64 * fps_den as f64 / fps_num as f64 * AUDIO_RATE as f64;
            assert!(
                (s_intro as f64 - expected_intro).abs() <= 0.5001,
                "intro drift at {fps_num}/{fps_den}: {s_intro} vs {expected_intro}"
            );
            assert!(
                (s_total as f64 - expected_total).abs() <= 0.5001,
                "total drift at {fps_num}/{fps_den}: {s_total} vs {expected_total}"
            );
        }
        assert_eq!(sample_at_frame(90, 30_000, 1_001), 132_432);
        assert_eq!(sample_at_frame(3_780, 30_000, 1_001), 5_562_157);
    }

    const TEST_SPEEDS: [f64; 13] = [
        1.0 / 128.0,
        0.01,
        0.125,
        0.25,
        0.5,
        0.75,
        1.0,
        1.5,
        2.0,
        16.0,
        128.0,
        0.333333,
        1.37,
    ];

    #[test]
    fn one_clock_maps_start_offsets_and_fractional_frame_grid() {
        for (start, offset, media) in [
            (0.0, -1.109, -1.109),
            (0.0, 0.05, 0.05),
            (2.0, -1.109, 0.891),
        ] {
            let t = ExportTimeline::new(start, FrameRange::new(start, 2.0, 12).unwrap(), offset)
                .unwrap();
            assert!((t.output_to_media(0.0) - media).abs() < 1e-10);
            assert_eq!(t.watch_to_output(t.watch_start), 0.0);
            assert_eq!(t.audio_sample_frames, 88_200);
            assert!(is_unity_speed(t.playback_speed));
            assert_eq!(t.audio_speed_mode, AudioSpeedMode::PreservePitch);
            assert_eq!(t.chart_duration, t.duration);
        }
        let t = ExportTimeline::new(1.01, FrameRange::new(1.01, 0.2, 10).unwrap(), 0.0).unwrap();
        assert_eq!(t.watch_start, 1.1);
        assert_eq!(t.audio_sample_frames, 8820);
    }

    #[test]
    fn playback_speed_validation_accepts_bounds_and_rejects_invalid_values() {
        for speed in TEST_SPEEDS {
            assert_eq!(validate_playback_speed(speed).unwrap(), speed);
        }
        for invalid in [
            0.0,
            -1.0,
            MIN_PLAYBACK_SPEED * 0.99,
            MAX_PLAYBACK_SPEED * 1.01,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            assert!(validate_playback_speed(invalid).is_err(), "{invalid:?}");
        }
    }

    #[test]
    fn atempo_chain_decomposes_all_supported_speeds_into_valid_stages() {
        for speed in TEST_SPEEDS {
            let chain = build_atempo_chain(speed);
            let mut product = 1.0_f64;
            for stage in chain.split(',') {
                let value: f64 = stage.strip_prefix("atempo=").unwrap().parse().unwrap();
                assert!(
                    (0.5..=2.0).contains(&value),
                    "stage {stage} out of [0.5, 2.0] for speed {speed}"
                );
                product *= value;
            }
            let rel_err = (product - speed).abs() / speed;
            assert!(
                rel_err < 1e-9,
                "atempo product {product} != {speed} (chain={chain})"
            );
        }
        assert_eq!(build_atempo_chain(128.0).split(',').count(), 7);
        assert_eq!(build_atempo_chain(1.0 / 128.0).split(',').count(), 7);
    }

    #[test]
    fn varispeed_filter_avoids_integer_truncation_at_extreme_slow_speeds() {
        let slow = build_varispeed_filter(AUDIO_RATE, 1.0 / 128.0);
        assert_eq!(slow, "asetrate=44100*0.0078125,aresample=44100");
        let fast = build_varispeed_filter(AUDIO_RATE, 128.0);
        assert_eq!(fast, "asetrate=44100*128,aresample=44100");
        let frac = build_varispeed_filter(AUDIO_RATE, 0.333333);
        assert_eq!(frac, "asetrate=44100*0.333333,aresample=44100");
    }

    #[test]
    fn unity_speed_bgm_filter_has_no_extra_filter_stages() {
        let range = FrameRange::new(0.0, 2.0, 60).unwrap();
        let unity = ExportTimeline::new(0.0, range, -0.5).unwrap();
        let filter = unity.bgm_filter();
        assert!(!filter.contains("atempo"));
        assert!(!filter.contains("asetrate"));
        assert!(!filter.contains("anullsrc"));
        assert!(filter.starts_with("aresample=44100,atrim=start_sample="));
        assert!(filter.ends_with("atrim=end_sample=88200,asetpts=N/SR/TB"));

        let explicit_unity = unity
            .with_playback_speed(1.0, AudioSpeedMode::PitchShift)
            .unwrap();
        assert_eq!(explicit_unity.bgm_filter(), filter);
    }

    #[test]
    fn non_unity_speed_timelines_map_clocks_and_terminate_filters_deterministically() {
        let range = FrameRange::new(1.0, 2.0, 60).unwrap();
        let base = ExportTimeline::new(1.0, range, 0.25).unwrap();
        for speed in TEST_SPEEDS {
            let timeline = base
                .with_playback_speed(speed, AudioSpeedMode::PreservePitch)
                .unwrap();
            let expected_out_duration = base.chart_duration / speed;
            assert!((timeline.duration - expected_out_duration).abs() < 1e-12);
            assert_eq!(
                timeline.audio_sample_frames,
                sample_frames(expected_out_duration)
            );
            assert_eq!(
                output_frame_count(base.chart_duration, 60, speed),
                if is_unity_speed(speed) {
                    120
                } else {
                    ((2.0 * 60.0) / speed - 1e-10).ceil().max(0.0) as u64
                }
            );
            for frac in [0.0, 0.25, 0.5, 1.0] {
                let output = timeline.duration * frac;
                let watch = timeline.output_to_watch(output);
                assert!((timeline.watch_to_output(watch) - output).abs() < 1e-9);
                assert!((timeline.output_to_media(output) - (watch + 0.25)).abs() < 1e-9);
            }
            let last_watch = timeline.watch_time_for_output_frame(1_000_000_000, 60);
            assert_eq!(last_watch, timeline.watch_start + timeline.chart_duration);
            if !is_unity_speed(speed) {
                let count = timeline.audio_sample_frames;
                let suffix =
                    format!("atrim=end_sample={count},apad=whole_len={count},asetpts=N/SR/TB");
                assert!(timeline.bgm_filter().ends_with(&suffix));
                assert!(timeline.sfx_filter(count).ends_with(&suffix));
                assert!(timeline.bgm_filter().contains("atempo="));
                let pitch = base
                    .with_playback_speed(speed, AudioSpeedMode::PitchShift)
                    .unwrap();
                assert!(pitch.bgm_filter().contains("asetrate=44100*"));
                assert!(pitch.bgm_filter().ends_with(&suffix));
                let muted = base
                    .with_playback_speed(speed, AudioSpeedMode::Mute)
                    .unwrap();
                assert_eq!(muted.projected_audio_pcm_bytes(), 0);
                assert!(muted.bgm_filter().starts_with("anullsrc="));
            }
        }
    }

    #[test]
    fn level_media_mapping_is_one_inverse_pair_for_positive_and_negative_offsets() {
        for (watch, offset) in [(0.0, -1.109), (14.45, 0.05), (8.0, 0.0)] {
            let media = watch_to_media_time(watch, offset);
            assert!((media_to_watch_time(media, offset) - watch).abs() < 1e-12);
        }
    }

    #[test]
    fn output_watch_media_clocks_round_trip_across_offset_and_frame_boundaries() {
        // Exercise values on both sides of zero and on the aligned interval's
        // first/last subframe. This catches sign mistakes and accidental use of
        // requested_start instead of the Watch-aligned start.
        for requested_start in [0.003, 0.0, 17.991] {
            for offset in [-3.25, 0.0, 0.125] {
                let range = FrameRange::new(requested_start, 0.25, 120).unwrap();
                let timeline = ExportTimeline::new(requested_start, range, offset).unwrap();
                assert!(timeline.watch_start >= requested_start);
                for output in [0.0, 1.0 / 120.0, timeline.duration - 1.0 / 120.0] {
                    let watch = timeline.output_to_watch(output);
                    assert!((timeline.watch_to_output(watch) - output).abs() < 1e-12);
                    assert!((timeline.output_to_media(output) - (watch + offset)).abs() < 1e-12);
                }
            }
        }
    }

    #[test]
    fn sample_frame_count_is_exact_at_and_just_above_sample_boundaries() {
        for samples in [0_u64, 1, 2, 44_100, 88_201] {
            let exact = f64::from(samples as u32) / f64::from(AUDIO_RATE);
            assert_eq!(sample_frames(exact), samples);
            if samples > 0 {
                let below = (f64::from(samples as u32) - 0.25) / f64::from(AUDIO_RATE);
                assert_eq!(sample_frames(below), samples);
            }
            let above = (f64::from(samples as u32) + 0.25) / f64::from(AUDIO_RATE);
            assert_eq!(sample_frames(above), samples + 1);
        }
    }
}
