# Unified Chart Presentation Specification (`v1.2.0`)

Authoritative specification for both the **Pre-Chart Song Information Screen** (`intro`) and the **Post-Chart ALL PERFECT / Ending Screen** (`results`) across:

- Stable desktop UI (`egui`, `src/gui.rs`)
- Desktop export pipeline (FFmpeg rawvideo pipe & Direct NVENC, `src/video_export.rs`)
- Browser export pipeline (`web/src/lib/renderer/chart-presentation.ts`)
- Experimental Svelte desktop UI (`--features svelte-ui`, `web/src/lib/renderer/desktop-adapter.ts`, `docs/EXPERIMENTAL_SVELTE_UI.md`)

All surfaces share the single `ChartPresentationConfig` schema (`src/chart_presentation.rs`, mirrored in `web/src/lib/renderer/chart-presentation.ts`). Target release version: **`v1.2.0`** (there is no `v1.1.3` release).

## 1. Authoritative Reference & Exclusions

- **Primary & sole visual reference:** **`Sono-Overlay`** (`AGPL-3.0`), specifically `main2_16-9_1920x1080.object`, `main2_4-3_1440x1080.object`, and the embedded `next-sekai-ui-pack` presentation assets (`assets/start_grad.png`, `assets/{easy,normal,hard,expert,master,append,eternal}_bg.png`, `assets/ap.mp4`, `assets/ap_43.mp4`).
- **Explicitly excluded:** `Supernova Editor` and `Android APK` are **`OWNER_EXCLUDED`** and must not be used as references or asset sources.
- **`data.ped` audit finding:** `data.ped` is a pipe-delimited scoring telemetry stream (`v|1.2.1`, frame-level score/combo/life/judgment records) — it is **superseded** by `src/sono_overlay_scoring.rs` (`Forecast`) and is not parsed by the presentation renderer.

## 2. Activation, Frozen Frame Contract & Compatibility

- **Master toggle:** `enabled: bool` (default `false`). When `false`, zero presentation frames or audio padding are emitted and existing exports remain bit-identical.
- **Independent stage toggles:** `intro_enabled: bool` (default `true`) and `results_enabled: bool` (default `true`). A stage with `duration_seconds == 0.0` is cleanly skipped without error.
- **Partial/mid-chart exports:** `only_on_full_chart: bool` (default `true`) omits both stages on partial exports unless explicitly set to `false`.
- **Frozen first & final gameplay frame contract:**
  - Intro composites over the **frozen first gameplay frame** (frame `0`).
  - Ending composites over the **frozen final gameplay frame**.
  - **Zero `WatchVm::eval` re-run** at negative time or past chart end.
  - **Zero double watermark** (the watermark/attribution layer is applied once, never duplicated on presentation overlays).
  - **No custom AP results dashboard:** the score panel, judgment breakdown grid, song info card, placeholder jacket, and `AUTOPLAY FORECAST` provenance badge have been removed from the AP ending screen.
- **Metadata & artwork:** Metadata auto-fills from `LevelData::metadata` (`.zip` / directory `item.json`, supporting strings, numeric `level`/`rating`, and localized `{ "en": ..., "ja": ... }` maps) with non-empty trimmed manual overrides taking precedence. Jacket artwork loads from `metadata_overrides.cover_path`, or archive members (`cover`, `cover.png`, `cover.jpg`, `jacket.png`).
- **Default AP ending video duration:** `DEFAULT_AP_VIDEO_DURATION_SECONDS = 10.28335` (`assets/ap.mp4` / `assets/ap_43.mp4`).

## 3. Exact Recovered `Sono-Overlay` 60 FPS `.object` Timeline

Origin is frame center `(width / 2, height / 2)` in reference space:

- **16:9 reference (`main2_16-9_1920x1080.object`):** `1920×1080`, offset `(0, 0)`, scale `1.0`.
- **4:3 reference (`main2_4-3_1440x1080.object`):** `1440×1080`, group offset **`Y = +135`**, scale **`0.75`**.
- **Shared `'auto'` mode (`web/src/lib/renderer/aspect-mode.ts`):** ultra-experimental uniform-scale (`scaleX === scaleY`) interpolation between `16:9` and `4:3` with safe clamping for `16:10`, ultrawide, square, and portrait outputs (always displays `AUTO_SCALING_WARNING`).

### Intro Timeline (`300` frames = `5.0 s` at `60 fps`)

| Layer | Element | Frames (60 fps) | Seconds | Transform / Opacity |
| ---: | --- | --- | --- | --- |
| `13` | Black fade overlay | `0..59` | `0.000..0.983` | Opacity `1.0 → 0.0` (linear) |
| `3` | Song card / cover slide-in | `0..111` | `0.000..1.850` | `X: +43 → 0`, `Y: -43 → 0` (quadratic decel `1 - (1 - t)^2`) |
| `2` | `start_grad.png` sweep #1 | `60..179` | `1.000..2.983` | `Y: +1500 → 0` (quadratic decel), scale `150%`, opacity `10%` |
| `2` | `start_grad.png` sweep #2 | `180..299` | `3.000..4.983` | `Y: +1500 → 0` (quadratic decel), scale `150%`, opacity `10%` |
| `3` | Song card exit fade | `270..299` | `4.500..4.983` | Opacity `1.0 → 0.0` (linear) |

### Bottom-Left Song Card Coordinates (1920×1080 center origin)

- Cover jacket: `(-618.0, +245.0)`
- Difficulty backing (`assets/{diff}_bg.png`): `(-661.5, +288.0)`
- Difficulty text: `(-845.0, +422.0)`
- Subtitle: `(-380.0, +200.0)`
- Title: `(-378.5, +274.0)` (`(-378.5, +349.0)` on 4:3)
- Artists (`description-1`): `(-380.0, +364.5)`
- Chart author (`description-2`): `(-380.0, +413.0)`

Durations (owner decision 2026-12-27): an enabled intro defaults to `5.0 s` and an enabled ending to `380/60 s`; each is configured independently, an explicitly saved `0` stays `0`, a custom nonzero duration scales that reference timeline proportionally (ending video and audio included), and chart presentation stays disabled by default. Status: `EXPERIMENTAL`.

### Ending / ALL PERFECT Timeline (relative to ending start frame `3620` at `60 fps`)

| Phase | Frames (abs / rel) | Seconds (rel) | Behavior |
| --- | --- | --- | --- |
| Background dim | `3620..4000` / `0..380` | `0.000..6.333` | Dim frozen final gameplay frame by `50%` toward black (`main2` layer 13). A saved nonzero `results.transition_seconds` eases this dim in (`render_ap_ending_timeline_frame_with_transition`; default `0` keeps the reference bytes) |
| AP video composite | `3620+` / `0+` | `0.000..10.283` | `unmult` (alpha = max of R, G, B) then Normal blend `out = src + d * (1 - alpha)`, clamped, of `assets/ap.mp4` (`16:9`) or `assets/ap_43.mp4` (`4:3`) via `render_ap_ending_frame` / `renderApEndingFrame` (owner decision 2026-12-27; replaces the earlier Screen blend) |
| Final black fade | `3891..3935` / `271..315` | `4.517..5.250` | Black overlay opacity `0.0 → 1.0` |
| Final black hold | `3891..4000` / `271..380` | `4.517..6.333` | Held at `1.0` through end of ending |

When no AP video frame is established (non-AP fallback or live preview without video decode), `render_results_frame` / `renderResultsFrameToCanvas` draws only the minimal centered status banner (`ALL PERFECT` / `FULL COMBO` / `STAGE CLEAR`) over the 50%-dimmed frame.

## 4. Typography (`Noto Sans JP` Variable Font) & Caching

- **Font:** Embedded variable-weight **`Noto Sans JP`** (`assets/fonts/NotoSansJP-VF.ttf`, **SIL OFL 1.1**, notice in `third_party_licenses/NotoSansJP-OFL-1.1.txt`). No CDN, no system font dependency, no pixel bitmap font fallback.
- **Weight mapping (`wght` axis `600`–`900`):**
  - `SemiBold` (`600`): subtitle, chart author
  - `Bold` (`700`): artists, labels
  - `ExtraBold` (`800`): song titles, difficulty label, **default watermark text**
  - `Black` (`900`): fallback centered status banner (`ALL PERFECT` / `FULL COMBO` / `STAGE CLEAR`)
- **Native rasterizer & bounded FIFO caches (`src/chart_presentation/typography.rs`):** `skrifa = "0.44.0"` with 4× vertical supersampled nonzero-winding scanline coverage, cached with bounded FIFO eviction (`MAX_GLYPH_CACHE_ENTRIES = 4096`, `MAX_MEASURE_CACHE_ENTRIES = 1024`), `cache_stats()`, and `clear_caches()`.

## 5. Rational Frame & Audio Synchronization

Represent frame rate as exact `(fps_num: u64, fps_den: u64)` (`30/1`, `60/1`, `30000/1001`, `60000/1001`):

- Video track timescale: `-video_track_timescale {fps_num}` (1 frame = `fps_den` ticks).
- Stage frame counts:
  - `intro_frames = ceil(intro_duration * fps_num / fps_den - 1e-10)`
  - `outro_frames = ceil(outro_duration * fps_num / fps_den - 1e-10)`
  - `total_frames = intro_frames + chart_frames + outro_frames`
- Cumulative-boundary sample mapping at `AUDIO_RATE = 44_100` (using `u128`, ≤ 0.5 sample = `11.3 µs` error, zero cumulative drift):
  ```text
  sample_at_frame(frame, fps_num, fps_den) =
      floor((frame * fps_den * 44_100 + fps_num / 2) / fps_num)
  ```
- When `intro_samples > 0 || outro_samples > 0`, apply identically to **both** BGM (`s16le`) and SFX (`.wav`) stems before `amix=inputs=2:duration=first:normalize=0`:
  ```text
  adelay={intro_samples}S:all=1,apad=whole_len={total_samples},atrim=end_sample={total_samples},asetpts=N/SR/TB
  ```
- When both are `0`, emit the exact legacy filtergraph unchanged.
- `sfx_event_sha1` and `sfx_pcm_sha1` continue hashing the unpadded chart-window stem.

## 6. Standardized Frontend API & Desktop Integration

- Both browser (`web/src/lib/renderer/browser-adapter.ts`) and experimental desktop (`web/src/lib/renderer/desktop-adapter.ts`) implement `RendererBackendAdapter` (`web/src/lib/renderer/api-contract.ts`, `protocolVersion: 1`, `docs/FRONTEND_API_CONTRACT.md`).
- Replay touch visualization (`web/src/lib/renderer/replay-touch.ts`) mirrors the Sonolus 1.1.5 replay touch spec independently of presentation screens and never fabricates touches from note data.
