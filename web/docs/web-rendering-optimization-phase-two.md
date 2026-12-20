# Web rendering optimization Phase 2 results

Date: 2026-12-20. Hardware: Edge 159.0.4402.55, Windows x64, AMD GCN-5. The renderer WASM artifact was the optimized Phase 1 build produced with Binaryen 132 `-O3` through the official `WASM_OPT_JS_PATH` setting. The baseline and after preview runs use the same Horizon/MV fixture, 320×180 output, and 60 FPS.

## P0.2 direct canvas preview and export

`WebGpuRenderer.render()` can target a configured opaque `rgba8unorm` OffscreenCanvas and transfer its ImageBitmap without texture readback, JS pixel unpack, or `bitmapFromRgb()`. The worker uses this path for WebGPU frames that do not need CPU presentation compositing. WebCodecs export creates `VideoFrame` directly from the returned ImageBitmap. CPU fallback and CPU presentation compositing retain the existing readback path.

The 600-frame preview run completed every worker request and transferred 600 ImageBitmaps. The parity harness then drew each bitmap to Canvas2D and read it back for CPU comparison, so the reported rate includes completion, bitmap transfer, and validation readback (it is not GPU submission-only throughput).

| Metric | Before P0 (Phase 1 baseline) | After P0 | Notes |
| --- | ---: | ---: | --- |
| 600-frame completed preview rate | 125.8 FPS | 297.5 FPS | Immediate before value is after P0.6; same Edge/adapter/chart/output settings |
| Evaluation+raster p50 | unavailable | 1.5 ms | P0.6 report did not preserve percentiles |
| Evaluation+raster p95 | unavailable | 2.2 ms | P0.6 report did not preserve percentiles |
| 30-frame VP9 WebCodecs rate | 103.1 FPS | 178.5 FPS | Offline export harness, P0.6 optimized WASM |
| CPU/WebGPU MV max channel error | 1 | 1 | No pixels above error 2; MAE 0.00210648 |
| WASM memory | 34,144,256 B | 34,144,256 B | Same WASM artifact size |

The production export benchmark completed 120-frame GPU MP4 cases at 389.1 and 376.3 FPS; both runs reported WebGPU backend and max encoder queue sizes 6 and 7. There is no pre-P0 `bench-gpu` result, so these GPU export values have no same-mode baseline. CPU MP4/WebM values are not used as a substitute.

For historical context, the pre-P0.6 unoptimized baseline was 59.6 preview FPS, 45.2 WebCodecs FPS, and 13.6/16.0 ms p50/p95 evaluation+raster. The P0.6 optimized WASM report supersedes that for the immediate P0.2 comparison; it recorded 125.8 preview FPS, 103.1 WebCodecs FPS, and seek p50/p95 155.5/466.4 ms. The post-P0.2 seek p50/p95 was 194.9/522.9 ms, a single-run regression that needs repeat measurement.

## P0.3 two-slot readback

When a readback is required, the renderer starts `mapAsync()` immediately after queue submission. `renderReadbackBatch()` snapshots frame and texture input before its first await, submits up to two frames into separate generation-tagged buffers, and resolves output in submission order. Resize rejects while tickets remain outstanding; batch errors drain and release tickets.

The Edge ring harness observed two busy slots concurrently. Both synthetic frame outputs matched their exact RGB references (`maxErr=0`, `gt1=0`). The direct OffscreenCanvas output matched the solid-color CPU reference exactly (`maxErr=0`, `gt1=0`). The MV parity check above separately covers real chart/MV data.

## Files changed

- `src/lib/renderer/webgpu.ts`: direct OffscreenCanvas target, transferable bitmap return, two-slot readback tickets and ordered batch API.
- `src/lib/renderer/renderer.worker.ts`: direct bitmap path with CPU presentation fallback retained.
- `src/lib/renderer/worker-export.ts`: direct `VideoFrame(ImageBitmap)` input while retaining held lead-in canvas behavior and Phase 1 bounded encoder queue logic.
- `tests/browser-mv-parity.ts`: labels completed bitmap-transfer work in the 600-frame measurement.
- `tests/browser-phase-two-readback.ts` and `scripts/browser-phase-two-readback.mjs`: browser checks for two in-flight readbacks and direct/readback pixel parity.

## Validation

- `npx tsc --noEmit`: passed.
- `npm run check`: passed, 0 errors and 0 warnings.
- `npm test`: passed, 43/43.
- `npm run build`: passed; static WASM was validated without regeneration.
- `npm run test:standalone-build`: passed.
- `node scripts/browser-phase-two-readback.mjs`: passed, two slots observed and exact synthetic pixel parity.
- `node scripts/browser-edge-mv-parity.mjs`: passed; 600 completed bitmap frames, MV parity max error 1 and zero pixels above error 2.
- `SONO_EXPORT_CASE=benchmark node scripts/browser-export-check.mjs`: production export benchmark completed GPU MP4 at 389.1 and 376.3 FPS; both runs completed 120 frames and reported max queue sizes 6 and 7.

`node scripts/browser-firefox.mjs` passed after P0. Firefox 162 retained CPU fallback because no WebGPU adapter was returned; 600 preview frames completed and 120-frame VP9 export plus trim/sync checks passed.

P1.1 binary frame transport is included in the live implementation: the renderer exposes packed draw parameters through a WASM `Float32Array` view and WebGPU uploads that view directly. It retains the JSON frame endpoint as a diagnostic oracle. The browser differential check rounds JSON numbers back to Float32 before bit-exact comparison. The WASM memory comes from the initialization result.

## P1.1 1080p60 results

The original-build baseline used the same Horizon chart fixtures and the actual DISPLAYHOLIC MV (`TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/DISPLAYHOLIC MV.mp4`) at 1920x1080 and 60 FPS. The P1.1 run passed exact frame-dimension checks, all 600 timed frames used WebGPU and transferred ImageBitmaps, MV was active for 500 frames (4,147,200,000 reported bytes), and 597 sampled output hashes were distinct.

| Metric | Original-build baseline | P1.1 binary transport |
| --- | ---: | ---: |
| 600-frame preview including canvas draw/readback | 5.707 FPS | 11.452 FPS |
| Evaluation+raster p50/p95 | 46.8/96.4 ms | 7.5/9.9 ms |
| Seek p50/p95 | 893.5/2251.4 ms | 619.7/1476.2 ms |
| Cold initialization through first rendered frame | 2319.4 ms | 3047.3 ms |
| 30-frame WebCodecs VP9 export | 4.984 FPS | 7.838 FPS |
| WASM memory | 59,113,472 B | 59,113,472 B |

P1.1 CPU/WebGPU MV parity had maximum channel error 2, zero channels above 2, and MAE 0.0042144097 at 100% brightness. The 0% and 200% checks also passed: MAE 0.0030160108 and 0.0021403999, respectively. The report is `web/artifacts/edge-mv-p11-1920x1080-60.json`.

## P1.2 direct MV upload results

P1.2 copies the decoded opaque canvas directly into the cached GPU background texture and skips CPU `getImageData`/WASM upload on normal WebGPU frames. CPU fallback and parity diagnostics preserve the CPU source path. Brightness is rounded and clipped per loaded texel in WGSL before interpolation, matching the CPU order.

The final P1.2 Edge run passed 1920x1080@60. It completed 600/600 WebGPU bitmap transfers in both measurement passes, updated 500 MV frames / 4,147,200,000 reported bytes, and produced 597 distinct sampled frame hashes.

| Metric | P1.2 result |
| --- | ---: |
| 600-frame preview including canvas draw/readback | 51.172 FPS |
| p50/p95 evaluation+raster | 1.8/3.2 ms |
| Separate no-draw/no-readback production-like preview | 150.000 FPS |
| Production-like p50/p95 evaluation+raster | 2.0/3.9 ms |
| Seek p50/p95 | 495.9/1302.2 ms |
| Cold initialization through first rendered frame | 1941.4 ms |
| 30-frame WebCodecs VP9 export | 31.400 FPS |
| WASM memory | 59,113,472 B |

CPU/WebGPU parity passed with max error 2 and zero channels above 2 at 0% (MAE 0.0030160108) and 100% (MAE 0.0042163387). At 200% it passed with max error 1, zero channels above 2, and MAE 0.0021400784. P1.1 did not have a no-readback pass, so no direct-throughput comparison is claimed for that metric. P1.2 report: `web/artifacts/edge-mv-p12-1920x1080-60.json`.

## P1.3 status

P1.3 has opt-in `baseline`, `paired`, and `half-resolution` modes on the existing WebGPU renderer request. Normal preview/export stays in baseline mode. Both experiments require `debugValidation`; half-resolution only activates on even-sized effect layers at radii of 32 or greater. Paired mode combines adjacent Gaussian taps with linear sampling. Half-resolution halves blur stage dimensions and radius/sigma, then samples the low-resolution result into the full-size vertical stage.

The Edge presentation scan found an actual frame at 1920×1080 with Glow radius 7 and Backlight radius 77. This fixture has no large-radius Glow; the half-resolution experiment therefore exercised the large Backlight while paired mode also included Glow. The existing baseline GPU UI output already exceeds the unchanged CPU parity gate (`max_err=3`): 5 pixels over 2 at 320×180 and 132 at 1920×1080. The experimental modes remain disabled because they also exceed that gate, even though they stay within one channel value of the baseline output.

| Output | Mode | Render time | Max channel error vs CPU | MAE | Pixels over 2 | Difference from baseline |
| --- | --- | ---: | ---: | ---: | ---: | --- |
| 320×180 | Baseline | 404.4 ms | 3 | 0.02782407 | 5 | — |
| 320×180 | Paired | 404.9 ms | 3 | 0.02782986 | 5 | max 1, MAE 0.00000579 |
| 320×180 | Half-resolution | 433.2 ms | 3 | 0.02782986 | 5 | max 1, MAE 0.00000579 |
| 1920×1080 | Baseline | 627.4 ms | 3 | 0.02792486 | 132 | — |
| 1920×1080 | Paired | 645.9 ms | 3 | 0.02792197 | 132 | max 1, MAE 0.00000386 |
| 1920×1080 | Half-resolution | 653.9 ms | 3 | 0.02792197 | 132 | max 1, MAE 0.00000386 |

These mode timings include the debug validation path and are not performance claims. The P1.3 metrics are in `web/artifacts/edge-p13-ui-blur-1920x1080.json`; the broader browser runner also completed the renderer UI file-selection and export flow.

The P1.1 oracle mismatch was isolated to JSON decimal formatting: binary metadata contained `0.1666666716337204` and legacy struct JSON contained `0.16666667` for the same f32 matrix value. Validation now compares only GPU f32 fields after `Math.fround`; dimensions, IDs, integer radii, command and array order, and all non-f32 numbers remain exact. A same-frame render through legacy JSON reproduces the HUD pixel mismatch (320×180 max 3, MAE 0.0278240741; 1920×1080 max 3, MAE 0.0279243827), showing that error predates P1.1 binary transport. Durable diagnostic: `web/artifacts/edge-p13-ui-blur-1920x1080.json`.

## Final actual-MV Edge verification

The refreshed optimized build was run against the real DISPLAYHOLIC 1920×1080@60 source (`web/artifacts/DISPLAYHOLIC-MV.mp4`) with debug validation and diagnostic hashes disabled during timed loops. Edge 159 on AMD GCN-5 completed 600/600 frames at both sizes and decoded 500 MV updates. The production-like metric includes RPC completion and ImageBitmap transfer/close without canvas draw, pixel readback, hashing, or debug validation; the comparison metric additionally draws/reads pixels for CPU parity.

| Output | Completed frames | MV frames / bytes | Production-like FPS | Draw + parity readback FPS | WebCodecs 30f FPS | Cold start | Seek p50/p95 | WASM bytes | CPU/WebGPU max error / >2 / MAE |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| 320×180@60 | 600 | 500 / 115,200,000 | 263.77 | 128.43 | 45.28 | 1740 ms | 336.4 / 1181 ms | 34,144,256 | 1 / 0 / 0.00410301 |
| 1920×1080@60 | 600 | 500 / 4,147,200,000 | 138.11 | 19.87 | 22.15 | 3190.2 ms | 529.3 / 1402.8 ms | 59,113,472 | 2 / 0 / 0.00421634 |

The 320×180 run sampled 595 unique frame hashes; 1920×1080 sampled 597. WebCodecs export encoded 30 VP9 frames and updated MV on 24 frames in each run. The focused parity harness does not measure FFmpeg export; production export timings and Edge/Firefox encode/decode evidence are in the Phase 1/worker export reports. Reports: `web/artifacts/edge-mv-320x180-60-p13.json` and `web/artifacts/edge-mv-1920x1080-60-p13.json`.

The exact no-override command was also run against the existing 320×180 `mv-color-clock.mp4` artifact and passed after the harness reloads the same fixture before each separately timed preview/export pass. It completed 600 frames with 499 MV updates in both preview passes; production-like preview was 469.08 FPS and parity/readback preview was 164.69 FPS. The 30-frame WebCodecs export updated MV on 24 frames at 21.80 FPS. Parity max error was 1, >2=0, MAE 0.00210648. The durable report is `web/artifacts/edge-mv-default-no-overrides.json`.
