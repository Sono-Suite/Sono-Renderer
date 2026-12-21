# Sono-Renderer

> [!IMPORTANT]
> **Sono-Renderer is being partially discontinued.**
>
> With the emergence of alternative rendering implementations, active development of Sono-Renderer is being phased out. Once a suitable native rendering alternative becomes available, this repository will be archived.
>
> I do intend to keep up with Sonolus updates, but for the most part, this program is effectively complete. Please do not ask for feature fixes.
>
> Existing installations will remain usable, and the web version will continue to be hosted for the foreseeable future.
>
> Sono-Renderer is now licensed under **`AGPL-3.0-or-later`** ([LICENSE](LICENSE)), with a custom organization-only additional permission for `UntitledCharts`, `Next-SEKAI`, and `Sonolus` documented in [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md).
>
> This discontinuation only affects Sono-Renderer. The wider SonoSuite project remains unaffected.
>
> Thank you to everyone who has used, tested, and supported Sono-Renderer! :)

Sono-Renderer renders Sonolus **Watch** mode from engine, LevelData, and
resource packages. It does not implement the Sonolus client's interactive Play
or Preview modes.

Web Ver: https://sono.nexint.ca/renderer

Files: https://files.nexint.ca/share/mei2S15D

This is a basic Sonolus renderer, with compatibility suited for Next Sekai, Next Rush, and Horizon charts.

- Windows desktop rendering with CPU or WGPU, audio, particles, video
  backgrounds, brightness controls, and MP4 export.
- Mandatory native Linux x86-64 support. Ubuntu 24.04.5 LTS build and release
  packaging have been exercised in WSL2; desktop feature parity is still under
  validation.
- A browser renderer using WebAssembly, CPU/WebGPU, local packages, and offline
  video export. Its tested coverage and known gaps are listed in the
  [browser compatibility report](web/docs/compatibility-status.md).
- Render jobs, profiles, diagnostics, and reproducible render records.

## Platform status

- **Windows x86-64:** existing native release target.
- **Linux x86-64:** mandatory support work is in progress. Ubuntu 24.04.5 LTS
  build and package commands were exercised in WSL2; GitHub CI has not run and
  runtime feature parity remains to be verified.
- **Browser:** implementation exists; parity is limited to the workloads and
  environments documented in the browser compatibility report.
- **macOS:** not currently supported.

See [installation status](docs/INSTALLATION.md) and
[build instructions](docs/BUILDING.md).

## Quick start

For the current Windows workflow, open **Quick Render**, choose an engine ZIP,
a Sonolus LevelData chart and its resource package, set the output and range,
then use **Check inputs** before queueing the render. Music, projects, and
profiles are optional. See [Getting Started](docs/GETTING_STARTED.md).

Build and launch from a Windows source checkout:

```powershell
cargo build --locked --release
cargo run --locked --release -- gui
```

The CLI exposes `render-video`, inspection, validation, and configuration
commands. Run `cargo run --release -- --help` for current options; see
[workspace commands](docs/WORKSPACE_COMMANDS.md) and
[user configuration](docs/USER_CONFIGURATION.md).

## Sonolus compatibility

Sonolus 1.1.5 is released. Sono-Renderer was initially built and tested against
1.1.4; 1.1.5 support and engine compatibility remain under audit. See the
[official 1.1.5 release notes](https://wiki.sonolus.com/release-notes/versions/1.1.5),
[conformance matrix](docs/CONFORMANCE.md),
[package compatibility matrix](docs/COMPATIBILITY.md), and
[current limitations](docs/KNOWN_LIMITATIONS.md).

## Documentation

Start at the [documentation index](docs/README.md). It links the current
architecture, build and test guides, conformance sources, compatibility
matrices, feature guides, and preserved historical reports. Original
Project-owned Sono-Renderer software is licensed under `AGPL-3.0-or-later` in [LICENSE](LICENSE) (with organization-only additional permissions in [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md)). Bundled
presentation resources and third-party source retain their separate terms;
see [ASSET_LICENSES.md](ASSET_LICENSES.md) before reusing or redistributing
them.

## AI disclosure and attribution


I do not claim to have written any of the code in this project, as I do not personally know the programming language Rust. This project is AI assisted "to the absolute extreme", and if you don't like that, it's fine. However, please make the distinction that I am not going to turn my YouTube content flow and actual creative works into AI slop machine. AI content slop is not something that I endorse in any way, shape or form. Please understand my intention with this project is not to claim that I wrote the code in this project, but to provide a tool that helps automate the chart production process much much quicker.

Note 2: Project-owned Sono-Renderer source code and documentation are licensed under **`AGPL-3.0-or-later`** in [LICENSE](LICENSE), which includes its warranty and liability terms. A custom, organization-only additional permission for official projects and repositories of **UntitledCharts** (`https://github.com/UntitledCharts`), **Next-SEKAI** (`https://github.com/Next-SEKAI`), and **Sonolus** (`https://github.com/Sonolus`) is documented in [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md). Downstream recipients outside those organizations remain subject to `AGPL-3.0-or-later` unless separately authorized. Separately licensed third-party material retains its own terms (see [ASSET_LICENSES.md](ASSET_LICENSES.md)).

Please do not ask me what you are allowed to do with this license :P

Acknowledgements:

Zihad - Sonolus Renderer Code provided as reference

LittleYang0531 - More rendering code provided as reference

qwewqa / Hyeon - Next Sekai Preview implementation for development reference

Burrito (Sonolus) - literally the entire reason this exists, W

Being mentioned here does not necessarily mean that they have endorsed this project.
Credit is given to acknowledge the people who made related works that contribute to its testing.

All developers whose code was provided to AI as a development reference were made explicitly aware and gave permission for my use case of their code. Again, this permission does not imply endorsement of Sono-Renderer.
