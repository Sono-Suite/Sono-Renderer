# Release process

The semantic application version has one source: `package.version` in
`Cargo.toml`. The build script embeds the Cargo version, short Git commit,
dirty-source marker, build channel, target triple, and build profile. Use a
clean source tag `v<version>` to create a stable release.

## Prepare a release

1. Update `Cargo.toml` and `Cargo.lock` only when a version/dependency change
   requires it. Do not maintain a second version constant.
2. Create `release-notes/v<version>.md` from `release-notes/TEMPLATE.md` and
   write human-reviewed changes, compatibility notes, and known issues.
   Verify distribution rights and attribution for every packaged asset under
   `assets/`; Cargo notices do not cover that media pack.
3. Run `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets`,
   `cargo test --locked --no-fail-fast`, and a release build. Complete the
   representative real-engine regression and GUI checks that are available;
   record fixture and environment limitations explicitly.
4. Create a clean annotated Git tag exactly matching `v<version>` and push it.
   `.github/workflows/release-windows.yml` rejects a dirty tree, mismatched
   version, missing notes, and test/build failures. The Linux job builds and
   packages on Ubuntu 24.04 before the Windows job assembles the draft release.

The workflow builds the same `renderer` binary as development, stages the
application, shipped asset/profile directories, notices, and Windows user
guides, creates an x86_64 Windows per-user Inno Setup installer plus a portable
ZIP, and includes the native Linux x86-64 `tar.gz` package and its SHA-256 file.
The Linux archive includes available asset/profile/localization data, a concise
`README-LINUX.txt`, `LINUX_DEPENDENCIES.txt`, the project license, and
third-party Cargo notices. Detailed Linux user and developer guides remain in
the source repository under `docs/`. The workflow writes Windows SHA-256
checksums and a JSON release manifest. It tests portable
launch from a directory containing spaces, with a different current working
directory and a restricted `PATH`; then it installs, runs CLI commands,
reinstalls, uninstalls, and checks that app data and an external Unicode-path
project survive. GitHub build-provenance attestations are generated before
creating a **draft** GitHub release. The draft must be reviewed before it is
made public, including asset redistribution rights and Windows Authenticode
signing status.

## Release contents and limits

- `Sono-Renderer-<version>-windows-x86_64-setup.exe`
- `Sono-Renderer-<version>-windows-x86_64-portable.zip`
- `sono-renderer-<version>-linux-x86_64.tar.gz` and its `.sha256` file
- `SHA256SUMS.txt` (Windows packages)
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
