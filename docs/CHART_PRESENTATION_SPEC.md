# Unified Chart Presentation Specification

This specification governs both the **Pre-Chart Song Information Screen** (`intro`) and the **Post-Chart Results / ALL PERFECT Screen** (`results`) across:

- Stable desktop UI (`egui`, `src/gui.rs`)
- Desktop export pipeline (FFmpeg rawvideo pipe & Direct NVENC, `src/video_export.rs`)
- Browser export pipeline (`web/src/lib/renderer/chart-presentation.ts`)
- Future experimental Svelte desktop UI (`--features svelte-ui`, `docs/EXPERIMENTAL_SVELTE_UI.md`)

All surfaces share the single `ChartPresentationConfig` schema (`src/chart_presentation.rs`, mirrored in `web/src/lib/renderer/chart-presentation.ts`).

## 1. Activation & Compatibility

- **Master toggle:** `enabled: bool` (default `false`). When `false`, zero presentation frames or audio padding are emitted and existing behavior is 100% preserved.
- **Independent stage toggles:** `intro_enabled: bool` (default `true`) and `results_enabled: bool` (default `true`). Effective duration is `0.0` when disabled or when `duration_seconds == 0.0`.
- **Partial/mid-chart exports:** `only_on_full_chart: bool` (default `true`) omits both stages on partial exports unless explicitly set to `false`.
- **Chart isolation:** Neither stage ever invokes `WatchVm::eval` at negative time or past chart end. Chart Watch, MV, BGM, SFX, scoring, and determinism hashes remain untouched.

## 2. Shared Metadata, Provenance & Assets

- Metadata auto-fills from `LevelData::metadata` (`.zip` / directory `item.json`, supporting strings, numeric `level`/`rating`, and localized `{ "en": ..., "ja": ... }` maps) with non-empty trimmed manual overrides taking precedence.
- Jacket artwork loads from `metadata_overrides.cover_path`, or falls back to archive members (`cover`, `cover.png`, `cover.jpg`, `jacket.png`). When absent, a clean geometric placeholder is rendered. Zero proprietary Project SEKAI assets are bundled.
- Results provenance is always explicit via `ResultDataSource`:
  - `AutoplayForecast` — derived from `sono_overlay_scoring::Forecast` (never claims verified player replay; displays `AUTOPLAY FORECAST` badge and `INCOMPLETE FORECAST` warning if `potentially_incomplete`).
  - `ReplayData` — reserved for future engine-specific replay judgment aggregation.
  - `ManualOverride` — user-supplied counts (`MANUAL` badge).

## 3. Shared Normalized Layout & Visual Rules

Both `src/chart_presentation/render.rs` (RGB24) and `web/src/lib/renderer/chart-presentation.ts` (2D Canvas) follow the same normalized visual contract:

- **Backdrop:** Diagonal gradient using `style.background_color` and `style.accent_color`, plus subtle upper-right glow and accent bands.
- **Card:** Centered rounded dark card with accent border.
- **Intro layout:** Framed jacket (left), difficulty pill + level badge, title, optional subtitle, artists/composer, chart author, animated bottom progress bar.
- **Results layout:** Song header + compact jacket, stylized status banner (`ALL PERFECT` / `FULL COMBO` / `STAGE CLEAR`), explicit provenance pill, large score & max combo, 5-row `PERFECT` / `GREAT` / `GOOD` / `BAD` / `MISS` breakdown grid.
- **Easing & transitions (`transition_alpha`):** Smooth-step `t * t * (3 - 2 * t)` clamped to `[0, 1]`. Intro holds at `1.0` then fades `1.0 -> 0.0` over the final `intro.transition_seconds`; Results fades `0.0 -> 1.0` over the first `results.transition_seconds` then holds at `1.0`.
- **Animation presets:** `fade` (opacity ease-in), `slide` (vertical/horizontal ease-out settle), `none` (static).
- **Parity tolerances:** Native RGB24 (`render_ui` bitmap font) and browser 2D Canvas (system sans-serif) must match layout bounds, colors, jacket framing, status/provenance text, and transition timing. Pixel-exact text glyph equivalence is **not** required due to platform font rasterization and antialiasing; compare card geometry, color balance, and frame-level brightness/transition curves.

## 4. Rational Frame & Audio Synchronization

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

## 5. Experimental Desktop GUI Integration

`docs/EXPERIMENTAL_SVELTE_UI.md` (`--features svelte-ui`, `wry` + `tao`) is currently spec-only. When implemented, it must reuse:

- `ChartPresentationConfig`, `resolve_metadata`, and `summary_from_autoplay_forecast` directly via the native Rust `AppService` facade.
- One typed `AppCommand` IPC surface mirroring the browser `RendererBackendAdapter` (zero duplicated config schemas or rendering backends).
- One shared Svelte 5 presentation editor component supporting interactive intro/results timeline, stage playback, live metadata/style updates, jacket positioning/scaling, animation/transition controls, aspect-ratio previews, and preset management.
