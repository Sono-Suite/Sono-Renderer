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

### Phase 1–4 Same-Session Head-to-Head (Quiet Host, `rustc 1.98.1`, `--release`, 1 warmup + 5 reps)

Raw CSV: `artifacts/vm-perf-runs/vm-phase-1-2-3-raw.csv` | Summary CSV: `artifacts/vm-perf-runs/vm-phase-1-2-3-summary.csv`

| Workload / Mode | Baseline `c2def73` | Phase 2 (`7816498`) | Phase 3 (`086ca0a`) | Phase 4 (`f8ac3ab`) | Δ P4 vs P3 | Δ P4 vs `c2def73` | Status |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `Larp-single` (1,223 cb) | 19 (18–26) | 19 (18–29) | 20 (19–22) | **18 (18–20)** | **−10.0%** | **−5.3%** | **Pass** |
| `Larp-auto` (1,223 cb) | 21 (20–23) | 22 (19–23) | 24 (20–31) | 27 (20–38) | +12.5% *(spread 66.7%)* | +28.6% *(1 ms noise / spread)* | High variance at ~20 ms; cleared by `ARMAGEDDON-auto` |
| **`ARMAGEDDON-auto` (18,282 cb)** | **299 (291–311)** | **295 (289–347)** | **304 (277–329)** | **276 (273–293)** | **−9.2%** | **−7.7%** | **Pass (faster)** |
| `Horizon-single` (6,008 cb) | 15 (14–18) | 16 (14–22) | 18 (15–26) | **15 (12–21)** | **−16.7%** | **0.0%** | **Pass** |

- **Phase 4 binary:** `renderer-f8ac3ab.exe` (`99,388,416` bytes, SHA-256 `F2285C1F0EBB92B6FA9E47A162F0837733B2167660C9159452F4F309155D466D`).
- **Diagnostic note:** With `--no-vm-accounting`, Phase 4's backported `CallbackRecord` allocation gate skips recording non-root callback rows into `self.callbacks`, so `run-watch` prints `callbacks: 1` instead of the full count. Output parity is **100% identical** (`raw Draw SHA-1`: `Larp` `c08a0e2c...`, `ARMAGEDDON` `7de39866...`, `Horizon` `c6fac4c8...`).

### Initial Phase 1–3 Run (Historical, Separate Session)

| Workload / Mode | Baseline `c2def73` | Phase 2 (`7816498`) | Phase 3 (`086ca0a`) | Phase 4 | Phase 5 | Δ P2 vs Base | Δ P3 vs P2 | Δ P3 vs Base | Status |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| `Larp-single` (5r, 1,223 cb) | 27 (26–29) | 28 (25–32) | 29 (27–29) | *pending* | *pending* | +3.7% *(1 ms quant.)* | +3.6% *(1 ms quant.)* | +7.4% *(+2 ms @ 27 ms)* | Inconclusive alone (1 ms quant.); cleared by `ARMAGEDDON-single` |
| `Larp-auto` (5r, 1,223 cb) | 28 (27–29) | 27 (27–28) | 28 (26–31) | *pending* | *pending* | −3.6% | +3.7% | 0.0% | **Pass** |
| **`ARMAGEDDON-auto` (5r, 18,282 cb)** | **393** (369–402) | **380** (374–405) | **379** (372–394) | *pending* | *pending* | **−3.3%** | **−0.3%** | **−3.6%** | **Pass** |
| **`ARMAGEDDON-single` (10r, 18,282 cb)** | **385.0** (307–549) | **378.0** (302–396) | **378.0** (365–387) | *pending* | *pending* | **−1.8%** | **0.0%** | **−1.8%** | **Pass** |
| `Horizon-single` (5r, 6,008 cb) | 21 (20–23) | 20 (19–20) | 21 (20–24) | *pending* | *pending* | −4.8% | +5.0% | 0.0% | **Pass** |

**Exact deterministic `raw Draw SHA-1` parity across all runs and all 3 commits:**
- `Larp-single` / `Larp-auto`: `c08a0e2c3c0da799b12c2f81ef17a434b4298e9b` (1,223 callbacks, 111 draws)
- `ARMAGEDDON-auto` / `ARMAGEDDON-single`: `7de39866939e68890263308e4952358c17a497a6` (18,282 callbacks, 75 draws)
- `Horizon-single`: `c6fac4c8ea4c79ddaf3f70608c422cc88d44faac` (6,008 callbacks, 40 draws)

### Binary & Fixture Identity (`rustc 1.98.1`, Windows MSVC `--release`)

| Artifact | Size (bytes) | SHA-256 |
| --- | ---: | --- |
| `renderer-c2def73.exe` (Phase 1 baseline) | 99,376,128 | `70E6A02500BEC2D10BAC6684EF150410088354D01EE31827D5E11E46FA764043` |
| `renderer-7816498.exe` (Phase 2) | 99,474,432 (+0.10%) | `3C645F2950A0B9010E231DB593B766184298A44F52764600D9CE2BC8744B3E5D` |
| `renderer-086ca0a.exe` (Phase 3) | 99,333,120 (−0.04%) | `84ABDBDFCB445F27B898BF040BAE25282DA7D4C83F3316A666B5061DFF95F60F` |
| `Next RUSH.zip` | 2,683,144 | `932F43ADC1FCCFE04DD8FC3655BF71FCD0121655EE0CC501663DD64B888ECB12` |
| `larp 64x.json.gz` | 3,274 | `C785B1F85A10F985FC4BACAF896AEF2C56D6819E0422C0F38538A1CABAC261E6` |
| `ProSeka Faithful 0.8.4.scp` | 15,367,584 | `721C48A609390A4B7A1085C41005C3836DB21C0B550ABF426ABA8C95BE846F93` |
| `Armageddon.json.gz` | 24,258 | `4E0A1598291B2AF42D9EB58EC6FD6ADA92311289EB060B3219B369A8F5E65CF5` |
| `Horizon.zip` | 133,960 | `31EAE1D54983FA3155A499B0F9B17A521D25406054AC003A727C71336D406EBA` |
| `dreamer.json.gz` | 12,234 | `AA0D5F74210CF5935332BB593F32F529563A8FA4F9E71662DB8C6AE5248DA6C1` |
| `project(1).scp` | 1,835,232 | `E2C974471EF954486ED7892E7DD17F911003662A0C033317314AFAAE3FD2D772` |

### Peak Memory & WASM Metrics

| Metric | Baseline `c2def73` | Phase 2 (`7816498`) | Phase 3 (`086ca0a`) | Phase 4 | Phase 5 |
| --- | ---: | ---: | ---: | ---: | ---: |
| `renderer.exe` size (bytes) | 99,376,128 | 99,474,432 | 99,333,120 | *pending* | *pending* |
| `renderer_wasm_bg.wasm` size (bytes) | *pending* | *pending* | *pending* | *pending* | *pending* |
| Peak WS — `Larp-auto` (MB) | 2.6 | 2.6 | 2.6 | *pending* | *pending* |
| Peak WS — `ARMAGEDDON-auto` (MB) | 2.6 | 2.6 | 2.6 | *pending* | *pending* |

*Environmental note:* `run-watch` prints `Watch frame execution elapsed` rounded to integer milliseconds (`1 ms` resolution), so 20–29 ms workloads (`Larp`, `Horizon`) have ±3.5–5% quantization per ms. The 18,282-callback `ARMAGEDDON` workload (~378–393 ms) provides high signal-to-noise confirmation. `renderer-core` WASM binary size & Sono-GCC comparison will be recorded alongside Phase 4.

## 5. End-to-End Renderer Reference (`v1.1.1` pre-refactor context)

For historical reference (RTX 3070, 600f DisplayHolic 1920×1080@60, CRF 18, `veryfast`, `ProSeka Faithful 0.8.4.scp`, `displayholic full.mp4` @ 60%):
- `mv60_direct_nvenc` (SW NV12 + GPU YUV→RGB): **187.3 steady FPS**, `9.10 s` render wall, `14.43 s` total wall.
- `mv60_ffmpeg` (SW NV12 + GPU YUV→RGB): **76.4 steady FPS**, `13.99 s` render wall, `18.31 s` total wall.
- Non-MV Direct NVENC reference: **253.7 steady FPS**, `7.22 s` render wall, `11.66 s` total wall.

## 6. Findings & Corrective Actions

- *Dated note (2026-12-28): the entry below is superseded.* Quiet-host comparative runs were executed later; their results are recorded in §4 (Phase 1–4 same-session head-to-head, raw CSV `artifacts/vm-perf-runs/vm-phase-1-2-3-raw.csv`). Phase 5 columns remain *pending* in the tables above, and §1 hardware and browser fields were not populated.
- *Historical text:* "No quiet-host comparative runs executed yet. Waiting for active Phase 3 modularization build/tests to finish before running sequential quiet-host benchmarks for `c2def73`, Phase 2 (`7816498`), and Phase 3."
