# User guide

## Open and configure a chart

Launch the desktop application or open the browser renderer. Import a local
chart/package through the renderer UI, or use an available Sonolus server
connection. Select the chart and start a preview. Generic engines are
supported. There is no required default engine ecosystem.

## Engines, skins, and resources

Choose an engine and matching skin when the chart requires them. Custom engine
and skin packages can be loaded through the UI's resource selection/import
flows. Background, effect, particle, and presentation resources can be
selected independently when supported by the active engine. Resource caches
and pinned bundled defaults are managed separately from chart data; see
[cache management](INSTALLATION.md).

## Profiles and advanced settings

Saved profiles retain user configuration for rendering and UI choices. Use
the profile controls to select, save, or restore a configuration. The
profile-backed gameplay UI can customize element visibility, placement,
scaling, clipping, style, and animation according to the supported profile
schema. Existing profile files should be backed up before manual edits.
Reference the [configuration profile guide](USAGE.md) and
[workspace commands](DEVELOPMENT.md) for available details.

Presentation Studio and related presentation controls support resource
selection and subtitle/audio configuration where available. Platform and
engine capabilities can differ; see [known limitations](CONFORMANCE.md).

## Preview and export

Use preview controls to inspect chart rendering before export. Export options
include video-oriented rendering and supported audio/video composition paths;
available options depend on the selected chart and platform. Check output
location and media settings in the UI before starting a long export. Keep the
application open until the job reports completion.

## Troubleshooting

- If a chart does not load, confirm its package is intact and the selected
  engine and skin match its requirements.
- If custom resources are missing, re-import them and check the selected
  resource configuration and cache state.
- A hardware decoder or encoder that stops responding is stopped after 30
  seconds without a frame, and the export is retried with software decoding or
  libx264. Set `SONO_RENDERER_STALL_TIMEOUT_SECS` to change the limit. A
  hardware decoding check that does not finish within 15 seconds uses software
  decoding for that video.
- If export fails, verify the destination is writable and consult
  [installation requirements](INSTALLATION.md) for optional media tools.
- If settings appear reset, check the active saved profile and per-user data
  location before clearing caches.
- Consult [troubleshooting](INSTALLATION.md) for diagnostic steps and
  [compatibility](CONFORMANCE.md) for platform differences.
