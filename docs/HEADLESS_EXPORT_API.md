# Headless Export Interface (Protocol v1)

Sono-Renderer provides a **language-independent, versioned CLI/JSON interface** so external applications (such as **Supernova**) can discover capabilities and invoke headless exports without opening the GUI, linking Rust libraries, or modifying the user's saved GUI preferences or profiles.

## 1. Capability Discovery

```bash
Sono-Renderer capabilities --json
```

Returns a single JSON object on `stdout`:

```json
{
  "protocol_version": 1,
  "renderer_version": "1.2.0",
  "license": "AGPL-3.0-or-later",
  "license_exceptions": "LICENSE-EXCEPTIONS.md",
  "backends": ["cpu", "wgpu"],
  "execution_modes": ["interpreter", "sono-gcc"],
  "hud_modes": ["faithful", "fast"],
  "watermark_modes": ["default", "custom_with_default", "custom_only", "none"],
  "mv_decode": [
    "cuda_nvdec_nv12",
    "software_nv12_packet_pts",
    "software_nv12_showinfo_fallback",
    "software_rgba_fallback"
  ],
  "hw_acceleration": {
    "hw_mv_decode": {
      "default": true,
      "env_opt_out": "SONO_HW_MV_DECODE",
      "fallback": "software_nv12_packet_pts"
    },
    "hw_video_encode": {
      "default": true,
      "env_opt_out": "SONO_DIRECT_NVENC",
      "legacy_env_opt_out": "SONO_EXPERIMENTAL_DIRECT_NVENC",
      "fallback": "ffmpeg"
    }
  },
  "experimental_capabilities": [
    "experimental_vm_fp64",
    "additive_particle_blending"
  ],
  "particle_blend_modes": ["normal", "additive"],
  "events": ["started", "progress", "warning", "completed", "cancelled", "error"],
  "exit_codes": {
    "ok": 0,
    "error": 1,
    "invalid_config": 2,
    "cancelled": 130
  },
  "invocation": {
    "export": "Sono-Renderer render-config <config.json> --json-events",
    "validate": "Sono-Renderer validate-config <config.json>",
    "template": "Sono-Renderer default-config <output.json>"
  }
}
```

## 2. Generate & Validate a Configuration

```bash
Sono-Renderer default-config export.json
Sono-Renderer validate-config export.json
```

The configuration schema is Sono-Renderer's standard shared `RenderConfig` JSON, covering:
- Level, engine, skin, particle, effect, background, MV, and audio resources.
- Resolution, FPS, frame range, playback speed, video codec/CRF/preset/encoder backend (`cpu` / `wgpu`).
- Presentation HUD mode (`faithful` / `fast`), attribution & optional custom watermark settings.
- Watermark mode (`watermark.enabled`, `watermark.attribution.enabled`, `watermark.moving.enabled`), selected with the shared mode table below. The CLI flag `--watermark-mode <MODE>` and the `set_watermark_mode` WASM/API call use the same identifiers.

### Watermark modes (v1.2.0)

| Mode id | Visible output | Switches (`enabled` / `attribution.enabled` / `moving.enabled`) |
|---|---|---|
| `default` | Default Sono-Renderer attribution only | `true` / `true` / `false` |
| `custom_with_default` | Custom moving watermark alongside the default attribution | `true` / `true` / `true` |
| `custom_only` | Custom moving watermark only | `true` / `false` / `true` |
| `none` | No watermark | `false` / (unchanged) / (unchanged) |

- `custom_only` is available to the backend, CLI, JSON, and WASM configuration without privilege checks. From v1.3.3 the official graphical applications (desktop egui, the Svelte desktop panel and the browser) also offer it as a choice, so users are not forced to show the Sono-Renderer attribution. It is never the default: the default mode is unchanged, and a configuration keeps `custom_only` only until another mode is chosen.
- Selecting a mode changes only the three switches; custom text, size, layout, and assets are kept.
- Saved configurations are unchanged: `attribution.enabled` defaults to `true` when absent, so existing files keep their previous output.
- Pre-v1.2.0 shell identifiers `stationary_bottom_left` (= `default`) and `moving_background` (= `custom_with_default`) are accepted as aliases.
- Capabilities are additive: `watermark_modes` now lists the four ids above; the earlier two identifiers are no longer advertised.
- Execution mode (`interpreter` / `sono-gcc`) and opt-in `experimental_vm_enabled` (default `false`).
- Independent hardware acceleration toggles: `hw_mv_decode` (default `true`, CUDA/NVDEC with automatic Gate 0 SW NV12 fallback) and `hw_video_encode` (default `true`, Direct NVENC with automatic FFmpeg fallback).

## 3. Execute a Headless Export (NDJSON Events on `stdout`)

```bash
Sono-Renderer render-config export.json --json-events
```

- **`stdout`:** Strictly newline-delimited JSON (NDJSON) events, each with `"protocol_version": 1` and `"event"`:
  - `started` — `{ output, width, height, fps }`
  - `progress` — `{ phase, completed_frames, total_frames, percentage, elapsed_seconds, frames_per_second, eta_seconds }`
  - `warning` — `{ code, message }`
  - `cancelled` — `{ output }`
  - `completed` — `{ output, submitted_frames, watch_execution, diagnostic_id, rgb_sha1, sfx_event_sha1 }`
  - `error` — `{ code: "invalid_config" | "render_failed", message }`
- **`stderr`:** Ordinary diagnostic logging only.
- **Preferences:** Never modifies saved GUI preferences or profiles.

## 4. Environment Controls (Hardware Acceleration Opt-Outs)

- `SONO_HW_MV_DECODE=0` (`false`/`off`/`no`) — Opt out of automatic CUDA/NVDEC MV decoding and force Gate 0 software NV12 (always overrides `hw_mv_decode: true`).
- `SONO_DIRECT_NVENC=0` (`false`/`off`/`no`) — Opt out of automatic Direct NVENC encoding and force FFmpeg encoding (independent of `SONO_HW_MV_DECODE`; always overrides `hw_video_encode: true`; legacy `SONO_EXPERIMENTAL_DIRECT_NVENC=0` is also respected).

## 5. Exit Codes

| Code | Meaning |
| ---: | --- |
| `0` | Export completed successfully |
| `1` | Runtime render/export failure |
| `2` | Invalid or incomplete configuration / profile |
| `130` | Cancelled (SIGINT / graceful termination) |

## 6. Integration Example (Python)

```python
import json, subprocess

caps = json.loads(subprocess.check_output(["Sono-Renderer", "capabilities", "--json"], text=True))
assert caps["protocol_version"] == 1

proc = subprocess.Popen(
    ["Sono-Renderer", "render-config", "export.json", "--json-events"],
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    text=True,
)
for line in proc.stdout:
    event = json.loads(line)
    if event["event"] == "progress":
        print(f"{event['phase']}: {event['completed_frames']}/{event['total_frames']}")
    elif event["event"] == "completed":
        print("Done:", event["output"])
raise SystemExit(proc.wait())
```
