# Unified Chart Acquisition & Resource Resolution Specification

Audit baseline derived from `Sono-Overlay` (`AGPL-3.0`, `pkg/sonolus/http.go` & `pkg/sono-overlay/chart.go`) and existing `Sono-Renderer` modules (`src/formats.rs`, `src/nse_updater.rs`, `src/media_acquisition.rs`, `src/render.rs`).

> **Status note (2026-12-28):** `src/chart_acquisition.rs` now implements the native side of §1 and §2: prefix detection (`detect_chart_source`), full-URL parsing (`parse_chart_reference`), `level_info_url`, `fetch_level_info` and `download_chart_bundle`. `src/gui.rs` and `src/app_service.rs` (`acquire_chart_outcome_controlled`) call it. The v1.3.0 changes (FIX-02 to FIX-09, not yet compiled or verified in this note) are: level URLs on servers with a base path (the base path is kept in `ChartSource.host`, the convention `detect_chart_source` already uses); a fetch clears only the four bundle files in its own folder; warnings for a preview clip used as music, for an engine the chart asks for and for a background that is not downloaded (`AcquiredChartPaths.warnings` and `ChartAcquisitionOutcome.warnings`); downloads under the user data root (`acquired-charts/<chart id>`); cancel through `ExportControl`, which kills the `curl` child, with progress lines through `ExportControl::log`; `curl` started without a console window. The engine and background are reported, not downloaded. The command line is `Sono-Renderer chart acquire <ref> --dest <dir> [--instance <v>] [--json]`. The browser has no resolver, and the shared resource-resolution rules in §3 are not yet met on every surface. The egui Fetch window has cancel and progress; the Svelte desktop window has neither yet. Live-server checks (§4) were not re-verified here.

## 1. Supported Sonolus Server Matrix (from `Sono-Overlay/pkg/sono-overlay/chart.go`)

| Prefix | Server ID | Name | Host | Status |
| --- | --- | --- | --- | --- |
| `sekai-best-` | `sekai_best` | Sekai Best | `sonolus.sekai.best` | Active |
| `chcy-` | `chart_cyanvas` | Chart Cyanvas | `cc.milkbun.org` / `chart-cyanvas.com` / custom host | Active |
| `ptlv-` | `potato_leaves` | Potato Leaves | `ptlv.milkbun.org` | Active |
| `UnCh-` | `untitledcharts` | UntitledCharts | `untitledcharts.com` | Active |
| `sss-` | `sbuga` | Sbuga | `sonolus.sbuga.com` | Active |
| `coconut-horizon-` | `horizon` | Sonolus Horizon | `coconut.sonolus.com/horizon` | Beta |
| `coconut-next-sekai-` | `next_sekai` | Next SEKAI | (see `chart.go`) | Active |
| `local-` | `local_server` | Sono-Server | `localhost:39039` (ScoreSync: `localhost:3939`) | Beta |
| `utsk-` | `untitled_sekai` | Untitled Sekai | `us.pim4n-net.com` | Discontinued |
| Local file/dir | `local_json` | Local Offline Chart | `local_disk` | Active |

## 2. Sonolus API Contract (`pkg/sonolus/http.go`)

- Level info endpoint: `{scheme}://{host}/sonolus/levels/{chartId}` returning `InfoResponse<LevelInfo>` (`{ item: LevelInfo }`).
- `LevelInfo` fields: `name`, `title`, `artists`, `author`, `version`, `rating`, `cover` (SRL `{ url, hash }`), `data` (SRL), `preview` (SRL), `useBackground` (`UseItem<BackgroundInfo>`), `engine` (`EngineInfo`), `tags`.
- Relative URLs join against the server base URL; `http`/`https` URLs pass through unchanged.

## 3. Unified Resource Resolution Rules

One authoritative resolver serves native preview, native export, browser preview, browser export, stable `egui`, experimental Svelte desktop, and headless CLI:

1. **Explicit user overrides always win** (engine, skin, resources, jacket, metadata).
2. **Default engine auto-resolution:** When `config.engine` is empty, resolve via `crate::nse_updater::resolve_active_nse_engine_path()` identically in preview (`src/gui.rs::ensure_realtime_preview`), options loading (`src/gui.rs::request_engine_options`), and export. Never silently substitute an incompatible engine.
3. **Standalone `LevelData`:** Remain supported even when `metadata` is `None`; request extra metadata/cover only when unavailable.
4. **Integrity & safety:** Verify SRL hashes when provided, enforce timeouts/cancellation, surface actionable errors, preserve caching, and never bypass server authentication or access restrictions.
5. **Presentation integration:** `ChartPresentationConfig` reads already-resolved metadata and jacket artwork from the shared service rather than performing separate downloads.

## 4. Testing Strategy

- **Recorded fixtures:** Deterministic unit/integration tests for server detection, `LevelInfo` parsing, SRL hash verification, cold/warm cache, offline mode, missing/incompatible engine, and corrupt resources.
- **Live-server checks:** Opt-in `#[ignore]` integration tests separate from default CI.
