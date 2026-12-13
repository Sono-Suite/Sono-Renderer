# Engine and package compatibility

This is the authoritative package and engine compatibility matrix. It records
what the current implementation actually accepts and renders. Read
[conformance](CONFORMANCE.md) for Sonolus semantic coverage and
[known limitations](KNOWN_LIMITATIONS.md) for product-wide gaps.

## Local regression packages

The entries below refer to ignored local inputs under `TestingSuite/Broken/`.
They are not committed fixtures. The original files must remain unchanged;
tests and repaired runs should read them directly when present.

| Input | Observed structure | Current status | Required verification |
|---|---|---|---|
| `Arrow.scp` | Valid SCP skin package containing `coconut-next-sekai-1` (version 4, 1,362 sprites); no separate engine effects, particles, or background. | `PARTIAL`: the original Auto Live failure used an unrelated Next RUSH engine and Next SEKAI level. A same-directory Next SEKAI candidate renders at 0/10/60 seconds. Current post-stack-ABI production Edge 159 output matches the freshly rebuilt Windows CPU executable exactly for default and `coconut-next-sekai-1` at all six samples (0/10/60 seconds), with particle component fingerprints passing. A current Windows/Linux package CPU/MV run at 5–6 seconds and 40% brightness also matches Watch RGB and SFX fingerprints plus decoded RGB24 and stereo PCM. Earlier 0/40/100 brightness and WGPU comparisons predate the stack ABI refresh; broad GPU parity is still partial. This is one candidate chart/resource set, not a full chart timeline or official-client comparison. See [current Windows/browser RGB comparisons](../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi-arrow/native-vs-browser-current-source.json), [current browser report](../artifacts/conformance/renderer-wasm-production-browser-run-20261213-stack-abi-arrow/browser-verification.json), [current Windows/Linux package parity](../artifacts/conformance/watch-stack-package-parity-refresh-20261213/package-parity.json), [historical particle trace](../artifacts/conformance/renderer-particle-platform-parity-20261213/particle-platform-parity.json), and [historical WGPU comparison](../artifacts/conformance/linux-wgpu-package-parity-20261213.json). | Confirm exact engine/chart identity, full chart coverage, and official-client output before closing the package audit. Preserve the original cross-engine probe as a diagnostic. |
| `HoloDreams+.zip` | Engine archive includes an uppercase `ROM` member. Its GZip-decoded ROM is 53,424 bytes (13,356 little-endian `f32` values). Watch data has 396,223 nodes, 99 archetypes, `entityMemoryLength=49`, `entityDataLength=38`, and `entitySharedMemoryLength=32`. The current release CLI reports Sonolus format version 13, 99 archetypes, 110 function/operators, 25 memory blocks, and required resources `holodori`, `holodori-next-rush`, and `next-sekai`. The embedded `engine.json` identifies HoloDreams+ and advertises `https://github.com/UntitledCharts/sonolus-next-rush-engine` with version text `v2.4.0`; this is package metadata, not an independently verified source revision or build provenance. | `PARTIAL`: desktop and browser loaders accept case/path variants and decompress GZip binary resources. Their shared ZIP selector applies candidate priority independently of ZIP order and rejects duplicate case-insensitive basename matches. Native and browser-core regressions cover ROM decoding, special values, malformed values, and duplicate rejection. The unchanged original archive now also loads through the compiled renderer-core loader, which verifies format version, decoded ROM size, Watch node count, and entity block lengths; see [browser-core package load evidence](../artifacts/conformance/holodreams-browser-core-package-load-20261213.json). The same record verifies all four original Hololive resource types through renderer-core. A synthetic `ROM`/`nested/rom` archive reproduced the old silent first-match behavior and is now rejected with an ambiguity error; renderer-core candidate-priority and duplicate-basename checks are recorded in [browser-core selector evidence](../artifacts/conformance/browser-core-zip-member-selection-20261213.json). | A local Python gzip-content scan of 55 TestingSuite level JSON files found no metadata naming HoloDreams+, holodori, or its advertised Next RUSH engine revision. The HoloDreams+ and Next RUSH Official ZIPs contain engine data, not levels. A chart confirmed for this exact engine revision and an official/reference result are still required; the available cross-engine chart probe is not proof of compatibility. The scan method and package hashes are recorded in the [ZIP member resolution evidence](../artifacts/conformance/zip-engine-member-resolution-20261212.json). See [the ZIP member resolution record](../artifacts/conformance/zip-engine-member-resolution-20261212.json). |
| `Hololive.scp` | Valid SCP; contains version-4 skin `holodori-next-rush`, version-2 background `holodori`, version-5 effect `holodori`, and version-3 particle `next-sekai`. It contains no level or engine package. These names match HoloDreams+'s listed resource dependencies. | `PARTIAL`: the original archive now loads all four named resource payload types through the compiled renderer-core loader: nonempty skin atlas, background image, effect clip map with a nonempty audio payload, and particle atlas/effect map. The current release CLI also parses the archive and reports all four expected package entries. This verifies resource parsing, not a compatible engine/chart combination; see [browser-core package load evidence](../artifacts/conformance/holodreams-browser-core-package-load-20261213.json). | Validate on a known compatible chart and compare CPU/GPU/browser outputs and resource selection. |

The official custom-server specification defines `GET /sonolus/{type}/list` as the item catalog endpoint ([server item list](https://wiki.sonolus.com/custom-server-specs/endpoints/get-sonolus-type-list)). A read-only request to `https://sonolus.holodori.best/sonolus/levels/list` from the current environment failed to connect on 2026-12-13, so it did not produce a new compatible chart fixture. Keep the HoloDreams+ audit row `PARTIAL`; retry the catalog search only when remote access is available, and do not treat the previous cross-engine chart probe as a compatibility result.

The current release CLI package-structure inspection, including SHA-256 values for
the three original inputs and exact commands, is recorded in
[`broken-package-inspection-20261206.json`](../artifacts/conformance/broken-package-inspection-20261206.json).

Ubuntu 24.04.5 WSL2 also ran the unmodified HoloDreams+ engine archive with the
Hololive resource archive at 5 seconds using the local `LIMBO.json.gz`
Next Sekai level. The renderer selected the declared skin, effect, particle,
and background; executed 295 callbacks across 105 entities; and rendered 67
Draw commands to a 640x360 CPU frame. This confirms the current loader/runtime
can execute this bounded cross-engine probe with the real uppercase-`ROM`
package. It does not establish a compatible chart pairing or visual correctness;
the row remains `PARTIAL`. The display list and diagnostic frame are retained
in [`holodreams-cross-engine-diagnostic-20261206.json`](../artifacts/conformance/holodreams-cross-engine-diagnostic-20261206.json)
and [the PPM frame](../artifacts/conformance/holodreams-cross-engine-diagnostic-20261206.ppm).

The Larp 64x chart was used as a cross-engine differential probe with
HoloDreams+, not as an assertion that it is a compatible HoloDreams chart. In
the earlier pre-fix run, the ZIP lookup did not match the uppercase `ROM`
member, and the current loader at that time executed with an empty Engine ROM.
A controlled copy that changed only the member name from `ROM` to `rom` changed
runtime entities from 204 to 791, active entities from 82 to 165, callbacks
from 412 to 1,675, and draw commands from 30 to 129 at the recorded test time.
The shared `src/zip_member.rs::select_index` helper now matches candidate
basenames case-insensitively, chooses candidates in the declared priority
order, and rejects duplicate matches for the selected basename. The current
Linux run against the original, unchanged uppercase-`ROM` package successfully executes Watch and
selects Hololive resources; see the bounded runtime evidence above. These are
renderer diagnostics, not official-reference output or proof that the Larp
level is compatible with HoloDreams+.

A separate synthetic ZIP regression contained both `ROM` and `nested/rom`,
with distinct valid ROM contents. The previous release executable
(`49d096dc9c2ff3af165837afc85e37c4d2696b3ecbf898b2a905659eb54794a2`)
accepted the archive without an ambiguity diagnostic; the repaired debug
executable (`7dfded3ea1e4a26e8417556ce95724d2849667b2ce840aea7737d62b68c66589`)
exits with an explicit multiple-match error. Shared selector and native and
browser loader tests pass on Windows and Ubuntu 24.04.5 WSL2. See the
[machine evidence and fixture hash](../artifacts/conformance/zip-engine-member-resolution-20261212.json).

The earlier Arrow probe used `Next RUSH Official (2).zip` with the Next SEKAI
Larp level and Arrow's explicit skin selection. That mismatched-engine probe
executed 1,199 callbacks and emitted 79 Draw commands, then failed at missing
bound sprite `Auto Live`; it is retained under `target/arrow-investigation/`
as a diagnostic, not as evidence that the skin fails with its matching engine.
The follow-up used the local `Next Sekai Engine.zip`, the adjacent `larp 64x`
level, Arrow, and the adjacent `ProSeka Faithful 0.8.3.scp` resource collection.
The generated merged archive preserves both originals and contains the
engine-selected default background, effect, particle, and skin resources.
Selecting Arrow completed Watch and 1280x720 CPU rendering at 0, 5, 10, 15,
30, and 60 seconds. The 10-second Arrow and default-skin frames differ across
304,018 pixels, consistent with the Arrow package's note-art changes. Visual
reference-client comparison and a full chart timeline remain open. A later
production browser run matches six selected Arrow/default frames exactly; that
sample set is not a complete timeline.
The shared missing-sprite resolver was then tested on Windows and Ubuntu
24.04.5 WSL2: unavailable IDs/names are skipped and a later valid draw remains
renderable, while malformed present atlas entries still fail. The Arrow
candidate was rerun after that change at 0, 10, and 60 seconds; the 10-second
display list contained 73 draws and all 73 resolved. See the focused
[sprite-resolution evidence](../artifacts/conformance/skin-sprite-resolution-20261206.json).
Ubuntu 24.04.5 WSL2 rendered the same three samples with byte-identical CPU PPM
files and matching runtime entity, callback, and Draw counts.
The compatibility analyzer skipped its dynamic check because this engine graph
has 213,221 nodes, above its 100,000-node safety limit. Machine outputs and
logs are in the ignored `target/arrow-investigation/` directory.

## Engine families and tested scope

| Engine/workload | Status | Evidence boundary |
|---|---|---|
| Horizon browser workload | `PARTIAL` | Browser reports record selected CPU/HUD reference comparisons and GPU checks in Edge/Firefox. Other engines, devices, and rendering modes remain open. |
| Next Sekai / Next Rush desktop workloads | `PARTIAL` | Local historical regression and performance reports exist. Re-run representative tests after runtime changes and identify the exact engine version and platform. |
| HoloDreams+ with Hololive | `PARTIAL` | ROM casing defect reproduced and general loader fix implemented; chart pairing still needs a confirmed compatible level/reference and regression run. |
| Unlisted engines | `UNVERIFIED` | Successful parsing or a rendered frame does not establish compatibility. Use the compatibility analyzer and report exact warnings. |

## Cross-platform parity status

The native and browser Watch evaluators now compile the same `src/runtime.rs`
source and the same Watch policy/address/numeric helpers. Package parsing,
Watch lifecycle orchestration, and rendering still contain duplicated or
adapted implementations, so shared evaluator code does not establish complete
desktop/browser parity. The shared evaluator and the browser-only regressions
are exercised in both crate builds; broader runtime behavior remains subject to
the per-row evidence in [Conformance](CONFORMANCE.md).
Windows remains the existing desktop baseline. A fresh native Linux x86-64
release package was built from the current source in Ubuntu 24.04.5 LTS under
WSL2 on 2026-12-13. Its archive SHA-256 is
`1ae6f94f2bb1a67816567a3ad24336efc737e12844f205627d69f659bab9433b`, and its
packaged executable SHA-256 is
`deef358c95c65085899c83075257e41d75865fec313e073616106eee7d1cec65`. The
subsequent no-UI repair was rebuilt and packaged with
`scripts/build-linux.sh target/linux-no-ui-release-20261213`; its archive SHA-256
is `245cd6dda71b55af5d73324deca687db64f2a9fa986a97e629f34d96b758de18`, and
the packaged executable matches the directly validated Linux ELF. Its archive
checksum passed, the executable is ELF x86-64, `--version` and `--help` passed,
and `ldd` found no missing libraries. The new package-backed 10-second Next Sekai frame matches
the Windows native PPM byte-for-byte. Earlier Linux archives were built twice
with byte-identical contents. Release archives include the Linux run guide,
dependency guide, license, third-party notices, and runtime data. Existing
same-fixture Windows/Linux checks also compare Watch lists and CPU PPM frames
for the Next RUSH / Larp 64x fixture at seven timeline positions; scope is
limited to those fixtures and CPU output. The focused native GPU renderer
module passes 7/7 tests on both WSL2 adapters: llvmpipe and Mesa D3D12 backed
by an NVIDIA RTX 3070. This validates GPU module behavior, not application-level
Linux GPU frame parity. Physical display/audio, MV, UI, and export parity
remain incomplete. Package-backed Ubuntu 24.04.5 WSL2 and Windows CPU exports
verify the `--no-ui` path with the Next Sekai candidate, coconut-next-sekai-1
skin, BGM, and a valid MV media interval. At 0%, 40%, and 100% MV brightness,
all six one-second MP4 outputs have identical decoded RGB frames per level
across platforms, and brightness produces increasing mean RGB values. At 40%,
the decoded stereo PCM is also byte-identical. FFprobe confirms 12 H.264 frames
and 44.1 kHz stereo AAC. The first time-zero test mapped to negative MV time and
is excluded from brightness evidence. This closes the missing-pack failure and
verifies one CPU export fixture only. Linux UI-enabled export, application GPU
output, and broader fixture/platform parity remain unverified.
See [the exact commands and hashes](../artifacts/conformance/linux-no-ui-presentation-pack-regression-20261213.json).
The managed URL-acquisition provider now selects and
verifies the official Linux x86-64 yt-dlp asset, but no live network download
was run. See [the current progress record](PROGRESS.md),
[current Linux release-package and particle trace evidence](../artifacts/conformance/renderer-particle-platform-parity-20261213/particle-platform-parity.json),
[previous Linux repeatable-build evidence](../artifacts/conformance/linux-watch-single-precision-release-20261206.json),
[current Windows/Linux Watch and CPU frame evidence](../artifacts/conformance/windows-linux-watch-single-precision-parity-20261206.json),
and [Linux GPU module evidence](../artifacts/conformance/linux-nvidia-wgpu-validation-20261212.json).

## File/package boundaries

- Engine input: ZIP archive or extracted engine directory.
- Level input: standalone JSON, gzip-compressed LevelData, or the explicitly
  supported legacy package forms documented in [Getting Started](GETTING_STARTED.md).
- Resource input: SCP/ZIP resource collection with verified content hashes.
- Browser packages stay local to the browser route; see the
  [browser compatibility report](../web/docs/compatibility-status.md).

Update this matrix when a package is repaired or a new compatibility result is
verified. Keep generated comparisons and machine-readable logs under
`artifacts/compatibility/`; do not copy large private fixture packages into
the repository.

