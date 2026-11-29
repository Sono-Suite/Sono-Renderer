# Browser renderer status

The browser renderer runs inside a Web Worker and uses the copied Sono-Renderer
Watch interpreter, entity lifecycle, frame evaluator, CPU rasterizer, particle
simulator and presentation compositor. WebGPU rasterizes real sprite/background/
particle commands from the same evaluated state, with CPU fallback. All selected
engine, chart, SCP, presentation and music files stay local to browser memory
or temporary browser storage.

The route supports seeking, one-frame stepping, 0.25x–2x playback speed,
configurable output size and frame rate, EngineConfiguration option controls,
local BGM preview using the LevelData `bgmOffset`, separate BGM and Watch SFX
volume controls, local presentation ZIP/profile loading, and fixed-timeline
WebCodecs MP4/WebM export. BGM and Watch effects mix into AAC/Opus on the export timeline,
including pre-roll schedules and loop stops. MediaRecorder remains an explicitly
labeled real-time fallback. The copied HUD supports desktop layouts, bitmap
assets, life/combo/judgment, timeline rules and the original animated score.

The browser build disables Sono-GCC native compilation and parallel Watch
updates. The Watch interpreter and lifecycle remain enabled. Effect clips that
are absent or unsupported by the browser decoder are skipped with diagnostics.
Nonzero background blur, watermark/MV composition and presentation
video/font media are unsupported. HUD pixels remain CPU-composited even in GPU
mode. Horizon CPU/HUD reference comparisons are exact; tested GPU output differs
by at most two channel values. This does not establish parity for all engines,
chart endpoints, GPU geometry cases or physical tablets.

Offline export has an independent worker/session and OffscreenCanvas. Entire-chart
mode uses proven Watch schedules and decoded audio durations, with manual ranges
for indeterminate engines. MP4 is directly muxed; WebM uses a bounded temporary
OPFS spool and cue index. Optional FFmpeg/WASM compatibility paths are explicit.
Tab hiding and SPA route navigation no longer cancel offline exports. Page reload,
browser closing, OS sleep and freezing cannot guarantee uninterrupted operation.
See [background export documentation](docs/background-export.md).

See [`README.md`](README.md), [`docs/renderer-architecture.md`](docs/renderer-architecture.md),
and [`docs/compatibility-status.md`](docs/compatibility-status.md) for build
instructions, implementation details, validation, and remaining limits.
