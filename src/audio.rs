//! Small deterministic PCM mixer for Sonolus EffectData clips used by offline video export.

use crate::{
    formats::EffectAssets,
    runtime::{
        AudioEffectEvent, ScheduledEffect, ScheduledLoopedEffect, ScheduledLoopedEffectStop,
    },
};
use anyhow::{bail, Context, Result};
use sha1::Digest;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    io::{BufWriter, Read, Write},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex, OnceLock, Weak,
    },
};

const CHUNK_FRAMES: usize = 16_384;

#[derive(Debug)]
pub(crate) struct SfxFileMixResult {
    pub wav_file: Option<tempfile::NamedTempFile>,
    pub pcm_sha1: Option<String>,
    pub warnings: Vec<String>,
    pub unique_resources: usize,
    pub ffmpeg_decodes: usize,
    pub playback_events: usize,
}

struct PreparedMixEvent {
    clip: Arc<PcmClip>,
    source_frame: usize,
    output_frame: usize,
    max_output: usize,
    source_step: f64,
    looping: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SfxMixResult {
    pub wav: Option<Vec<u8>>,
    /// SHA-1 of the deterministic interleaved S16LE PCM payload, excluding
    /// the WAV header. Encoded AAC bytes are intentionally not treated as the
    /// audio reference layer because codec/container output can vary.
    pub pcm_sha1: Option<String>,
    pub warnings: Vec<String>,
    pub unique_resources: usize,
    pub ffmpeg_decodes: usize,
    pub playback_events: usize,
}

#[derive(Debug, Clone)]
struct PcmClip {
    rate: u32,
    channels: usize,
    samples: Vec<f32>,
}

const DECODED_SFX_CACHE_MAX_BYTES: usize = 256 * 1024 * 1024;
const DECODED_SFX_CACHE_MAX_ENTRIES: usize = 128;

struct CachedPcmClip {
    clip: Arc<PcmClip>,
    byte_len: usize,
    last_used: u64,
}

#[derive(Default)]
struct DecodedSfxCache {
    clips: HashMap<[u8; 20], CachedPcmClip>,
    retained_bytes: usize,
    clock: u64,
    generation: u64,
}

impl DecodedSfxCache {
    fn get(&mut self, key: &[u8; 20]) -> Option<Arc<PcmClip>> {
        self.clock = self.clock.wrapping_add(1);
        let tick = self.clock;
        let entry = self.clips.get_mut(key)?;
        entry.last_used = tick;
        Some(Arc::clone(&entry.clip))
    }

    fn insert(&mut self, key: [u8; 20], clip: Arc<PcmClip>) {
        let byte_len = std::mem::size_of_val(clip.samples.as_slice());
        if byte_len > DECODED_SFX_CACHE_MAX_BYTES {
            return;
        }
        while self.clips.len() >= DECODED_SFX_CACHE_MAX_ENTRIES
            || self.retained_bytes.saturating_add(byte_len) > DECODED_SFX_CACHE_MAX_BYTES
        {
            let Some(oldest) = self
                .clips
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(removed) = self.clips.remove(&oldest) {
                self.retained_bytes = self.retained_bytes.saturating_sub(removed.byte_len);
            }
        }
        self.clock = self.clock.wrapping_add(1);
        self.retained_bytes = self.retained_bytes.saturating_add(byte_len);
        self.clips.insert(
            key,
            CachedPcmClip {
                clip,
                byte_len,
                last_used: self.clock,
            },
        );
    }

    fn clear(&mut self) -> usize {
        let count = self.clips.len();
        self.clips.clear();
        self.retained_bytes = 0;
        self.generation = self.generation.wrapping_add(1);
        count
    }

    fn insert_if_generation(&mut self, generation: u64, key: [u8; 20], clip: Arc<PcmClip>) -> bool {
        if self.generation != generation {
            return false;
        }
        self.insert(key, clip);
        true
    }
}

static DECODED_SFX: OnceLock<Mutex<DecodedSfxCache>> = OnceLock::new();
static SFX_FFMPEG_DECODES: AtomicUsize = AtomicUsize::new(0);
type DecodedSfxGateRegistry = Mutex<HashMap<[u8; 20], Weak<Mutex<()>>>>;
static DECODED_SFX_GATES: OnceLock<DecodedSfxGateRegistry> = OnceLock::new();

fn decoded_sfx_gate(key: [u8; 20]) -> Result<Arc<Mutex<()>>> {
    let mut gates = DECODED_SFX_GATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .map_err(|_| anyhow::anyhow!("SFX decode gate map poisoned"))?;
    gates.retain(|_, gate| gate.strong_count() != 0);
    if let Some(gate) = gates.get(&key).and_then(Weak::upgrade) {
        return Ok(gate);
    }
    let gate = Arc::new(Mutex::new(()));
    gates.insert(key, Arc::downgrade(&gate));
    Ok(gate)
}

/// Mix supported Watch play and loop events into stereo PCM16 WAV at 44.1 kHz.
/// Clip encodings outside uncompressed PCM16 mono/stereo are rejected explicitly.
pub fn mix_effects_wav(
    assets: &EffectAssets,
    bindings: &BTreeMap<i64, String>,
    events: &[AudioEffectEvent],
    scheduled: &[ScheduledEffect],
    loop_starts: &[ScheduledLoopedEffect],
    loop_stops: &[ScheduledLoopedEffectStop],
    timeline_start: f64,
    duration: f64,
) -> Result<SfxMixResult> {
    mix_effects_wav_with_pcm_hash(
        assets,
        bindings,
        events,
        scheduled,
        loop_starts,
        loop_stops,
        timeline_start,
        duration,
        1.0,
        false,
    )
}

/// Profiling-only SFX mixer entry point. Ordinary rendering leaves PCM hashing
/// disabled; regression media capture opts in so it can compare pre-AAC data.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mix_effects_wav_with_pcm_hash(
    assets: &EffectAssets,
    bindings: &BTreeMap<i64, String>,
    events: &[AudioEffectEvent],
    scheduled: &[ScheduledEffect],
    loop_starts: &[ScheduledLoopedEffect],
    loop_stops: &[ScheduledLoopedEffectStop],
    timeline_start: f64,
    duration: f64,
    sfx_volume: f64,
    capture_pcm_hash: bool,
) -> Result<SfxMixResult> {
    if !timeline_start.is_finite() || !duration.is_finite() || duration <= 0.0 {
        bail!("SFX mix timeline must be finite and duration positive");
    }
    if !sfx_volume.is_finite() || !(0.0..=1.0).contains(&sfx_volume) {
        bail!("SFX volume must be finite and in 0.0..=1.0");
    }
    if sfx_volume == 0.0 {
        return Ok(SfxMixResult {
            wav: None,
            pcm_sha1: None,
            warnings: Vec::new(),
            unique_resources: 0,
            ffmpeg_decodes: 0,
            playback_events: 0,
        });
    }
    let active =
        collect_active_effect_events(bindings, events, scheduled, loop_starts, loop_stops)?;
    if active.is_empty() {
        return Ok(SfxMixResult {
            wav: None,
            pcm_sha1: None,
            warnings: Vec::new(),
            unique_resources: 0,
            ffmpeg_decodes: 0,
            playback_events: 0,
        });
    }

    let sample_rate = 44_100_u32;
    let frames = crate::export_timeline::sample_frames(duration) as usize;
    let mut wav_out = Vec::new();
    let (pcm_sha1, warnings, unique_resources, ffmpeg_decodes, playback_events, has_playable_event) =
        mix_effects_wav_streaming(
            assets,
            active,
            timeline_start,
            duration,
            sample_rate,
            frames,
            sfx_volume,
            capture_pcm_hash,
            &mut wav_out,
        )?;
    if !has_playable_event {
        return Ok(SfxMixResult {
            wav: None,
            pcm_sha1: None,
            warnings,
            unique_resources,
            ffmpeg_decodes,
            playback_events,
        });
    }
    Ok(SfxMixResult {
        wav: Some(wav_out),
        pcm_sha1,
        warnings,
        unique_resources,
        ffmpeg_decodes,
        playback_events,
    })
}

/// Bounded-memory SFX mixer that streams deterministic stereo PCM16 WAV directly
/// to a temporary file using a fixed `CHUNK_FRAMES` working window.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mix_effects_wav_to_file(
    assets: &EffectAssets,
    bindings: &BTreeMap<i64, String>,
    events: &[AudioEffectEvent],
    scheduled: &[ScheduledEffect],
    loop_starts: &[ScheduledLoopedEffect],
    loop_stops: &[ScheduledLoopedEffectStop],
    timeline_start: f64,
    duration: f64,
    sfx_volume: f64,
    capture_pcm_hash: bool,
) -> Result<SfxFileMixResult> {
    if !timeline_start.is_finite() || !duration.is_finite() || duration <= 0.0 {
        bail!("SFX mix timeline must be finite and duration positive");
    }
    if !sfx_volume.is_finite() || !(0.0..=1.0).contains(&sfx_volume) {
        bail!("SFX volume must be finite and in 0.0..=1.0");
    }
    if sfx_volume == 0.0 {
        return Ok(SfxFileMixResult {
            wav_file: None,
            pcm_sha1: None,
            warnings: Vec::new(),
            unique_resources: 0,
            ffmpeg_decodes: 0,
            playback_events: 0,
        });
    }
    let active =
        collect_active_effect_events(bindings, events, scheduled, loop_starts, loop_stops)?;
    if active.is_empty() {
        return Ok(SfxFileMixResult {
            wav_file: None,
            pcm_sha1: None,
            warnings: Vec::new(),
            unique_resources: 0,
            ffmpeg_decodes: 0,
            playback_events: 0,
        });
    }
    let sample_rate = 44_100_u32;
    let frames = crate::export_timeline::sample_frames(duration) as usize;
    let file = tempfile::Builder::new().suffix(".wav").tempfile()?;
    let (pcm_sha1, warnings, unique_resources, ffmpeg_decodes, playback_events, has_playable_event) = {
        let mut writer = BufWriter::new(file.as_file().try_clone()?);
        let result = mix_effects_wav_streaming(
            assets,
            active,
            timeline_start,
            duration,
            sample_rate,
            frames,
            sfx_volume,
            capture_pcm_hash,
            &mut writer,
        )?;
        writer.flush()?;
        result
    };
    Ok(SfxFileMixResult {
        wav_file: has_playable_event.then_some(file),
        pcm_sha1,
        warnings,
        unique_resources,
        ffmpeg_decodes,
        playback_events,
    })
}

/// Apply the timeline's playback speed mode (`PreservePitch`, `PitchShift`, or
/// `Mute`) to an already-mixed 44.1 kHz stereo SFX WAV stem via FFmpeg.
pub(crate) fn apply_sfx_speed_filter(
    installation: &crate::ffmpeg::FfmpegInstallation,
    input_wav: &std::path::Path,
    timeline: crate::export_timeline::ExportTimeline,
    output_sample_frames: u64,
    control: &crate::export_control::ExportControl,
) -> Result<Option<tempfile::NamedTempFile>> {
    if timeline.audio_speed_mode == crate::export_timeline::AudioSpeedMode::Mute {
        return Ok(None);
    }
    let out = tempfile::Builder::new().suffix(".wav").tempfile()?;
    let filter = timeline.sfx_filter(output_sample_frames);
    let output = control
        .output(
            crate::export_control::hide_child_window(&mut Command::new(&installation.ffmpeg))
                .args(["-hide_banner", "-loglevel", "error", "-y", "-i"])
                .arg(input_wav)
                .args([
                    "-af",
                    &filter,
                    "-ar",
                    &crate::export_timeline::AUDIO_RATE.to_string(),
                    "-ac",
                    "2",
                    "-c:a",
                    "pcm_s16le",
                    "-f",
                    "wav",
                ])
                .arg(out.path()),
        )
        .context("applying playback speed filter to SFX stem")?;
    if !output.status.success() {
        bail!(
            "SFX speed filter failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    Ok(Some(out))
}

fn collect_active_effect_events(
    bindings: &BTreeMap<i64, String>,
    events: &[AudioEffectEvent],
    scheduled: &[ScheduledEffect],
    loop_starts: &[ScheduledLoopedEffect],
    loop_stops: &[ScheduledLoopedEffectStop],
) -> Result<Vec<(String, f64, Option<f64>, f64, bool)>> {
    let mut active = Vec::<(String, f64, Option<f64>, f64, bool)>::new();
    for event in events {
        match *event {
            AudioEffectEvent::Play {
                clip_id,
                minimum_distance,
                requested_at,
            } => {
                if !minimum_distance.is_finite() || !requested_at.is_finite() {
                    bail!("immediate effect event contains a non-finite parameter");
                }
                let name = resolve(bindings, clip_id)?;
                active.push((name, requested_at, None, minimum_distance, false));
            }
            AudioEffectEvent::StartLoop { .. } | AudioEffectEvent::StopLoop { .. } => {}
        }
    }
    for event in scheduled {
        if !event.time.is_finite()
            || !event.requested_at.is_finite()
            || !event.minimum_distance.is_finite()
        {
            bail!("scheduled effect event contains a non-finite parameter");
        }
        let name = resolve(bindings, event.clip_id)?;
        active.push((name, event.time, None, event.minimum_distance, false));
    }
    for start in loop_starts {
        if !start.start_time.is_finite() || !start.requested_at.is_finite() {
            bail!("scheduled loop start contains a non-finite parameter");
        }
        let name = resolve(bindings, start.clip_id)?;
        let end = loop_stops
            .iter()
            .find(|stop| stop.instance_id == start.instance_id)
            .map(|stop| stop.end_time);
        active.push((name, start.start_time, end, start.instance_id as f64, true));
    }
    let mut immediate = HashMap::<i64, (String, f64)>::new();
    for event in events {
        match event {
            AudioEffectEvent::StartLoop {
                instance_id,
                clip_id,
                requested_at,
            } => {
                if !requested_at.is_finite() {
                    bail!("immediate loop start time must be finite");
                }
                immediate.insert(*instance_id, (resolve(bindings, *clip_id)?, *requested_at));
            }
            AudioEffectEvent::StopLoop {
                instance_id,
                requested_at,
            } => {
                if !requested_at.is_finite() {
                    bail!("immediate loop stop time must be finite");
                }
                if let Some((name, start)) = immediate.remove(instance_id) {
                    active.push((name, start, Some(*requested_at), *instance_id as f64, true));
                }
            }
            _ => {}
        }
    }
    active.extend(
        immediate
            .into_iter()
            .map(|(id, (name, start))| (name, start, None, id as f64, true)),
    );
    Ok(active)
}

#[allow(clippy::too_many_arguments)]
fn mix_effects_wav_streaming<W: Write>(
    assets: &EffectAssets,
    mut active: Vec<(String, f64, Option<f64>, f64, bool)>,
    timeline_start: f64,
    duration: f64,
    sample_rate: u32,
    frames: usize,
    sfx_volume: f64,
    capture_pcm_hash: bool,
    writer: &mut W,
) -> Result<(Option<String>, Vec<String>, usize, usize, usize, bool)> {
    let data_bytes = (frames as u64)
        .checked_mul(4)
        .context("SFX PCM byte count overflow")?;
    if data_bytes > u32::MAX as u64 - 36 {
        bail!("SFX WAV output exceeds 4 GiB RIFF/WAVE limit ({data_bytes} PCM bytes)");
    }

    let mut decoded = BTreeMap::new();
    let mut last_play = BTreeMap::<String, f64>::new();
    let mut warned = BTreeSet::<String>::new();
    let mut warnings = Vec::new();
    let mut prepared = Vec::<PreparedMixEvent>::new();
    active.sort_by(|a, b| a.1.total_cmp(&b.1));
    let playback_events = active.len();
    let mut ffmpeg_decodes = 0;

    for (name, start, end, minimum_distance, looping) in active {
        let Some(source_start) = start
            .max(timeline_start)
            .partial_cmp(&(timeline_start + duration))
            .filter(|o| *o == std::cmp::Ordering::Less)
            .map(|_| start.max(timeline_start))
        else {
            continue;
        };
        if let Some(previous) = last_play.get(&name) {
            if !looping && start - *previous < minimum_distance.max(0.0) {
                continue;
            }
        }
        // Matches Sonolus v1.1.5 AudioSystem: only non-looped Play commands update last_play.
        if !looping {
            last_play.insert(name.clone(), start);
        }
        if !decoded.contains_key(&name) {
            let payload = assets
                .clips
                .get(&name)
                .and_then(Option::as_ref)
                .filter(|bytes| !bytes.is_empty());
            let Some(bytes) = payload else {
                if warned.insert(name.clone()) {
                    warnings.push(format!(
                        "SFX clip {name:?} is unavailable (missing resource binding or audio payload); skipping its events"
                    ));
                }
                continue;
            };
            let (clip, was_decoded) = decode_sfx_cached(bytes)
                .with_context(|| format!("decoding SFX clip {name:?} with FFmpeg"))?;
            ffmpeg_decodes += usize::from(was_decoded);
            decoded.insert(name.clone(), clip);
        }
        let clip = Arc::clone(decoded.get(&name).unwrap());
        let source_frame = ((source_start - start).max(0.0) * f64::from(clip.rate)) as usize;
        let output_frame = ((start - timeline_start).max(0.0) * f64::from(sample_rate)) as usize;
        let until = end
            .unwrap_or(timeline_start + duration)
            .min(timeline_start + duration);
        let max_output = (crate::export_timeline::sample_frames((until - timeline_start).max(0.0))
            as usize)
            .min(frames);
        if output_frame < max_output {
            prepared.push(PreparedMixEvent {
                source_step: f64::from(clip.rate) / f64::from(sample_rate),
                clip,
                source_frame,
                output_frame,
                max_output,
                looping,
            });
        }
    }

    if prepared.is_empty() {
        return Ok((
            None,
            warnings,
            decoded.len(),
            ffmpeg_decodes,
            playback_events,
            false,
        ));
    }

    write_wav_header(writer, sample_rate, 2, data_bytes as u32)?;

    let mut mix_chunk = vec![[0.0_f32; 2]; CHUNK_FRAMES];
    let mut pcm_chunk = vec![0_u8; CHUNK_FRAMES * 4];
    let mut hasher = capture_pcm_hash.then(sha1::Sha1::new);
    let volume = sfx_volume as f32;

    let mut chunk_start = 0_usize;
    while chunk_start < frames {
        let chunk_end = (chunk_start + CHUNK_FRAMES).min(frames);
        let chunk_len = chunk_end - chunk_start;
        for sample in &mut mix_chunk[..chunk_len] {
            *sample = [0.0_f32; 2];
        }
        for ev in &prepared {
            if ev.max_output <= chunk_start || ev.output_frame >= chunk_end {
                continue;
            }
            let source_frames = ev.clip.samples.len() / ev.clip.channels;
            let start_out = ev.output_frame.max(chunk_start);
            let end_out = ev.max_output.min(chunk_end);
            for out in start_out..end_out {
                let position =
                    ev.source_frame as f64 + (out - ev.output_frame) as f64 * ev.source_step;
                let mut src = position.floor() as usize;
                if ev.looping {
                    src %= source_frames.max(1);
                } else if src >= source_frames {
                    break;
                }
                let next = if ev.looping {
                    (src + 1) % source_frames.max(1)
                } else {
                    (src + 1).min(source_frames.saturating_sub(1))
                };
                let fraction = (position.fract()) as f32;
                let left0 = ev.clip.samples[src * ev.clip.channels];
                let right0 = if ev.clip.channels == 2 {
                    ev.clip.samples[src * 2 + 1]
                } else {
                    left0
                };
                let left1 = ev.clip.samples[next * ev.clip.channels];
                let right1 = if ev.clip.channels == 2 {
                    ev.clip.samples[next * 2 + 1]
                } else {
                    left1
                };
                let left = left0 + (left1 - left0) * fraction;
                let right = right0 + (right1 - right0) * fraction;
                let slot = &mut mix_chunk[out - chunk_start];
                slot[0] += left;
                slot[1] += right;
            }
        }
        let byte_len = chunk_len * 4;
        for (idx, frame) in mix_chunk[..chunk_len].iter().enumerate() {
            let l = ((frame[0] * volume).clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let r = ((frame[1] * volume).clamp(-1.0, 1.0) * 32767.0).round() as i16;
            let base = idx * 4;
            pcm_chunk[base..base + 2].copy_from_slice(&l.to_le_bytes());
            pcm_chunk[base + 2..base + 4].copy_from_slice(&r.to_le_bytes());
        }
        if let Some(h) = hasher.as_mut() {
            h.update(&pcm_chunk[..byte_len]);
        }
        writer.write_all(&pcm_chunk[..byte_len])?;
        chunk_start = chunk_end;
    }

    let pcm_sha1 = hasher.map(|h| format!("{:x}", h.finalize()));
    Ok((
        pcm_sha1,
        warnings,
        decoded.len(),
        ffmpeg_decodes,
        playback_events,
        true,
    ))
}

fn write_wav_header<W: Write>(
    writer: &mut W,
    rate: u32,
    channels: u16,
    data_bytes: u32,
) -> Result<()> {
    let mut header = [0_u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&(36_u32 + data_bytes).to_le_bytes());
    header[8..16].copy_from_slice(b"WAVEfmt ");
    header[16..20].copy_from_slice(&16_u32.to_le_bytes());
    header[20..22].copy_from_slice(&1_u16.to_le_bytes());
    header[22..24].copy_from_slice(&channels.to_le_bytes());
    header[24..28].copy_from_slice(&rate.to_le_bytes());
    header[28..32].copy_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    header[32..34].copy_from_slice(&(channels * 2).to_le_bytes());
    header[34..36].copy_from_slice(&16_u16.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    writer.write_all(&header)?;
    Ok(())
}

fn resolve(bindings: &BTreeMap<i64, String>, id: i64) -> Result<String> {
    Ok(bindings
        .get(&id)
        .cloned()
        .unwrap_or_else(|| format!("<unbound clip ID {id}>")))
}

pub(crate) fn clip_duration(bytes: &[u8]) -> Result<f64> {
    let (clip, _) = decode_sfx_cached(bytes)?;
    Ok(clip.samples.len() as f64 / clip.channels as f64 / f64::from(clip.rate))
}

/// Warm the thread-safe SFX decode cache for the supplied clip payloads
/// concurrently with video rendering so post-render mixing hits memory.
pub(crate) fn predecode_clip_payloads(
    clips: &[Vec<u8>],
    cancel: &std::sync::atomic::AtomicBool,
) -> usize {
    let mut warmed = 0usize;
    for bytes in clips {
        if cancel.load(std::sync::atomic::Ordering::Acquire) {
            break;
        }
        if !bytes.is_empty() {
            if let Ok((_, true)) = decode_sfx_cached(bytes) {
                warmed += 1;
            }
        }
    }
    warmed
}

/// Decode extensionless Sonolus audio through the shared FFmpeg installation.
/// The content cache is shared by duration inference and the later mixer, so a
/// resource is transcoded at most once during this process.
fn decode_sfx_cached(bytes: &[u8]) -> Result<(Arc<PcmClip>, bool)> {
    let key: [u8; 20] = sha1::Sha1::digest(bytes).into();
    let cache = DECODED_SFX.get_or_init(|| Mutex::new(DecodedSfxCache::default()));
    if let Some(clip) = cache
        .lock()
        .map_err(|_| anyhow::anyhow!("SFX decode cache poisoned"))?
        .get(&key)
    {
        return Ok((clip, false));
    }

    let gate = decoded_sfx_gate(key)?;
    let _gate_guard = gate
        .lock()
        .map_err(|_| anyhow::anyhow!("SFX per-content decode gate poisoned"))?;
    let (generation, cached) = {
        let mut cache = cache
            .lock()
            .map_err(|_| anyhow::anyhow!("SFX decode cache poisoned"))?;
        (cache.generation, cache.get(&key))
    };
    if let Some(clip) = cached {
        return Ok((clip, false));
    }

    // Decoding happens outside the shared LRU lock. Same-resource callers are
    // serialized by the content gate, while unrelated clips can decode in
    // parallel. A clear advances generation so this result cannot repopulate
    // the cache after the user's clear action.
    let clip = Arc::new(decode_sfx_ffmpeg(bytes)?);
    cache
        .lock()
        .map_err(|_| anyhow::anyhow!("SFX decode cache poisoned"))?
        .insert_if_generation(generation, key, Arc::clone(&clip));
    SFX_FFMPEG_DECODES.fetch_add(1, Ordering::Relaxed);
    Ok((clip, true))
}

pub(crate) fn decode_cache_stats() -> (usize, usize) {
    let resources = DECODED_SFX
        .get()
        .and_then(|cache| cache.lock().ok().map(|cache| cache.clips.len()))
        .unwrap_or(0);
    (resources, SFX_FFMPEG_DECODES.load(Ordering::Relaxed))
}

pub(crate) fn decoded_sfx_cache_info() -> (usize, u64, u64) {
    let (entries, bytes) = DECODED_SFX
        .get()
        .and_then(|cache| {
            cache
                .lock()
                .ok()
                .map(|cache| (cache.clips.len(), cache.retained_bytes as u64))
        })
        .unwrap_or_default();
    (entries, bytes, DECODED_SFX_CACHE_MAX_BYTES as u64)
}

pub(crate) fn clear_decoded_sfx_cache() -> usize {
    DECODED_SFX
        .get()
        .and_then(|cache| cache.lock().ok().map(|mut cache| cache.clear()))
        .unwrap_or(0)
}

fn decode_sfx_ffmpeg(bytes: &[u8]) -> Result<PcmClip> {
    let installation = crate::ffmpeg::resolve().context("resolving FFmpeg for SFX decoding")?;
    let mut child =
        crate::export_control::hide_child_window(&mut Command::new(&installation.ffmpeg))
            .args([
                "-hide_banner",
                "-loglevel",
                "error",
                "-i",
                "pipe:0",
                "-acodec",
                "pcm_f32le",
                "-ar",
                "44100",
                "-f",
                "wav",
                "pipe:1",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("starting {}", installation.ffmpeg.display()))?;
    let mut stdout = child.stdout.take().context("FFmpeg stdout unavailable")?;
    let reader = std::thread::spawn(move || {
        let mut pcm = Vec::new();
        stdout.read_to_end(&mut pcm).map(|_| pcm)
    });
    let mut stderr = child.stderr.take().context("FFmpeg stderr unavailable")?;
    let error_reader = std::thread::spawn(move || {
        let mut message = String::new();
        stderr.read_to_string(&mut message).map(|_| message)
    });
    let write_result = child
        .stdin
        .take()
        .context("FFmpeg stdin unavailable")?
        .write_all(bytes);
    let status = child.wait().context("waiting for FFmpeg SFX decode")?;
    let pcm = reader
        .join()
        .map_err(|_| anyhow::anyhow!("FFmpeg PCM reader thread panicked"))?
        .context("reading FFmpeg PCM output")?;
    let stderr = error_reader
        .join()
        .map_err(|_| anyhow::anyhow!("FFmpeg error reader thread panicked"))?
        .context("reading FFmpeg diagnostics")?;
    if let Err(error) = write_result {
        bail!("feeding SFX bytes to FFmpeg: {error}");
    }
    if !status.success() {
        bail!("FFmpeg exited with {status}: {}", stderr.trim());
    }
    let decoded = decode_pcm_wav(&pcm).context("parsing FFmpeg's canonical PCM WAV stream")?;
    if decoded.rate != 44_100 || !matches!(decoded.channels, 1 | 2) {
        bail!(
            "FFmpeg returned {} Hz audio with {} channels; the mixer requires 44.1 kHz mono/stereo",
            decoded.rate,
            decoded.channels
        );
    }
    Ok(decoded)
}

#[cfg(test)]
fn decode_wav(bytes: &[u8]) -> Result<PcmClip> {
    decode_pcm_wav(bytes)
}

fn decode_pcm_wav(bytes: &[u8]) -> Result<PcmClip> {
    if bytes.len() < 44 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        bail!("unsupported audio: expected RIFF/WAVE");
    }
    let mut offset = 12;
    let mut format = None;
    let mut data = None;
    while offset + 8 <= bytes.len() {
        let id = &bytes[offset..offset + 4];
        let size = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap()) as usize;
        let begin = offset + 8;
        // WAV written to a pipe cannot seek back to fill RIFF/data sizes.
        // FFmpeg uses 0xffffffff for the final data chunk in that case.
        if id == b"data" && size == u32::MAX as usize {
            data = Some(&bytes[begin..]);
            break;
        }
        let end = begin
            .checked_add(size)
            .context("WAV chunk length overflow")?;
        if end > bytes.len() {
            bail!("truncated WAV chunk");
        }
        if id == b"fmt " && size >= 16 {
            let tag = u16::from_le_bytes(bytes[begin..begin + 2].try_into().unwrap());
            let bits = u16::from_le_bytes(bytes[begin + 14..begin + 16].try_into().unwrap());
            let effective_format = if tag == 0xfffe && size >= 40 {
                let extension_size =
                    u16::from_le_bytes(bytes[begin + 16..begin + 18].try_into().unwrap());
                let valid_bits =
                    u16::from_le_bytes(bytes[begin + 18..begin + 20].try_into().unwrap());
                let subformat = &bytes[begin + 24..begin + 40];
                const PCM_SUBFORMAT: [u8; 16] =
                    [1, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
                const FLOAT_SUBFORMAT: [u8; 16] =
                    [3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113];
                if extension_size < 22 || valid_bits != bits {
                    0
                } else if subformat == PCM_SUBFORMAT {
                    1
                } else if subformat == FLOAT_SUBFORMAT {
                    3
                } else {
                    0
                }
            } else {
                tag
            };
            format = Some((
                effective_format,
                u16::from_le_bytes(bytes[begin + 2..begin + 4].try_into().unwrap()),
                u32::from_le_bytes(bytes[begin + 4..begin + 8].try_into().unwrap()),
                bits,
            ));
        } else if id == b"data" {
            data = Some(&bytes[begin..end]);
        }
        offset = end + (size & 1);
    }
    let (format, channels, rate, bits) = format.context("WAV has no fmt chunk")?;
    if !((format == 1 && bits == 16) || (format == 3 && bits == 32)) || !matches!(channels, 1 | 2) {
        bail!("unsupported WAV: require PCM16 or float32 mono/stereo");
    }
    if rate == 0 {
        bail!("WAV sample rate must be positive");
    }
    let raw = data.context("WAV has no data chunk")?;
    let bytes_per_sample = usize::from(bits / 8);
    if raw.len() % bytes_per_sample != 0 {
        bail!("WAV payload ends with an incomplete audio sample");
    }
    let samples: Vec<f32> = if format == 1 {
        raw.chunks_exact(2)
            .map(|chunk| f32::from(i16::from_le_bytes([chunk[0], chunk[1]])) / 32768.0)
            .collect()
    } else {
        raw.chunks_exact(4)
            .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
            .collect()
    };
    if samples.is_empty() || samples.len() % channels as usize != 0 {
        bail!("WAV contains no complete PCM frames");
    }
    Ok(PcmClip {
        rate,
        channels: channels as usize,
        samples,
    })
}

pub(crate) fn wav_header(rate: u32, channels: u16, pcm: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(44 + pcm.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36_u32 + pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16_u32.to_le_bytes());
    out.extend_from_slice(&1_u16.to_le_bytes());
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(channels) * 2).to_le_bytes());
    out.extend_from_slice(&(channels * 2).to_le_bytes());
    out.extend_from_slice(&16_u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    out.extend_from_slice(pcm);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoded_sfx_cache_is_lru_bounded_and_clear_keeps_active_clips_alive() {
        fn key(index: u64) -> [u8; 20] {
            let mut key = [0; 20];
            key[..8].copy_from_slice(&index.to_le_bytes());
            key
        }
        let mut cache = DecodedSfxCache::default();
        for index in 0..DECODED_SFX_CACHE_MAX_ENTRIES as u64 {
            cache.insert(
                key(index),
                Arc::new(PcmClip {
                    rate: 44_100,
                    channels: 1,
                    samples: vec![index as f32],
                }),
            );
        }
        let newest = key(0);
        let active = cache.get(&newest).unwrap();
        let one = key(1);
        cache.insert(
            key(999),
            Arc::new(PcmClip {
                rate: 44_100,
                channels: 1,
                samples: vec![999.0],
            }),
        );
        assert_eq!(cache.clips.len(), DECODED_SFX_CACHE_MAX_ENTRIES);
        assert!(cache.clips.contains_key(&newest));
        assert!(!cache.clips.contains_key(&one));
        assert_eq!(cache.retained_bytes, DECODED_SFX_CACHE_MAX_ENTRIES * 4);
        assert_eq!(cache.clear(), DECODED_SFX_CACHE_MAX_ENTRIES);
        assert_eq!(active.samples, [0.0]);
        assert_eq!(cache.retained_bytes, 0);
    }

    #[test]
    fn decoded_sfx_gates_are_per_content_and_clear_invalidates_inflight_insert() {
        let key = [7; 20];
        let same = decoded_sfx_gate(key).unwrap();
        let same_again = decoded_sfx_gate(key).unwrap();
        let unrelated = decoded_sfx_gate([8; 20]).unwrap();
        assert!(Arc::ptr_eq(&same, &same_again));
        assert!(!Arc::ptr_eq(&same, &unrelated));
        let held = same.lock().unwrap();
        assert!(same_again.try_lock().is_err());
        assert!(unrelated.try_lock().is_ok());
        drop(held);

        let mut cache = DecodedSfxCache::default();
        let generation = cache.generation;
        cache.clear();
        let clip = Arc::new(PcmClip {
            rate: 44_100,
            channels: 1,
            samples: vec![1.0],
        });
        assert!(!cache.insert_if_generation(generation, key, clip));
        assert!(cache.clips.is_empty());
    }

    #[test]
    fn sfx_born_before_window_is_clipped_instead_of_restarted() {
        let pcm: Vec<_> = (0..4410_i16).flat_map(i16::to_le_bytes).collect();
        let assets = EffectAssets {
            clips: [("ramp".into(), Some(wav_header(44100, 1, &pcm)))].into(),
        };
        let events = [AudioEffectEvent::Play {
            clip_id: 1,
            minimum_distance: 0.0,
            requested_at: 0.0,
        }];
        let wav = mix_effects_wav(
            &assets,
            &[(1, "ramp".into())].into(),
            &events,
            &[],
            &[],
            &[],
            0.05,
            0.1,
        )
        .unwrap()
        .wav
        .unwrap();
        let clip = decode_wav(&wav).unwrap();
        assert!(
            clip.samples[0] > 0.06,
            "clipped first sample: {}",
            clip.samples[0]
        ); // source sample 2205, not sample zero.
        assert!(clip.samples[4410..].iter().all(|v| *v == 0.0));
    }
    #[test]
    fn sfx_start_and_tail_share_export_sample_count_and_output_origin() {
        let assets = EffectAssets {
            clips: [(
                "hit".into(),
                Some(wav_header(
                    44100,
                    1,
                    &[12000_i16.to_le_bytes(); 441].concat(),
                )),
            )]
            .into(),
        };
        let bindings = [(1, "hit".into())].into();
        let events = [AudioEffectEvent::Play {
            clip_id: 1,
            minimum_distance: 0.0,
            requested_at: 2.005,
        }];
        let duration = 2.0 / 240.0;
        let wav = mix_effects_wav(&assets, &bindings, &events, &[], &[], &[], 2.0, duration)
            .unwrap()
            .wav
            .unwrap();
        let expected = crate::export_timeline::sample_frames(duration) as usize;
        let decoded = decode_wav(&wav).unwrap();
        assert_eq!(decoded.samples.len() / 2, expected);
        let leading = ((2.005_f64 - 2.0) * 44100.0) as usize;
        assert!(decoded.samples[..leading * 2].iter().all(|v| *v == 0.0));
        assert!(decoded.samples[leading * 2..].iter().all(|v| *v > 0.0));
        assert!(
            mix_effects_wav(&assets, &bindings, &[], &[], &[], &[], 2.0, duration)
                .unwrap()
                .wav
                .is_none()
        );
    }
    #[test]
    fn rejects_compressed_or_non_pcm_effect_clip_formats() {
        assert!(decode_wav(b"OggS")
            .unwrap_err()
            .to_string()
            .contains("RIFF/WAVE"));
    }

    #[test]
    fn decodes_wave_format_extensible_float_output_from_ffmpeg() {
        let mut wav = Vec::new();
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&0_u32.to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&40_u32.to_le_bytes());
        wav.extend_from_slice(&0xfffe_u16.to_le_bytes());
        wav.extend_from_slice(&1_u16.to_le_bytes());
        wav.extend_from_slice(&44_100_u32.to_le_bytes());
        wav.extend_from_slice(&(44_100_u32 * 4).to_le_bytes());
        wav.extend_from_slice(&4_u16.to_le_bytes());
        wav.extend_from_slice(&32_u16.to_le_bytes());
        wav.extend_from_slice(&22_u16.to_le_bytes());
        wav.extend_from_slice(&32_u16.to_le_bytes());
        wav.extend_from_slice(&4_u32.to_le_bytes());
        wav.extend_from_slice(&[3, 0, 0, 0, 0, 0, 16, 0, 128, 0, 0, 170, 0, 56, 155, 113]);
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&8_u32.to_le_bytes());
        wav.extend_from_slice(&0.25_f32.to_le_bytes());
        wav.extend_from_slice(&(-0.5_f32).to_le_bytes());
        let riff_size = (wav.len() - 8) as u32;
        wav[4..8].copy_from_slice(&riff_size.to_le_bytes());

        let clip = decode_wav(&wav).unwrap();
        assert_eq!(clip.rate, 44_100);
        assert_eq!(clip.channels, 1);
        assert_eq!(clip.samples, [0.25, -0.5]);
    }

    #[test]
    fn horizon_extensionless_mp3_decodes_to_cached_canonical_pcm() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let scp_path = root.join("TestingSuite/Horizon/project(1).scp");
        if !scp_path.is_file() {
            eprintln!(
                "skipping horizon_extensionless_mp3_decodes_to_cached_canonical_pcm: missing {}",
                scp_path.display()
            );
            return;
        }
        let assets = crate::formats::load_effect_assets(&scp_path, "coconut-horizon-10").unwrap();
        let bytes = assets.clips["#PERFECT"].as_ref().unwrap();
        assert_ne!(&bytes[..4], b"RIFF");
        let (clip, decoded_now) = decode_sfx_cached(bytes).unwrap();
        assert!(decoded_now);
        assert_eq!(clip.rate, 44_100);
        assert_eq!(clip.channels, 1, "FFmpeg keeps the source mono layout");
        assert!(!clip.samples.is_empty());
        let (again, decoded_now) = decode_sfx_cached(bytes).unwrap();
        assert!(!decoded_now, "same resource bytes must hit PCM cache");
        assert!(Arc::ptr_eq(&clip, &again));
        assert!((clip_duration(bytes).unwrap() - 0.22).abs() < 0.03);
    }

    #[test]
    fn overlapping_plays_decode_one_resource_once() {
        let wav = wav_header(44_100, 1, &[27111_i16.to_le_bytes(); 441].concat());
        let assets = EffectAssets {
            clips: [("overlap-cache-unique".into(), Some(wav))].into(),
        };
        let events = [
            AudioEffectEvent::Play {
                clip_id: 1,
                minimum_distance: 0.0,
                requested_at: 0.0,
            },
            AudioEffectEvent::Play {
                clip_id: 1,
                minimum_distance: 0.0,
                requested_at: 0.005,
            },
        ];
        let result = mix_effects_wav(
            &assets,
            &[(1, "overlap-cache-unique".into())].into(),
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.05,
        )
        .unwrap();
        assert_eq!(result.unique_resources, 1);
        assert_eq!(result.playback_events, 2);
        assert_eq!(result.ffmpeg_decodes, 1);
    }

    #[test]
    fn looped_sfx_does_not_suppress_subsequent_oneshot_play_on_same_clip() {
        let wav = wav_header(44_100, 1, &[20_000_i16.to_le_bytes(); 441].concat());
        let assets = EffectAssets {
            clips: [("shared".into(), Some(wav))].into(),
        };
        let bindings = [(1, "shared".into())].into();
        let events = [
            AudioEffectEvent::StartLoop {
                instance_id: 99,
                clip_id: 1,
                requested_at: 0.0,
            },
            AudioEffectEvent::StopLoop {
                instance_id: 99,
                requested_at: 0.005,
            },
            AudioEffectEvent::Play {
                clip_id: 1,
                minimum_distance: 0.05,
                requested_at: 0.01,
            },
        ];
        let mixed = mix_effects_wav(&assets, &bindings, &events, &[], &[], &[], 0.0, 0.04)
            .unwrap()
            .wav
            .unwrap();
        let oneshot_start = 44 + (0.01_f64 * 44_100.0) as usize * 4;
        let oneshot_end = oneshot_start + 441 * 4;
        let peak = mixed[oneshot_start..oneshot_end]
            .chunks_exact(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(
            peak > 10_000,
            "one-shot play after loop start must not be suppressed by loop cooldown (peak={peak})"
        );
    }

    #[test]
    fn mixes_play_and_loop_requests_and_requires_declared_clip_binding() {
        let mut data = Vec::new();
        for _ in 0..441 {
            data.extend_from_slice(&12000_i16.to_le_bytes());
        }
        let wav = wav_header(44_100, 1, &data);
        let assets = EffectAssets {
            clips: [("hit".to_owned(), Some(wav))].into(),
        };
        let bindings = [(4, "hit".to_owned())].into();
        let events = [AudioEffectEvent::Play {
            clip_id: 4,
            minimum_distance: 0.0,
            requested_at: 0.0,
        }];
        let mixed = mix_effects_wav(&assets, &bindings, &events, &[], &[], &[], 0.0, 0.1)
            .unwrap()
            .wav
            .unwrap();
        assert_eq!(&mixed[..4], b"RIFF");
        assert!(mixed[44..].iter().any(|byte| *byte != 0));
        let looped = mix_effects_wav(
            &assets,
            &bindings,
            &[],
            &[],
            &[ScheduledLoopedEffect {
                instance_id: 8,
                clip_id: 4,
                start_time: 0.0,
                requested_at: 0.0,
                has_required_lead_time: true,
            }],
            &[ScheduledLoopedEffectStop {
                instance_id: 8,
                end_time: 0.05,
                requested_at: 0.0,
                has_required_lead_time: true,
            }],
            0.0,
            0.1,
        )
        .unwrap()
        .wav
        .unwrap();
        assert!(looped[44..44 + (0.05_f64 * 44_100.0) as usize * 4]
            .iter()
            .any(|byte| *byte != 0));
        assert!(looped[44 + (0.06_f64 * 44_100.0) as usize * 4..]
            .iter()
            .all(|byte| *byte == 0));
        let immediate_loop = mix_effects_wav(
            &assets,
            &bindings,
            &[
                AudioEffectEvent::StartLoop {
                    instance_id: 12,
                    clip_id: 4,
                    requested_at: 0.0,
                },
                AudioEffectEvent::StopLoop {
                    instance_id: 12,
                    requested_at: 0.05,
                },
            ],
            &[],
            &[],
            &[],
            0.0,
            0.1,
        )
        .unwrap()
        .wav
        .unwrap();
        assert!(immediate_loop[44..44 + (0.05_f64 * 44_100.0) as usize * 4]
            .iter()
            .any(|byte| *byte != 0));
        assert!(immediate_loop[44 + (0.06_f64 * 44_100.0) as usize * 4..]
            .iter()
            .all(|byte| *byte == 0));
        let unavailable =
            mix_effects_wav(&assets, &BTreeMap::new(), &events, &[], &[], &[], 0.0, 0.1).unwrap();
        assert!(unavailable.wav.is_none());
        assert_eq!(unavailable.warnings.len(), 1);
    }

    #[test]
    fn missing_and_empty_payload_clips_warn_once_and_valid_clip_still_mixes() {
        let mut data = Vec::new();
        for _ in 0..441 {
            data.extend_from_slice(&9000_i16.to_le_bytes());
        }
        let assets = EffectAssets {
            clips: [
                ("valid".to_owned(), Some(wav_header(44_100, 1, &data))),
                ("empty".to_owned(), None),
            ]
            .into(),
        };
        let bindings = [
            (1, "valid".to_owned()),
            (2, "empty".to_owned()),
            (3, "absent".to_owned()),
        ]
        .into();
        let events = [
            AudioEffectEvent::Play {
                clip_id: 2,
                minimum_distance: 0.0,
                requested_at: 0.0,
            },
            AudioEffectEvent::Play {
                clip_id: 2,
                minimum_distance: 0.0,
                requested_at: 0.01,
            },
            AudioEffectEvent::Play {
                clip_id: 3,
                minimum_distance: 0.0,
                requested_at: 0.0,
            },
            AudioEffectEvent::Play {
                clip_id: 1,
                minimum_distance: 0.0,
                requested_at: 0.0,
            },
        ];
        let result = mix_effects_wav(&assets, &bindings, &events, &[], &[], &[], 0.0, 0.1).unwrap();
        assert!(
            result.pcm_sha1.is_none(),
            "ordinary SFX mixing must not hash PCM"
        );
        let wav = result.wav.unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert!(wav[44..].iter().any(|byte| *byte != 0));
        assert_eq!(result.warnings.len(), 2);
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.contains("empty")));
        assert!(result
            .warnings
            .iter()
            .any(|warning| warning.contains("absent")));

        let profiled = mix_effects_wav_with_pcm_hash(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.1,
            1.0,
            true,
        )
        .unwrap();
        assert!(
            profiled.pcm_sha1.is_some(),
            "opt-in media capture hashes PCM"
        );

        let muted = mix_effects_wav_with_pcm_hash(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.1,
            0.0,
            false,
        )
        .unwrap();
        assert!(muted.wav.is_none());
        assert_eq!(muted.playback_events, 0);

        let full = mix_effects_wav_with_pcm_hash(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.1,
            1.0,
            false,
        )
        .unwrap();
        assert_eq!(full.wav.as_deref(), Some(wav.as_slice()));

        let half = mix_effects_wav_with_pcm_hash(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.1,
            0.5,
            false,
        )
        .unwrap();
        let half_wav = half.wav.unwrap();
        assert_eq!(half_wav.len(), wav.len());
        let max_full = wav[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap();
        let max_half = half_wav[44..]
            .chunks_exact(2)
            .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
            .max()
            .unwrap();
        assert!(max_full > 0 && max_half > 0);
        assert!(
            (max_half as i32 - (max_full as f64 * 0.5).round() as i32).abs() <= 1,
            "expected half amplitude ~{}, got {max_half}",
            (max_full as f64 * 0.5).round()
        );
    }

    #[test]
    fn chunked_file_mixer_matches_memory_mixer_across_chunk_boundaries() {
        let clip_samples: Vec<_> = (0..1000_i16)
            .flat_map(|i| ((i % 200) * 60).to_le_bytes())
            .collect();
        let assets = EffectAssets {
            clips: [("span".into(), Some(wav_header(44_100, 1, &clip_samples)))].into(),
        };
        let bindings = [(1, "span".into())].into();
        let duration = (CHUNK_FRAMES * 2 + 500) as f64 / 44_100.0;
        let events = [
            AudioEffectEvent::Play {
                clip_id: 1,
                minimum_distance: 0.0,
                requested_at: (CHUNK_FRAMES - 250) as f64 / 44_100.0,
            },
            AudioEffectEvent::StartLoop {
                instance_id: 7,
                clip_id: 1,
                requested_at: (CHUNK_FRAMES / 2) as f64 / 44_100.0,
            },
            AudioEffectEvent::StopLoop {
                instance_id: 7,
                requested_at: (CHUNK_FRAMES * 2 + 100) as f64 / 44_100.0,
            },
        ];
        let mem = mix_effects_wav_with_pcm_hash(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            duration,
            0.8,
            true,
        )
        .unwrap();
        let file = mix_effects_wav_to_file(
            &assets,
            &bindings,
            &events,
            &[],
            &[],
            &[],
            0.0,
            duration,
            0.8,
            true,
        )
        .unwrap();
        let mem_wav = mem.wav.unwrap();
        let file_wav = std::fs::read(file.wav_file.unwrap().path()).unwrap();
        assert_eq!(file_wav, mem_wav);
        assert_eq!(file.pcm_sha1, mem.pcm_sha1);
        assert!(file.pcm_sha1.is_some());
    }

    #[test]
    fn malformed_or_unsupported_present_clip_remains_fatal() {
        let assets = EffectAssets {
            clips: [("bad".to_owned(), Some(b"not a wav".to_vec()))].into(),
        };
        let events = [AudioEffectEvent::Play {
            clip_id: 1,
            minimum_distance: 0.0,
            requested_at: 0.0,
        }];
        let error = mix_effects_wav(
            &assets,
            &[(1, "bad".to_owned())].into(),
            &events,
            &[],
            &[],
            &[],
            0.0,
            0.1,
        )
        .unwrap_err();
        let detail = format!("{error:#}");
        assert!(detail.contains("decoding SFX clip \"bad\""));
        assert!(detail.contains("FFmpeg exited"));
    }
}
