# User guide

## Open and configure a chart

Launch the desktop application or open the browser renderer. Import a local
chart/package through the renderer UI, or use an available Sonolus server
connection. Select the chart and start a preview. Generic engines are
supported. There is no required default engine ecosystem.

## Fetch a chart by ID or URL

**Please don't use other people's charts without their permission.** Only fetch and render charts that are yours or that you have permission to use.

The desktop application can download a Sonolus chart straight from its server
instead of importing local files. In the desktop window, enter a chart ID
(for example `sekai-best-123`, `chcy-abc`, `ptlv-42`, `UnCh-xyz`,
`coconut-horizon-7`, `coconut-next-sekai-5`, `sss-1`) or a full level URL, then
select **Fetch** (or **Acquire chart** in the webview window). A level URL works
on servers with a base path too, such as
`https://coconut.sonolus.com/next-sekai/levels/my-chart`.

The download includes the level data, the music (or preview clip), the cover
and the chart's `info.json`. Downloaded files go to a folder under your user
data directory (`acquired-charts/<chart id>`). A new fetch replaces only the
previous files in that chart's own folder, so the new chart never keeps the old
chart's music, cover or details. In the **Fetch** window, the status line shows
progress while a fetch runs, and **Cancel** stops it.

The status line reports anything that may need your attention:

- **No full music track**: the server has only a preview clip, which is used as
  the music.
- **Engine**: the chart asks for a specific engine. Engines are not downloaded;
  the engine you configured is used, and it may differ from the chart's.
- **Background**: the chart uses a background that is not downloaded; the
  renderer's own background is used instead.

From the command line, the same download is available with
`chart acquire`. It writes the files to a folder you choose and prints the
same warnings:

```text
Sono-Renderer chart acquire sekai-best-123 --dest ./charts/sekai-best-123
Sono-Renderer chart acquire https://coconut.sonolus.com/next-sekai/levels/my-chart --dest ./charts/my-chart --json
```

Add `--instance 0|1|<host>` for `chcy-` IDs that use a non-default server, and
`--json` for machine-readable output. Press Ctrl+C to cancel. The acquisition
uses the system `curl` to download; downloads are limited in size and time.

## Engines, skins, and resources

Choose an engine and matching skin when the chart requires them. Custom engine
and skin packages can be loaded through the UI's resource selection/import
flows. Background, effect, particle, and presentation resources can be
selected independently when supported by the active engine. Resource caches
and pinned bundled defaults are managed separately from chart data; list them
with `Sono-Renderer cache list` and `Sono-Renderer cache stats`.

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

Desktop exports use hardware video encoding by default when it is available
(NVIDIA NVENC). AMD (AMF) and Intel (QSV) encoding and D3D11VA/VA-API decoding
are experimental, on by default, and have not been tested on physical AMD or
Intel hardware; the software path is the fallback. In the browser, Chromium
browsers (Chrome, Edge) default to MP4 when they can encode H.264 and AAC, and
other browsers default to WebM. A container you chose yourself is kept.

The default attribution watermark scales with the output (42 px at a 1080 px
short edge in v1.2.2). Watermark sizes saved before v1.2.2 were replaced by the
new default once; set and save your size again if you need a different one.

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
- Platform differences are listed in [compatibility](CONFORMANCE.md).
