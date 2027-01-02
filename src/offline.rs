//! Deterministic Watch-frame production for offline rendering.
//! Optional MV snapshots consume canonical media time; encoding stays in video_export.

use crate::{
    formats,
    runtime::DisplayList,
    watch::WatchData,
    watch_runtime::{FrameReport, WatchRuntime},
};
use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;

pub(crate) const MAX_EXPORT_FRAMES: u64 = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameRange {
    pub first_index: u64,
    pub frame_count: u64,
    pub fps: u32,
}

impl FrameRange {
    pub fn new(start_time: f64, duration: f64, fps: u32) -> Result<Self> {
        if !start_time.is_finite() || start_time < 0.0 {
            bail!("segment start time must be finite and nonnegative");
        }
        if !duration.is_finite() || duration <= 0.0 {
            bail!("segment duration must be finite and positive");
        }
        if fps == 0 || fps > 240 {
            bail!("FPS must be in 1..=240");
        }
        let first = (start_time * f64::from(fps)).ceil();
        let count = (duration * f64::from(fps) - 1e-10).ceil();
        if !first.is_finite() || !count.is_finite() || first > u64::MAX as f64 || count < 1.0 {
            bail!("segment frame range is outside supported bounds");
        }
        let first_index = first as u64;
        let frame_count = count as u64;
        first_index
            .checked_add(frame_count)
            .context("segment frame range overflows")?;
        if frame_count > MAX_EXPORT_FRAMES {
            bail!("segment is too long (limit: 1,000,000 frames)");
        }
        Ok(Self {
            first_index,
            frame_count,
            fps,
        })
    }

    pub fn index(self, segment_frame: u64) -> Result<u64> {
        if segment_frame >= self.frame_count {
            bail!("segment frame index is out of range");
        }
        Ok(self.first_index + segment_frame)
    }

    /// Sonolus timeline time for a global video frame index.
    pub fn time(self, global_frame_index: u64) -> f64 {
        global_frame_index as f64 / f64::from(self.fps)
    }

    pub fn start_time(self) -> f64 {
        self.time(self.first_index)
    }
}

/// Map level timeline time to source audio position. Sonolus starts the BGM at
/// `bgmOffset` and derives level time as `audioPosition - bgmOffset`, so the
/// inverse mapping is `sourcePosition = levelTime + bgmOffset`. Negative source
/// positions become leading silence in the exported clip.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize)]
pub struct AudioWindow {
    pub source_start: f64,
    pub leading_silence: f64,
}

pub fn audio_window(level_start: f64, bgm_offset: f64) -> Result<AudioWindow> {
    if !level_start.is_finite() || level_start < 0.0 || !bgm_offset.is_finite() {
        bail!("audio timeline inputs must be finite and level start nonnegative");
    }
    let source_time = crate::export_timeline::watch_to_media_time(level_start, bgm_offset);
    Ok(AudioWindow {
        source_start: source_time.max(0.0),
        leading_silence: (-source_time).max(0.0),
    })
}

pub(crate) const DEFAULT_CHECKPOINT_INTERVAL_FRAMES: u64 = 120;
pub(crate) const DEFAULT_MAX_CHECKPOINTS: usize = 240;
/// Byte budget for the preview checkpoint cache (sized by `approx_bytes`).
pub(crate) const DEFAULT_CHECKPOINT_MAX_BYTES: usize = 256 * 1024 * 1024;
/// Frames the preview steps per background-loading chunk before it polls its
/// command channel again. A command waits for one chunk at most.
pub(crate) const BACKGROUND_LOAD_CHUNK_FRAMES: u64 = 8;

/// Stepper settings that decide which Watch state a frame index produces. A
/// checkpoint is reusable only under the timeline it was captured with. The
/// session frame rate is fixed for a session, so it is not part of the key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct WatchTimelineKey {
    playback_speed_bits: u64,
    watch_start_bits: u64,
    watch_end_bits: Option<u64>,
    max_sim_dt_bits: u64,
}

impl WatchTimelineKey {
    fn of(stepper: &WatchFrameStepper<'_>) -> Self {
        Self {
            playback_speed_bits: stepper.playback_speed.to_bits(),
            watch_start_bits: stepper.watch_start_time.to_bits(),
            watch_end_bits: stepper.watch_end_time.map(f64::to_bits),
            max_sim_dt_bits: stepper.max_sim_dt.to_bits(),
        }
    }
}

/// Deterministic snapshot of the Watch and UI state after `frame_index`.
#[derive(Clone)]
struct WatchFrameCheckpoint {
    frame_index: u64,
    runtime: crate::watch_runtime::WatchRuntimeCheckpoint,
    stepper_last_frame_index: Option<u64>,
    stepper_last_watch_time: Option<f64>,
    timeline: WatchTimelineKey,
    ui_event_index: usize,
    ui_gameplay_state: Option<crate::render_ui::UiGameplayState>,
    /// `runtime.approx_bytes(previous)` against the preceding entry; refreshed whenever the ring changes.
    bytes: usize,
}

/// Evenly spaced ring of deterministic Watch frame checkpoints over everything
/// evaluated so far. Captures happen only at multiples of `interval_frames`.
/// When the ring exceeds its entry or byte budget the interval doubles and
/// entries that no longer lie on it are dropped, so coverage stays uniform
/// across the whole timeline (same policy as `WatchCheckpointStore`).
struct WatchCheckpointCache {
    base_interval_frames: u64,
    interval_frames: u64,
    max_entries: usize,
    max_bytes: usize,
    total_bytes: usize,
    timeline: WatchTimelineKey,
    /// Sorted by `frame_index`, strictly increasing.
    entries: Vec<WatchFrameCheckpoint>,
}

impl WatchCheckpointCache {
    fn new(interval_frames: u64, max_entries: usize) -> Self {
        let interval_frames = interval_frames.max(1);
        Self {
            base_interval_frames: interval_frames,
            interval_frames,
            max_entries: max_entries.max(1),
            max_bytes: DEFAULT_CHECKPOINT_MAX_BYTES,
            total_bytes: 0,
            timeline: WatchTimelineKey {
                playback_speed_bits: crate::export_timeline::DEFAULT_PLAYBACK_SPEED.to_bits(),
                watch_start_bits: 0.0_f64.to_bits(),
                watch_end_bits: None,
                max_sim_dt_bits: (1.0_f64 / 60.0).to_bits(),
            },
            entries: Vec::new(),
        }
    }

    /// Drop every checkpoint captured under a different timeline.
    fn sync_timeline(&mut self, timeline: WatchTimelineKey) {
        if self.timeline != timeline {
            self.clear();
            self.timeline = timeline;
        }
    }

    fn should_capture(&self, frame_index: u64) -> bool {
        frame_index % self.interval_frames == 0
            && self
                .entries
                .binary_search_by_key(&frame_index, |e| e.frame_index)
                .is_err()
    }

    fn insert(&mut self, mut cp: WatchFrameCheckpoint) {
        let Err(position) = self
            .entries
            .binary_search_by_key(&cp.frame_index, |e| e.frame_index)
        else {
            return;
        };
        let previous = position
            .checked_sub(1)
            .map(|index| &self.entries[index].runtime);
        cp.bytes = cp.runtime.approx_bytes(previous);
        if cp.bytes > self.max_bytes {
            return;
        }
        self.entries.insert(position, cp);
        self.recount_bytes();
        while (self.entries.len() > self.max_entries || self.total_bytes > self.max_bytes)
            && self.entries.len() > 1
        {
            self.decimate();
        }
    }

    fn decimate(&mut self) {
        self.interval_frames = self.interval_frames.saturating_mul(2);
        let interval = self.interval_frames;
        self.entries.retain(|e| e.frame_index % interval == 0);
        self.recount_bytes();
    }

    /// Re-measure every entry against its stored predecessor. Storage shared
    /// with the previous entry is charged once, so a neighbour change (insert
    /// or thinning) changes the byte estimate of the entries around it.
    fn recount_bytes(&mut self) {
        let bytes: Vec<usize> = (0..self.entries.len())
            .map(|index| {
                let previous = index.checked_sub(1).map(|prev| &self.entries[prev].runtime);
                self.entries[index].runtime.approx_bytes(previous)
            })
            .collect();
        for (entry, value) in self.entries.iter_mut().zip(bytes.iter()) {
            entry.bytes = *value;
        }
        self.total_bytes = bytes.iter().sum();
    }

    /// Latest retained checkpoint at or before `target_frame`.
    fn nearest_le(&self, target_frame: u64) -> Option<&WatchFrameCheckpoint> {
        let count = self
            .entries
            .partition_point(|e| e.frame_index <= target_frame);
        count.checked_sub(1).map(|index| &self.entries[index])
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
        self.interval_frames = self.base_interval_frames;
    }
}

/// Restore `cp` into the stepper. Returns `false` (stepper untouched) when the
/// checkpoint belongs to another runtime instance or configuration epoch.
fn apply_watch_checkpoint(
    stepper: &mut WatchFrameStepper<'_>,
    cp: &WatchFrameCheckpoint,
) -> Result<bool> {
    if cp.runtime.identity() != stepper.runtime.checkpoint_identity() {
        return Ok(false);
    }
    stepper.runtime.restore_seek_checkpoint(&cp.runtime)?;
    stepper.last_frame_index = cp.stepper_last_frame_index;
    stepper.last_watch_time = cp.stepper_last_watch_time;
    Ok(true)
}

/// UI state that must be restored alongside a Watch checkpoint.
struct RestoredUi {
    ui_event_index: usize,
    ui_gameplay_state: Option<crate::render_ui::UiGameplayState>,
}

enum Positioned {
    /// The stepper is at or before `base`; `Some` carries UI state to restore.
    Ready(Option<RestoredUi>),
    /// The stepper is past `base` and no restore point applies: rebuild.
    NeedsRebuild,
}

/// Move the stepper to a state from which frame `base + 1` can be evaluated,
/// using the best restore point at or before `base`: the dedicated resume point
/// or the cache, whichever is later. A restore is taken when the stepper is
/// past `base` (backward seek) or when the restore point is ahead of the
/// stepper (forward seek). Otherwise the stepper keeps its position. Restores
/// are exact prefix states, so stepping from them equals stepping from zero.
/// The caller steps the remaining frames up to `base`.
fn restore_for_position(
    stepper: &mut WatchFrameStepper<'_>,
    mut cache: Option<&mut WatchCheckpointCache>,
    resume: Option<&WatchFrameCheckpoint>,
    base: u64,
) -> Result<Positioned> {
    let timeline = WatchTimelineKey::of(stepper);
    if let Some(cache) = cache.as_deref_mut() {
        cache.sync_timeline(timeline);
    }
    let last = stepper.last_frame_index;
    if last == Some(base) {
        return Ok(Positioned::Ready(None));
    }
    let must_restore = last.is_some_and(|l| l > base);
    let resume = resume.filter(|r| r.timeline == timeline && r.frame_index <= base);
    let cache_cp = cache
        .as_deref()
        .and_then(|c| c.nearest_le(base))
        .filter(|cp| cp.timeline == timeline);
    let chosen = match (cache_cp, resume) {
        (Some(a), Some(b)) => Some(if b.frame_index >= a.frame_index { b } else { a }),
        (a, b) => a.or(b),
    };
    let worth_restoring =
        chosen.is_some_and(|cp| must_restore || last.is_none_or(|l| cp.frame_index > l));
    let mut restored = None;
    let mut applied = false;
    if worth_restoring {
        if let Some(cp) = chosen {
            applied = apply_watch_checkpoint(stepper, cp)?;
            if applied {
                restored = Some(RestoredUi {
                    ui_event_index: cp.ui_event_index,
                    ui_gameplay_state: cp.ui_gameplay_state.clone(),
                });
            }
        }
    }
    if !applied {
        if must_restore {
            return Ok(Positioned::NeedsRebuild);
        }
        if worth_restoring {
            if let Some(cache) = cache.as_deref_mut() {
                cache.clear();
            }
        }
    }
    Ok(Positioned::Ready(restored))
}

/// Restore the nearest cached checkpoint at or before `target_frame` into the
/// stepper. A checkpoint from another timeline, runtime instance, or runtime
/// configuration epoch is refused: the whole ring is dropped and `None` tells
/// the caller to replay from frame zero.
#[cfg(test)]
fn restore_checkpoint_from_cache(
    stepper: &mut WatchFrameStepper<'_>,
    cache: &mut WatchCheckpointCache,
    target_frame: u64,
) -> Result<Option<WatchFrameCheckpoint>> {
    cache.sync_timeline(WatchTimelineKey::of(stepper));
    let Some(cp) = cache.nearest_le(target_frame).cloned() else {
        return Ok(None);
    };
    if !apply_watch_checkpoint(stepper, &cp)? {
        cache.clear();
        return Ok(None);
    }
    Ok(Some(cp))
}

pub struct FrameSession<'a> {
    stepper: WatchFrameStepper<'a>,
    mv: Option<crate::export_mv::MvDecoder>,
    render: std::sync::Arc<FrameRenderResources>,
    apply_engine_background_rotation: bool,
    profile: bool,
    runtime_construction: std::time::Duration,
    atlas_identity_preparation: std::time::Duration,
    ui_event_index: usize,
    ui_gameplay_state: Option<crate::render_ui::UiGameplayState>,
    particle_scratch: Vec<crate::runtime::ParticleEffectInstance>,
    checkpoints: Option<WatchCheckpointCache>,
    /// Dedicated restore point at the last displayed frame. Separate from the
    /// cache, never evicted by thinning, dropped on clear, rebuild or timeline change.
    resume: Option<WatchFrameCheckpoint>,
}

/// Immutable renderer inputs shared with the render worker. Watch state is
/// intentionally absent: only per-frame snapshots cross the pipeline boundary.
#[derive(Clone)]
pub(crate) struct FrameRenderResources {
    requested_skin_mode: crate::skin_render_mode::SkinRenderModePreference,
    skin_mode: crate::skin_render_mode::SkinRenderMode,
    skin: std::sync::Arc<formats::SkinAssets>,
    skin_atlas_identity: Option<crate::gpu_render::AtlasIdentity>,
    background: Option<formats::BackgroundAssets>,
    has_explicit_background_override: bool,
    background_reference_quad: Option<[[f64; 2]; 4]>,
    background_atlas_identity: Option<crate::gpu_render::AtlasIdentity>,
    bindings: BTreeMap<u32, String>,
    particles: Option<formats::ParticleAssets>,
    particle_atlas_identity: Option<crate::gpu_render::AtlasIdentity>,
    particle_bindings: BTreeMap<i64, String>,
    particles_enabled: bool,
    ui: crate::render_ui::RendererUiConfig,
    watermark: crate::watermark::WatermarkConfig,
    /// AUTO-PLAY badge over gameplay frames (NF-06); set per render from the presentation profile.
    auto_play_badge: Option<crate::chart_presentation::AspectMode>,
    replay_touch_track: Option<crate::replay_touch::ReplayTouchTrack>,
    replay_touch_config: crate::replay_touch::ReplayTouchOverlayConfig,
    ui_segment_start: f64,
    ui_segment_duration: f64,
    width: u32,
    height: u32,
    backend: crate::render::RenderBackend,
    gpu: Option<&'static crate::gpu_render::GpuRenderer>,
}

impl FrameRenderResources {
    pub(crate) fn backend(&self) -> crate::render::RenderBackend {
        self.backend
    }
}

/// Owned frame snapshot. It can be rasterized after the producer advances the
/// Watch runtime to later frames.
#[cfg_attr(test, derive(Clone))]
pub(crate) struct PreparedFrame {
    pub(crate) report: FrameReport,
    mv_frame: Option<std::sync::Arc<crate::export_mv::MvFrame>>,
    mv_enabled: bool,
    apply_engine_background_rotation: bool,
    particle_draws: Option<Vec<crate::particles::ParticleSpriteDraw>>,
    ui_state: crate::render_ui::UiFrameState,
    vm: std::time::Duration,
    preparation: std::time::Duration,
    total_start: Option<std::time::Instant>,
    runtime_construction: std::time::Duration,
    atlas_identity_preparation: std::time::Duration,
}

impl PreparedFrame {
    pub(crate) fn producer_timings(&self) -> (std::time::Duration, std::time::Duration) {
        (self.vm, self.preparation)
    }
}

pub struct RenderedFrame {
    pub mv_media_pts: Option<f64>,
    pub report: FrameReport,
    pub rgb: Vec<u8>,
    pub profile: Option<FrameStageProfile>,
    /// State supplied to the generic gameplay-UI compositor for this frame.
    /// Exposed so diagnostics and regression captures can identify the values
    /// actually rendered without inferring gameplay outcomes from chart data.
    pub ui_state: crate::render_ui::UiFrameState,
}

#[derive(Debug, Clone, Default)]
pub struct FrameStageProfile {
    pub vm: std::time::Duration,
    pub preparation: std::time::Duration,
    pub cpu_render: std::time::Duration,
    pub backend_wall: std::time::Duration,
    pub runtime_ui: std::time::Duration,
    pub total: std::time::Duration,
    pub entities: usize,
    pub skin_draws: usize,
    pub particle_draws: usize,
    pub gpu_encode_submit: std::time::Duration,
    pub gpu_draw_preparation: std::time::Duration,
    pub gpu_render_target_setup: std::time::Duration,
    pub gpu_initial_rgba_conversion: std::time::Duration,
    pub gpu_initial_framebuffer_upload: std::time::Duration,
    pub gpu_atlas_hashing: std::time::Duration,
    pub gpu_atlas_cache_upload: std::time::Duration,
    pub gpu_readback_buffer_setup: std::time::Duration,
    pub gpu_wait_map: std::time::Duration,
    pub framebuffer_unpack: std::time::Duration,
    pub gpu_draw_calls: usize,
    pub atlas_uploads: usize,
    pub readback_bytes: u64,
    pub adapter: Option<String>,
    pub runtime: crate::watch_runtime::FrameRuntimeProfile,
    pub runtime_construction: std::time::Duration,
    pub atlas_identity_preparation: std::time::Duration,
}

pub fn effect_clip_bindings(watch: &WatchData) -> Result<BTreeMap<i64, String>> {
    let values = watch
        .effect
        .get("clips")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData effect bindings have no clips array")?;
    values
        .iter()
        .map(|binding| {
            let id = binding
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .context("effect clip binding has invalid ID")?;
            let name = binding
                .get("name")
                .and_then(serde_json::Value::as_str)
                .context("effect clip binding has no name")?;
            Ok((id, name.to_owned()))
        })
        .collect()
}

pub fn particle_effect_bindings(watch: &WatchData) -> Result<BTreeMap<i64, String>> {
    let values = watch
        .particle
        .get("effects")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData particle bindings have no effects array")?;
    values
        .iter()
        .map(|binding| {
            let id = binding
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .context("particle effect binding has invalid ID")?;
            let name = binding
                .get("name")
                .and_then(serde_json::Value::as_str)
                .context("particle effect binding has no name")?;
            Ok((id, name.to_owned()))
        })
        .collect()
}

/// A stateful, deterministic Watch timeline advanced at one configured rate.
/// Frame index `N` maps to absolute Sonolus time `N/F` at unity speed, or
/// `watch_start_time + N * playback_speed / F` (clamped to `watch_end_time`).
pub struct WatchFrameStepper<'a> {
    runtime: WatchRuntime<'a>,
    fps: u32,
    playback_speed: f64,
    watch_start_time: f64,
    watch_end_time: Option<f64>,
    max_sim_dt: f64,
    last_frame_index: Option<u64>,
    last_watch_time: Option<f64>,
}

impl<'a> WatchFrameStepper<'a> {
    pub fn new(watch: &'a WatchData, level: &formats::LevelData, fps: u32) -> Result<Self> {
        if fps == 0 || fps > 240 {
            bail!("FPS must be in 1..=240");
        }
        Ok(Self {
            runtime: WatchRuntime::new(watch, level)?,
            fps,
            playback_speed: crate::export_timeline::DEFAULT_PLAYBACK_SPEED,
            watch_start_time: 0.0,
            watch_end_time: None,
            max_sim_dt: 1.0 / 60.0,
            last_frame_index: None,
            last_watch_time: None,
        })
    }

    pub(crate) fn set_playback_speed(&mut self, speed: f64) -> Result<()> {
        let speed = crate::export_timeline::validate_playback_speed(speed)?;
        self.playback_speed = speed;
        Ok(())
    }

    pub(crate) fn set_watch_start_time(&mut self, start_time: f64) -> Result<()> {
        if !start_time.is_finite() || start_time < 0.0 {
            bail!("watch start time must be finite and nonnegative");
        }
        self.watch_start_time = start_time;
        Ok(())
    }

    pub(crate) fn set_watch_end_time(&mut self, end_time: Option<f64>) {
        self.watch_end_time = end_time;
    }

    pub(crate) fn set_max_sim_dt(&mut self, max_sim_dt: f64) -> Result<()> {
        if !max_sim_dt.is_finite() || max_sim_dt <= 0.0 {
            bail!("max_sim_dt must be finite and positive");
        }
        self.max_sim_dt = max_sim_dt;
        Ok(())
    }

    pub(crate) fn watch_time_for_frame(&self, frame_index: u64) -> f64 {
        let raw = if crate::export_timeline::is_unity_speed(self.playback_speed) {
            self.watch_start_time + frame_index as f64 / f64::from(self.fps)
        } else {
            self.watch_start_time + (frame_index as f64) * self.playback_speed / f64::from(self.fps)
        };
        match self.watch_end_time {
            Some(end) => raw.min(end),
            None => raw,
        }
    }

    pub fn new_with_engine_options(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        fps: u32,
        overrides: &[(usize, f64)],
    ) -> Result<Self> {
        let mut stepper = Self::new(watch, level, fps)?;
        let runtime = stepper.runtime_mut();
        runtime.bind_engine_rom(rom)?;
        runtime.bind_engine_option_defaults(configuration)?;
        runtime.bind_engine_ui_configuration(configuration)?;
        runtime.hide_engine_drawn_ui();
        runtime.bind_engine_option_overrides(configuration, overrides)?;
        Ok(stepper)
    }

    pub fn runtime_mut(&mut self) -> &mut WatchRuntime<'a> {
        &mut self.runtime
    }

    /// Attach an optional Sonolus Replay Data resource before advancing the
    /// Watch timeline. This affects only replay stream queries.
    pub fn set_replay_data_gzip(&mut self, data: &[u8]) -> Result<()> {
        self.runtime.set_replay_data_gzip(data)
    }

    pub(crate) fn set_execution_mode_with_compile_policy(
        &mut self,
        mode: crate::sono_gcc::WatchExecutionMode,
        compile_on_demand: bool,
    ) {
        self.runtime
            .set_execution_mode_with_compile_policy(mode, compile_on_demand);
    }

    pub(crate) fn set_experimental_mode_enabled(&mut self, enabled: bool) {
        self.runtime.set_experimental_mode_enabled(enabled);
    }

    pub(crate) fn set_watch_compatibility(
        &mut self,
        policy: crate::runtime::WatchCompatibilityPolicy,
        random_seed: u64,
    ) -> Result<()> {
        self.runtime.set_compatibility_policy(policy);
        self.runtime.set_random_seed(random_seed)
    }

    pub(crate) fn set_parallel_updates(
        &mut self,
        enabled: bool,
        worker_count: Option<usize>,
    ) -> Result<()> {
        self.runtime.set_parallel_updates(enabled, worker_count)
    }

    pub fn advance_to(&mut self, frame_index: u64) -> Result<FrameReport> {
        self.advance_to_with_hook(frame_index, &mut |_, _| Ok(()))
    }

    pub(crate) fn advance_to_with_hook(
        &mut self,
        frame_index: u64,
        on_frame: &mut dyn FnMut(u64, &WatchRuntime<'a>) -> Result<()>,
    ) -> Result<FrameReport> {
        if self
            .last_frame_index
            .is_some_and(|previous| frame_index <= previous)
        {
            bail!("Watch frame indices must advance monotonically");
        }
        if self.last_frame_index.is_none() && frame_index > MAX_EXPORT_FRAMES {
            bail!("pre-roll exceeds 1,000,000 frames");
        }
        let start = self.last_frame_index.map_or(0, |previous| previous + 1);
        let mut final_report = None;
        let mut runtime_profile = crate::watch_runtime::FrameRuntimeProfile::default();
        let mut audio_events = Vec::new();
        let mut scheduled_effects = Vec::new();
        let mut scheduled_looped_effects = Vec::new();
        let mut scheduled_looped_effect_stops = Vec::new();
        for index in start..=frame_index {
            let t_target = self.watch_time_for_frame(index);
            let t_prev = self.last_watch_time.unwrap_or(0.0);
            let need_substeps = !crate::export_timeline::is_unity_speed(self.playback_speed)
                && self.playback_speed > 1.0
                && t_target > t_prev
                && (t_target - t_prev) > self.max_sim_dt;
            let mut report = if need_substeps {
                let steps = ((t_target - t_prev) / self.max_sim_dt).ceil().max(1.0) as usize;
                let mut last_report = None;
                let mut substep_profile = crate::watch_runtime::FrameRuntimeProfile::default();
                for s in 1..=steps {
                    let t_sub = if s == steps {
                        t_target
                    } else {
                        t_prev + (t_target - t_prev) * (s as f64 / steps as f64)
                    };
                    let r = self.runtime.frame(t_sub)?;
                    audio_events.extend(r.audio_events.iter().cloned());
                    scheduled_effects.extend(r.scheduled_effects.iter().cloned());
                    scheduled_looped_effects.extend(r.scheduled_looped_effects.iter().cloned());
                    scheduled_looped_effect_stops
                        .extend(r.scheduled_looped_effect_stops.iter().cloned());
                    substep_profile.accumulate(&r.runtime_profile);
                    last_report = Some(r);
                }
                let mut r = last_report.context("substep Watch frame was not evaluated")?;
                r.runtime_profile = substep_profile;
                r
            } else {
                let r = self.runtime.frame(t_target)?;
                audio_events.extend(r.audio_events.iter().cloned());
                scheduled_effects.extend(r.scheduled_effects.iter().cloned());
                scheduled_looped_effects.extend(r.scheduled_looped_effects.iter().cloned());
                scheduled_looped_effect_stops
                    .extend(r.scheduled_looped_effect_stops.iter().cloned());
                r
            };
            let aggregation_start =
                (report.runtime_profile.frame_count > 0).then(std::time::Instant::now);
            self.last_frame_index = Some(index);
            self.last_watch_time = Some(t_target);
            on_frame(index, &self.runtime)?;
            if index == frame_index {
                report.audio_events = audio_events.clone();
                report.scheduled_effects = scheduled_effects.clone();
                report.scheduled_looped_effects = scheduled_looped_effects.clone();
                report.scheduled_looped_effect_stops = scheduled_looped_effect_stops.clone();
            }
            if let Some(start) = aggregation_start {
                report.runtime_profile.stepper_event_aggregation += start.elapsed();
            }
            runtime_profile.accumulate(&report.runtime_profile);
            if index == frame_index {
                report.runtime_profile = runtime_profile.clone();
                final_report = Some(report);
            }
        }
        final_report.context("requested Watch frame was not evaluated")
    }
}

/// Watch-only session used when export needs SFX events before FFmpeg starts.
/// It applies the same runtime inputs as `FrameSession` but does not rasterize
/// the Watch-produced display list, prepare particle draws, or create a GPU
/// renderer/framebuffer.
pub struct EventSession<'a> {
    stepper: WatchFrameStepper<'a>,
}

pub(crate) fn watch_compile_metrics_to_performance(
    metrics: crate::watch_runtime::WatchCompileMetrics,
) -> crate::performance::SonoGccCompilationMetrics {
    crate::performance::SonoGccCompilationMetrics {
        cache_state: metrics.cache_state,
        cache_lookup_ms: metrics.cache_lookup_ms,
        compilation_ms: metrics.compilation_ms,
        native_load_ms: metrics.native_load_ms,
        graph_identity_ms: metrics.graph_identity_ms,
        disk_validation_ms: metrics.disk_validation_ms,
        metadata_reconstruction_ms: metrics.metadata_reconstruction_ms,
        cache_write_ms: metrics.cache_write_ms,
    }
}

impl<'a> EventSession<'a> {
    pub(crate) fn set_export_control(&mut self, control: crate::export_control::ExportControl) {
        self.stepper
            .runtime_mut()
            .set_host_control(std::sync::Arc::new(control));
    }

    pub(crate) fn set_execution_mode_with_compile_policy(
        &mut self,
        mode: crate::sono_gcc::WatchExecutionMode,
        compile_on_demand: bool,
    ) {
        self.stepper
            .set_execution_mode_with_compile_policy(mode, compile_on_demand);
    }

    pub(crate) fn set_experimental_mode_enabled(&mut self, enabled: bool) {
        self.stepper.set_experimental_mode_enabled(enabled);
    }

    pub(crate) fn set_watch_compatibility(
        &mut self,
        policy: crate::runtime::WatchCompatibilityPolicy,
        random_seed: u64,
    ) -> Result<()> {
        self.stepper.set_watch_compatibility(policy, random_seed)
    }

    pub(crate) fn set_parallel_updates(
        &mut self,
        enabled: bool,
        worker_count: Option<usize>,
    ) -> Result<()> {
        self.stepper.set_parallel_updates(enabled, worker_count)
    }

    pub(crate) fn performance_compile_metrics(
        &self,
    ) -> Option<crate::performance::SonoGccCompilationMetrics> {
        self.stepper
            .runtime
            .performance_compile_metrics()
            .map(watch_compile_metrics_to_performance)
    }

    pub(crate) fn compile_report(&self) -> std::sync::Arc<crate::watch_runtime::CompileReport> {
        self.stepper.runtime.compile_report()
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_configured(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        profile: bool,
        draw_tracing: bool,
    ) -> Result<Self> {
        Self::new_configured_with_sources(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            particles_enabled,
            profile,
            draw_tracing,
            &crate::render::ResourceOverrides::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_configured_with_sources(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        profile: bool,
        draw_tracing: bool,
        sources: &crate::render::ResourceOverrides,
    ) -> Result<Self> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        let mut stepper = WatchFrameStepper::new_with_engine_options(
            watch,
            rom,
            configuration,
            level,
            fps,
            level_option_overrides,
        )?;
        let runtime = stepper.runtime_mut();
        runtime.set_draw_tracing(draw_tracing);
        runtime.set_profiling(profile);
        runtime.set_vm_accounting(false);
        runtime.set_screen_aspect_ratio(f64::from(width) / f64::from(height))?;

        let sprite_names = formats::load_skin_sprite_names(
            sources.skin.as_deref().unwrap_or(resources_path),
            skin_name,
        )?;
        runtime.bind_skin_sprite_names(&sprite_names)?;
        if let Some(name) = effect_name {
            let names = formats::load_effect_clip_names(
                sources.effects.as_deref().unwrap_or(resources_path),
                name,
            )
            .with_context(|| format!("resolving selected effect resource {name:?}"))?;
            if watch
                .effect
                .get("clips")
                .and_then(serde_json::Value::as_array)
                .is_some()
            {
                runtime.bind_effect_clip_names(&names)?;
            }
        }
        if let Some(name) = particle_name {
            let names = formats::load_particle_effect_names(
                sources.particles.as_deref().unwrap_or(resources_path),
                name,
            )
            .with_context(|| format!("resolving selected particle resource {name:?}"))?;
            if watch
                .particle
                .get("effects")
                .and_then(serde_json::Value::as_array)
                .is_some()
            {
                runtime.bind_particle_effect_names(&names)?;
            }
        } else if particles_enabled
            && watch
                .particle
                .get("effects")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|bindings| !bindings.is_empty())
        {
            bail!("engine declares particle effects but no particle resource was selected");
        }
        if let Some(name) = background_name {
            let background_source = sources.background.as_deref().unwrap_or(resources_path);
            let screen_aspect = f64::from(width) / f64::from(height);
            let quad = match sources.pjsekai_jacket.as_deref() {
                None => {
                    formats::load_background_runtime_quad(background_source, name, screen_aspect)
                }
                Some(jacket) => {
                    crate::background_jacket::preflight(jacket)?;
                    formats::load_background_runtime_quad_replaced(
                        background_source,
                        name,
                        screen_aspect,
                        sources.effective_background_style(),
                    )
                }
            }
            .with_context(|| format!("resolving selected background resource {name:?}"))?;
            runtime.set_runtime_background_quad(quad)?;
        }
        Ok(Self { stepper })
    }

    pub fn advance_global_frame(&mut self, frame_index: u64) -> Result<FrameReport> {
        self.stepper.advance_to(frame_index)
    }

    pub(crate) fn schedule_evidence(&mut self) -> Result<FrameReport> {
        self.stepper.runtime_mut().export_schedule_evidence()
    }

    pub(crate) fn runtime(&self) -> &WatchRuntime<'a> {
        &self.stepper.runtime
    }
}

impl<'a> FrameSession<'a> {
    /// Attach optional Watch replay streams before rendering the first frame.
    pub fn set_replay_data_gzip(&mut self, data: &[u8]) -> Result<()> {
        self.stepper.runtime_mut().set_replay_data_gzip(data)
    }

    pub fn skin_render_modes(
        &self,
    ) -> (
        crate::skin_render_mode::SkinRenderModePreference,
        crate::skin_render_mode::SkinRenderMode,
    ) {
        (self.render.requested_skin_mode, self.render.skin_mode)
    }
    pub(crate) fn set_export_control(&mut self, control: crate::export_control::ExportControl) {
        if let Some(particles) = &self.render.particles {
            for warning in &particles.warnings {
                control.log_once(
                    format!(
                        "particle-resource:{}:{}",
                        warning.resource_name, warning.effect_name
                    ),
                    warning.to_string(),
                );
            }
        }
        self.stepper
            .runtime_mut()
            .set_host_control(std::sync::Arc::new(control));
    }

    pub(crate) fn set_execution_mode_with_compile_policy(
        &mut self,
        mode: crate::sono_gcc::WatchExecutionMode,
        compile_on_demand: bool,
    ) {
        self.stepper
            .set_execution_mode_with_compile_policy(mode, compile_on_demand);
    }

    pub(crate) fn set_experimental_mode_enabled(&mut self, enabled: bool) {
        self.stepper.set_experimental_mode_enabled(enabled);
    }

    pub(crate) fn set_watch_compatibility(
        &mut self,
        policy: crate::runtime::WatchCompatibilityPolicy,
        random_seed: u64,
    ) -> Result<()> {
        self.stepper.set_watch_compatibility(policy, random_seed)
    }

    pub(crate) fn set_parallel_updates(
        &mut self,
        enabled: bool,
        worker_count: Option<usize>,
    ) -> Result<()> {
        self.stepper.set_parallel_updates(enabled, worker_count)
    }

    pub(crate) fn execution_mode_status(&self) -> String {
        self.stepper.runtime.execution_mode_status()
    }

    pub(crate) fn performance_compile_metrics(
        &self,
    ) -> Option<crate::performance::SonoGccCompilationMetrics> {
        self.stepper
            .runtime
            .performance_compile_metrics()
            .map(watch_compile_metrics_to_performance)
    }

    pub(crate) fn compile_report(&self) -> std::sync::Arc<crate::watch_runtime::CompileReport> {
        self.stepper.runtime.compile_report()
    }

    pub(crate) fn parallel_updates_status(&self) -> String {
        self.stepper.runtime.parallel_updates_status()
    }

    pub fn new(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
    ) -> Result<Self> {
        Self::new_configured(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            true,
            crate::render_ui::RendererUiConfig::default(),
            0.0,
            1.0,
            crate::render::RenderBackend::Cpu,
            false,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_configured(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        ui: crate::render_ui::RendererUiConfig,
        ui_segment_start: f64,
        ui_segment_duration: f64,
        backend: crate::render::RenderBackend,
        profile: bool,
        draw_tracing: bool,
    ) -> Result<Self> {
        Self::new_configured_with_sources(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            particles_enabled,
            ui,
            ui_segment_start,
            ui_segment_duration,
            backend,
            profile,
            draw_tracing,
            &crate::render::ResourceOverrides::default(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_configured_with_sources(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        ui: crate::render_ui::RendererUiConfig,
        ui_segment_start: f64,
        ui_segment_duration: f64,
        backend: crate::render::RenderBackend,
        profile: bool,
        draw_tracing: bool,
        sources: &crate::render::ResourceOverrides,
    ) -> Result<Self> {
        Self::new_configured_with_sources_and_watermark(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            particles_enabled,
            ui,
            ui_segment_start,
            ui_segment_duration,
            backend,
            profile,
            draw_tracing,
            sources,
            crate::watermark::WatermarkConfig::default(),
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_configured_with_sources_and_watermark(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        ui: crate::render_ui::RendererUiConfig,
        ui_segment_start: f64,
        ui_segment_duration: f64,
        backend: crate::render::RenderBackend,
        profile: bool,
        draw_tracing: bool,
        sources: &crate::render::ResourceOverrides,
        watermark: crate::watermark::WatermarkConfig,
        skin_archive_path: Option<&std::path::Path>,
    ) -> Result<Self> {
        Self::new_configured_with_sources_and_watermark_inner(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            particles_enabled,
            ui,
            ui_segment_start,
            ui_segment_duration,
            backend,
            profile,
            draw_tracing,
            sources,
            watermark,
            skin_archive_path,
            true,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new_for_preview(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        ui: crate::render_ui::RendererUiConfig,
        ui_segment_start: f64,
        ui_segment_duration: f64,
        backend: crate::render::RenderBackend,
        profile: bool,
        draw_tracing: bool,
        sources: &crate::render::ResourceOverrides,
        watermark: crate::watermark::WatermarkConfig,
        skin_archive_path: Option<&std::path::Path>,
    ) -> Result<Self> {
        Self::new_configured_with_sources_and_watermark_inner(
            watch,
            rom,
            configuration,
            level,
            resources_path,
            skin_name,
            background_name,
            effect_name,
            particle_name,
            width,
            height,
            fps,
            level_option_overrides,
            particles_enabled,
            ui,
            ui_segment_start,
            ui_segment_duration,
            backend,
            profile,
            draw_tracing,
            sources,
            watermark,
            skin_archive_path,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn new_configured_with_sources_and_watermark_inner(
        watch: &'a WatchData,
        rom: &[u8],
        configuration: &serde_json::Value,
        level: &formats::LevelData,
        resources_path: &std::path::Path,
        skin_name: &str,
        background_name: Option<&str>,
        effect_name: Option<&str>,
        particle_name: Option<&str>,
        width: u32,
        height: u32,
        fps: u32,
        level_option_overrides: &[(usize, f64)],
        particles_enabled: bool,
        mut ui: crate::render_ui::RendererUiConfig,
        ui_segment_start: f64,
        ui_segment_duration: f64,
        backend: crate::render::RenderBackend,
        profile: bool,
        draw_tracing: bool,
        sources: &crate::render::ResourceOverrides,
        mut watermark: crate::watermark::WatermarkConfig,
        skin_archive_path: Option<&std::path::Path>,
        init_shared_gpu: bool,
    ) -> Result<Self> {
        if width == 0 || height == 0 || width > 8192 || height > 8192 {
            bail!("frame dimensions must be in 1..=8192");
        }
        if fps == 0 || fps > 240 {
            bail!("FPS must be in 1..=240");
        }
        ui.prepare_for_render()?;
        ui.prepare_scoring_for_level(level);
        ui.validate()?;
        if watermark.enabled && watermark.loaded_assets.is_empty() && !watermark.assets.is_empty() {
            watermark.load_external_data()?;
        }
        watermark.validate()?;
        let ui_gameplay_state = match ui.resolved_scoring_source() {
            crate::render_ui::UiScoringSource::EventTrack => {
                if ui.events_file.is_some() {
                    ui.scoring
                        .as_ref()
                        .map(crate::render_ui::UiGameplayState::from_config)
                } else {
                    None
                }
            }
            crate::render_ui::UiScoringSource::SonoOverlay => ui.gameplay_state_at(0.0)?,
            crate::render_ui::UiScoringSource::Disabled
            | crate::render_ui::UiScoringSource::Automatic => None,
        };
        let runtime_start = profile.then(std::time::Instant::now);
        let mut stepper = WatchFrameStepper::new_with_engine_options(
            watch,
            rom,
            configuration,
            level,
            fps,
            level_option_overrides,
        )?;
        let runtime_construction = runtime_start
            .map(|start| start.elapsed())
            .unwrap_or_default();
        let runtime = stepper.runtime_mut();
        runtime.set_draw_tracing(draw_tracing);
        runtime.set_profiling(profile);
        runtime.set_vm_accounting(false);
        runtime.set_screen_aspect_ratio(f64::from(width) / f64::from(height))?;
        let skin_path = skin_archive_path
            .or(sources.skin.as_deref())
            .unwrap_or(resources_path);
        let skin = formats::load_cached_skin_assets(skin_path, skin_name)
            .with_context(|| format!("loading skin {skin_name:?}"))?;
        let bindings = skin_bindings(watch)?;
        let sprite_names = skin.sprites.keys().cloned().collect();
        runtime.bind_skin_sprite_names(&sprite_names)?;
        if let Some(name) = effect_name {
            let names = formats::load_effect_clip_names(
                sources.effects.as_deref().unwrap_or(resources_path),
                name,
            )
            .with_context(|| format!("resolving selected effect resource {name:?}"))?;
            if watch
                .effect
                .get("clips")
                .and_then(serde_json::Value::as_array)
                .is_some()
            {
                runtime.bind_effect_clip_names(&names)?;
            }
        }
        let mut particles = None;
        let mut particle_bindings = BTreeMap::new();
        if let Some(name) = particle_name {
            let names = formats::load_particle_effect_names(
                sources.particles.as_deref().unwrap_or(resources_path),
                name,
            )
            .with_context(|| format!("resolving selected particle resource {name:?}"))?;
            if particles_enabled {
                particles = Some(
                    formats::load_particle_assets(
                        sources.particles.as_deref().unwrap_or(resources_path),
                        name,
                    )
                    .with_context(|| format!("loading selected particle resource {name:?}"))?,
                );
            }
            let effect_names: std::collections::BTreeSet<String> = particles
                .as_ref()
                .map(|assets| assets.effects.keys().cloned().collect())
                .unwrap_or_default();
            if watch
                .particle
                .get("effects")
                .and_then(serde_json::Value::as_array)
                .is_some()
            {
                runtime.bind_particle_effect_names(&names)?;
                particle_bindings = particle_effect_bindings(watch)?
                    .into_iter()
                    .filter(|(_, name)| effect_names.contains(name))
                    .collect();
            }
        } else if particles_enabled
            && watch
                .particle
                .get("effects")
                .and_then(serde_json::Value::as_array)
                .is_some_and(|bindings| !bindings.is_empty())
        {
            bail!("engine declares particle effects but no particle resource was selected");
        }
        let background = background_name
            .map(|name| {
                formats::load_background_assets(
                    sources.background.as_deref().unwrap_or(resources_path),
                    name,
                )
                .with_context(|| format!("resolving selected background resource {name:?}"))
            })
            .transpose()?;
        // Generated once per session: the chosen image replaces the background image.
        let background = crate::background_jacket::background_for_session(
            background,
            sources.pjsekai_jacket.as_deref(),
            sources.effective_background_style(),
        )?;
        let background_reference_quad = background
            .as_ref()
            .map(|assets| {
                assets.data.runtime_quad(
                    f64::from(width) / f64::from(height),
                    f64::from(assets.width) / f64::from(assets.height),
                )
            })
            .transpose()?;
        if let Some(quad) = background_reference_quad {
            runtime.set_runtime_background_quad(quad)?;
        }
        let atlas_identity_start = profile.then(std::time::Instant::now);
        let (skin_atlas_identity, background_atlas_identity, particle_atlas_identity) =
            if backend == crate::render::RenderBackend::Wgpu {
                (
                    Some(crate::gpu_render::atlas_identity(
                        &skin.rgba,
                        skin.width,
                        skin.height,
                    )),
                    background.as_ref().map(|assets| {
                        crate::gpu_render::atlas_identity(&assets.rgba, assets.width, assets.height)
                    }),
                    particles.as_ref().map(|assets| {
                        crate::gpu_render::atlas_identity(&assets.rgba, assets.width, assets.height)
                    }),
                )
            } else {
                (None, None, None)
            };
        let atlas_identity_preparation = atlas_identity_start
            .map(|start| start.elapsed())
            .unwrap_or_default();
        let render = std::sync::Arc::new(FrameRenderResources {
            requested_skin_mode: watch
                .skin_render_mode()
                .context("invalid EngineWatchData skin.renderMode")?,
            skin_mode: watch
                .skin_render_mode()?
                .resolve(crate::skin_render_mode::SkinRenderMode::Standard),
            skin,
            skin_atlas_identity,
            background,
            has_explicit_background_override: sources.background.is_some(),
            background_reference_quad,
            background_atlas_identity,
            bindings,
            particles,
            particle_atlas_identity,
            particle_bindings,
            particles_enabled,
            ui,
            watermark,
            auto_play_badge: None,
            replay_touch_track: None,
            replay_touch_config: crate::replay_touch::ReplayTouchOverlayConfig::default(),
            ui_segment_start,
            ui_segment_duration,
            width,
            height,
            backend,
            gpu: if init_shared_gpu && backend == crate::render::RenderBackend::Wgpu {
                Some(crate::gpu_render::GpuRenderer::shared()?)
            } else {
                None
            },
        });
        Ok(Self {
            stepper,
            mv: None,
            render,
            apply_engine_background_rotation: false,
            profile,
            runtime_construction,
            atlas_identity_preparation,
            ui_event_index: 0,
            ui_gameplay_state,
            particle_scratch: Vec::new(),
            checkpoints: None,
            resume: None,
        })
    }

    pub(crate) fn enable_checkpoints(&mut self, interval_frames: u64, max_entries: usize) {
        let mut cache = WatchCheckpointCache::new(interval_frames, max_entries);
        cache.timeline = WatchTimelineKey::of(&self.stepper);
        self.checkpoints = Some(cache);
        self.resume = None;
    }

    /// Timeline setters drop checkpoints captured under the previous timeline.
    fn sync_checkpoint_timeline(&mut self) {
        let timeline = WatchTimelineKey::of(&self.stepper);
        if let Some(cache) = &mut self.checkpoints {
            cache.sync_timeline(timeline);
        }
    }

    pub(crate) fn set_playback_speed(&mut self, speed: f64) -> Result<()> {
        self.stepper.set_playback_speed(speed)?;
        self.sync_checkpoint_timeline();
        Ok(())
    }

    pub(crate) fn set_watch_start_time(&mut self, start_time: f64) -> Result<()> {
        self.stepper.set_watch_start_time(start_time)?;
        self.sync_checkpoint_timeline();
        Ok(())
    }

    pub(crate) fn set_watch_end_time(&mut self, end_time: Option<f64>) {
        self.stepper.set_watch_end_time(end_time);
        self.sync_checkpoint_timeline();
    }

    pub(crate) fn set_max_sim_dt(&mut self, max_sim_dt: f64) -> Result<()> {
        self.stepper.set_max_sim_dt(max_sim_dt)?;
        self.sync_checkpoint_timeline();
        Ok(())
    }

    /// Enable or disable the AUTO-PLAY badge (NF-06). Off leaves frames unchanged.
    pub(crate) fn set_auto_play_badge(
        &mut self,
        mode: Option<crate::chart_presentation::AspectMode>,
    ) {
        std::sync::Arc::make_mut(&mut self.render).auto_play_badge = mode;
    }

    pub(crate) fn set_watermark(
        &mut self,
        mut watermark: crate::watermark::WatermarkConfig,
    ) -> Result<()> {
        if watermark.enabled && watermark.loaded_assets.is_empty() && !watermark.assets.is_empty() {
            watermark.load_external_data()?;
        }
        watermark.validate()?;
        std::sync::Arc::make_mut(&mut self.render).watermark = watermark;
        Ok(())
    }

    /// Configure the optional native replay touch overlay. Strict no-op when
    /// disabled or when no authentic replay touch track is supplied.
    pub(crate) fn set_replay_touch(
        &mut self,
        track: Option<crate::replay_touch::ReplayTouchTrack>,
        config: crate::replay_touch::ReplayTouchOverlayConfig,
    ) -> Result<()> {
        config.validate()?;
        let render = std::sync::Arc::make_mut(&mut self.render);
        render.replay_touch_track = track;
        render.replay_touch_config = config;
        Ok(())
    }

    pub(crate) fn watch_time_for_frame(&self, frame_index: u64) -> f64 {
        self.stepper.watch_time_for_frame(frame_index)
    }

    pub(crate) fn checkpoint_count(&self) -> usize {
        self.checkpoints.as_ref().map_or(0, |c| c.entries.len())
    }

    pub(crate) fn clear_checkpoints(&mut self) {
        if let Some(cache) = &mut self.checkpoints {
            cache.clear();
        }
        self.resume = None;
    }

    /// Frame index of the last evaluated frame (the session's Watch position).
    pub(crate) fn evaluated_frame(&self) -> Option<u64> {
        self.stepper.last_frame_index
    }

    /// Frame index of the dedicated resume point, when one is held.
    #[cfg(test)]
    pub(crate) fn resume_frame(&self) -> Option<u64> {
        self.resume.as_ref().map(|r| r.frame_index)
    }

    /// Capture the state at the last evaluated frame as the dedicated resume
    /// point. Call when the preview pauses, before background loading moves
    /// the session. A no-op when the resume point already matches that frame.
    pub(crate) fn capture_resume_point(&mut self) -> Result<()> {
        let Some(frame_index) = self.stepper.last_frame_index else {
            return Ok(());
        };
        let timeline = WatchTimelineKey::of(&self.stepper);
        if self
            .resume
            .as_ref()
            .is_some_and(|r| r.frame_index == frame_index && r.timeline == timeline)
        {
            return Ok(());
        }
        self.resume = Some(WatchFrameCheckpoint {
            frame_index,
            runtime: self.stepper.runtime.capture_checkpoint()?,
            stepper_last_frame_index: Some(frame_index),
            stepper_last_watch_time: self.stepper.last_watch_time,
            timeline,
            ui_event_index: self.ui_event_index,
            ui_gameplay_state: self.ui_gameplay_state.clone(),
            bytes: 0,
        });
        Ok(())
    }

    /// Position the session so that `target_frame` can be rendered next, which
    /// requires the state after `target_frame - 1`. Restores the best resume
    /// point or cache entry when that is cheaper than stepping (a backward
    /// seek, or a forward seek past the current position), then steps the
    /// remainder. Returns `Ok(false)` when the session is past the target and
    /// no restore point applies; the caller must then rebuild the session.
    pub(crate) fn prepare_render_position(&mut self, target_frame: u64) -> Result<bool> {
        let Some(base) = target_frame.checked_sub(1) else {
            return Ok(self.stepper.last_frame_index.is_none());
        };
        match restore_for_position(
            &mut self.stepper,
            self.checkpoints.as_mut(),
            self.resume.as_ref(),
            base,
        )? {
            Positioned::NeedsRebuild => Ok(false),
            Positioned::Ready(restored) => {
                if let Some(ui) = restored {
                    self.ui_event_index = ui.ui_event_index;
                    self.ui_gameplay_state = ui.ui_gameplay_state;
                }
                if self.stepper.last_frame_index.is_none_or(|last| last < base) {
                    self.advance_watch_only(base)?;
                }
                Ok(true)
            }
        }
    }

    pub(crate) fn set_mv_background(&mut self, percent: f64) {
        if let Some(mv) = &mut self.mv {
            mv.set_background_percentage(percent);
        }
    }

    pub(crate) fn set_apply_engine_background_rotation(&mut self, enabled: bool) {
        self.apply_engine_background_rotation = enabled;
    }

    pub(crate) fn configure_mv(
        &mut self,
        installation: &crate::ffmpeg::FfmpegInstallation,
        path: &std::path::Path,
        timeline: crate::export_timeline::ExportTimeline,
        control: &crate::export_control::ExportControl,
    ) -> Result<()> {
        let configuration = self
            .render
            .background
            .as_ref()
            .map(|b| b.configuration.clone())
            .unwrap_or(formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".into(),
            });
        let decoder = crate::export_mv::MvDecoder::new_with_format(
            installation,
            path,
            timeline,
            self.render.width,
            self.render.height,
            configuration,
            // GPU sessions convert NV12 on the GPU (the owner accepts small colour
            // differences from the CPU RGBA path). CPU sessions keep RGBA frames.
            self.render.gpu.is_some(),
            control,
        )?;
        self.mv = Some(decoder);
        Ok(())
    }

    pub(crate) fn render_resources(&self) -> std::sync::Arc<FrameRenderResources> {
        self.render.clone()
    }

    /// Rasterize one already-prepared Watch frame with another pixel backend.
    /// This keeps cross-backend regression tests focused on raster parity and
    /// avoids executing the same expensive Watch traversal twice.
    #[cfg(test)]
    pub(crate) fn render_prepared_with_backend(
        &self,
        prepared: PreparedFrame,
        backend: crate::render::RenderBackend,
    ) -> Result<RenderedFrame> {
        self.render_prepared_with_backend_and_ui(prepared, backend, self.render.ui.clone())
    }

    #[cfg(test)]
    pub(crate) fn render_prepared_with_backend_and_ui(
        &self,
        prepared: PreparedFrame,
        backend: crate::render::RenderBackend,
        ui: crate::render_ui::RendererUiConfig,
    ) -> Result<RenderedFrame> {
        ui.validate()?;
        let mut resources = (*self.render).clone();
        resources.backend = backend;
        resources.ui = ui;
        resources.gpu = if backend == crate::render::RenderBackend::Wgpu {
            Some(crate::gpu_render::GpuRenderer::shared()?)
        } else {
            None
        };
        render_prepared_frame(std::sync::Arc::new(resources), self.profile, prepared)
    }

    /// Advance the deterministic host at every frame from level time zero.
    /// The returned buffer is tightly packed top-to-bottom RGB24.
    pub fn render_global_frame(&mut self, frame_index: u64) -> Result<RenderedFrame> {
        self.render_global_frame_into(frame_index, Vec::new())
    }

    pub(crate) fn render_global_frame_into(
        &mut self,
        frame_index: u64,
        out_rgb: Vec<u8>,
    ) -> Result<RenderedFrame> {
        let prepared = self.prepare_global_frame(frame_index)?;
        render_prepared_frame_into(self.render.clone(), self.profile, prepared, out_rgb)
    }

    pub(crate) fn submit_global_gpu_frame(
        &mut self,
        frame_index: u64,
    ) -> Result<PendingGpuPreparedFrame<'static>> {
        let prepared = self.prepare_global_frame(frame_index)?;
        submit_prepared_gpu_frame(self.render.clone(), self.profile, prepared)
    }

    pub(crate) fn advance_watch_only(
        &mut self,
        frame_index: u64,
    ) -> Result<(
        crate::watch_runtime::FrameReport,
        crate::render_ui::UiFrameState,
    )> {
        let prepared = self.prepare_global_frame(frame_index)?;
        Ok((prepared.report, prepared.ui_state))
    }

    pub(crate) fn render_global_frame_to_preview_texture(
        &mut self,
        frame_index: u64,
        renderer: &crate::gpu_render::GpuRenderer,
        preview_dst: &wgpu::Texture,
    ) -> Result<(
        crate::watch_runtime::FrameReport,
        crate::render_ui::UiFrameState,
    )> {
        let prepared = self.prepare_global_frame(frame_index)?;
        let PreparedFrame {
            report,
            mv_frame,
            mv_enabled,
            apply_engine_background_rotation,
            particle_draws,
            ui_state,
            ..
        } = prepared;
        let resources = &self.render;
        // NV12 MV frames carry no RGBA pixels; convert them into the streaming
        // background texture before the preview pass samples it.
        if let (Some(nv12), crate::gpu_render::AtlasIdentity::Streaming { stream, generation }) = (
            mv_frame.as_ref().and_then(|frame| frame.nv12.as_ref()),
            mv_frame
                .as_ref()
                .map(|frame| frame.identity)
                .unwrap_or(crate::gpu_render::AtlasIdentity::Content([0; 20])),
        ) {
            renderer.upload_streaming_mv_nv12(nv12, stream, generation)?;
        }
        let quad: [[f64; 2]; 4] = if report.runtime_background_quad.len() == 8 {
            let q = &report.runtime_background_quad;
            [[q[0], q[1]], [q[2], q[3]], [q[4], q[5]], [q[6], q[7]]]
        } else {
            anyhow::bail!("Runtime Background quad has invalid length");
        };
        let background = select_effective_background(
            mv_frame.as_deref(),
            mv_enabled,
            resources.has_explicit_background_override,
            resources.background.as_ref(),
            resources.background_reference_quad,
            quad,
            apply_engine_background_rotation,
        )?;
        let mut after_bg_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
        crate::watermark::append_after_background_gpu_plan(
            &mut after_bg_plan,
            &resources.watermark,
            ui_state.time,
        )?;
        let mut ui_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
        crate::watermark::append_before_gameplay_ui_gpu_plan(
            &mut ui_plan,
            &resources.watermark,
            ui_state.time,
        )?;
        let ui_rendered_on_gpu =
            crate::render_ui::append_gameplay_ui_gpu_plan(&mut ui_plan, &resources.ui, &ui_state)?;
        if ui_rendered_on_gpu {
            if let Some(mode) = resources.auto_play_badge {
                crate::chart_presentation::auto_play_badge::append_auto_play_badge_gpu_plan(
                    &mut ui_plan,
                    mode,
                    ui_state.time,
                );
            }
            crate::watermark::append_after_gameplay_ui_gpu_plan(
                &mut ui_plan,
                &resources.watermark,
                ui_state.time,
            )?;
        }
        crate::gpu_render::render_display_list_to_preview_texture(
            renderer,
            &report.display_list,
            resources.width,
            resources.height,
            f64::from(resources.width) / f64::from(resources.height),
            &resources.skin,
            resources
                .skin_atlas_identity
                .context("wgpu skin atlas identity was not initialized")?,
            &resources.bindings,
            &report.runtime_skin_transform,
            background.map(|(assets, quad)| {
                (
                    assets,
                    quad,
                    mv_frame
                        .as_ref()
                        .map(|frame| frame.identity)
                        .or(resources.background_atlas_identity)
                        .expect("background identity follows loaded background"),
                )
            }),
            resources
                .particles
                .as_ref()
                .zip(particle_draws.as_deref())
                .map(|(assets, draws)| {
                    (
                        assets,
                        draws,
                        &report.runtime_particle_transform,
                        resources
                            .particle_atlas_identity
                            .expect("particle identity follows loaded particles"),
                    )
                }),
            (!after_bg_plan.is_empty()).then_some(&after_bg_plan),
            ui_rendered_on_gpu.then_some(&ui_plan),
            self.profile,
            resources.skin_mode,
            preview_dst,
        )?;
        Ok((report, ui_state))
    }

    #[cfg(windows)]
    pub(crate) fn create_direct_nvenc_encoder(
        &self,
        config: crate::nvenc_d3d12::NvencEncoderConfig,
    ) -> Result<crate::nvenc_d3d12::NvencD3d12Encoder> {
        self.render
            .gpu
            .as_ref()
            .context("wgpu backend was not initialized")?
            .create_direct_nvenc_encoder(config)
    }

    #[cfg(windows)]
    pub(crate) fn encode_prepared_frame_to_nvenc(
        resources: &FrameRenderResources,
        profile: bool,
        prepared: PreparedFrame,
        nvenc: &mut crate::nvenc_d3d12::NvencD3d12Encoder,
        out: &mut dyn std::io::Write,
        encode_idx: u64,
    ) -> Result<(
        crate::watch_runtime::FrameReport,
        crate::render_ui::UiFrameState,
    )> {
        let PreparedFrame {
            report,
            mv_frame,
            mv_enabled,
            apply_engine_background_rotation,
            particle_draws,
            ui_state,
            ..
        } = prepared;
        let quad: [[f64; 2]; 4] = if report.runtime_background_quad.len() == 8 {
            let q = &report.runtime_background_quad;
            [[q[0], q[1]], [q[2], q[3]], [q[4], q[5]], [q[6], q[7]]]
        } else {
            anyhow::bail!("Runtime Background quad has invalid length");
        };
        let background = select_effective_background(
            mv_frame.as_deref(),
            mv_enabled,
            resources.has_explicit_background_override,
            resources.background.as_ref(),
            resources.background_reference_quad,
            quad,
            apply_engine_background_rotation,
        )?;
        let mut after_bg_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
        crate::watermark::append_after_background_gpu_plan(
            &mut after_bg_plan,
            &resources.watermark,
            ui_state.time,
        )?;
        let mut ui_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
        crate::watermark::append_before_gameplay_ui_gpu_plan(
            &mut ui_plan,
            &resources.watermark,
            ui_state.time,
        )?;
        let ui_rendered_on_gpu =
            crate::render_ui::append_gameplay_ui_gpu_plan(&mut ui_plan, &resources.ui, &ui_state)?;
        if ui_rendered_on_gpu {
            if let Some(mode) = resources.auto_play_badge {
                crate::chart_presentation::auto_play_badge::append_auto_play_badge_gpu_plan(
                    &mut ui_plan,
                    mode,
                    ui_state.time,
                );
            }
            crate::watermark::append_after_gameplay_ui_gpu_plan(
                &mut ui_plan,
                &resources.watermark,
                ui_state.time,
            )?;
        }
        let gpu = resources
            .gpu
            .as_ref()
            .context("wgpu backend was not initialized")?;
        if let (
            Some(frame),
            Some(nv12),
            crate::gpu_render::AtlasIdentity::Streaming { stream, generation },
        ) = (
            mv_frame.as_ref(),
            mv_frame.as_ref().and_then(|frame| frame.nv12.as_ref()),
            mv_frame
                .as_ref()
                .map(|frame| frame.identity)
                .unwrap_or(crate::gpu_render::AtlasIdentity::Content([0; 20])),
        ) {
            let _ = frame;
            gpu.upload_streaming_mv_nv12(nv12, stream, generation)?;
        }
        crate::gpu_render::encode_display_list_to_nvenc(
            gpu,
            &report.display_list,
            resources.width,
            resources.height,
            f64::from(resources.width) / f64::from(resources.height),
            &resources.skin,
            resources
                .skin_atlas_identity
                .context("wgpu skin atlas identity was not initialized")?,
            &resources.bindings,
            &report.runtime_skin_transform,
            background.map(|(assets, quad)| {
                (
                    assets,
                    quad,
                    mv_frame
                        .as_ref()
                        .map(|frame| frame.identity)
                        .or(resources.background_atlas_identity)
                        .expect("background identity follows loaded background"),
                )
            }),
            resources
                .particles
                .as_ref()
                .zip(particle_draws.as_deref())
                .map(|(assets, draws)| {
                    (
                        assets,
                        draws,
                        &report.runtime_particle_transform,
                        resources
                            .particle_atlas_identity
                            .expect("particle identity follows loaded particles"),
                    )
                }),
            (!after_bg_plan.is_empty()).then_some(&after_bg_plan),
            ui_rendered_on_gpu.then_some(&ui_plan),
            profile,
            resources.skin_mode,
            nvenc,
            out,
            encode_idx,
        )?;
        Ok((report, ui_state))
    }

    #[cfg(windows)]
    pub(crate) fn encode_global_frame_to_nvenc(
        &mut self,
        frame_index: u64,
        nvenc: &mut crate::nvenc_d3d12::NvencD3d12Encoder,
        out: &mut dyn std::io::Write,
        encode_idx: u64,
    ) -> Result<(
        crate::watch_runtime::FrameReport,
        crate::render_ui::UiFrameState,
    )> {
        let prepared = self.prepare_global_frame(frame_index)?;
        Self::encode_prepared_frame_to_nvenc(
            &self.render,
            self.profile,
            prepared,
            nvenc,
            out,
            encode_idx,
        )
    }

    /// Attach bounded diagnostics to this session's single Watch traversal.
    pub fn set_execution_trace(
        &mut self,
        trace: Option<crate::watch_diagnostics::SharedWatchTrace>,
    ) {
        self.stepper.runtime_mut().context.execution_trace = trace;
    }

    pub(crate) fn prepare_global_frame(&mut self, frame_index: u64) -> Result<PreparedFrame> {
        let total_start = self.profile.then(std::time::Instant::now);
        let vm_start = self.profile.then(std::time::Instant::now);
        let fps = f64::from(self.stepper.fps);
        let playback_speed = self.stepper.playback_speed;
        let timeline = WatchTimelineKey::of(&self.stepper);
        let watch_start_time = self.stepper.watch_start_time;
        let watch_end_time = self.stepper.watch_end_time;
        let report = if self.checkpoints.is_some() {
            let ui_ref = &self.render.ui;
            let mut ui_event_index = self.ui_event_index;
            let mut ui_gameplay_state = self.ui_gameplay_state.clone();
            let cache = self.checkpoints.as_mut().unwrap();
            cache.sync_timeline(timeline);
            let mut hook = |index: u64, runtime: &WatchRuntime<'a>| -> Result<()> {
                let raw_t = if crate::export_timeline::is_unity_speed(playback_speed) {
                    watch_start_time + index as f64 / fps
                } else {
                    watch_start_time + (index as f64) * playback_speed / fps
                };
                let t = match watch_end_time {
                    Some(end) => raw_t.min(end),
                    None => raw_t,
                };
                match ui_ref.resolved_scoring_source() {
                    crate::render_ui::UiScoringSource::EventTrack
                        if !ui_ref.animate_score_count =>
                    {
                        if let (Some(scoring), Some(gameplay)) =
                            (&ui_ref.scoring, &mut ui_gameplay_state)
                        {
                            while let Some(event) = ui_ref.loaded_events.get(ui_event_index) {
                                if event.time > t {
                                    break;
                                }
                                gameplay.apply(scoring, event)?;
                                ui_event_index += 1;
                            }
                        }
                    }
                    _ => {}
                }
                if cache.should_capture(index) {
                    let cp_ui_state = match ui_ref.resolved_scoring_source() {
                        crate::render_ui::UiScoringSource::EventTrack
                            if ui_ref.animate_score_count =>
                        {
                            ui_ref.gameplay_state_at_with_frame_rate(t, fps)?
                        }
                        crate::render_ui::UiScoringSource::EventTrack => ui_gameplay_state.clone(),
                        crate::render_ui::UiScoringSource::SonoOverlay => {
                            ui_ref.gameplay_state_at_with_frame_rate(t, fps)?
                        }
                        crate::render_ui::UiScoringSource::Disabled
                        | crate::render_ui::UiScoringSource::Automatic => None,
                    };
                    cache.insert(WatchFrameCheckpoint {
                        frame_index: index,
                        runtime: runtime.capture_checkpoint()?,
                        stepper_last_frame_index: Some(index),
                        stepper_last_watch_time: Some(t),
                        timeline,
                        ui_event_index,
                        ui_gameplay_state: cp_ui_state,
                        bytes: 0,
                    });
                }
                Ok(())
            };
            self.stepper.advance_to_with_hook(frame_index, &mut hook)?
        } else {
            self.stepper.advance_to(frame_index)?
        };
        let vm = vm_start.map(|t| t.elapsed()).unwrap_or_default();
        let preparation_start = self.profile.then(std::time::Instant::now);
        let execution_trace = self.stepper.runtime_mut().context.execution_trace.clone();
        let particle_draws = if self.render.particles_enabled {
            if let Some(assets) = &self.render.particles {
                let guard = self
                    .stepper
                    .runtime_mut()
                    .context
                    .particle_instances
                    .read()
                    .map_err(|_| anyhow::anyhow!("particle instance state lock was poisoned"))?;
                if guard.instances().is_empty() {
                    Some(Vec::new())
                } else {
                    self.particle_scratch.clear();
                    self.particle_scratch
                        .extend(guard.instances().values().cloned());
                    drop(guard);
                    Some(crate::particles::render_instances_traced(
                        assets,
                        &self.render.particle_bindings,
                        &self.particle_scratch,
                        report.timeline.unwrap_or(0.0),
                        execution_trace.as_ref(),
                        Some((
                            self.render.width,
                            self.render.height,
                            &report.runtime_particle_transform,
                        )),
                    )?)
                }
            } else {
                None
            }
        } else {
            None
        };
        let timeline = report.timeline.unwrap_or(0.0);
        match self.render.ui.resolved_scoring_source() {
            crate::render_ui::UiScoringSource::EventTrack if self.render.ui.animate_score_count => {
                self.ui_gameplay_state = self
                    .render
                    .ui
                    .gameplay_state_at_with_frame_rate(timeline, f64::from(self.stepper.fps))?;
            }
            crate::render_ui::UiScoringSource::EventTrack => {
                if let (Some(scoring), Some(gameplay)) =
                    (&self.render.ui.scoring, &mut self.ui_gameplay_state)
                {
                    while let Some(event) = self.render.ui.loaded_events.get(self.ui_event_index) {
                        if event.time > timeline {
                            break;
                        }
                        gameplay.apply(scoring, event)?;
                        self.ui_event_index += 1;
                    }
                }
            }
            crate::render_ui::UiScoringSource::SonoOverlay => {
                self.ui_gameplay_state = self
                    .render
                    .ui
                    .gameplay_state_at_with_frame_rate(timeline, f64::from(self.stepper.fps))?;
            }
            crate::render_ui::UiScoringSource::Disabled
            | crate::render_ui::UiScoringSource::Automatic => {
                self.ui_gameplay_state = None;
            }
        }
        if let Some(gameplay) = &mut self.ui_gameplay_state {
            crate::render_ui::apply_note_hud_animations(
                gameplay,
                timeline,
                f64::from(self.stepper.fps),
            );
        }
        let ui_needs_memory = match self.render.ui.mode {
            crate::render_ui::GameplayUiMode::Off => false,
            crate::render_ui::GameplayUiMode::Custom => self.render.ui.enabled,
            crate::render_ui::GameplayUiMode::Legacy => true,
        };
        let ui_state = crate::render_ui::UiFrameState {
            time: timeline,
            frame_rate: f64::from(self.stepper.fps),
            delta_time: report.runtime_update[1],
            progress: if self.render.ui_segment_duration > 0.0 {
                ((timeline - self.render.ui_segment_start) / self.render.ui_segment_duration)
                    .clamp(0.0, 1.0)
            } else {
                0.0
            },
            runtime_entities: report.runtime_entity_count,
            active_entities: report.active_entity_count,
            callbacks: report.callbacks.len(),
            draws: report.display_list.sprites.len(),
            scheduled_events: report.audio_events.len()
                + report.scheduled_effects.len()
                + report.particle_events.len(),
            memory: ui_needs_memory.then(|| self.stepper.runtime_mut().global_memory.clone()),
            gameplay: self.ui_gameplay_state.clone(),
            scoring_status: self.render.ui.scoring_status().map(str::to_owned),
            scoring_details: self.render.ui.scoring_details(),
            presentation_values: Default::default(),
            presentation_categories: Default::default(),
        };
        let mv_watch_time = self.stepper.watch_time_for_frame(frame_index);
        let mv_frame = self
            .mv
            .as_mut()
            .map(|mv| mv.at_watch_time(mv_watch_time))
            .transpose()?
            .flatten();
        let preparation = preparation_start.map(|t| t.elapsed()).unwrap_or_default();
        Ok(PreparedFrame {
            mv_frame,
            mv_enabled: self.mv.is_some(),
            apply_engine_background_rotation: self.apply_engine_background_rotation,
            report,
            particle_draws,
            ui_state,
            vm,
            preparation,
            total_start,
            runtime_construction: std::mem::take(&mut self.runtime_construction),
            atlas_identity_preparation: std::mem::take(&mut self.atlas_identity_preparation),
        })
    }
}

pub(crate) struct PendingGpuPreparedFrame<'a> {
    resources: std::sync::Arc<FrameRenderResources>,
    profile_enabled: bool,
    report: FrameReport,
    mv_media_pts: Option<f64>,
    particle_draw_count: usize,
    ui_state: crate::render_ui::UiFrameState,
    ui_rendered_on_gpu: bool,
    ui_plan_build: std::time::Duration,
    vm: std::time::Duration,
    preparation: std::time::Duration,
    backend_start: Option<std::time::Instant>,
    total_start: Option<std::time::Instant>,
    runtime_construction: std::time::Duration,
    atlas_identity_preparation: std::time::Duration,
    pending_gpu: crate::gpu_render::PendingGpuFrame<'a>,
}

impl PendingGpuPreparedFrame<'_> {
    pub(crate) fn finish_into(self, mut rgb: Vec<u8>) -> Result<RenderedFrame> {
        let mut gpu_profile = self
            .profile_enabled
            .then(crate::gpu_render::GpuFrameProfile::default);
        self.pending_gpu
            .finish_into(&mut rgb, gpu_profile.as_mut())?;
        let cpu_render = self.backend_start.map(|t| t.elapsed()).unwrap_or_default();
        let backend_wall = cpu_render;
        let ui_start = self.profile_enabled.then(std::time::Instant::now);
        if !self.ui_rendered_on_gpu {
            crate::watermark::render_before_gameplay_ui(
                &mut rgb,
                self.resources.width,
                self.resources.height,
                &self.resources.watermark,
                self.ui_state.time,
            )?;
            crate::render_ui::render_gameplay_ui_validated(
                &mut rgb,
                self.resources.width,
                self.resources.height,
                &self.resources.ui,
                &self.ui_state,
            )?;
            if let Some(mode) = self.resources.auto_play_badge {
                crate::chart_presentation::auto_play_badge::render_auto_play_badge(
                    &mut rgb,
                    self.resources.width,
                    self.resources.height,
                    mode,
                    self.ui_state.time,
                );
            }
            crate::watermark::render_after_gameplay_ui(
                &mut rgb,
                self.resources.width,
                self.resources.height,
                &self.resources.watermark,
                self.ui_state.time,
            )?;
        }
        apply_replay_touch_overlay(&mut rgb, &self.resources, self.ui_state.time);
        let runtime_ui = self.ui_plan_build + ui_start.map(|t| t.elapsed()).unwrap_or_default();
        let profile = self.total_start.map(|_| FrameStageProfile {
            vm: self.vm,
            preparation: self.preparation,
            cpu_render,
            backend_wall,
            runtime_ui,
            total: std::time::Duration::ZERO,
            entities: self.report.runtime_entity_count,
            skin_draws: self.report.display_list.sprites.len(),
            particle_draws: self.particle_draw_count,
            gpu_encode_submit: gpu_profile.as_ref().map_or_default(|p| p.encode_submit),
            gpu_draw_preparation: gpu_profile.as_ref().map_or_default(|p| p.draw_preparation),
            gpu_render_target_setup: gpu_profile
                .as_ref()
                .map_or_default(|p| p.render_target_setup),
            gpu_initial_rgba_conversion: gpu_profile
                .as_ref()
                .map_or_default(|p| p.initial_rgba_conversion),
            gpu_initial_framebuffer_upload: gpu_profile
                .as_ref()
                .map_or_default(|p| p.initial_framebuffer_upload),
            gpu_atlas_hashing: gpu_profile.as_ref().map_or_default(|p| p.atlas_hashing),
            gpu_atlas_cache_upload: gpu_profile
                .as_ref()
                .map_or_default(|p| p.atlas_cache_upload),
            gpu_readback_buffer_setup: gpu_profile
                .as_ref()
                .map_or_default(|p| p.readback_buffer_setup),
            gpu_wait_map: gpu_profile.as_ref().map_or_default(|p| p.wait_map),
            framebuffer_unpack: gpu_profile.as_ref().map_or_default(|p| p.unpack),
            gpu_draw_calls: gpu_profile.as_ref().map_or(0, |p| p.draw_calls),
            atlas_uploads: gpu_profile.as_ref().map_or(0, |p| p.atlas_uploads),
            readback_bytes: gpu_profile.as_ref().map_or(0, |p| p.readback_bytes),
            adapter: gpu_profile.and_then(|p| p.adapter),
            runtime: self.report.runtime_profile.clone(),
            runtime_construction: self.runtime_construction,
            atlas_identity_preparation: self.atlas_identity_preparation,
        });
        let mut rendered = RenderedFrame {
            mv_media_pts: self.mv_media_pts,
            report: self.report,
            rgb,
            profile,
            ui_state: self.ui_state,
        };
        if let (Some(start), Some(profile)) = (self.total_start, rendered.profile.as_mut()) {
            profile.total = start.elapsed();
        }
        Ok(rendered)
    }
}

pub(crate) fn submit_prepared_gpu_frame(
    resources: std::sync::Arc<FrameRenderResources>,
    profile_enabled: bool,
    prepared: PreparedFrame,
) -> Result<PendingGpuPreparedFrame<'static>> {
    let PreparedFrame {
        report,
        mv_frame,
        mv_enabled,
        apply_engine_background_rotation,
        particle_draws,
        ui_state,
        vm,
        preparation,
        total_start,
        runtime_construction,
        atlas_identity_preparation,
    } = prepared;
    let backend_start = profile_enabled.then(std::time::Instant::now);
    let quad: [[f64; 2]; 4] = if report.runtime_background_quad.len() == 8 {
        let q = &report.runtime_background_quad;
        [[q[0], q[1]], [q[2], q[3]], [q[4], q[5]], [q[6], q[7]]]
    } else {
        anyhow::bail!("Runtime Background quad has invalid length");
    };
    let background = select_effective_background(
        mv_frame.as_deref(),
        mv_enabled,
        resources.has_explicit_background_override,
        resources.background.as_ref(),
        resources.background_reference_quad,
        quad,
        apply_engine_background_rotation,
    )?;
    let ui_plan_start = profile_enabled.then(std::time::Instant::now);
    let mut after_bg_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
    crate::watermark::append_after_background_gpu_plan(
        &mut after_bg_plan,
        &resources.watermark,
        ui_state.time,
    )?;
    let mut ui_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
    crate::watermark::append_before_gameplay_ui_gpu_plan(
        &mut ui_plan,
        &resources.watermark,
        ui_state.time,
    )?;
    let ui_rendered_on_gpu =
        crate::render_ui::append_gameplay_ui_gpu_plan(&mut ui_plan, &resources.ui, &ui_state)?;
    if ui_rendered_on_gpu {
        if let Some(mode) = resources.auto_play_badge {
            crate::chart_presentation::auto_play_badge::append_auto_play_badge_gpu_plan(
                &mut ui_plan,
                mode,
                ui_state.time,
            );
        }
        crate::watermark::append_after_gameplay_ui_gpu_plan(
            &mut ui_plan,
            &resources.watermark,
            ui_state.time,
        )?;
    }
    let ui_plan_build = ui_plan_start.map(|t| t.elapsed()).unwrap_or_default();
    let gpu = resources
        .gpu
        .as_ref()
        .context("wgpu backend was not initialized")?;
    if let (Some(nv12), crate::gpu_render::AtlasIdentity::Streaming { stream, generation }) = (
        mv_frame.as_ref().and_then(|frame| frame.nv12.as_ref()),
        mv_frame
            .as_ref()
            .map(|frame| frame.identity)
            .unwrap_or(crate::gpu_render::AtlasIdentity::Content([0; 20])),
    ) {
        gpu.upload_streaming_mv_nv12(nv12, stream, generation)?;
    }
    let pending_gpu = crate::gpu_render::submit_display_list_with_ui(
        gpu,
        &report.display_list,
        resources.width,
        resources.height,
        f64::from(resources.width) / f64::from(resources.height),
        &resources.skin,
        resources
            .skin_atlas_identity
            .context("wgpu skin atlas identity was not initialized")?,
        &resources.bindings,
        &report.runtime_skin_transform,
        background.map(|(assets, quad)| {
            (
                assets,
                quad,
                mv_frame
                    .as_ref()
                    .map(|frame| frame.identity)
                    .or(resources.background_atlas_identity)
                    .expect("background identity follows loaded background"),
            )
        }),
        resources
            .particles
            .as_ref()
            .zip(particle_draws.as_deref())
            .map(|(assets, draws)| {
                (
                    assets,
                    draws,
                    &report.runtime_particle_transform,
                    resources
                        .particle_atlas_identity
                        .expect("particle identity follows loaded particles"),
                )
            }),
        (!after_bg_plan.is_empty()).then_some(&after_bg_plan),
        ui_rendered_on_gpu.then_some(&ui_plan),
        profile_enabled,
        resources.skin_mode,
    )?;
    Ok(PendingGpuPreparedFrame {
        resources,
        profile_enabled,
        report,
        mv_media_pts: mv_frame.as_ref().map(|f| f.media_pts),
        particle_draw_count: particle_draws.as_ref().map_or(0, Vec::len),
        ui_state,
        ui_rendered_on_gpu,
        ui_plan_build,
        vm,
        preparation,
        backend_start,
        total_start,
        runtime_construction,
        atlas_identity_preparation,
        pending_gpu,
    })
}

pub(crate) fn render_prepared_frame(
    resources: std::sync::Arc<FrameRenderResources>,
    profile_enabled: bool,
    prepared: PreparedFrame,
) -> Result<RenderedFrame> {
    render_prepared_frame_into(resources, profile_enabled, prepared, Vec::new())
}

pub(crate) fn render_prepared_frame_into(
    resources: std::sync::Arc<FrameRenderResources>,
    profile_enabled: bool,
    prepared: PreparedFrame,
    mut rgb: Vec<u8>,
) -> Result<RenderedFrame> {
    let PreparedFrame {
        report,
        mv_frame,
        mv_enabled,
        apply_engine_background_rotation,
        particle_draws,
        ui_state,
        vm,
        preparation,
        total_start,
        runtime_construction,
        atlas_identity_preparation,
    } = prepared;
    let render_start = profile_enabled.then(std::time::Instant::now);
    let mut gpu_profile = profile_enabled.then(crate::gpu_render::GpuFrameProfile::default);
    let backend_start = profile_enabled.then(std::time::Instant::now);
    let quad: [[f64; 2]; 4] = if report.runtime_background_quad.len() == 8 {
        let q = &report.runtime_background_quad;
        [[q[0], q[1]], [q[2], q[3]], [q[4], q[5]], [q[6], q[7]]]
    } else {
        anyhow::bail!("Runtime Background quad has invalid length");
    };
    let background = select_effective_background(
        mv_frame.as_deref(),
        mv_enabled,
        resources.has_explicit_background_override,
        resources.background.as_ref(),
        resources.background_reference_quad,
        quad,
        apply_engine_background_rotation,
    )?;
    let mut ui_rendered_on_gpu = false;
    let mut ui_plan_build = std::time::Duration::ZERO;
    match resources.backend {
        crate::render::RenderBackend::Cpu => {
            rgb = report
                .display_list
                .render_skin_rgb_with_mode_and_after_background(
                    resources.width,
                    resources.height,
                    f64::from(resources.width) / f64::from(resources.height),
                    &resources.skin,
                    &resources.bindings,
                    &report.runtime_skin_transform,
                    background,
                    resources.skin_mode,
                    Some(|buf: &mut [u8]| {
                        crate::watermark::render_after_background(
                            buf,
                            resources.width,
                            resources.height,
                            &resources.watermark,
                            ui_state.time,
                        )
                    }),
                )?;
        }
        crate::render::RenderBackend::Wgpu => {
            let ui_plan_start = profile_enabled.then(std::time::Instant::now);
            let mut after_bg_plan =
                crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
            crate::watermark::append_after_background_gpu_plan(
                &mut after_bg_plan,
                &resources.watermark,
                ui_state.time,
            )?;
            let mut ui_plan = crate::render_ui::UiGpuPlan::new(resources.width, resources.height);
            crate::watermark::append_before_gameplay_ui_gpu_plan(
                &mut ui_plan,
                &resources.watermark,
                ui_state.time,
            )?;
            ui_rendered_on_gpu = crate::render_ui::append_gameplay_ui_gpu_plan(
                &mut ui_plan,
                &resources.ui,
                &ui_state,
            )?;
            if ui_rendered_on_gpu {
                if let Some(mode) = resources.auto_play_badge {
                    crate::chart_presentation::auto_play_badge::append_auto_play_badge_gpu_plan(
                        &mut ui_plan,
                        mode,
                        ui_state.time,
                    );
                }
                crate::watermark::append_after_gameplay_ui_gpu_plan(
                    &mut ui_plan,
                    &resources.watermark,
                    ui_state.time,
                )?;
            }
            ui_plan_build = ui_plan_start.map(|t| t.elapsed()).unwrap_or_default();
            let gpu = resources
                .gpu
                .as_ref()
                .context("wgpu backend was not initialized")?;
            if let (
                Some(nv12),
                crate::gpu_render::AtlasIdentity::Streaming { stream, generation },
            ) = (
                mv_frame.as_ref().and_then(|frame| frame.nv12.as_ref()),
                mv_frame
                    .as_ref()
                    .map(|frame| frame.identity)
                    .unwrap_or(crate::gpu_render::AtlasIdentity::Content([0; 20])),
            ) {
                gpu.upload_streaming_mv_nv12(nv12, stream, generation)?;
            }
            crate::gpu_render::render_display_list_with_ui_into(
                gpu,
                &report.display_list,
                resources.width,
                resources.height,
                f64::from(resources.width) / f64::from(resources.height),
                &resources.skin,
                resources
                    .skin_atlas_identity
                    .context("wgpu skin atlas identity was not initialized")?,
                &resources.bindings,
                &report.runtime_skin_transform,
                background.map(|(assets, quad)| {
                    (
                        assets,
                        quad,
                        mv_frame
                            .as_ref()
                            .map(|frame| frame.identity)
                            .or(resources.background_atlas_identity)
                            .expect("background identity follows loaded background"),
                    )
                }),
                resources
                    .particles
                    .as_ref()
                    .zip(particle_draws.as_deref())
                    .map(|(assets, draws)| {
                        (
                            assets,
                            draws,
                            &report.runtime_particle_transform,
                            resources
                                .particle_atlas_identity
                                .expect("particle identity follows loaded particles"),
                        )
                    }),
                (!after_bg_plan.is_empty()).then_some(&after_bg_plan),
                ui_rendered_on_gpu.then_some(&ui_plan),
                gpu_profile.as_mut(),
                resources.skin_mode,
                &mut rgb,
            )?;
        }
    }
    if resources.backend == crate::render::RenderBackend::Cpu {
        if let (Some(assets), Some(draws)) = (&resources.particles, particle_draws.as_deref()) {
            DisplayList::composite_particle_sprites(
                &mut rgb,
                resources.width,
                resources.height,
                f64::from(resources.width) / f64::from(resources.height),
                assets,
                draws,
                &report.runtime_particle_transform,
            )?;
        }
    }
    let cpu_render = render_start.map(|t| t.elapsed()).unwrap_or_default();
    let backend_wall = backend_start.map(|t| t.elapsed()).unwrap_or_default();
    let ui_start = profile_enabled.then(std::time::Instant::now);
    if !ui_rendered_on_gpu {
        crate::watermark::render_before_gameplay_ui(
            &mut rgb,
            resources.width,
            resources.height,
            &resources.watermark,
            ui_state.time,
        )?;
        crate::render_ui::render_gameplay_ui_validated(
            &mut rgb,
            resources.width,
            resources.height,
            &resources.ui,
            &ui_state,
        )?;
        if let Some(mode) = resources.auto_play_badge {
            crate::chart_presentation::auto_play_badge::render_auto_play_badge(
                &mut rgb,
                resources.width,
                resources.height,
                mode,
                ui_state.time,
            );
        }
        crate::watermark::render_after_gameplay_ui(
            &mut rgb,
            resources.width,
            resources.height,
            &resources.watermark,
            ui_state.time,
        )?;
    }
    apply_replay_touch_overlay(&mut rgb, &resources, ui_state.time);
    let runtime_ui = ui_plan_build + ui_start.map(|t| t.elapsed()).unwrap_or_default();
    let profile = total_start.map(|_| FrameStageProfile {
        vm,
        preparation,
        cpu_render,
        backend_wall,
        runtime_ui,
        total: std::time::Duration::ZERO,
        entities: report.runtime_entity_count,
        skin_draws: report.display_list.sprites.len(),
        particle_draws: particle_draws.as_ref().map_or(0, Vec::len),
        gpu_encode_submit: gpu_profile.as_ref().map_or_default(|p| p.encode_submit),
        gpu_draw_preparation: gpu_profile.as_ref().map_or_default(|p| p.draw_preparation),
        gpu_render_target_setup: gpu_profile
            .as_ref()
            .map_or_default(|p| p.render_target_setup),
        gpu_initial_rgba_conversion: gpu_profile
            .as_ref()
            .map_or_default(|p| p.initial_rgba_conversion),
        gpu_initial_framebuffer_upload: gpu_profile
            .as_ref()
            .map_or_default(|p| p.initial_framebuffer_upload),
        gpu_atlas_hashing: gpu_profile.as_ref().map_or_default(|p| p.atlas_hashing),
        gpu_atlas_cache_upload: gpu_profile
            .as_ref()
            .map_or_default(|p| p.atlas_cache_upload),
        gpu_readback_buffer_setup: gpu_profile
            .as_ref()
            .map_or_default(|p| p.readback_buffer_setup),
        gpu_wait_map: gpu_profile.as_ref().map_or_default(|p| p.wait_map),
        framebuffer_unpack: gpu_profile.as_ref().map_or_default(|p| p.unpack),
        gpu_draw_calls: gpu_profile.as_ref().map_or(0, |p| p.draw_calls),
        atlas_uploads: gpu_profile.as_ref().map_or(0, |p| p.atlas_uploads),
        readback_bytes: gpu_profile.as_ref().map_or(0, |p| p.readback_bytes),
        adapter: gpu_profile.and_then(|p| p.adapter),
        runtime: report.runtime_profile.clone(),
        runtime_construction,
        atlas_identity_preparation,
    });
    let mut rendered = RenderedFrame {
        mv_media_pts: mv_frame.as_ref().map(|f| f.media_pts),
        report,
        rgb,
        profile,
        ui_state,
    };
    if let (Some(start), Some(profile)) = (total_start, rendered.profile.as_mut()) {
        profile.total = start.elapsed();
    }
    Ok(rendered)
}

fn skin_bindings(watch: &WatchData) -> Result<BTreeMap<u32, String>> {
    let values = watch
        .skin
        .get("sprites")
        .and_then(serde_json::Value::as_array)
        .context("EngineWatchData skin bindings have no sprites array")?;
    values
        .iter()
        .map(|value| {
            let name = value
                .get("name")
                .and_then(serde_json::Value::as_str)
                .context("skin sprite binding has no name")?;
            let id = value
                .get("id")
                .and_then(serde_json::Value::as_u64)
                .and_then(|id| u32::try_from(id).ok())
                .context("skin sprite binding ID is outside u32 range")?;
            Ok((id, name.to_owned()))
        })
        .collect()
}

pub fn ppm_rgb_payload(ppm: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let mut offset = 0;
    for _ in 0..3 {
        let relative = ppm[offset..]
            .iter()
            .position(|byte| *byte == b'\n')
            .context("renderer returned malformed PPM header")?;
        offset += relative + 1;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .context("RGB frame size overflows address space")?;
    if ppm.len() - offset != expected {
        bail!("renderer returned a PPM with an unexpected RGB payload length");
    }
    Ok(ppm[offset..].to_vec())
}

pub fn hash_draw_commands(display_list: &crate::runtime::DisplayList) -> String {
    display_list.draw_sha1()
}

pub fn hash_rgb(rgb: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    hex::encode(Sha1::digest(rgb))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_frame_keeps_particle_and_ui_snapshots_after_runtime_advances() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let engine_path = repo.join("TestingSuite/Next RUSH/engine/Next RUSH.zip");
        let level_path = repo.join("TestingSuite/Next Sekai Engine/levels/Various Artists - Baumkuchen x Retry Now/Baumkuchen x Retry Now.json.gz");
        let resources = repo.join("TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp");
        if !engine_path.is_file() || !level_path.is_file() || !resources.is_file() {
            eprintln!(
                "skipping prepared_frame_keeps_particle_and_ui_snapshots_after_runtime_advances: local TestingSuite fixtures unavailable"
            );
            return;
        }
        let package = formats::load_engine(&engine_path).unwrap();
        let level = formats::load_level(&level_path).unwrap();
        let defaults: BTreeMap<_, _> = package.metadata.resource_defaults().into_iter().collect();
        let mut ui = crate::render_ui::RendererUiConfig::default();
        ui.enabled = true;
        ui.primary_metric.provider = crate::render_ui::UiValueProvider::Memory {
            block_id: 0,
            index: 0,
        };
        let make_session = || {
            FrameSession::new_configured(
                &package.watch,
                &package.rom,
                &package.configuration,
                &level,
                &resources,
                defaults.get("skins").unwrap(),
                defaults.get("backgrounds").map(String::as_str),
                defaults.get("effects").map(String::as_str),
                defaults.get("particles").map(String::as_str),
                96,
                54,
                12,
                &[(1, 10.8), (22, 1.0)],
                true,
                ui.clone(),
                0.0,
                10.0,
                crate::render::RenderBackend::Cpu,
                false,
                false,
            )
            .unwrap()
        };

        let mut delayed = make_session();
        delayed.stepper.runtime_mut().global_memory.set(0, 0, 0.25);
        let prepared = delayed.prepare_global_frame(0).unwrap();
        delayed.stepper.runtime_mut().global_memory.set(0, 0, 0.95);
        let resources_snapshot = delayed.render_resources();
        delayed.prepare_global_frame(1).unwrap();
        let delayed_frame = render_prepared_frame(resources_snapshot, false, prepared).unwrap();

        let mut reference = make_session();
        reference
            .stepper
            .runtime_mut()
            .global_memory
            .set(0, 0, 0.25);
        let reference_frame = reference.render_global_frame(0).unwrap();
        assert_eq!(hash_rgb(&delayed_frame.rgb), hash_rgb(&reference_frame.rgb));
        assert_eq!(
            hash_draw_commands(&delayed_frame.report.display_list),
            hash_draw_commands(&reference_frame.report.display_list)
        );
    }

    #[test]
    fn frame_range_uses_global_indices_and_exact_rational_times() {
        let range = FrameRange::new(14.0, 2.0, 12).unwrap();
        assert_eq!(range.first_index, 168);
        assert_eq!(range.frame_count, 24);
        assert_eq!(range.index(0).unwrap(), 168);
        assert_eq!(range.index(23).unwrap(), 191);
        assert_eq!(range.time(180), 15.0);
    }

    #[test]
    fn frame_range_rounds_start_up_to_the_next_frame_boundary() {
        let range = FrameRange::new(1.01, 0.2, 10).unwrap();
        assert_eq!(range.first_index, 11);
        assert_eq!(range.frame_count, 2);
        assert!((range.start_time() - 1.1).abs() < 1e-12);
    }

    #[test]
    fn audio_window_applies_level_bgm_offset_and_initial_silence() {
        assert_eq!(
            audio_window(14.0, 0.05).unwrap(),
            AudioWindow {
                source_start: 14.05,
                leading_silence: 0.0
            }
        );
        assert_eq!(
            audio_window(0.0, -0.05).unwrap(),
            AudioWindow {
                source_start: 0.0,
                leading_silence: 0.05
            }
        );
        assert_eq!(
            audio_window(2.0, -0.25).unwrap(),
            AudioWindow {
                source_start: 1.75,
                leading_silence: 0.0
            }
        );
        assert_eq!(
            audio_window(15.0, -1.109).unwrap(),
            AudioWindow {
                source_start: 13.891,
                leading_silence: 0.0
            }
        );
    }

    #[test]
    fn ppm_payload_is_exact_rgb24_without_header() {
        let ppm = b"P6\n2 1\n255\n\x01\x02\x03\x04\x05\x06";
        assert_eq!(ppm_rgb_payload(ppm, 2, 1).unwrap(), [1, 2, 3, 4, 5, 6]);
        assert!(ppm_rgb_payload(b"P6\n2 1\n255\n\0", 2, 1).is_err());
    }

    #[test]
    fn whole_chart_uses_evaluated_schedules_not_music_alone_or_raw_timeline() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [
                {"name":"Note", "hasInput":true, "spawnTime":{"index":0}, "despawnTime":{"index":1}},
                {"name":"Stage", "spawnTime":{"index":6}, "despawnTime":{"index":7}}
            ],
            "nodes":[{"value":0},{"value":2},{"value":1001},{"func":"Get","args":[2,0]},
                {"value":0.5},{"func":"Multiply","args":[3,4]}, {"value":-100000000},{"value":100000000}],
            "updateSpawn":5
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(
            serde_json::json!({"entities":[{"archetype":"Note","data":[]},{"archetype":"Stage","data":[]}]}),
        )
        .unwrap();
        let mut session = EventSession {
            stepper: WatchFrameStepper::new(&watch, &level, 10).unwrap(),
        };
        let end = crate::export_end::discover(
            &mut session,
            10,
            Some(1.0),
            &formats::EffectAssets {
                clips: BTreeMap::new(),
            },
            &BTreeMap::new(),
            None,
            &watch,
        )
        .unwrap();
        assert!((end.watch_end - (4.0 + 1.0 / 60.0)).abs() < 1e-9); // Include the lifecycle endpoint, with a fixed 60-Hz inference policy.
        assert_eq!(end.discovery_frames, 0);
        assert_eq!(end.persistent_entity_count, 1);
        assert_eq!(end.confidence, "inferred");
    }

    #[test]
    fn whole_chart_keeps_known_sfx_tail_and_rejects_unbounded_content() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[{"name":"Note","spawnTime":{"index":0},"despawnTime":{"index":1},"preprocess":{"index":2}}],
            "nodes":[{"value":0},{"value":0.2},{"func":"PlayScheduled","args":[0,0,0]}]
        })).unwrap();
        let level: formats::LevelData = serde_json::from_value(
            serde_json::json!({"entities":[{"archetype":"Note","data":[]}]}),
        )
        .unwrap();
        let pcm = vec![0; 44100 * 2];
        let assets = formats::EffectAssets {
            clips: [(
                "hit".to_string(),
                Some(crate::audio::wav_header(44100, 1, &pcm)),
            )]
            .into(),
        };
        let mut session = EventSession {
            stepper: WatchFrameStepper::new(&watch, &level, 10).unwrap(),
        };
        session.stepper.runtime_mut().context.effect_clips.insert(0);
        let end = crate::export_end::discover(
            &mut session,
            10,
            None,
            &assets,
            &[(0, "hit".into())].into(),
            None,
            &watch,
        )
        .unwrap();
        assert_eq!(end.sfx_watch_end, 1.0);
        assert_eq!(end.watch_end, 1.0);
        let unbounded: WatchData =
            serde_json::from_value(serde_json::json!({"archetypes":[{"name":"Note"}]})).unwrap();
        let mut session = EventSession {
            stepper: WatchFrameStepper::new(&unbounded, &level, 10).unwrap(),
        };
        assert!(crate::export_end::discover(
            &mut session,
            10,
            None,
            &assets,
            &BTreeMap::new(),
            None,
            &unbounded
        )
        .unwrap_err()
        .to_string()
        .contains("indeterminate"));
        let input: WatchData = serde_json::from_value(
            serde_json::json!({"archetypes":[{"name":"Note","hasInput":true}]}),
        )
        .unwrap();
        let mut session = EventSession {
            stepper: WatchFrameStepper::new(&input, &level, 10).unwrap(),
        };
        assert!(crate::export_end::discover(
            &mut session,
            10,
            Some(1.0),
            &assets,
            &BTreeMap::new(),
            None,
            &input
        )
        .unwrap_err()
        .to_string()
        .contains("indeterminate"));
    }

    #[test]
    fn whole_chart_includes_future_activation_of_persistent_non_input_entity() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes":[
                {"name":"Note","hasInput":true,"spawnTime":{"index":0},"despawnTime":{"index":1}},
                {"name":"FinalDisplay","spawnTime":{"index":2},"despawnTime":{"index":3}}
            ],
            "nodes":[{"value":0},{"value":2},{"value":4},{"value":100000000}]
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(serde_json::json!({"entities":[{"archetype":"Note","data":[]},{"archetype":"FinalDisplay","data":[]}]})).unwrap();
        let mut session = EventSession {
            stepper: WatchFrameStepper::new(&watch, &level, 10).unwrap(),
        };
        let end = crate::export_end::discover(
            &mut session,
            10,
            Some(1.0),
            &formats::EffectAssets {
                clips: BTreeMap::new(),
            },
            &BTreeMap::new(),
            None,
            &watch,
        )
        .unwrap();
        assert!((end.watch_end - (4.0 + 1.0 / 60.0)).abs() < 1e-9);
        assert_eq!(end.finite_entity_count, 1);
        assert_eq!(end.persistent_entity_count, 1);
    }

    #[test]
    fn offline_watch_frames_keep_runtime_update_fresh_and_draws_time_dependent() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{"name":"Moving", "updateParallel":{"index":12}}],
            "nodes": [
                {"value":1001}, {"value":0}, {"func":"Get", "args":[0,1]},
                {"value":0.2}, {"func":"Multiply", "args":[2,3]},
                {"value":1}, {"func":"Add", "args":[4,5]},
                {"value":-0.5}, {"value":0.5}, {"value":0}, {"value":1},
                {"value":0},
                {"func":"Draw", "args":[11,4,7,6,7,6,8,4,8,9,10]}
            ]
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Moving","data":[]}]
        }))
        .unwrap();
        let mut timeline = WatchFrameStepper::new(&watch, &level, 1).unwrap();
        timeline.runtime_mut().context.skin_sprites.insert(0);
        let first = timeline.advance_to(0).unwrap();
        let second = timeline.advance_to(1).unwrap();
        let third = timeline.advance_to(2).unwrap();

        assert_eq!(first.runtime_update, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(second.runtime_update, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(third.runtime_update, [2.0, 1.0, 2.0, 0.0]);
        assert_eq!(second.runtime_update_after_callbacks[0], 1.0);
        assert_eq!(third.runtime_update_after_callbacks[0], 2.0);

        let draw_hashes = [
            hash_draw_commands(&first.display_list),
            hash_draw_commands(&second.display_list),
            hash_draw_commands(&third.display_list),
        ];
        let frame_hashes = [first, second, third].map(|report| {
            let ppm = report.display_list.render_ppm(64, 64).unwrap();
            hash_rgb(&ppm_rgb_payload(&ppm, 64, 64).unwrap())
        });
        assert!(draw_hashes.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(frame_hashes.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(timeline.runtime_mut().entities[0]
            .memory
            .entries_for_block(1001)
            .is_empty());
    }

    #[test]
    fn configured_frame_stepper_applies_overrides_before_preprocessing() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{"name":"Initialization", "preprocess":{"index":3}}],
            "nodes": [
                {"value":2002}, {"value":0}, {"func":"Get", "args":[0,1]},
                {"func":"DebugLog", "args":[2]}
            ]
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(serde_json::json!({
            "entities":[{"archetype":"Initialization","data":[]}]
        }))
        .unwrap();
        let configuration = serde_json::json!({"options":[{"def":6.0}]});
        let mut timeline = WatchFrameStepper::new_with_engine_options(
            &watch,
            &[],
            &configuration,
            &level,
            12,
            &[(0, 10.8)],
        )
        .unwrap();

        let frame = timeline.advance_to(0).unwrap();
        assert!(matches!(
            frame.debug_events.as_slice(),
            [crate::runtime::DebugEvent::Log { value, .. }] if *value == f64::from(10.8f32)
        ));
    }

    #[test]
    fn watch_checkpoint_cache_restores_bit_exact_state_and_thins_evenly() {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Stage",
                "updateParallel": {"index": 6}
            }],
            "nodes": [
                {"value": 1000}, {"value": 0},
                {"func": "Get", "args": [0, 1]},
                {"value": 1.0},
                {"func": "Add", "args": [2, 3]},
                {"func": "Set", "args": [0, 1, 4]},
                {"func": "DebugLog", "args": [4]}
            ]
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(serde_json::json!({
            "bgmOffset": 0.0,
            "entities": [{"archetype": "Stage", "data": []}]
        }))
        .unwrap();
        let configuration = serde_json::json!({ "options": [] });
        // Step sequentially from frame 0 with checkpoints enabled every 4 frames, max 3 entries.
        let mut stepper_ref = WatchFrameStepper::new_with_engine_options(
            &watch,
            &[],
            &configuration,
            &level,
            60,
            &[],
        )
        .unwrap();
        let mut stepper_cp = WatchFrameStepper::new_with_engine_options(
            &watch,
            &[],
            &configuration,
            &level,
            60,
            &[],
        )
        .unwrap();
        let mut cache = WatchCheckpointCache::new(4, 3);
        let mut ref_reports = std::collections::BTreeMap::new();
        let mut ref_global_mem = std::collections::BTreeMap::new();
        for f in 0u64..=16 {
            let r = stepper_ref.advance_to(f).unwrap();
            ref_reports.insert(f, r);
            ref_global_mem.insert(f, stepper_ref.runtime.global_memory.entries_for_block(1000));
            stepper_cp
                .advance_to_with_hook(f, &mut |idx, rt| {
                    if cache.should_capture(idx) {
                        cache.insert(WatchFrameCheckpoint {
                            frame_index: idx,
                            runtime: rt.capture_checkpoint()?,
                            stepper_last_frame_index: Some(idx),
                            stepper_last_watch_time: Some(idx as f64 / 60.0),
                            timeline: cache.timeline,
                            ui_event_index: 0,
                            ui_gameplay_state: None,
                            bytes: 0,
                        });
                    }
                    Ok(())
                })
                .unwrap();
        }
        // Max 3 entries: capturing 12 exceeds the budget, so the interval doubles
        // to 8 and frame 4 is dropped. Coverage stays even: 0, 8, 16 remain.
        assert_eq!(cache.interval_frames, 8);
        let frames: Vec<u64> = cache.entries.iter().map(|e| e.frame_index).collect();
        assert_eq!(frames, vec![0, 8, 16]);
        assert_eq!(cache.nearest_le(7).unwrap().frame_index, 0);
        let cp8 = cache.nearest_le(13).unwrap().clone();
        assert_eq!(cp8.frame_index, 8);

        // Restore frame 8 and step to 15 -> must match sequential frame 15 bit-for-bit.
        stepper_cp.runtime.restore_checkpoint(&cp8.runtime).unwrap();
        stepper_cp.last_frame_index = cp8.stepper_last_frame_index;
        let restored_15 = stepper_cp.advance_to(15).unwrap();
        let expected_15 = &ref_reports[&15];
        assert_eq!(restored_15.timeline, expected_15.timeline);
        assert_eq!(restored_15.runtime_update, expected_15.runtime_update);
        assert_eq!(
            restored_15.runtime_entity_count,
            expected_15.runtime_entity_count
        );
        assert_eq!(
            restored_15.active_entity_count,
            expected_15.active_entity_count
        );
        assert_eq!(restored_15.display_list, expected_15.display_list);
        assert_eq!(
            restored_15.scheduled_life_changes,
            expected_15.scheduled_life_changes
        );
        assert_eq!(
            restored_15.audio_events.len(),
            expected_15.audio_events.len()
        );
        assert_eq!(
            stepper_cp.runtime.global_memory.entries_for_block(1000),
            ref_global_mem[&15]
        );

        // Non-zero start seek: restore frame 8 and step to 10.
        let cp8 = cache.nearest_le(10).unwrap().clone();
        assert_eq!(cp8.frame_index, 8);
        stepper_cp.runtime.restore_checkpoint(&cp8.runtime).unwrap();
        stepper_cp.last_frame_index = cp8.stepper_last_frame_index;
        let restored_10 = stepper_cp.advance_to(10).unwrap();
        let expected_10 = &ref_reports[&10];
        assert_eq!(restored_10.timeline, expected_10.timeline);
        assert_eq!(restored_10.display_list, expected_10.display_list);
        assert_eq!(
            restored_10.audio_events.len(),
            expected_10.audio_events.len()
        );
        assert_eq!(
            stepper_cp.runtime.global_memory.entries_for_block(1000),
            ref_global_mem[&10]
        );
    }

    /// Stage-counter fixture shared by the checkpoint invalidation tests.
    fn seek_checkpoint_fixture() -> (WatchData, formats::LevelData, serde_json::Value) {
        let watch: WatchData = serde_json::from_value(serde_json::json!({
            "archetypes": [{
                "name": "Stage",
                "updateParallel": {"index": 6}
            }],
            "nodes": [
                {"value": 1000}, {"value": 0},
                {"func": "Get", "args": [0, 1]},
                {"value": 1.0},
                {"func": "Add", "args": [2, 3]},
                {"func": "Set", "args": [0, 1, 4]},
                {"func": "DebugLog", "args": [4]}
            ]
        }))
        .unwrap();
        let level: formats::LevelData = serde_json::from_value(serde_json::json!({
            "bgmOffset": 0.0,
            "entities": [{"archetype": "Stage", "data": []}]
        }))
        .unwrap();
        (watch, level, serde_json::json!({ "options": [] }))
    }

    fn seek_stepper<'a>(
        watch: &'a WatchData,
        level: &formats::LevelData,
        configuration: &serde_json::Value,
    ) -> WatchFrameStepper<'a> {
        WatchFrameStepper::new_with_engine_options(watch, &[], configuration, level, 60, &[])
            .unwrap()
    }

    /// Advance `stepper` through `last_frame`, capturing into a 4-frame ring.
    fn capture_seek_cache(
        stepper: &mut WatchFrameStepper<'_>,
        last_frame: u64,
    ) -> WatchCheckpointCache {
        let mut cache = WatchCheckpointCache::new(4, 8);
        cache.sync_timeline(WatchTimelineKey::of(stepper));
        let timeline = cache.timeline;
        for f in 0..=last_frame {
            stepper
                .advance_to_with_hook(f, &mut |idx, rt| {
                    if cache.should_capture(idx) {
                        cache.insert(WatchFrameCheckpoint {
                            frame_index: idx,
                            runtime: rt.capture_checkpoint()?,
                            stepper_last_frame_index: Some(idx),
                            stepper_last_watch_time: Some(idx as f64 / 60.0),
                            timeline,
                            ui_event_index: 0,
                            ui_gameplay_state: None,
                            bytes: 0,
                        });
                    }
                    Ok(())
                })
                .unwrap();
        }
        cache
    }

    #[test]
    fn watch_checkpoint_restore_is_refused_for_foreign_or_reconfigured_runtimes() {
        let (watch, level, configuration) = seek_checkpoint_fixture();

        // A different runtime instance never restores a foreign checkpoint.
        let mut source = seek_stepper(&watch, &level, &configuration);
        let mut cache = capture_seek_cache(&mut source, 12);
        assert_eq!(cache.entries.len(), 4);
        let mut other = seek_stepper(&watch, &level, &configuration);
        assert!(restore_checkpoint_from_cache(&mut other, &mut cache, 12)
            .unwrap()
            .is_none());
        assert!(cache.entries.is_empty());

        // A runtime configuration change after capture bumps the epoch.
        let mut source = seek_stepper(&watch, &level, &configuration);
        let mut cache = capture_seek_cache(&mut source, 12);
        source.runtime_mut().set_draw_tracing(false);
        assert!(restore_checkpoint_from_cache(&mut source, &mut cache, 12)
            .unwrap()
            .is_none());
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn watch_checkpoint_restore_is_refused_after_timeline_changes() {
        let (watch, level, configuration) = seek_checkpoint_fixture();
        let changes: [fn(&mut WatchFrameStepper<'_>); 4] = [
            |s| s.set_playback_speed(2.0).unwrap(),
            |s| s.set_watch_start_time(0.25).unwrap(),
            |s| s.set_watch_end_time(Some(0.1)),
            |s| s.set_max_sim_dt(1.0 / 120.0).unwrap(),
        ];
        for change in changes {
            let mut stepper = seek_stepper(&watch, &level, &configuration);
            let mut cache = capture_seek_cache(&mut stepper, 12);
            assert_eq!(cache.entries.len(), 4);
            change(&mut stepper);
            // The ring is checked lazily against the stepper's current
            // timeline, so a stale checkpoint is refused and dropped.
            assert!(restore_checkpoint_from_cache(&mut stepper, &mut cache, 12)
                .unwrap()
                .is_none());
            assert!(cache.entries.is_empty());
        }
    }

    #[test]
    fn watch_checkpoint_restore_reproduces_uninterrupted_execution() {
        let (watch, level, configuration) = seek_checkpoint_fixture();
        let mut reference = seek_stepper(&watch, &level, &configuration);
        let mut expected = Vec::new();
        for f in 0u64..=16 {
            expected.push(reference.advance_to(f).unwrap());
        }

        let mut stepper = seek_stepper(&watch, &level, &configuration);
        let mut cache = capture_seek_cache(&mut stepper, 16);
        // The stepper is already at frame 16, so each target below is a
        // backward seek that must be served from the ring.
        for target in [10u64, 5, 13] {
            let restored = restore_checkpoint_from_cache(&mut stepper, &mut cache, target)
                .unwrap()
                .expect("checkpoint applies to the same runtime");
            assert!(restored.frame_index <= target);
            let report = stepper.advance_to(target).unwrap();
            let want = &expected[target as usize];
            assert_eq!(report.timeline, want.timeline, "target {target}");
            assert_eq!(report.display_list, want.display_list, "target {target}");
            assert_eq!(
                report.runtime_update, want.runtime_update,
                "target {target}"
            );
            assert_eq!(
                stepper.runtime.global_memory.entries_for_block(1000),
                reference_memory_at(&watch, &level, &configuration, target),
                "target {target}"
            );
        }
    }

    /// Checkpoint of the stepper's current state, labelled `frame_index`.
    fn checkpoint_of(stepper: &WatchFrameStepper<'_>, frame_index: u64) -> WatchFrameCheckpoint {
        WatchFrameCheckpoint {
            frame_index,
            runtime: stepper.runtime.capture_checkpoint().unwrap(),
            stepper_last_frame_index: Some(frame_index),
            stepper_last_watch_time: stepper.last_watch_time,
            timeline: WatchTimelineKey::of(stepper),
            ui_event_index: 0,
            ui_gameplay_state: None,
            bytes: 0,
        }
    }

    #[test]
    fn watch_checkpoint_thinning_keeps_even_coverage() {
        let (watch, level, configuration) = seek_checkpoint_fixture();
        let mut stepper = seek_stepper(&watch, &level, &configuration);
        let mut cache = WatchCheckpointCache::new(4, 4);
        cache.timeline = WatchTimelineKey::of(&stepper);
        for f in 0u64..=40 {
            stepper
                .advance_to_with_hook(f, &mut |idx, rt| {
                    if cache.should_capture(idx) {
                        cache.insert(WatchFrameCheckpoint {
                            frame_index: idx,
                            runtime: rt.capture_checkpoint()?,
                            stepper_last_frame_index: Some(idx),
                            stepper_last_watch_time: Some(idx as f64 / 60.0),
                            timeline: cache.timeline,
                            ui_event_index: 0,
                            ui_gameplay_state: None,
                            bytes: 0,
                        });
                    }
                    Ok(())
                })
                .unwrap();
        }
        // Entry budget forces doubling; every retained frame lies on the interval,
        // the ring spans from frame zero to the last multiple of the interval, and
        // the spacing is uniform.
        let interval = cache.interval_frames;
        assert!(interval > 4, "thinning must have doubled the interval");
        assert!(cache.entries.len() <= 4);
        let frames: Vec<u64> = cache.entries.iter().map(|e| e.frame_index).collect();
        assert_eq!(frames.first(), Some(&0));
        assert_eq!(*frames.last().unwrap(), 40 / interval * interval);
        for pair in frames.windows(2) {
            assert_eq!(pair[1] - pair[0], interval);
        }
        assert_eq!(
            cache.total_bytes,
            cache.entries.iter().map(|e| e.bytes).sum::<usize>()
        );
    }

    #[test]
    fn watch_position_forward_and_backward_match_straight_stepping() {
        let (watch, level, configuration) = seek_checkpoint_fixture();
        let mut reference = seek_stepper(&watch, &level, &configuration);
        let mut expected = Vec::new();
        for f in 0u64..=16 {
            let report = reference.advance_to(f).unwrap();
            expected.push((
                report.display_list,
                reference.runtime.global_memory.entries_for_block(1000),
            ));
        }

        // The cache is captured from the same stepper that restores it: the
        // stepper ends at frame 16 and every restore below must be a checkpoint
        // of that runtime instance.
        let mut stepper = seek_stepper(&watch, &level, &configuration);
        let mut cache = capture_seek_cache(&mut stepper, 16);
        let check = |stepper: &mut WatchFrameStepper<'_>, frame: u64| {
            let report = stepper.advance_to(frame).unwrap();
            assert_eq!(
                report.display_list, expected[frame as usize].0,
                "frame {frame}"
            );
            assert_eq!(
                stepper.runtime.global_memory.entries_for_block(1000),
                expected[frame as usize].1,
                "frame {frame}"
            );
        };
        // Backward: stepper at 16, next render needs state after 1 -> restore frame 0.
        let positioned = restore_for_position(&mut stepper, Some(&mut cache), None, 1).unwrap();
        assert!(matches!(positioned, Positioned::Ready(Some(_))));
        assert_eq!(stepper.last_frame_index, Some(0));
        check(&mut stepper, 2);
        // Forward: stepper at 2, next render needs state after 12. The checkpoint at 12
        // lies ahead of the stepper, so it is restored instead of stepping.
        let positioned = restore_for_position(&mut stepper, Some(&mut cache), None, 12).unwrap();
        assert!(matches!(positioned, Positioned::Ready(Some(_))));
        assert_eq!(
            stepper.last_frame_index,
            Some(12),
            "forward seek restores frame 12"
        );
        check(&mut stepper, 13);
        // Backward again: stepper at 13, next render needs state after 4 -> frame 4.
        let positioned = restore_for_position(&mut stepper, Some(&mut cache), None, 4).unwrap();
        assert!(matches!(positioned, Positioned::Ready(Some(_))));
        assert_eq!(stepper.last_frame_index, Some(4));
        check(&mut stepper, 5);
    }

    #[test]
    fn watch_resume_point_restores_without_replay_and_is_never_a_cache_entry() {
        let (watch, level, configuration) = seek_checkpoint_fixture();
        let mut reference = seek_stepper(&watch, &level, &configuration);
        let mut expected = Vec::new();
        for f in 0u64..=14 {
            expected.push(reference.advance_to(f).unwrap().display_list);
        }

        // Pause at frame 10, capture the resume point, then move far ahead.
        let mut stepper = seek_stepper(&watch, &level, &configuration);
        stepper.advance_to(10).unwrap();
        let resume = checkpoint_of(&stepper, 10);
        stepper.advance_to(14).unwrap();

        // Without a restore point a backward position past the session is a rebuild.
        let mut ahead = seek_stepper(&watch, &level, &configuration);
        ahead.advance_to(14).unwrap();
        assert!(matches!(
            restore_for_position(&mut ahead, None, None, 10).unwrap(),
            Positioned::NeedsRebuild
        ));

        // With the resume point the session returns to frame 10 and Play continues exactly.
        let positioned = restore_for_position(&mut stepper, None, Some(&resume), 10).unwrap();
        assert!(matches!(positioned, Positioned::Ready(Some(_))));
        assert_eq!(stepper.last_frame_index, Some(10));
        let report = stepper.advance_to(11).unwrap();
        assert_eq!(report.display_list, expected[11]);
    }

    fn reference_memory_at(
        watch: &WatchData,
        level: &formats::LevelData,
        configuration: &serde_json::Value,
        target: u64,
    ) -> Vec<(usize, f64)> {
        let mut stepper = seek_stepper(watch, level, configuration);
        for f in 0..=target {
            stepper.advance_to(f).unwrap();
        }
        stepper.runtime.global_memory.entries_for_block(1000)
    }
}

#[cfg(test)]
#[path = "mv_composition_tests.rs"]
mod mv_composition_tests;

#[cfg(test)]
#[path = "dynamic_stage_tests.rs"]
mod dynamic_stage_tests;

/// Choose the background texture/quad for a frame according to the MV
/// Background Policy:
/// 1. When an MV frame is present, draw it over the black-cleared viewport so
///    letterboxing and transparent regions show pure black.
/// 2. When MV rendering is enabled without an explicit user background override
///    and no MV frame is available, keep the viewport pure black (`None`)
///    rather than revealing the `.scp` package's static background.
/// 3. When MV rendering is disabled, or when the user provided an explicit
///    background override, preserve the static background.
fn select_effective_background<'a>(
    mv_frame: Option<&'a crate::export_mv::MvFrame>,
    mv_enabled: bool,
    has_explicit_background_override: bool,
    static_background: Option<&'a formats::BackgroundAssets>,
    background_reference_quad: Option<[[f64; 2]; 4]>,
    runtime_quad: [[f64; 2]; 4],
    apply_engine_background_rotation: bool,
) -> Result<Option<(&'a formats::BackgroundAssets, [[f64; 2]; 4])>> {
    if let Some(frame) = mv_frame {
        let mv_quad = if apply_engine_background_rotation {
            let reference = background_reference_quad.context(
                "engine background rotation needs the selected Sonolus background geometry",
            )?;
            crate::runtime::transfer_runtime_background_transform(
                reference,
                runtime_quad,
                frame.quad,
            )
            .context("transferring Runtime Background transform to MV footage")?
        } else {
            frame.quad
        };
        Ok(Some((&frame.assets, mv_quad)))
    } else if mv_enabled && !has_explicit_background_override {
        Ok(None)
    } else {
        Ok(static_background.map(|assets| (assets, runtime_quad)))
    }
}

fn apply_replay_touch_overlay(rgb: &mut [u8], resources: &FrameRenderResources, time: f64) {
    if !resources.replay_touch_config.enabled {
        return;
    }
    if let Some(track) = resources.replay_touch_track.as_ref() {
        crate::replay_touch::render_replay_touches_rgb24(
            rgb,
            resources.width,
            resources.height,
            track,
            time,
            &resources.replay_touch_config,
        );
    }
}

#[cfg(test)]
mod mv_background_policy_tests {
    use super::*;

    fn solid_bg(rgba: [u8; 4]) -> formats::BackgroundAssets {
        formats::BackgroundAssets {
            width: 1,
            height: 1,
            rgba: rgba.to_vec(),
            data: formats::BackgroundData {
                aspect_ratio: Some(16.0 / 9.0),
                fit: "width".to_owned(),
                color: "#000000".to_owned(),
                scale_x: None,
                scale_y: None,
            },
            configuration: formats::BackgroundConfiguration {
                blur: 0.0,
                mask: "#0000".to_owned(),
            },
        }
    }

    fn unit_quad() -> [[f64; 2]; 4] {
        [[-1.0, -1.0], [-1.0, 1.0], [1.0, 1.0], [1.0, -1.0]]
    }

    fn letterbox_quad() -> [[f64; 2]; 4] {
        [[-1.0, -0.75], [-1.0, 0.75], [1.0, 0.75], [1.0, -0.75]]
    }

    #[test]
    fn mv_enabled_without_frame_defaults_to_black_over_scp_background() {
        let scp_bg = solid_bg([20, 120, 220, 255]);
        let selected =
            select_effective_background(None, true, false, Some(&scp_bg), None, unit_quad(), false)
                .unwrap();
        assert!(
            selected.is_none(),
            "MV enabled without explicit override must leave black clear instead of showing SCP background"
        );
    }

    #[test]
    fn mv_disabled_preserves_normal_scp_background() {
        let scp_bg = solid_bg([20, 120, 220, 255]);
        let quad = unit_quad();
        let (assets, out_quad) =
            select_effective_background(None, false, false, Some(&scp_bg), None, quad, false)
                .unwrap()
                .expect("normal SCP background must remain active when MV is disabled");
        assert_eq!(assets.rgba, scp_bg.rgba);
        assert_eq!(out_quad, quad);
    }

    #[test]
    fn explicit_background_override_is_preserved_even_when_mv_enabled() {
        let override_bg = solid_bg([255, 80, 40, 255]);
        let quad = unit_quad();
        let (assets, out_quad) =
            select_effective_background(None, true, true, Some(&override_bg), None, quad, false)
                .unwrap()
                .expect("explicit user background override must be preserved");
        assert_eq!(assets.rgba, override_bg.rgba);
        assert_eq!(out_quad, quad);
    }

    #[test]
    fn mv_frame_uses_mv_assets_and_letterbox_quad() {
        let scp_bg = solid_bg([20, 120, 220, 255]);
        let mv_quad = letterbox_quad();
        let mv_frame = crate::export_mv::MvFrame {
            assets: solid_bg([10, 200, 30, 255]),
            nv12: None,
            identity: crate::gpu_render::AtlasIdentity::Content([7; 20]),
            quad: mv_quad,
            media_pts: 1.5,
        };
        let (assets, out_quad) = select_effective_background(
            Some(&mv_frame),
            true,
            false,
            Some(&scp_bg),
            None,
            unit_quad(),
            false,
        )
        .unwrap()
        .expect("MV frame must be selected when present");
        assert_eq!(assets.rgba, mv_frame.assets.rgba);
        assert_eq!(out_quad, mv_quad);
    }

    #[test]
    fn replay_touch_overlay_is_noop_when_disabled_and_draws_ring_when_enabled() {
        let track = crate::replay_touch::ReplayTouchTrack {
            play_area: crate::replay_touch::PlayArea {
                width: 16.0,
                height: 16.0,
            },
            touches: vec![crate::replay_touch::ReplayTouch {
                start_time: 1.0,
                end_time: 1.5,
                x: 0.0,
                y: 0.0,
            }],
        };
        let width = 128u32;
        let height = 128u32;
        let base = vec![12u8; (width * height * 3) as usize];

        let mut disabled_buf = base.clone();
        let disabled_cfg = crate::replay_touch::ReplayTouchOverlayConfig::default();
        crate::replay_touch::render_replay_touches_rgb24(
            &mut disabled_buf,
            width,
            height,
            &track,
            1.25,
            &disabled_cfg,
        );
        assert_eq!(
            disabled_buf, base,
            "disabled replay touch must be bit-identical"
        );

        let mut enabled_buf = base.clone();
        let enabled_cfg = crate::replay_touch::ReplayTouchOverlayConfig {
            enabled: true,
            opacity: 0.65,
            radius: 28.0,
            thickness: 4.0,
            replay_path: None,
        };
        crate::replay_touch::render_replay_touches_rgb24(
            &mut enabled_buf,
            width,
            height,
            &track,
            1.25,
            &enabled_cfg,
        );
        assert_ne!(enabled_buf, base, "enabled replay touch must draw ring");
        // Center stays transparent (exact base background).
        let center_idx = ((64 * width + 64) * 3) as usize;
        assert_eq!(&enabled_buf[center_idx..center_idx + 3], &[12, 12, 12]);
        // Perimeter at radius 28 is blended grey (> base).
        let ring_idx = ((64 * width + 92) * 3) as usize;
        assert!(enabled_buf[ring_idx] > 100);
    }
}

#[cfg(test)]
#[path = "sdb_particle_tests.rs"]
mod sdb_particle_tests;
