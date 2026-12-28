# Variable-Speed Rendering & Smooth Slow Motion Architecture (v2)

> **Status:** Approved for **v1.1.0** implementation. Covers arbitrary decimal playback speeds from `1/128×` (`0.0078125×`) to `128×` across native desktop preview/export, browser preview/export, CLI, and saved export profiles.
>
> **Status note (2026-12-28):** The design is implemented in source. Desktop: `playback_speed` and `audio_speed_mode` in `src/render.rs`, `ExportTimeline`, `build_atempo_chain` and the `PLAYBACK_SPEED_PRESETS` in `src/export_timeline.rs`, and the fixed-window `CHUNK_FRAMES` mixer in `src/audio.rs`. Browser: `evaluate_frame_at_time` in `web/crates/renderer-core/src/renderer.rs` and the 120,000-frame and 1,000,000-end checks in `web/src/lib/renderer/offline-export.ts`. Line references below are from the design date: `MAX_EXPORT_FRAMES` is at `src/offline.rs:13` now, and the browser count check is at `offline-export.ts:26`. Validation (§6) was not re-run here.

## 1. Locked-In Design Decisions

1. **Default audio mode:** `PreservePitch` when `playback_speed != 1.0`, exposing `PitchShift` and `Mute`.
2. **SFX in `PreservePitch` mode:** Time-stretch the mixed audio stem for faithful SFX timing and duration. Crisp, unmodified 1× SFX triggered at output time may be offered as an optional mode (`PreservePitchCrispSfx`).
3. **High-speed simulation substeps:** Mandatory wherever required for correctness — **no** correctness-breaking toggle exposed as an ordinary user option.
4. **Frame limits:** Retain desktop `MAX_EXPORT_FRAMES = 1_000_000` (`src/offline.rs:14`) and browser `count <= 120_000` (`web/src/lib/renderer/offline-export.ts:13`) initially.
5. **Large audio allocations:** Warn and suggest `Mute` or partial-range exports; replace overlapping full-length PCM buffers with bounded chunked streaming audio processing (benefiting 1× exports as well).
6. **1× fast path:** When `speed.to_bits() == 1.0_f64.to_bits()`, execute the exact existing 1× math and filter pipelines for bit-exact regression parity.

## 2. Core Time-Mapping Architecture

Decouple three independent quantities:
- **`output_fps`** (integer `1..=240`): container/video frame rate, video PTS (`k / output_fps`), mux framerate, and HUD animation frame unit.
- **`playback_speed`** (`f64` in `[1/128, 128]`, default `1.0`): presets `[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 2.0]` plus arbitrary decimal input.
- **`sim_dt`** (maximum simulation substep, e.g. `1.0 / 60.0` or `1.0 / output_fps`): maximum chart-time delta passed to `WatchRuntime::frame(t)` between consecutive evaluations.

Given `watch_start`, `chart_duration`, `watch_end = watch_start + chart_duration`, `output_fps`, and `playback_speed`:

```rust
// Non-drifting output-frame count:
let output_frame_count = ((chart_duration * f64::from(output_fps)) / playback_speed - 1e-10).ceil();

// Non-drifting Watch chart time at output frame k (0 <= k < output_frame_count):
let raw = if playback_speed.to_bits() == 1.0_f64.to_bits() {
    global_frame_index as f64 / f64::from(output_fps)
} else {
    watch_start + (k as f64) * playback_speed / f64::from(output_fps)
};
let watch_time = raw.min(watch_end);
```

- **Slow motion (`speed <= 1.0`):** `Δwatch = speed / output_fps <= 1 / output_fps`. Every output frame is a genuine Watch simulation sample (e.g., `0.25×` at `60 FPS` evaluates 240 real Watch samples per chart-second).
- **Fast motion (`speed > 1.0`):** When `Δwatch > sim_dt`, subdivide `[t_prev, t_target]` into `N = ceil((t_target - t_prev) / sim_dt)` **internal full Watch lifecycle substeps** (`update_spawn` → `compute_schedules` → `Terminate` → `Initialize` → `UpdateSequential` → `UpdateParallel`), accumulating audio/effect events across every substep and rendering only `t_target`.
- **Pre-roll (`0 → watch_start`):** Always evaluated on a consistent chart-time cadence independent of `playback_speed`.

## 3. Relevant Source Locations & Current Behavior

| Component | Source Location | Current Behavior |
|---|---|---|
| Watch VM | `src/watch_runtime.rs:1700-1830` | Accepts continuous `time: f64`; exposes `RUNTIME_UPDATE` (`id = 1001`) with `[time, delta_time, scaled_time, 0.0]`. |
| Particles | `src/particles.rs:75-155` | Purely continuous `age = (time - spawned_at).max(0.0)`, `effect_time = (age / duration).fract()`. |
| HUD animations | `src/render_ui.rs:5497-5590, 5964-5995` | Continuous `(time - event_time) * fps`; `previous_combo_event_time` holds previous animation while `progress < 1.0`. Pass **output `fps`**. |
| Desktop timeline | `src/export_timeline.rs:1-74` | Assumes 1:1 `output_to_watch(output) = watch_start + output`. |
| Desktop stepper | `src/offline.rs:14-67, 91-160, 327-449, 1550-1725` | `FrameRange` & `WatchFrameStepper` hard-code `index / fps`; `WatchCheckpointCache` keyed only by `frame_index`. |
| Desktop audio | `src/audio.rs:380-390`, `src/export_media.rs:58-97` | `mix_effects_wav_with_pcm_hash` overlaps 3 full-length buffers (`mix`, `pcm`, `wav`) in RAM (~10.8 GB for 1/128× of 120 s). |
| Desktop export | `src/video_export.rs:176-218, 801-860, 1445-1540` | Wires `FrameRange`, `ExportTimeline`, BGM/SFX mixing, muxing. |
| Config / profiles | `src/render.rs:41-95`, `src/config_profiles.rs:14-60` | Add `#[serde(default)]` fields on `RenderConfig` for v1 profile backwards compatibility. |
| Desktop preview | `src/gui.rs:382-415, 19233-19247, 19460-19498, 19791-19810` | `PreviewSharedClock` clamped to `0.25..=2.0`; duplicates frames on fixed `fps` grid; mutes audio whenever `speed != 1.0`. |
| Browser core | `web/crates/renderer-core/src/renderer.rs:15, 481-605` | `evaluate_frame` computes `frame_index / fps`; add `evaluate_frame_at_time`. |
| Browser export | `web/src/lib/renderer/offline-export.ts:5-16` | Enforces `count <= 120_000`, `endFrame <= 1_000_000`. |
| Browser audio | `web/src/lib/renderer/offline-audio.ts:1-70` | Bounded 960-sample chunk mixer; `time = watchStart + (sampleStart + index) / EXPORT_AUDIO_RATE`. |
| Browser preview SFX | `web/src/lib/renderer/audio-effects.ts:133-235` | Already supports `playbackRate`. |

## 4. Compatibility Caveats & Audio Limits

- **Engine callback-frequency dependence:** Continuous `time` is frequency-independent only for engines driven by absolute `time`/`scaled_time`/`beat`. Engines accumulating `RUNTIME_UPDATE[1]` (`delta_time`) or using frame-counted timers are callback-frequency dependent; surface a clear informational warning in docs/UI.
- **Checkpoints:** Key `WatchCheckpointCache` by `(output_frame_index, speed)` (or invalidate on speed change) so a 1× checkpoint's `last_frame_time` history is never restored into a non-1× timeline.
- **Streaming audio (`src/audio.rs`):** Replace overlapping full-length `mix`/`pcm`/`wav` vectors with a fixed-window chunked mixer (`CHUNK_FRAMES = 16_384` stereo frames ≈ 128 KiB `f32` + 64 KiB `s16le`) streaming directly into a `BufWriter` / FFmpeg stdin pipe with incremental `Sha1::update` hashing. Warn above `512 MiB` projected uncompressed PCM output.
- **`atempo` (`PreservePitch`):** Decompose any speed into chained `[0.5, 2.0]` stages (up to 7 stages at `1/128×` / `128×`). Outside `[0.25×, 4×]`, transient smearing and metallic artifacts can occur; always terminate with `atrim=end_sample={count},apad=whole_len={count},asetpts=N/SR/TB`.
- **`asetrate` + `aresample` (`PitchShift`):** *Not* universally artifact-free. High speeds alias without band-limiting (`128×` creates a `5,644,800 Hz` intermediate rate); slow speeds like `1/128×` (`344.53 Hz`) must use exact rational `asetrate=44100*{num}/{den}` to avoid integer truncation.
- **Browser `offline-audio.ts`:** Bounded memory; linear interpolation aliases at `speed > 1×`. Document tradeoff and support `PreservePitch` / `Mute`.
- **Browser preview `playbackRate` bounds:**
  - Chromium / Edge: `[0.0625, 16.0]` (throws `NotSupportedError` outside).
  - Firefox: muted outside `[0.25, 4.0]`.
  - Safari / WebKit: typically `[0.5, 2.0]`.
  - Always keep visual Watch sub-stepping running across `[1/128×, 128×]`; catch unsupported rates, auto-mute preview audio outside the audible range, and display a subtle badge.

## 5. Performance & Storage Reference (120 s chart @ 60 FPS)

| Speed | Output Duration | Frames | `Δwatch` | Cost vs 1× |
|---|---:|---:|---:|---:|
| `1/128×` (`0.0078125×`) | 4.27 h | 921,600 | `0.000130 s` | 128× |
| `0.25×` | 8 min | 28,800 | `0.004167 s` | 4× |
| `0.5×` | 4 min | 14,400 | `0.008333 s` | 2× |
| `1×` | 2 min | 7,200 | `0.016667 s` | 1× |
| `2×` | 1 min | 3,600 | `0.033333 s` | 0.5× |
| `128×` | 0.94 s | 57 | `2.133 s` | ~0.008× (+ substeps) |

## 6. Validation Matrix

Test across **`1/128×`, `0.01×`, `0.125×`, `0.25×`, `0.5×`, `0.75×`, `1×`, `1.5×`, `2×`, `16×`, `128×`**, plus arbitrary decimals **`0.333333×`** and **`1.37×`** (short 1–2 s ranges for extreme slow motion):
1. Bit-exact `1×` frame hashes, `pcm_sha1`, and duration/frame counts.
2. Ordinary charts: strictly distinct consecutive display-list coordinates at `0.25×` and `0.125×`, exact frame count and endpoint clamping.
3. DisplayHolic: particle age continuity and HUD animation behavior across speeds and non-60 FPS.
4. Replay-based charts & partial-range exports matching full-chart slices.
5. Synthetic `dt`-accumulating / short-window Watch engine fixture: high-speed full Watch substeps trigger events and checkpoint restore matches linear stepping.
6. Streaming audio: chunked mixer `pcm_sha1` matches reference at 1× with bounded RSS; exact `audio_sample_frames` across all speeds; pre-export warning > `512 MiB`.
7. Desktop vs browser parity at fractional timestamps.
8. Legacy v1 profile JSON backwards compatibility (`playback_speed = 1.0`, `audio_speed_mode = PreservePitch`).
