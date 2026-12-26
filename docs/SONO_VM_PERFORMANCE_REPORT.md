# Sono-VM Architectural Performance Regression Report

Tracks mandatory controlled performance qualification across Phases 2–5 of
[`docs/SONO_VM_ARCHITECTURE.md`](SONO_VM_ARCHITECTURE.md).

## 1. Immutable Baseline Identity

| Field | Value |
| --- | --- |
| **Baseline Commit** | `c2def736d7ad706fc98bd3ac273d054b2f081e51` (`test(vm): complete Phase 1 RefVm unwind/side-effect/subnormal, sparse overlay, and eval_compiled reusability`) |
| **Rust Toolchain** | `rustc 1.98.1 (48a229cea 2026-09-01)` / `cargo 1.98.1 (797e8a9bc 2026-08-05)` (**note:** CI logs use `rustc 1.99.0` — never compare `1.98.1` runs directly against `1.99.0` runs; if upgraded, rebuild and rebenchmark `c2def73` and all milestones under the new toolchain and keep historical results separately) |
| **OS / Architecture** | Windows (`x86_64-pc-windows-msvc`, VS 2019 BuildTools `vcvars64.bat`) |
| **Build Profile** | `--release` (production-equivalent; exact `Cargo.toml` LTO/opt-level/codegen-units/target-cpu flags recorded per run) |
| **Hardware** | RTX 3070 benchmark host (exact CPU/RAM/power/driver fields to be populated during quiet-host baseline run) |
| **Browser Versions** | To be recorded on browser WASM/JIT benchmark run |
| **Worktree Policy** | Each milestone (`c2def73`, Phase 2 `7816498`, Phase 3 commit, Phase 4 commit, Phase 5 milestones) is built independently from an isolated detached worktree or reproducible source snapshot with separate target directories so active `dev` work is never disrupted |

## 2. Regression Thresholds, Phase Dependencies & Protocol

- **Warmup:** ≥ 1 warmup run per workload/mode before measurement.
- **Measured Repetitions:** ≥ 5 sequential runs on a **quiet host** (zero competing builds, tests, or renders).
- **Statistics:** Median, min, max, and relative spread (`(max - min) / median`), plus raw measurements.
- **Thresholds:**
  - `≤ 2%`: potentially measurement noise; verify against observed variability.
  - `2–5%`: investigate and repeat under controlled conditions.
  - `> 5%`: presumptive regression — blocks phase completion until resolved.
- **Required classification per entry:** `Pass`, `Fail`, or `Inconclusive` (missing or inconclusive measurements never count as passing).
- **Isolated VM priority:** End-to-end rendering FPS alone cannot pass a phase gate or offset an isolated VM regression. VM timings must be measured separately from GPU rasterization, MV decode/color conversion, encoding, readback/sync, audio, file I/O, and browser presentation.
- **Phase dependencies:** Phase 3 cannot be marked `Complete` until Phase 2 passes; Phase 4 production implementation cannot start until Phase 3 passes; Phase 5 production integration cannot start until Phases 1–4 independently pass.
- **Reproducible evidence fields required per result:** source commit, baseline commit, binary/executable identity (size & SHA-256), exact toolchain/config, exact benchmark command, fixture hashes, raw measurements, median/min/max/variability, Δ vs predecessor and Δ vs `c2def73`, correctness parity (`raw Draw SHA-1` & `display-list SHA-256`), classification, and environmental limitations.

## 3. Available Workloads & Harnesses

- `scripts/benchmark_sono_gcc.ps1`: compares `--vm interpreter` vs `--vm sono-gcc` via `run-watch`, recording `WatchMs`, `ProcessMs`, `CompileMs`, `CacheLookupMs`, `DllLoadMs`, `Callbacks`, `Draws`, `GccRegions`, `VmToNativeCuts`, `HeapInputRegions`, `DrawSha1`, and `DisplaySha256`.
- `scripts/benchmark_watch_workers.ps1`: compares `single`, `auto`, and explicit worker counts on `Larp`, `ARMAGEDDON`, and `Baumkuchen` fixtures with `frame_seconds`, `process_seconds`, `process_cpu_milliseconds`, `peak_working_set_megabytes`, and draw hashes.
- **Local fixtures present under `TestingSuite/`:** `Horizon`, `Next RUSH`, `Next Sekai Engine` (including `larp 64x`, `ARMAGEDDON`, `Baumkuchen x Retry Now`), `DisplayHolic Blank.mp4`, `proseka_official+2.scp`, `Sekai (NxSk) Skin(1).scp`, `Sekai UI Presentation Pack(1).zip`.
- **Browser WASM/JIT & size:** Track generated `web/static/renderer-wasm/` `.wasm` byte size, init time, and real browser runs (Chromium / Firefox) when rebuilt.

## 4. Per-Phase Comparison Matrix

### Native `run-watch` (Median of ≥ 5 runs, ms)

| Workload / Mode | Baseline `c2def73` | Phase 2 (`7816498`) | Phase 3 (pending) | Phase 4 (pending) | Phase 5 (pending) | Δ vs Prev | Δ vs `c2def73` | Status |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Larp / interpreter (single) | *pending* | *pending* | *pending* | *pending* | *pending* | — | — | Awaiting quiet host |
| Larp / interpreter (auto) | *pending* | *pending* | *pending* | *pending* | *pending* | — | — | Awaiting quiet host |
| Larp / sono-gcc | *pending* | *pending* | *pending* | *pending* | *pending* | — | — | Awaiting quiet host |
| ARMAGEDDON / interpreter (auto) | *pending* | *pending* | *pending* | *pending* | *pending* | — | — | Awaiting quiet host |
| ARMAGEDDON / sono-gcc | *pending* | *pending* | *pending* | *pending* | *pending* | — | — | Awaiting quiet host |

### Peak Memory & Binary / WASM Metrics

| Metric | Baseline `c2def73` | Phase 2 (`7816498`) | Phase 3 (pending) | Phase 4 (pending) | Phase 5 (pending) |
| --- | ---: | ---: | ---: | ---: | ---: |
| `renderer.exe` size (bytes) | *pending* | *pending* | *pending* | *pending* | *pending* |
| `renderer_wasm_bg.wasm` size (bytes) | *pending* | *pending* | *pending* | *pending* | *pending* |
| Peak WS — Larp interpreter (MB) | *pending* | *pending* | *pending* | *pending* | *pending* |
| Peak WS — Larp sono-gcc (MB) | *pending* | *pending* | *pending* | *pending* | *pending* |

## 5. End-to-End Renderer Reference (`v1.1.1` pre-refactor context)

For historical reference (RTX 3070, 600f DisplayHolic 1920×1080@60, CRF 18, `veryfast`, `ProSeka Faithful 0.8.4.scp`, `displayholic full.mp4` @ 60%):
- `mv60_direct_nvenc` (SW NV12 + GPU YUV→RGB): **187.3 steady FPS**, `9.10 s` render wall, `14.43 s` total wall.
- `mv60_ffmpeg` (SW NV12 + GPU YUV→RGB): **76.4 steady FPS**, `13.99 s` render wall, `18.31 s` total wall.
- Non-MV Direct NVENC reference: **253.7 steady FPS**, `7.22 s` render wall, `11.66 s` total wall.

## 6. Findings & Corrective Actions

- *No quiet-host comparative runs executed yet.* Waiting for active Phase 3 modularization build/tests to finish before running sequential quiet-host benchmarks for `c2def73`, Phase 2 (`7816498`), and Phase 3.
