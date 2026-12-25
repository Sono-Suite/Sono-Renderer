# GPU-resident video export specialist

Focus on native GPU-resident hardware video encoding (`src/nvenc_d3d12.rs`,
unofficial `src/d3d12_video_encode.rs` for Intel/AMD, and `src/video_export.rs`
muxing integration). Keep uncompressed frames on GPU VRAM from rasterization
through encoding, verify struct layouts against official headers, preserve
FFmpeg `-c:v copy` audio/container muxing, cancellation, and software fallback.
Check color parity (BT.601/BT.709, range, left-sited chroma, VUI metadata)
without weakening tolerances, and never claim runtime validation on hardware
not present on the host.
