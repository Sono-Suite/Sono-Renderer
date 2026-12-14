# Sono-Overlay reference fixture

This directory vendors the upstream `pkg/sono-overlay/sekai.obj2` source as a
test fixture. It is pinned to Sono-Suite/Sono-Overlay version 1.2.4 at commit
[`7b71f95d0786e6ad55be4aa1fb98e51a02614f99`](https://github.com/Sono-Suite/Sono-Overlay/commit/7b71f95d0786e6ad55be4aa1fb98e51a02614f99).
The file's upstream Git blob SHA-1 is
`d6f3b07e8e3fc95a6c701540edfb925ae95d58c6`; its pinned SHA-256 and byte length
are recorded in [manifest.json](manifest.json).

The upstream project is licensed under AGPL-3.0. Its complete upstream
[LICENSE](LICENSE) is retained verbatim. The pinned `sekai.obj2` source is used
only by regression tests and is not linked into or copied into renderer release
packages. Its original file header is retained. The upstream README credits
Nexint for the Sono-Overlay project and identifies TootieJin and Nanashi in
the fork history; this attribution does not establish that Nexint exclusively
owns contributor-created assets. See the repository-level
[asset license boundary](../../ASSET_LICENSES.md). Use
`python scripts/verify-sono-overlay-reference.py` to verify the tracked files.
To update it, select and review an immutable upstream commit, then run
`python scripts/update-sono-overlay-reference.py --commit <full-commit-sha>
--version <upstream-version>` and review the resulting diff.

Only this source fixture and the required license notice are copied from the
upstream repository. No artwork, audio, effects, skins, dependencies,
executables, or other inspection-corpus files are part of this fixture. The
UI assets have separate terms and provenance; do not infer their ownership or
license from this AGPL-licensed source fixture.
