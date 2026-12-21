# Release process

The semantic application version has one source: `package.version` in
`Cargo.toml`. The build script embeds the Cargo version, short Git commit,
dirty-source marker, build channel, target triple, and build profile.

## Release channels and tags

[`.github/workflows/release.yml`](../.github/workflows/release.yml) is the
single versioned release workflow (triggered on `push: tags: ['v*']` or
`workflow_dispatch` with an existing `tag` input). It enforces two channels:

| Channel | Tag format | Branch ancestry requirement | Extra gate | GitHub Release mode |
| --- | --- | --- | --- | --- |
| Preview | `vX.Y.Z-preview.N`, `vX.Y.Z-alpha.N`, `vX.Y.Z-beta.N`, or `vX.Y.Z-rc.N` | Tag commit must be an ancestor of `origin/dev` | Matching `Cargo.toml` version and `release-notes/vX.Y.Z.md` | Published with `--prerelease` |
| Stable | `vX.Y.Z` | Tag commit must be an ancestor of `origin/main` | Matching `Cargo.toml` version, `release-notes/vX.Y.Z.md`, and `node scripts/check-stable-release-readiness.mjs` (all applicable `docs/CONFORMANCE.md` rows `VERIFIED`) | Standard release |

The workflow refuses to replace or edit an existing GitHub Release with the
same tag.

## Prepare a release

1. Update `Cargo.toml` and `Cargo.lock` only when a version/dependency change
   requires it. Do not maintain a second version constant.
2. Create `release-notes/v<version>.md` from `release-notes/TEMPLATE.md` and
   write human-reviewed changes, compatibility notes, and known issues.
   Verify distribution rights and attribution for every packaged asset under
   `assets/`; Cargo notices do not cover that media pack. Original
   Project-owned Sono-Renderer material uses `AGPL-3.0-or-later` in `LICENSE` (plus `LICENSE-EXCEPTIONS.md`); bundled
   presentation assets retain their separate terms in
   `PROSEKA_FAITHFUL_ASSET_TERMS.md` and `ASSET_LICENSES.md`.
3. Run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets`,
   `cargo test --locked --no-fail-fast`, `./scripts/validate-locales.ps1`, and a
   release build. Complete the representative real-engine regression and GUI
   checks that are available; record fixture and environment limitations
   explicitly.
4. For a **stable** release, ensure `node scripts/check-stable-release-readiness.mjs`
   passes on `origin/main`.
5. Create a clean annotated Git tag matching the target channel (`v<version>`
   on `main` for stable, or `v<version>-preview.<N>` / `-alpha.<N>` /
   `-beta.<N>` / `-rc.<N>` on `dev` for preview) and push it.
   `.github/workflows/release.yml` validates channel/branch ancestry, version,
   clean worktree, and release notes, then verifies pinned offline resources
   (`npm run nse:skin:verify`, `npm run nse:verify`, `npm run nse:verify:desktop`,
   `npm run presentation:verify`) before building all three platform jobs:
   `linux-x86_64`, `windows-x86_64`, and `web-node`.

The workflow builds the same `renderer` binary as development, stages the
application, shipped asset/profile directories, notices, and Windows user
guides, creates an x86_64 Windows per-user Inno Setup installer plus a portable
ZIP, builds the native Linux x86-64 `tar.gz` package and its SHA-256 file, and
packages the standalone Node.js web distribution ZIP and manifest from the
matching precompiled renderer WASM artifact.
The Linux archive includes available asset/profile/localization data, a concise
`README-LINUX.txt`, `LINUX_DEPENDENCIES.txt`, the project license, and
third-party Cargo notices. Detailed Linux user and developer guides remain in
the source repository under `docs/`. The Windows job tests portable
launch from a directory containing spaces, with a different current working
directory and a restricted `PATH`; then it installs, runs CLI commands,
reinstalls, uninstalls, and checks that app data and an external Unicode-path
project survive. The web job runs `npm test`, `npm run check`, standalone build
verification, production build, real Edge browser presentation testing, and
`scripts/smoke-web-release.mjs`. The `publish` job calls
`scripts/assemble-release-assets.py` to generate release-wide checksums and
build manifest, generates GitHub build-provenance attestations via
`actions/attest-build-provenance@v2`, and publishes a new GitHub Release
(`--prerelease` for preview tags). Review asset redistribution rights and
Windows Authenticode signing status before announcing a release.

## Release contents and limits

- `Sono-Renderer-<version>-windows-x86_64-setup.exe`
- `Sono-Renderer-<version>-windows-x86_64-portable.zip`
- `sono-renderer-<version>-linux-x86_64.tar.gz` and its `.sha256` file
- `Sono-Renderer-<version>-web-node.zip`
- `Sono-Renderer-<version>-web-release-manifest.json`
- `SHA256SUMS.txt` (release-wide asset checksums)
- `Sono-Renderer-<version>-release-manifest.json`
- The tag-specific release notes

Windows and Linux x86_64 package jobs are configured; the Linux build and
archive were exercised in Ubuntu 24.04.5 LTS under WSL2. The GitHub workflows
have not yet run from this working tree, and Linux CPU/GPU/audio/MV/runtime
parity remains a release gate. macOS is outside the current support target.
Release executables are unsigned; configure and verify Authenticode signing before
claiming an official signed installer. Do not publish an artifact until its
tag, manifest, hashes, provenance attestation, dependency notices, and manual
GUI acceptance results have been reviewed.

## Maintainer checklist

- [ ] Set the Cargo package version and prepare `release-notes/v<version>.md`.
- [ ] Verify the packaged assets' redistribution rights and attribution.
- [ ] Run formatting, Clippy, the full tests, and the optimized test suite.
- [ ] Run real-engine render/VM-GCC checks and review visual output.
- [ ] Repeat the native Linux x86-64 build and execute the packaged binary on
      Ubuntu 24.04 LTS; compare runtime and rendering with Windows and browser.
- [ ] Verify Windows and Linux CI builds and the Linux release package in GitHub
      Actions before advertising Linux support.
- [ ] Validate the default Quick Render workflow, Program Preview, and export.
- [ ] If a release build registers Chart Studio, separately validate its
      standalone LevelData import and export; it is not in the default UI.
- [ ] Build the Windows installer and portable ZIP from the clean matching tag.
- [ ] Exercise first launch, Quick Render, Program Preview, and export on
      a clean Windows user or VM with no Rust toolchain or FFmpeg on PATH.
- [ ] Exercise the portable archive, upgrade, reinstall, uninstall, and
      preservation of user data and external projects.
- [ ] Review FFmpeg behavior, missing license texts, asset rights, diagnostics,
      and secret redaction.
- [ ] Verify SHA-256 values and GitHub provenance attestations.
- [ ] Configure/verify Authenticode signing before describing an installer as
      signed.
- [ ] Review the draft release, then publish it explicitly.

## Local packaging

On Windows with Rust stable and Python 3.9 or later, run:

```powershell
./scripts/package-windows.ps1
```

The script creates a development-channel portable archive in
`target/distribution`. Existing `distribution` and `release-stage` outputs are
preserved: choose a fresh `-OutputRoot` for another package run, for example:

```powershell
./scripts/package-windows.ps1 -OutputRoot target/rc-review-<build-id>
```

If Inno Setup 6 is installed, the script also creates the installer. Use
`-RequireInstaller` to make a missing Inno compiler fatal. Do not pass
`-Channel stable` except from a clean `v<version>` release tag. CI is the
release publisher; local output is not an official release.

On native Linux x86-64 or Ubuntu 24.04 WSL2, run
[`scripts/build-linux.sh`](../scripts/build-linux.sh) from the repository root
to create the versioned Linux archive and checksum. The script refuses to
overwrite existing output; select a fresh destination directory.

Both release targets generate dependency notices through
[`scripts/generate-third-party-notices.py`](../scripts/generate-third-party-notices.py).
The PowerShell notice command is a compatibility wrapper that selects the
Windows Cargo target; target-specific FFmpeg guidance is rendered by the shared
generator.

The checksum list covers the installer and portable ZIP. The manifest records
source/build identity, target, size, and hash. The Linux archive was rebuilt
twice in the same Ubuntu 24.04.5 WSL2 environment and matched byte-for-byte.
This does not establish reproducibility across different Linux toolchains or
hosts. Windows package output is not currently claimed to be byte-for-byte
reproducible.
