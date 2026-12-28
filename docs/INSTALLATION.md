# Installation

## Windows

Use the versioned setup executable for an installed desktop application, or the portable ZIP to run `Sono-Renderer.exe` from an extracted folder. Bundled resources are examples/defaults and do not limit compatible engine or resource selection. Keep the complete extracted folder together when using the portable build.

## Linux

Extract the versioned `sono-renderer-*-linux-x86_64.tar.gz` archive and run its `renderer` executable. Distribution dependencies and optional media tooling are listed in [LINUX_DEPENDENCIES.txt](LINUX_DEPENDENCIES.txt). The packaged dependency guide is installed beside the application.

## Browser

Use the hosted renderer or unpack the versioned `Sono-Renderer-*-web-node.zip` distribution. The standalone package is designed to run with Node.js and does not need the parent Rust repository. Browser rendering uses generated WebAssembly when WebGPU is unavailable or unsuitable, with CPU fallback behavior documented in the [renderer reference](ARCHITECTURE.md).

## User data

Application settings, saved profiles, and caches are stored in per-user application data. Avoid deleting this data when updating the application if saved configuration should be retained. See [configuration](USAGE.md). Generated caches are listed by
`Sono-Renderer cache list`; user data is never included in that listing.

## Legal and resource terms

Review the included `LICENSE` and `ASSET_LICENSES.md`. Any separately licensed bundled resource retains its own terms in its distribution.
