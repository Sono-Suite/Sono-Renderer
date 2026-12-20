# Compatibility and conformance

## Target and scope

The compatibility target is Sonolus 1.1.5 Watch behavior on Windows, Linux,
and browser platforms. Generic engines and custom resources are supported; no upstream engine ecosystem is required as the default. Practical chart compatibility and broad implemented functionality
do not establish universal or formal conformance.

Official-client runtime instrumentation is unavailable to the project owner.
That is a verification blocker for claims requiring client observation, not
automatic evidence that the implementation is defective. Full official-client
runtime verification is not a maintenance or release acceptance requirement
while the necessary tooling is unavailable.

## Evidence categories

Keep these claims separate:

- **Implemented**: code exists and is reachable for the described operation.
- **Specification-supported**: pinned, applicable Sonolus 1.1.5 specification
  evidence supports the behavior.
- **Static official-client evidence**: analysis of available client material,
  with scope and provenance stated.
- **Official-client runtime verified**: behavior compared against an
  instrumented official client; currently unavailable to the owner.
- **Internal regression tested**: the repository's test checks implementation
  behavior. This alone does not prove official semantics.
- **Native/browser consistent**: shared or matching behavior has been checked
  across those implementations; this does not itself prove specification
  conformance.
- **Practically compatible**: real charts/resources operate in observed use;
  this is not universal coverage.

Do not promote an evidence category or status without matching evidence for
the exact source revision and a cited artifact or command. Preserve existing
partial, unknown, or unsupported statuses.

## Existing evidence and retrieval

The former detailed conformance and compatibility reports, source audits,
benchmarks, and test artifacts remain accessible at their v1.0.3 source
revision. Use [the archive inventory](archive/README.md) to retrieve original
document paths with `git show`. Tracked artifacts under `artifacts/conformance/`
retain their original names, contents, and context. They are evidence inputs,
not automatically current validation results.

Historical records include static Sonolus engine-spec source analysis,
Watch-runtime regressions, native/browser renderer-core comparisons, platform
build evidence, resource compatibility checks, and practical chart runs.
Each claim must be read with its cited revision, platform, test selection,
fixture, and known limitations. Release qualification currently exercises
native Windows/Linux builds, browser WASM and production builds, bundled Next
SEKAI resources, presentation validation, and existing rendering/audio/video
tests as defined in the workflow.

## Known scope limits

The implementation is not claimed to support every Sonolus engine, resource,
Watch edge case, browser GPU, or media codec. GPU availability and output can
vary by driver/platform; CPU and GPU parity is checked within established
tolerances. Official-client runtime comparison is unavailable. Historical
conformance entries may cover Sonolus 1.1.4-era audits or later targeted
1.1.5 changes; do not treat versionless sources or internal tests as proof of
1.1.5 conformance without applicability analysis.

Do not convert every unverified historical requirement into implementation
work. Further compatibility changes require a reproducible defect, upstream
Sonolus change, or explicit authorization. Sonolus 1.1.5 remains the target
until the project owner authorizes a target update.
