# Web Rendering Optimization Baseline

Captured on 2026-12-20 before P0 changes, using the existing Edge MV parity harness.

## Environment and command

- Command: `node scripts/browser-edge-mv-parity.mjs` (working directory `web/`)
- Browser: Microsoft Edge 159 headless on Windows NT 10.0 x64
- GPU adapter: `amd / gcn-5`
- Fixture: `web/artifacts/mv-color-clock.mp4`
- Resolution/FPS: 320x180, 60 FPS; sampled chart frame 255 (4.25 seconds)
- Harness result: PASS

The first sandboxed attempt failed because esbuild could not read an ancestor directory. The same command completed after sandbox escalation. The harness writes only in `web/artifacts/` and `web/target/`; its `TestingSuite/Horizon` access is read-only.

## MV parity baseline

| Comparison | Maximum channel error | Pixels with error > 2 | MAE |
| --- | ---: | ---: | ---: |
| CPU vs WebGPU, selected MV frame | 1 | 0 | 0.0021064815 |

The three CPU MV probes (100%, 0%, 200% brightness) and the WebGPU comparison passed. The detailed machine-readable report is `web/artifacts/edge-mv-backend-verification.json`.

## Section 3 coverage limits

The finalized harness captured: cold start through first rendered frame 1,339.4 ms; 600-frame WebGPU preview 59.600 FPS (evaluation+raster p50 13.6 ms, p95 16 ms); 10 random seeks p50 223.3 ms and p95 731 ms; 30-frame WebCodecs VP9 export 45.228 FPS; and WASM heap 34,144,256 bytes. The machine report is `web/artifacts/edge-mv-backend-verification.json`. The harness is 320x180 and uses the `Horizon` project with its MV fixture. GPU export feeds the actual WebGPU output into WebCodecs.

FFmpeg export throughput is separately labeled unavailable because this focused harness uses the WebCodecs offline export path, not the production FFmpeg export worker. Chromium did not expose `performance.memory` in this run, so peak JS heap remains unavailable. The broader `browser-check.mjs` harness is blocked by missing `web/artifacts/desktop-horizon/reference.json`.

## Before/after procedure

Run the same harness on the unchanged fixture and production build before and after each change. Preserve each JSON report under `web/artifacts/` with the slice name. Record any Section 3 metrics only when a harness actually emits them; keep unavailable values labeled unavailable. Do not write benchmark output under `TestingSuite/`.

## Slice measurements

| Slice | Cold first frame (ms) | Preview FPS | Eval+raster p50/p95 (ms) | Seek p50/p95 (ms) | WebCodecs FPS | Parity max_err / gt2 / MAE |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| Baseline | 1339.4 | 59.600 | 13.6 / 16.0 | 223.3 / 731.0 | 45.228 | 1 / 0 / 0.00210648 |
| P0.1 cached atlas digests, hashes opt-in | 1302.9 | 50.549 | 16.7 / 19.1 | 332.3 / 845.5 | 43.228 | 1 / 0 / 0.00210648 |
| P0.4 no steady-state WebGPU error scopes | 1216.6 | 128.066 | 5.0 / 6.3 | 191.7 / 483.7 | 96.308 | 1 / 0 / 0.00210648 |

P0.1's single run regressed relative to baseline and should not be claimed as a speed win; the later P0.4 change removed per-frame GPU validation fences and improved the same harness substantially. P0.5 uses the separate production export worker suite, which exports 120 frames per MP4/WebM/remux/software case; its first run measured 130.5/146.5/99.4/69.4 FPS respectively, with final queue depth 0. Maximum queue telemetry was then added for a repeat run.

P0.5 paired production worker runs with 120 frames per case (60 FPS, 320x180):

| Container/path | Before P0.5 FPS | After P0.5 FPS | After max queue | Final queue |
| --- | ---: | ---: | ---: | ---: |
| WebCodecs MP4 | 142.7 | 117.3 | 7 | 0 |
| WebCodecs WebM | 162.4 | 146.7 | 2 | 0 |
| WebCodecs remux MP4 | 89.1 | 99.4 | 7 | 0 |
| Software H.264 MP4 | 65.7 | 67.3 | 1 | 0 |

Throughput is mixed: the muxed MP4 and WebM cases slowed in this run while remux and software improved. All completed exactly 120 frames, and the queue remained below the wait threshold of 8. `ffprobe` and FFmpeg frame decode validation confirmed 120 distinct frames, 2-second duration, 320x180, 60 FPS, monotonic timestamps, and audio (AAC for MP4, Opus for WebM) with 96,000 presented samples. The P0.5 machine report is `web/artifacts/short-export-verification.json`; its decoded artifact checks are in `web/artifacts/worker-artifact-validation.json`.

P0.6 used Binaryen 132 `wasm-opt -O3` through the official WASM generation script. The unoptimized generated WASM was 3,062,150 bytes; the optimized file is 2,424,769 bytes (20.82% smaller). Edge preview was 128.066 FPS before and 125.781 FPS after; WebCodecs was 96.308 vs 103.128 FPS, and seek p50/p95 moved from 191.7/483.7 ms to 155.5/466.4 ms. The sample does not show a sustained preview speed gain; size decreased and parity stayed exact at the recorded tolerance. Binaryen is not a project dependency. Set `WASM_OPT_JS_PATH` when running `npm run renderer:wasm` to opt in; with it unset, WASM generation stays on the regular toolchain.

## Browser export validation

- Edge 159 production export suite: `node scripts/browser-export-check.mjs`. MP4, WebM, remux MP4, and software H.264 MP4 each completed 120 frames; FFmpeg/ffprobe decoded the outputs and confirmed duration, distinct frame count, size, codecs, audio samples, and monotonic timestamps.
- Edge FFmpeg wasm path: `$env:SONO_EXPORT_CASE='benchmark'; node scripts/browser-export-check.mjs` includes two `ffmpeg-audio` production-worker runs. They completed 120 frames at 90.2 and 99.4 FPS; FFmpeg/ffprobe confirmed 2-second H.264/AAC MP4s, 120 distinct frames, monotonic timestamps, and 96,000 presented audio samples. This is distinct from the software WebCodecs cases (`libx264` on the software pipeline) in the same 12-case suite.
- Firefox 162.0.1 renderer suite: `node scripts/browser-firefox.mjs`. 120-frame VP9+audio export completed at 30.82 FPS and decoded to 2 seconds at 320x180 with nonblack frame content; 60-frame trimmed/sync exports and cancellation recovery passed.
- Firefox real UI + FFmpeg wasm export: `node scripts/browser-firefox-ffmpeg-ui.mjs both`, using a temporary FFmpeg/ffprobe tool directory under `web/target`. Dev and production preview each passed 1-second WebM and FFmpeg H.264/AAC MP4. Both passed 10-second, 600-frame H.264/AAC MP4 at 24 Mbps (preview 30.8s; dev rerun 26.1s), decoded duration 10 seconds and all 600 frames. The first combined run timed out on the dev 10-second case at 90 seconds during concurrent activity; increasing its harness timeout to 180 seconds and rerunning dev completed normally. Firefox was version 162.0.1; Edge adapter for GPU measurements was `amd / gcn-5`.

## Original-build 1080p60 real-footage baseline

This separate baseline was captured after Phase 2 work had started, using an isolated sparse copy of original revision `60fadb47acf3d931b958c603037ff63f716ca86e` and its original tracked WASM (3,060,903 bytes). No source files or benchmark outputs were written under `TestingSuite/`. The MV source was `TestingSuite/Next Sekai Engine/levels/ABM - DISPLAYHOLIC/DISPLAYHOLIC MV.mp4` (H.264, 1920x1080, nominal 60 FPS, 1,050 frames); the report's copied fixture SHA-256 is `E60BE3519D5F9FBFD901556D25D5F316FA576709EC9AEB0EC5F7E15CB5E2BCE6`.

The harness source was the current `tests/browser-mv-parity.ts` and `scripts/browser-edge-mv-parity.mjs`, with only the scratch runner's fixture-root setting pointed at the read-only `TestingSuite/Horizon`. PowerShell command (run from the isolated clone's `web/` directory):

```powershell
$env:SONO_BENCH_WIDTH='1920'; $env:SONO_BENCH_HEIGHT='1080'; $env:SONO_BENCH_FPS='60'; $env:SONO_BENCH_MV_PATH='web/artifacts/DISPLAYHOLIC-MV.mp4'; $env:SONO_FIXTURE_ROOT='C:\Users\Admin\Documents\GitHub\Sono-Renderer\TestingSuite\Horizon'; node scripts/browser-edge-mv-parity.mjs
```

Edge 159 headless on AMD / GCN-5 passed 600/600 rendered preview frames. It recorded 500 frames with changed MV payloads (4,147,200,000 bytes), 597 sampled output hashes, and end-to-end preview throughput of 5.707 FPS. This is the harness's RPC completion plus bitmap draw/readback measurement, not just worker render time. Evaluation+raster p50/p95 were 46.8/96.4 ms; 10 random seeks were 893.5/2,251.4 ms p50/p95; cold start through first rendered frame was 2,319.4 ms. WebCodecs VP9 export completed 30 frames at 4.984 FPS and recorded 27 MV payload updates. Worker-reported WASM memory was 59,113,472 bytes. Peak JS heap and FFmpeg export are unavailable in this focused harness; separate production export runs are still needed at this resolution.

The real-footage CPU/WebGPU parity checks passed with the existing exact rule (`pixelsOverTwo === 0`): normal brightness max channel error 2, 0 pixels over 2, MAE 0.0042144097; 0% brightness max error 2, 0 over 2, MAE 0.0030160108; 200% brightness max error 1, 0 over 2, MAE 0.0021403999. Both 0% and 200% brightness changed rendered pixels. The prior external-decoder-to-worker source pixel identity attempt found no comparable unobscured pixels and did not pass; these results establish same-worker CPU/WebGPU parity, not decoder identity.

Machine report: `web/artifacts/edge-mv-1920x1080-60-original-baseline.json`. The 500/600 payload update count is reported as observed; the harness proves nonzero changing MV output but does not establish why 100 calls had no changed MV payload.

## Original-build 1080p60 production export baseline

Using the same original-build clone and DISPLAYHOLIC MV, the production export worker completed six sequential 120-frame, 2-second cases at 1920x1080 and 60 FPS. The focused case list was added only to the scratch copy of `scripts/browser-export-check.mjs`; the production worker bundle and WASM were from the original build. Each case recorded an MV payload, and each final video queue was empty.

| Edge 159 export path | Worker FPS | Output |
| --- | ---: | --- |
| WebCodecs CPU MP4 | 3.6 | H.264/AAC |
| WebCodecs WebGPU MP4 | 7.4 | H.264/AAC |
| WebCodecs WebM | 3.6 | VP9/Opus |
| FFmpeg remux MP4 | 3.8 | H.264/AAC |
| FFmpeg software MP4 | 2.6 | H.264/AAC |
| FFmpeg AAC MP4 | 3.7 | H.264/AAC |

`ffprobe -count_frames` verified all six files at 1920x1080, 120 video frames, and 2.000 seconds. FFmpeg decoded both video and audio streams for every output. The WebCodecs WebM contained Opus audio; all MP4 outputs contained AAC. Detailed worker reports and the independent decode summary are `web/artifacts/edge-1080-original-export-verification.json` and `web/artifacts/edge-1080-original-export-decodes.json`. The exact run command from the isolated clone's `web/` directory set `SONO_BENCH_WIDTH=1920`, `SONO_BENCH_HEIGHT=1080`, `SONO_BENCH_FPS=60`, `SONO_BENCH_MV_PATH=web/artifacts/DISPLAYHOLIC-MV.mp4`, `SONO_FIXTURE_ROOT=<repo>/TestingSuite/Horizon`, and `SONO_EXPORT_CASE=focused-1080`, then ran `node scripts/browser-export-check.mjs`. Only the read-only fixture root was under `TestingSuite`; all outputs were under scratch or `web/artifacts/`.

## Original-build Firefox real-MV export baseline

Firefox 162.0.1 preview ran the Svelte production UI in the isolated original-build clone. It loaded the same Horizon files and the DISPLAYHOLIC MV, set 1920x1080 and 60 FPS, and exported one second per path (60 frames): direct WebM completed in 18.921 seconds at 4.0 reported render FPS; FFmpeg H.264/AAC MP4 completed in 17.487 seconds at 3.5 reported render FPS. Worker UI telemetry showed MV decode time of 0.29 seconds and 0.24 seconds respectively, confirming the MV participated. Firefox playback recognized 1920x1080 output. `ffprobe` counted all 60 video frames and confirmed one-second duration, VP9/Opus for WebM and H.264/AAC for MP4; FFmpeg decoded both audio and video streams. The MP4's audio/video start and duration matched. This short run uses `SONO_E2E_SHORT_ONLY=1`; it does not claim a 10-second Firefox real-MV export.

Reports: `web/artifacts/firefox-1080-original-real-mv-export.json` and `web/artifacts/firefox-1080-original-real-mv-decodes.json`.

## P1.2 1080p60 production export rerun

On the live P1.2 build, Edge 159 ran all six production export paths with the same DISPLAYHOLIC MV, at 1920x1080 and 60 FPS. The MV copy in `web/artifacts/DISPLAYHOLIC-MV.mp4` matches the source SHA-256 `e60be3519d5f9fbfd901556d25d5f316fa576709ec9aeb0ec5f7e15cb5e2bce6`; it was copied out of `TestingSuite` for a space-free environment path, and the source directory was not written. Every output decoded to 120 video frames and 2 seconds; FFmpeg decoded both audio and video for all six. The explicit GPU MP4 case reported backend `webgpu`. Worker telemetry recorded 116 MV updates per export, 962,150,400 bytes total, and final video queue 0.

| Edge P1.2 path | Worker FPS | Harness wall time (s) | Preparation (s) | Rendering (s) | Flush (s) | Mux (s) | Other encode/finalize (s) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| WebCodecs CPU MP4 | 4.8 | 83.785 | 48.319 | 25.121 | 0.032 | 0.001 | finalization 0.000 |
| WebCodecs WebGPU MP4 | 87.0 | 88.501 | 1.585 | 1.297 | 0.081 | 0.001 | finalization 0.000 |
| WebCodecs WebM | 4.7 | 82.663 | 1.293 | 25.296 | 0.018 | 0.007 | finalization 0.000 |
| FFmpeg remux MP4 | 1.4 | 88.334 | 61.672 | 25.870 | 0.031 | 0.168 | finalization 0.019 |
| FFmpeg software MP4 | 1.3 | 184.920 | 56.003 | 25.962 | 0.019 | 0.012 | video encode 8.687; finalization 0.036 |
| FFmpeg AAC MP4 | 4.6 | 29.005 | 1.819 | 25.637 | 0.029 | 0.005 | audio encode 0.341; finalization 0.020 |

Worker FPS comes from the export worker telemetry, where `throughput = rendered frames / time in the rendering phase`; it excludes preparation, flush, mux, FFmpeg processing, and delivery. Harness wall time starts before the page's export request and ends after `exportTest.result()` has base64-encoded the artifact and browser-decoded/seeks it. P1.2 `wallMs` was much larger than worker phase sums, including the WebGPU case (88.501 seconds wall versus 2.964 seconds across listed worker phases). That gap is not attributed to rendering or encoding. A separate request-to-Blob timing was added for a same-settings original-build comparison and will be rerun against the post-Phase-2 build. These export rates are not directly comparable to the 600-frame preview FPS.

Edge reports: `web/artifacts/edge-1080-p12-export-verification.json` and `web/artifacts/edge-1080-p12-export-decodes.json`. Firefox 162.0.1 ran the live P1.2 production preview with the same MV and one-second WebM and FFmpeg H.264/AAC exports. It completed 60 frames per file; WebM worker render rate was 4.4 FPS with 15.341 seconds harness wall time, and MP4 was 4.5 FPS with 15.291 seconds wall time. MV decode telemetry was 0.23 and 0.21 seconds. Both files independently decoded at 1920x1080 for one second, with VP9/Opus and H.264/AAC respectively. Firefox playback confirmed 1920x1080. Reports: `web/artifacts/firefox-1080-p12-real-mv-export.json` and `web/artifacts/firefox-1080-p12-real-mv-decodes.json`.

## Original-build request-to-Blob export timing

The request-to-Blob measurement starts immediately before `exportManager.start()` in the browser test and stops when the call returns its encoded `Blob`. Its FPS is `120 / requestToBlobSeconds`; it includes export preparation, rendering, encoding/muxing and delivery to the page, while excluding later base64 conversion and browser decode/seek. It is separate from the worker render-loop FPS and the outer harness wall time. This timing harness was copied into the isolated original-build clone; it did not alter the original worker or tracked WASM.

| Original build path | Worker render FPS | Request-to-Blob (s) | Request-to-Blob FPS | Harness wall (s) | Preparation (s) | Rendering (s) | Remaining worker phases |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| WebGPU MP4 | 8.9 | 39.991 | 3.001 | 96.846 | 26.466 | 13.458 | flush 0.002; mux 0.002 |
| FFmpeg remux MP4 | 1.4 | 86.569 | 1.386 | 87.159 | 59.275 | 27.098 | flush 0.002; mux 0.167; finalize 0.016 |
| Software H.264/AAC MP4 | 1.3 | 91.538 | 1.311 | 173.556 | 56.608 | 25.421 | video encode 9.438; flush 0.001; mux 0.009; finalize 0.043 |

All three files were 1920x1080, 120 frames, 2 seconds, H.264/AAC; FFmpeg decoded both audio and video. The original WebGPU run's 56.855-second wall residual and software run's 82.018-second residual are outside request-to-Blob and include initial harness work and post-Blob base64/browser verification; they are not reported as export work. Machine evidence: `web/artifacts/edge-1080-original-request-to-blob.json` and `web/artifacts/edge-1080-original-request-to-blob-decodes.json`.

## Refreshed production build: focused 1080p60 exports

After the byte-identical particles mirror was restored and the official `renderer:wasm` and production build completed, Edge 159 ran the 7-case `focused-1080` production worker suite against the DISPLAYHOLIC MV. Every case rendered 120 frames at 1920x1080, reported 116 MV updates / 962,150,400 uploaded bytes, returned a 2-second file, and decoded in Edge at 1920x1080. The table separates worker render-loop rate from request-to-Blob rate and outer harness wall time; the request-to-Blob timer ends at Blob return and excludes base64 conversion and decode checks.

| Case | Backend | Worker FPS | Request-to-Blob FPS | Request-to-Blob (s) | Harness wall (s) |
| --- | --- | ---: | ---: | ---: | ---: |
| CPU MP4 | CPU | 5.0 | 1.97 | 60.849 | 107.458 |
| WebGPU MP4 | WebGPU | 83.6 | 36.13 | 3.321 | 87.279 |
| WebM | CPU | 3.3 | 3.11 | 38.608 | 83.176 |
| FFmpeg remux | CPU | 1.8 | 1.73 | 69.433 | 69.928 |
| FFmpeg software | CPU | 1.3 | 1.25 | 95.663 | 160.359 |
| FFmpeg AAC | CPU | 1.2 | 1.23 | 97.712 | 98.295 |
| WebGPU + FFmpeg AAC | WebGPU | 1.7 | 1.67 | 71.847 | 72.442 |

`ffprobe -count_frames` independently found 120 video frames and 2.000 seconds in all seven outputs. MP4 files contained H.264/AAC (94 AAC frames, 2.000 seconds); WebM contained VP9/Opus (101 Opus frames). All seven outputs passed FFmpeg probing. The per-case production report is `web/artifacts/focused-1080-export-verification.json`; external decode evidence is `web/artifacts/edge-1080-p13-focused-export-decodes.json`. Encoded files are `web/artifacts/focused-cpu.mp4`, `focused-gpu.mp4`, `focused-webm.webm`, `focused-remux.mp4`, `focused-software.mp4`, `focused-ffmpeg-audio.mp4`, and `focused-gpu-ffmpeg-audio.mp4`. This is one run per case, so treat the rates as measurements for this machine and run, not a statistical comparison.

Firefox 162.0.1 then ran the production preview `preview` mode for the 1-second WebM and FFmpeg H.264/AAC cases, at 1920x1080@60 with the same TestingSuite MV. The report records MV SHA-256 `e60be3519d5f9fbfd901556d25d5f316fa576709ec9aeb0ec5f7e15cb5e2bce6`, matching the source, and positive MV decode/composite timing in both cases. WebM took 14.387 seconds and rendered at 4.7 worker FPS; its VP9/Opus file has 60 video frames and 1.000-second duration. FFmpeg MP4 took 14.777 seconds and rendered at 4.7 worker FPS; its H.264/AAC file has 60 video frames and 1.000-second duration. Firefox playback reported 1920x1080. FFmpeg independently decoded both files. The run report is `web/artifacts/firefox-ui-preview-report.json`; FFprobe results and MV hash/activity checks are `web/artifacts/firefox-ui-p13-export-decodes.json`; downloaded files are under `web/artifacts/firefox-ui-preview-downloads-4C1L58/`.

## Tracked implementation and harness files

The final worktree inventory contains these implementation paths:

- `web/crates/renderer-core/src/renderer.rs`, `web/crates/renderer-core/src/upstream/particles.rs`, `web/crates/renderer-wasm/src/lib.rs`.
- `web/scripts/browser-check.mjs`, `web/scripts/browser-edge-mv-parity.mjs`, `web/scripts/browser-export-check.mjs`, `web/scripts/browser-firefox-ffmpeg-ui.mjs`, `web/scripts/build-renderer-wasm.mjs`, `web/scripts/validate-worker-exports.mjs`, `web/scripts/browser-phase-two-readback.mjs`.
- `web/src/lib/renderer/export-types.ts`, `web/src/lib/renderer/mv-frame-source.ts`, `web/src/lib/renderer/renderer.worker.ts`, `web/src/lib/renderer/sprites.wgsl`, `web/src/lib/renderer/ui-effect.wgsl`, `web/src/lib/renderer/webgpu.ts`, `web/src/lib/renderer/worker-export.ts`.
- Generated WASM bindings: `web/static/renderer-wasm/sono_renderer_renderer.d.ts`, `web/static/renderer-wasm/sono_renderer_renderer.js`, `web/static/renderer-wasm/sono_renderer_renderer.manifest.json`, `web/static/renderer-wasm/sono_renderer_renderer_bg.wasm`, and `web/static/renderer-wasm/sono_renderer_renderer_bg.wasm.d.ts`.
- Browser tests: `web/tests/browser-export.ts`, `web/tests/browser-mv-parity.ts`, `web/tests/browser-renderer.ts`, `web/tests/browser-phase-two-readback.ts`.

The supporting records are `web/docs/web-rendering-optimization-plan.md`, this baseline report, and `web/docs/web-rendering-optimization-phase-two.md`. At final audit, `web/static/nse/manifest.json` was listed as modified by Git status but its current bytes matched the HEAD file exactly, so no content change is recorded here. No tracked files are under `web/target`, and no worktree changes are under `TestingSuite/`.
