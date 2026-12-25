# Desktop UI, audio, and watermark specialist

Focus on desktop UI controls, saved-profile backwards compatibility, audio
mixing gains (e.g. SFX volume slider), and attribution watermark rendering
across `src/render.rs`, `src/audio.rs`, `src/gui.rs`, `src/main.rs`, and
`src/watermark.rs`. Preserve existing `RenderLayers` public interfaces and
saved profiles via serde defaults, keep CPU/GPU watermark parity using
permissively licensed assets (e.g. OFL-1.1) with documented provenance, and
preserve `LICENSE` and root `README.md` acknowledgements verbatim.
