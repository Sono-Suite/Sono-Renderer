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
| `Arrow.scp` | Valid SCP resource archive containing one skin, `coconut-next-sekai-1` version 4; inspection reports 1,362 sprites. The standalone package does not contain the effect resource required by the probe engine. | `PARTIAL`: explicit skin selection is wired through CLI and browser paths. A real `run-watch` probe executed the Watch callbacks and produced a display list, then CPU skin rendering failed because the selected skin lacks the bound `Auto Live` sprite. The same engine/level probe with its default `NR-V3-S1-EN` skin completed and wrote a 1280x720 PPM control. No compatible engine/reference pairing for Arrow has been established, so this cross-engine probe is not a package pass. | Identify the intended engine/version and compatible level, compare exact sprite/resource requirements, then verify representative frames and CLI/browser parity against a reference. Do not substitute a different sprite or skin silently. |
| `HoloDreams+.zip` | Engine archive includes an uppercase `ROM` member. Watch data has 396,223 nodes, 99 archetypes, `entityMemoryLength=49`, `entityDataLength=38`, and `entitySharedMemoryLength=32`. | `PARTIAL`: desktop ZIP loading now matches engine-member basenames case-insensitively across slash styles; the browser engine reader uses equivalent matching. Extracted desktop engine directories also discover optional ROM/play-data files case-insensitively. Focused desktop and browser archive regressions pass. | Read the real member without modifying the archive; compare runtime and rendering against the controlled lowercase-member run and an official/reference result where available. |
| `Hololive.scp` | Valid SCP; provides the engine defaults: skin `holodori-next-rush`, background/effect `holodori`, particles `next-sekai`. Resource loaders decoded the selected resource contents. | `PARTIAL`: package parsing and selected assets load, but this alone does not prove an engine/chart combination is compatible. | Validate on a known compatible chart and compare CPU/GPU/browser outputs and resource selection. |

The Larp 64x chart was used as a cross-engine differential probe with
HoloDreams+, not as an assertion that it is a compatible HoloDreams chart. With
Hololive resources, the current loader selected the named assets but omitted
ROM. The controlled copy with only the ZIP member renamed from `ROM` to `rom`
changed runtime entities from 204 to 791, active entities from 82 to 165,
callbacks from 412 to 1,675, and draw commands from 30 to 129 at the recorded
test time. These are differential findings, not official-reference output.

The Arrow runtime probe used `Next RUSH Official (2).zip`,
`Next Sekai Engine/levels/larp 64x/larp 64x.json.gz`, and Arrow's explicit skin
selection. Because Arrow is only a skin package, a generated resource archive
under `target/arrow-investigation/` combined its skin manifest and
content-addressed payloads with the unrelated complete collection
`proseka_official+2.scp`; neither original package was changed. The direct
single-package attempt correctly failed to resolve the engine's separate
effect resource. With the generated collection, the Watch host executed 1,199
callbacks and emitted 79 Draw commands, but rendering stopped at missing bound
sprite `Auto Live`. The default-skin control completed with 108 Draw commands
and wrote a PPM; this only establishes a functioning probe path, not reference
visual correctness. The compatibility analyzer skipped its dynamic check
because this engine graph has 213,221 nodes, above its 100,000-node safety
limit. Detailed generated evidence is in the ignored `target` directory.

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
[machine-readable Linux package evidence](../artifacts/conformance/linux-release-package-validation.json),
[Windows/Linux Watch and CPU frame evidence](../artifacts/conformance/windows-linux-watch-cpu-parity.json),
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
