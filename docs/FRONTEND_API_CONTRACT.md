# Standardized Sono-Renderer API & Frontend Contract

Authoritative contract for sharing frontend code, settings editors, preview controls, and presentation editors between the **browser Svelte frontend** and the **experimental Svelte desktop frontend** (without introducing a network server or REST API).

Stable `egui` (`src/gui.rs`) continues consuming the same underlying Rust application services directly without passing through TypeScript or IPC.

The TypeScript source of truth is `web/src/lib/renderer/api-contract.ts`
(`RendererBackendAdapter`, `RendererCapabilities`, `REQUIRED_API_METHODS`), with
`browser-adapter.ts` and `desktop-adapter.ts` implementing it.

## 1. Architecture & Adapters

```text
Shared Svelte 5 Components / Stores / Presentation & Watermark Editors
                             │
             RendererBackendAdapter (TypeScript, v1)
                  ┌──────────┴──────────┐
       BrowserAdapter                 DesktopAdapter
  (WASM + Web Worker postMessage)   (wry/tao native AppCommand IPC)
                  │                     │
      renderer-wasm / core         Rust AppService (native wgpu/NVENC/FFmpeg)
```

## 2. Core Contract Domains (`protocolVersion: 1`)

1. **Capabilities:** Explicit discovery (`backends`, `hwMvDecode`, `hwVideoEncode`, `directNvenc`, `filesystemAccess`, `experimentalVm`, `additiveParticles`, `chartPresentation`, `watermark`, `maxResolution`, `maxFps`). Never silently ignore unsupported commands.
2. **Chart Loading & Resources:** Load engine, skin, level, background, effects, particles, music, and MV (browser `File` handles vs desktop opaque path tokens via `rfd::FileDialog`).
3. **Preview Lifecycle:** `previewInit`, `previewPlay`, `previewPause`, `previewSeek`, `previewResize`, `setSettings`, `setWatermark`, `setPresentation`, `setPreviewStage` (`intro` | `gameplay` | `results`), `captureFrame`, `previewDispose`.
4. **Configuration, Profiles & Presets:** Shared `RenderConfig`, `WatermarkConfig`, and `ChartPresentationConfig` schemas with round-trip serde compatibility.
5. **Export Lifecycle:** `submitExport`, `progress` events, `cancelExport`, `completed` (with exact hashes/counts/duration), `error` (typed code + message).
6. **Diagnostics & Lifecycle Events:** Structured warnings, unsupported-capability diagnostics, fatal error recovery, and interface-switch restart requests.

## 3. Versioning & Compatibility Rules

- Additive optional fields stay within `protocolVersion: 1`.
- Breaking schema or command changes increment `protocolVersion` and require updating both adapters and contract tests together.
- Platform-specific acceleration (Direct NVENC, CUDA/NVDEC, filesystem access) is surfaced through capabilities rather than restricted to browser limits.

## 4. Contract Testing & Phase Integration

- **Phase 3:** Add adapter contract tests (argument validation, response schemas, event ordering, error semantics, cancellation, config round-trip, missing-method detection) integrated into Headless GUI Part II (`docs/TESTING_STRATEGY.md`).
- **Phase 4:** Extract shared Rust `AppService` facade and modular GUI/settings/presentation boundaries.
- **Phase 5:** Adopt `RendererBackendAdapter` across browser and experimental Svelte desktop UIs; verify feature parity against `egui`.
- **Phase 6:** Full cross-platform API & behavioral acceptance against the capability matrix.
