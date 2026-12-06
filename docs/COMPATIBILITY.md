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
| `Arrow.scp` | Valid SCP resource archive containing only the version-4 skin `coconut-next-sekai-1` with 1,362 sprites. The skin-only SCP intentionally lacks the separate engine effects, particles, and background. The current release CLI re-inspection confirms the package boundary. | `PARTIAL`: the initial `Auto Live` failure used the unrelated Next RUSH engine with the Next SEKAI Larp level, so it was a cross-engine probe and does not establish an Arrow defect. A same-directory Next SEKAI engine/level candidate was run with a generated resource collection combining Arrow and `ProSeka Faithful 0.8.3.scp`; the engine's default skin/effect/particle/background are present. With Arrow selected, post-resolver CPU Watch/render completed at 0, 10, and 60 seconds; earlier runs also completed at 5, 15, and 30 seconds. At 10 seconds 73/73 displayed Draws resolved and the Arrow frame SHA-256 remained `4384a95a22f93ca10e6f45e5a05f6d19fe24dfe9af30926ec3728df42ef3ba8d`. Shared regressions now verify that IDs without bindings and names absent from SkinData are skipped, later valid Draws still render, and malformed present atlas entries still error. The local Sonolus 1.1.4 interpreter dump shows a failed sprite lookup branches past the Draw call. This supports the missing-sprite policy but does not make the candidate an official compatibility oracle. | Verify the candidate against a confirmed server/engine identity and official-client output, exercise the full relevant chart timeline, and compare browser CPU/GPU paths. Preserve the original cross-engine probe as a diagnostic, not as valid Arrow package compatibility evidence. |
| `HoloDreams+.zip` | Engine archive includes an uppercase `ROM` member. Its GZip-decoded ROM is 53,424 bytes (13,356 little-endian `f32` values). Watch data has 396,223 nodes, 99 archetypes, `entityMemoryLength=49`, `entityDataLength=38`, and `entitySharedMemoryLength=32`. The current release CLI reports Sonolus format version 13, 99 archetypes, 110 function/operators, 25 memory blocks, and required resources `holodori`, `holodori-next-rush`, and `next-sekai`. The embedded `engine.json` identifies HoloDreams+ and advertises `https://github.com/UntitledCharts/sonolus-next-rush-engine` with version text `v2.4.0`; this is package metadata, not an independently verified source revision or build provenance. | `PARTIAL`: desktop and browser loaders accept case/path variants and decompress GZip binary resources; native and browser-core regressions cover the specified little-endian float schema, special float values, and malformed partial values. The real package passes `inspect-engine` without modifying the original archive. | Locate a chart confirmed for this exact HoloDreams+/Next RUSH engine revision, then compare runtime and rendered output with an official/reference result. The available cross-engine chart probe is not proof of compatibility. |
| `Hololive.scp` | Valid SCP; contains version-4 skin `holodori-next-rush`, version-2 background `holodori`, version-5 effect `holodori`, and version-3 particle `next-sekai`. It contains no level or engine package. These names match HoloDreams+'s listed resource dependencies. | `PARTIAL`: the current release CLI parses the original resource archive and reports all four expected package entries; package parsing and selected assets load, but this alone does not prove an engine/chart combination is compatible. | Validate on a known compatible chart and compare CPU/GPU/browser outputs and resource selection. |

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
The general `member_name_matches` archive lookup in `src/formats.rs` now matches
candidate basenames case-insensitively. The current Linux run against the
original, unchanged uppercase-`ROM` package successfully executes Watch and
selects Hololive resources; see the bounded runtime evidence above. These are
renderer diagnostics, not official-reference output or proof that the Larp
level is compatible with HoloDreams+.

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
reference-client comparison, browser parity, and a full timeline remain open.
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
Windows remains the existing desktop baseline. The current native Linux x86-64
package was built twice in Ubuntu 24.04.5 LTS under WSL2; both archives matched
byte-for-byte. The checksum-verified, extracted executable reported version
0.1.0, printed CLI help, resolved `/usr/bin/ffmpeg` and `/usr/bin/ffprobe`, and
had no missing `ldd` dependencies. Ubuntu runtime package names were checked
with `dpkg-query`. The archive includes the Linux run guide, dependency guide,
license, third-party notices, and runtime data. Build and CLI/package startup
are verified. A same-fixture Windows/Linux run now also verifies byte-identical
Watch display lists and package-backed CPU frames for the Next RUSH / Larp 64x
fixture at seven timeline positions. The test used Ubuntu 24.04.5 LTS under
WSL2 and is scoped to this engine, level, resource set, and CPU path. A focused
Linux WGPU source-over regression also passes on the llvmpipe software adapter
within one RGB channel unit; physical GPU/display, audio, MV, UI, and export
parity remain unverified. The managed URL-acquisition provider now selects and
verifies the official Linux x86-64 yt-dlp asset, but no live network download
was run. See [the current progress record](PROGRESS.md),
[current Linux package and repeatability evidence](../artifacts/conformance/linux-watch-single-precision-release-20261206.json),
[current Windows/Linux Watch and CPU frame evidence](../artifacts/conformance/windows-linux-watch-single-precision-parity-20261206.json),
and [Linux WGPU backend evidence](../artifacts/conformance/linux-wgpu-backend-validation.json).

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
