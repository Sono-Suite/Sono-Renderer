# Svelte desktop interface audit (2026-12-29)

Comparison of the experimental Svelte desktop interface with the egui interface,
requested by the owner. Nothing was fixed. Planned for v1.8.0
([tracker](POST_V1_2_0_TRACKER.md), UI-01).

**Basis.** One owner screenshot (window opens, no chart loaded) and a reading of
`DesktopRenderer.svelte`, `src/svelte_ui.rs`, the site layout and the egui pages.
The interface was not driven. Except where marked **seen**, items come from the
code and are not reproduced. The egui list is by page and control label, not a
line-by-line comparison of behaviour.

## Bugs

| ID | Severity | Finding |
| --- | --- | --- |
| SV-01 | High | **Seen:** the panel renders inside the public website layout: "This website is a WIP" banner, Home and Levels navigation, site background and footer. Navigation leads away from the renderer |
| SV-02 | High | **Seen:** the chart ID field is invisible in dark mode (dark text, no background or visible border). Other text and number fields use the same classes and are likely unreadable too. Fixed 2027-01-02 (dark-mode classes on those fields); not yet seen in the window |
| SV-03 | High | Export always sends `hwVideoEncode: false` and `hwMvDecode: false`, and the backend defaults to CPU. The GPU policy requires hardware by default, and egui defaults to it. Fixed 2027-01-02 for the two hardware video flags; the backend default is unchanged |
| SV-04 | High | No way to choose music. The loaded chart's music is used for preview audio; whether export includes it was not traced |
| SV-05 | High | Preview uses the output size and is refused above 1920×1080, so after choosing a larger size (for example 4K) preview fails |
| SV-06 | High | Applying a saved profile does not update the controls, and the next export sends the old control values over it |
| SV-07 | Medium | Replay style fields show fixed values (0.65, 28, 4), and presentation fields show defaults, instead of reading the saved configuration |
| SV-08 | Medium | Dragging the seek bar queues a native render for every movement, with no dropping of stale requests |
| SV-09 | Medium | Preview frames cross to the page as base64 raw RGB (about 8 MB each at 1080p), so playback is likely slow |
| SV-10 | Medium | Errors appear only at the top of the page, away from the control that caused them |

## Feature comparison

| Area | egui | Svelte |
| --- | --- | --- |
| Level, engine | Path fields, browse, drag and drop | Browse only; no drag and drop |
| Level file filter | Lists LevelData types | All files |
| Skin, particles, effects, background overrides | Yes, with automatic-choice notices | One "Resources" file |
| Music, MV | Yes | No (SV-04); MV always off |
| Chart acquisition | From ID or URL, with progress and cancel | ID or URL; no progress or cancel |
| Engine options (Note Speed and others) | Yes | **No** |
| Range | Start, duration, whole chart | Duration only; start fixed at 0, whole chart off |
| Resolution, FPS | Width, height, FPS | Width, height; FPS fixed |
| Quality, encoder speed | Yes | No |
| Layers and volumes | Particles, SFX, BGM, volumes | No (defaults sent) |
| Playback and audio speed | Yes | Presets only |
| Hardware and performance settings | Yes | Backend CPU or wgpu only (SV-03) |
| Watch execution and compatibility policy | Yes | No |
| Preview | Frame stepping, preview and seek, program preview | Play, step, seek, music only |
| Watermark | Modes, sizes, opacity, moving-mark settings, profile files | Modes and moving text |
| HUD | Mode and a gameplay UI editor | Mode only |
| Chart presentation | Full settings, metadata overrides, live preview | Enable, lengths, full-chart only; 16:9 only |
| Replay overlay | Yes | Yes (SV-07) |
| Output | Automatic name, overwrite confirmation | Save dialog for every export |
| Validation before render | Validation section and findings | No |
| Queue and job manager, history | Yes | No; one export at a time |
| Render projects, configuration files | Yes | Saved profiles only (SV-06) |
| Notifications (desktop, Discord) | Yes | No |
| Diagnostics, logs, cache manager | Yes | No |
| Performance lab, regression lab, compatibility | Yes | No |
| Presentation Studio and editing tools | Present (some to be removed in v1.4.0) | No; not proposed |
| Command palette, shortcuts, help, tour | Yes | No |
| Interface switch and experiments | Experiments page | No |

## Suggested order, when work starts

1. SV-01 and SV-02, so the window is usable.
2. SV-03 to SV-06, which change or break output.
3. Missing everyday controls: engine options, music and MV, resource overrides,
   range, layers and volumes, encoding quality.
4. SV-07 to SV-10, then queue, history, projects and diagnostics.

The panel's own "Unavailable in this desktop shell" list is shorter than the gaps
above.
