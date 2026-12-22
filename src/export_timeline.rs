//! Shared Watch, media-source, and output-relative clocks for BGM and future MV.
use crate::offline::FrameRange;
use anyhow::{bail, Result};
use serde::Serialize;

pub const AUDIO_RATE: u32 = 44_100;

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
    (duration * f64::from(AUDIO_RATE) - 1e-8).ceil() as u64
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct ExportTimeline {
    pub requested_start: f64,
    pub watch_start: f64,
    pub duration: f64,
    pub media_offset: f64,
    pub audio_sample_frames: u64,
}

impl ExportTimeline {
    /// Preserve the renderer's existing upward alignment to the Watch frame grid.
    pub fn new(requested_start: f64, range: FrameRange, media_offset: f64) -> Result<Self> {
        if !media_offset.is_finite() {
            bail!("media offset must be finite");
        }
        let duration = range.frame_count as f64 / f64::from(range.fps);
        Ok(Self {
            requested_start,
            watch_start: range.start_time(),
            duration,
            media_offset,
            audio_sample_frames: sample_frames(duration),
        })
    }

    pub fn output_to_watch(self, output: f64) -> f64 {
        self.watch_start + output
    }

    pub fn watch_to_output(self, watch: f64) -> f64 {
        watch - self.watch_start
    }

    pub fn watch_to_media(self, watch: f64) -> f64 {
        watch_to_media_time(watch, self.media_offset)
    }

    pub fn output_to_media(self, output: f64) -> f64 {
        self.watch_to_media(self.output_to_watch(output))
    }

    /// Exact sample-domain clipping, real leading/trailing silence, zero-based PTS.
    /// The output is bounded even when the desired interval is outside the source.
    pub fn bgm_filter(self) -> String {
        let start = self.output_to_media(0.0);
        let source = (start.max(0.0) * f64::from(AUDIO_RATE)).round() as u64;
        let delay = ((-start).max(0.0).min(self.duration) * f64::from(AUDIO_RATE)).round() as u64;
        let count = self.audio_sample_frames;
        let source_end = source + count.saturating_sub(delay);
        format!("aresample={AUDIO_RATE},atrim=start_sample={source}:end_sample={source_end},asetpts=PTS-STARTPTS,adelay={delay}S:all=1,apad=whole_len={count},atrim=end_sample={count},asetpts=N/SR/TB")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        }
        let t = ExportTimeline::new(1.01, FrameRange::new(1.01, 0.2, 10).unwrap(), 0.0).unwrap();
        assert_eq!(t.watch_start, 1.1);
        assert_eq!(t.audio_sample_frames, 8820);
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
