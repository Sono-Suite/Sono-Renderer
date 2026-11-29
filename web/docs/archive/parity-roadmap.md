# Browser parity implementation roadmap

> Archived planning snapshot. Its baseline column predates the implemented
> worker export, HUD/package loading, and WebGPU work below. Use the current
> [compatibility status](../compatibility-status.md) for verified behavior and
> remaining gaps.

Desktop sources are read-only references. All implementation, generated output,
profiles, artifacts and tests in this effort stay under `web/`.

| Feature | Desktop behavior | Browser baseline | Implementation and verification | Limits to track |
|---|---|---|---|---|
| Watch / CPU / particles | Serial interpreter, CPU sprite/background composition, particle simulator | Copied interpreter and CPU paths execute Horizon | Generate genuine desktop reference images with identical settings; compare RGB mismatch count, maximum error and mean absolute error against browser output | Existing archived checkpoints use another workload; cannot relabel them Horizon references |
| Offline video | Fixed frame grid, FFmpeg encodes/muxes | Real-time MediaRecorder only | WebCodecs VP8/VP9 and Opus; local WebM muxer; bounded encoder queue; explicit start/end; validate with decoder/ffprobe | Browser codec availability; encoded output memory cap; no native FFmpeg in application |
| Offline audio | Deterministic PCM mixer; Watch time + BGM offset | Web Audio preview scheduler | Decode local files; mix on fixed sample timeline including pre-roll schedules, loops and stops; encode Opus | Browser decoding variation; no spatial positions supplied by Watch events |
| HUD | `render_ui.rs` custom layout, timeline, bitmap assets, animated score, forecast/event state | Absent | Reuse desktop compositor and scoring semantics, replace filesystem asset loading with local bytes; resolution/time/seek tests | Unsupported asset kinds must produce diagnostics |
| Presentation packs | Version 1 manifest, relative paths, `pack://id@aspect` | Absent | Validate schema and resolve selected local files; image bytes passed into compositor | No backend or automatic remote fetch; video/font integration must be explicit |
| GPU | Prepared ordered draw ops, inverse-bilinear/perspective shader, texture cache and readback | CPU only; FramePacket preserves Watch output | Adapt desktop draw preparation and shader to browser WebGPU; async device and readback; CPU fallback uses same evaluated packet | Float precision and blend quantization; device loss; readback overhead |
| Playback | Sequential lifecycle, replay on backward seek | Working 0.25x–2x, stepping, seek | Preserve runtime; prevent stale results; cancellation releases worker/resources; suspension handling | Synchronous individual WASM evaluation cannot process worker messages |
| Validation | Native reference and regression fixtures | Horizon smoke, Edge preview, unit checks | Browser CPU/reference/GPU comparison; real encoded video and audio inspection; export cancellation; Svelte/TS/build | Physical mobile devices unavailable unless connected |

Implementation order: reference harness → offline encoding/audio and artifact
validation → portable HUD/pack loading → shared GPU draws/backend → regression
and performance measurements. Each phase records actual results in the existing
compatibility document; compilation alone does not satisfy a runtime gate.

Implemented checkpoints now include genuine native CPU/HUD references, fixed
WebCodecs/WebM export and sample-clock validation, the copied HUD/scoring and
local package loader, and real WebGPU draws with device-loss CPU fallback.
See `compatibility-status.md` and generated `artifacts/` reports for measured
results and remaining platform/coverage limits. This roadmap is not itself a
claim of universal parity.
