# Sonolus semantics and interpretation

This is the current interpretation guide for the Sonolus behavior Sono-Renderer
implements. The [conformance matrix](CONFORMANCE.md) owns verification status;
the [compatibility matrix](COMPATIBILITY.md) owns engine and package results.
Older 1.1.4 audits remain useful historical evidence and are not the current
acceptance record.

## Specification baseline

Sonolus 1.1.5 is the latest released version as of 2026-12-13, when the official
release-note index was rechecked. The renderer's
initial baseline was 1.1.4. The release version is not proof that this renderer
implements every feature in that release. The Engine Specs pages are live,
versionless documentation, so each audit records the page, access date, code
revision, and tested input rather than implying that the wiki is version-pinned.

Official sources:

- [Sonolus 1.1.5 release notes](https://wiki.sonolus.com/release-notes/versions/1.1.5)
- [Official release-note index](https://wiki.sonolus.com/release-notes/)
- [Engine overview](https://wiki.sonolus.com/engine-specs/overview)
- [Engine Watch Data](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data)
- [Engine Watch Data Archetype](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data-archetype)
- [Watch blocks](https://wiki.sonolus.com/engine-specs/watch-blocks/overview)
- [Engine ROM resource schema](https://wiki.sonolus.com/engine-specs/resources/engine-rom)
- [GZip requirements for binary resources](https://wiki.sonolus.com/custom-server-specs/misc/resources)
- [Watch `Get`](https://wiki.sonolus.com/engine-specs/functions/get)
- [Watch `DebugLog`](https://wiki.sonolus.com/engine-specs/functions/debug-log)
- [Watch `DebugPause`](https://wiki.sonolus.com/engine-specs/functions/debug-pause)
- [Easing Functions](https://wiki.sonolus.com/engine-specs/functions/easing-functions), which defines the named variant catalog and links to [easings.net](https://easings.net/) for curve definitions
- Linked [easings.net function source](https://github.com/ai/easings.net/blob/master/src/easings/easingsFunctions.ts), checked 2026-12-06; the `master` source contains In, Out, and InOut curves for the nine named families, but no OutIn formulas
- Official audio host function pages: [`Play`](https://wiki.sonolus.com/engine-specs/functions/play), [`PlayLooped`](https://wiki.sonolus.com/engine-specs/functions/play-looped), [`StopLooped`](https://wiki.sonolus.com/engine-specs/functions/stop-looped), [`PlayScheduled`](https://wiki.sonolus.com/engine-specs/functions/play-scheduled), [`PlayLoopedScheduled`](https://wiki.sonolus.com/engine-specs/functions/play-looped-scheduled), and [`StopLoopedScheduled`](https://wiki.sonolus.com/engine-specs/functions/stop-looped-scheduled), checked 2026-12-06
- Mode-limited function pages: [`Paint`](https://wiki.sonolus.com/engine-specs/functions/paint) (tutorial only) and [`Print`](https://wiki.sonolus.com/engine-specs/functions/print) (preview only), checked 2026-12-06
- [Watch `Spawn`](https://wiki.sonolus.com/engine-specs/functions/spawn), which describes deferred entity creation, injected data, and the spawned entity's unavailable blocks
- [Watch `Draw`](https://wiki.sonolus.com/engine-specs/functions/draw) and [`DrawCurvedB`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-b), [`DrawCurvedBT`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-bt), [`DrawCurvedL`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-l), [`DrawCurvedLR`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-lr), [`DrawCurvedR`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-r), and [`DrawCurvedT`](https://wiki.sonolus.com/engine-specs/functions/draw-curved-t)
- [Graphics essentials](https://wiki.sonolus.com/engine-specs/essentials/graphics)
- [Particle Data Effect](https://wiki.sonolus.com/particle-specs/resources/particle-data-effect), checked 2026-12-13; versionless page covering resource syntax, group-shared random variables, particle timing, interpolation, rotation, and alpha range
- [Particle Effect Particle Property Expression](https://wiki.sonolus.com/particle-specs/essentials/particle-effect-particle-property-expression), checked 2026-12-13; versionless page defining weighted-sum evaluation and the mathematical sin(2 * PI * rN) / cos(2 * PI * rN) inputs
- Official [Sonolus 0.7.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.7.0), which state that DrawCurved control-point calculation changed
- Official [Sonolus 1.1.2 release preparation notes](https://github.com/Sonolus/feedback/issues/35), which say optional multiple Z values were added to `Draw*` functions
- Official pinned [`Clamp` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/clamp.md) at commit `f36988c`, file blob `ac6e6cd9a827c6a889631fbec047b1137eb41d3b`
- Official pinned [`Arccos` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arccos.md) at commit `f36988c`, file blob `94990a4fd89ae67f1a11c7bf23c3af7ce89472ef`
- Official pinned [`Arcsin` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arcsin.md) at commit `f36988c`, file blob `9e51f90ed4d0d392444dfab73359395594547b00`
- Official pinned [`Arctan` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arctan.md) at commit `f36988c`, file blob `f2916d1792d3aaeecb34cf826e9a5cfb810cba03`
- Official pinned [`Arctan2` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arctan2.md) at commit `f36988c`, file blob `26cc857a4f2fb1909411056b81780420a57c3ab5`
- Official pinned [`BeatToBPM` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/beat-to-bpm.md) at commit `f36988c`, file blob `8651c89615b10e370039f3b5dd61cec36231e5dc`
- Official pinned [`BeatToStartingBeat` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/beat-to-starting-beat.md) at commit `f36988c`, file blob `97a1ca27f3ec970a59f59229bf6c6558dd7159e2`
- Official pinned [`BeatToStartingTime` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/beat-to-starting-time.md) at commit `f36988c`, file blob `36f74a758b0a1bcca602baebe6594d41d1244802`
- Official pinned [`BeatToTime` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/beat-to-time.md) at commit `f36988c`, file blob `818b42374787c6ac9d9bf6a005a07aaae4e85774`
- Official pinned [`Block` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/block.md) at commit `f36988c`, file blob `47af119f1a1bfc059b91023efea8fc942449c6a0`
- Official pinned [`Break` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/break.md) at commit `f36988c`, file blob `40b8afca1ed4ec4f7d7010b4d5b4526d3629f7df`
- Official pinned [`Judge` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/judge.md) at commit `f36988c`, file blob `b7670c65648ed0cdc054f964472e9018e484713e`
- Official pinned [`JudgeSimple` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/judge-simple.md) at commit `f36988c`, file blob `285339d5555f438c982e8fe7247f894d981684bf`
- Historical official [`Judge`](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/engine-specs/functions/judge.md) and [`JudgeSimple`](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/engine-specs/functions/judge-simple.md) pages at `Sonolus/wiki` commit `3d321ef`, both checked as part of its 0.5.11 release-note tree.
- Official [Sonolus 0.5.11 release notes](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/release-notes/versions/0.5.11.md) at commit `3d321ef`; this establishes the revision context only, not Judge/JudgeSimple's introduction date.
- Official `Sonolus/runtime-metadata` [`Runtime/Functions.json`](https://github.com/Sonolus/runtime-metadata/blob/8da7fab2580701fdff82e10224f428db05add4bc/Runtime/Functions.json) at commit `8da7fab`, blob `3f4d6644543d09cdf1d4b4dc5cde55972035c639`, which records fixed argument layouts and marks Judge/JudgeSimple pure, side-effect-free, and non-control-flow.
- Official pinned [`JumpLoop` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/jump-loop.md) at commit `f36988c`, file blob `da021f185de2ae8a9b87ff2e0c82c6f1cc6bb407`
- Official [`sonolus.js` Math augmentation](https://github.com/Sonolus/sonolus.js/blob/d4149899cf29278bfbbc8c121b5c61ffb58c425b/src/lib/augmentations/Math.ts) at commit `d414989`, blob `22fd2fd22ef3ee011721da4dd3c54bf5b044e60d`, which maps `Math.atan` to `native.Arctan` and `Math.atan2` to `native.Arctan2`
- [ECMAScript 2026 `Math.atan`](https://tc39.es/ecma262/2026/multipage/numbers-and-dates.html#sec-math.atan) and [`Math.atan2`](https://tc39.es/ecma262/2026/multipage/numbers-and-dates.html#sec-math.atan2) reference algorithms
- [Watch `Abs`](https://wiki.sonolus.com/engine-specs/functions/abs)
- [Watch `Sign`](https://wiki.sonolus.com/engine-specs/functions/sign)
- [Sonolus 0.3.2.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.3.2.0), which record a fix to `Sign`
- Pinned [Sonolus 0.5.11 release notes](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/release-notes/versions/0.5.11.md), file blob `88d2ea86b37643929ee52dd1e32a0517ace28ded`, which record the addition of `JumpLoop`
- [Watch `Add`](https://wiki.sonolus.com/engine-specs/functions/add)
- [Watch `Multiply`](https://wiki.sonolus.com/engine-specs/functions/multiply)
- [Watch `Divide`](https://wiki.sonolus.com/engine-specs/functions/divide)
- Official pinned [`Power` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/power.md) at commit `f36988c`, file blob `8db6f590c32eab963dad9d1705537a28cf935d02`
- [Watch `Subtract`](https://wiki.sonolus.com/engine-specs/functions/subtract)
- [Watch `Degree`](https://wiki.sonolus.com/engine-specs/functions/degree) and [`Radian`](https://wiki.sonolus.com/engine-specs/functions/radian)
- [Watch `Frac`](https://wiki.sonolus.com/engine-specs/functions/frac)
- Watch [`Sin`](https://wiki.sonolus.com/engine-specs/functions/sin), [`Cos`](https://wiki.sonolus.com/engine-specs/functions/cos), and [`Tan`](https://wiki.sonolus.com/engine-specs/functions/tan)
- Watch [`Cosh`](https://wiki.sonolus.com/engine-specs/functions/cosh), [`Sinh`](https://wiki.sonolus.com/engine-specs/functions/sinh), and [`Tanh`](https://wiki.sonolus.com/engine-specs/functions/tanh)
- [Watch `DoWhile`](https://wiki.sonolus.com/engine-specs/functions/do-while)
- Official pinned [`Or` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/or.md) at commit `f36988c`, file blob `b48a92ea15c3a226cf8b6b5621cab90c0bc07fc`
- [Watch `GetPointed`](https://wiki.sonolus.com/engine-specs/functions/get-pointed)
- [Watch `GetShifted`](https://wiki.sonolus.com/engine-specs/functions/get-shifted)
- [Watch `Set`](https://wiki.sonolus.com/engine-specs/functions/set)
- Official pinned [`SetAdd`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-add.md), [`SetDivide`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-divide.md), [`SetMultiply`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-multiply.md), and [`SetPower`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-power) function sources at commit `f36988c` (blobs `035f18a3`, `ae33da34`, `e563d8f3`, and `ef524f8e`)
- Official pinned [`SetSubtract` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-subtract.md) at commit `f36988c`, file blob `5fd33547f6d11872528f3b04c8804ba1b136edfa`
- Official [`Sonolus/runtime-metadata` function table](https://github.com/Sonolus/runtime-metadata/blob/8da7fab2580701fdff82e10224f428db05add4bc/Runtime/Functions.json) at commit `8da7fab`, blob `3f4d6644543d09cdf1d4b4dc5cde55972035c639`, listing fixed arguments and side-effect classifications for the direct `Set` arithmetic family
- [Watch `SetPointed`](https://wiki.sonolus.com/engine-specs/functions/set-pointed)
- Pointed read-modify-write functions: [`SetAddPointed`](https://wiki.sonolus.com/engine-specs/functions/set-add-pointed), [`SetSubtractPointed`](https://wiki.sonolus.com/engine-specs/functions/set-subtract-pointed), [`SetMultiplyPointed`](https://wiki.sonolus.com/engine-specs/functions/set-multiply-pointed), [`SetDividePointed`](https://wiki.sonolus.com/engine-specs/functions/set-divide-pointed), [`SetModPointed`](https://wiki.sonolus.com/engine-specs/functions/set-mod-pointed), [`SetRemPointed`](https://wiki.sonolus.com/engine-specs/functions/set-rem-pointed), and [`SetPowerPointed`](https://wiki.sonolus.com/engine-specs/functions/set-power-pointed)
- Pointed increment/decrement functions: [`IncrementPrePointed`](https://wiki.sonolus.com/engine-specs/functions/increment-pre-pointed), [`IncrementPostPointed`](https://wiki.sonolus.com/engine-specs/functions/increment-post-pointed), [`DecrementPrePointed`](https://wiki.sonolus.com/engine-specs/functions/decrement-pre-pointed), and [`DecrementPostPointed`](https://wiki.sonolus.com/engine-specs/functions/decrement-post-pointed)
- [Watch `SetShifted`](https://wiki.sonolus.com/engine-specs/functions/set-shifted)
- Shifted increment/decrement functions: [`IncrementPreShifted`](https://wiki.sonolus.com/engine-specs/functions/increment-pre-shifted), [`IncrementPostShifted`](https://wiki.sonolus.com/engine-specs/functions/increment-post-shifted), [`DecrementPreShifted`](https://wiki.sonolus.com/engine-specs/functions/decrement-pre-shifted), and [`DecrementPostShifted`](https://wiki.sonolus.com/engine-specs/functions/decrement-post-shifted)
- Shifted read-modify-write functions: [`SetAddShifted`](https://wiki.sonolus.com/engine-specs/functions/set-add-shifted), [`SetSubtractShifted`](https://wiki.sonolus.com/engine-specs/functions/set-subtract-shifted), [`SetMultiplyShifted`](https://wiki.sonolus.com/engine-specs/functions/set-multiply-shifted), [`SetDivideShifted`](https://wiki.sonolus.com/engine-specs/functions/set-divide-shifted), [`SetModShifted`](https://wiki.sonolus.com/engine-specs/functions/set-mod-shifted), [`SetRemShifted`](https://wiki.sonolus.com/engine-specs/functions/set-rem-shifted), and [`SetPowerShifted`](https://wiki.sonolus.com/engine-specs/functions/set-power-shifted)
- [Engine ROM block](https://wiki.sonolus.com/engine-specs/watch-blocks/engine-rom)
- [Official `sonolus-pack` input layout](https://github.com/Sonolus/sonolus-pack/blob/main/README.md)

The initial core pages above were checked on 2026-11-29; each later function
audit records its own access date. The [Sonolus Wiki engine-spec index](https://wiki.sonolus.com/engine-specs/)
links the block, callback, and function specifications that the opcode audit
must cover individually. The [conformance matrix](CONFORMANCE.md) snapshots
each individually named function page and the separately documented easing
variants; those inventory rows do not assert Watch applicability or version
coverage until each page and its historical release scope have been audited.

## Versioned client implementation evidence

The [official Sonolus sideload page](https://sonolus.com/) links the Android
release at [download.sonolus.com](https://download.sonolus.com/Sonolus_1.1.5.apk).
That APK was downloaded on 2026-12-13 and inspected without modification. Its
manifest identifies `com.FosFenes.Sonolus`, versionName `1.1.5`, versionCode
`17`, compile/target SDK `36`, and minimum SDK `25`. APK SHA-256:
`2b469e017ccee7b61e616edd344dfe681d8b187dfab03b9b333eb41df71c736a`.
The ARM64 `libil2cpp.so` SHA-256 is
`ce50496f087ddf090119d1bd3085697f68c0dd13356320fdfc99e03b4c23719f`; its
`global-metadata.dat` SHA-256 is
`ab17258294fbe686e12e1cf0eab50fbb60a9f7ec5a4fa48ecf0f4c42829e0bbe`. The
APK contains 25 `arm64-v8a` libraries and 33 `armeabi-v7a` libraries; it has no
x86 or x86-64 native libraries. Its UnityFS data header identifies Unity
`6000.0.60f1`.

The repository file `TestingSuite/Sonolus_1.1.5.apk` is not that client: its
manifest says versionName `1.1.4`, versionCode `16`, compile/target SDK `36`,
and its SHA-256 is
`5b93a61f388ba5da59529fb008adcf2a576c3b445633031a08427c75012f9592`. The
separate `TestingSuite/Sonolus_1.1.4.apk` baseline is also versionCode `16`
(compile/target SDK `35`) and has SHA-256
`86c0c6795501daeb37012e2787facffa3942173f2a26a7effddbfee9aa5dda73`. The
repository's misleading filename is retained unchanged. The actual official
1.1.5 artifact and complete native-library inventory remain in the ignored
`TestingSuite/` inspection corpus. Their hashes, exact tool/output references,
and the machine-readable static comparison are in the [v1.1.5 APK audit
record](../artifacts/conformance/sonolus-v115-apk-static-review-20261213.json).

The versioned [1.1.5 release notes](https://wiki.sonolus.com/release-notes/versions/1.1.5),
rechecked 2026-12-13, list fallback language, iOS game-mode support, UI/UX and
performance improvements, and a preview-playback fix. They do not specify
Watch VM, stack, memory, callback scheduling, rendering, particle, or audio
semantics. The live Engine Specs pages remain versionless; neither the release
notes nor that versionless status is evidence that implementation behavior
stayed unchanged.

The current versionless [Engine Watch Data schema](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data),
[Watch block access tables](https://wiki.sonolus.com/engine-specs/watch-blocks/overview),
and [`Get`](https://wiki.sonolus.com/engine-specs/functions/get)/
[`Set`](https://wiki.sonolus.com/engine-specs/functions/set) pages were also
rechecked on 2026-12-13. The schema does not list the three memory-length
fields. The access tables specify lifecycle permissions; `Get` returns zero
for an out-of-range index or missing block, while `Set` specifies a `Value`
return without defining invalid-write side effects. The versionless [Particle
Data Effect page](https://wiki.sonolus.com/particle-specs/resources/particle-data-effect)
specifies group-shared `r1`–`r8`, normalized start/duration, and animated
particle properties, but does not establish v1.1.5 client behavior or a PRNG
algorithm. These sources constrain the present implementation audit; they do
not erase the versioned-client gap.

<a id="v115-cross-release-revalidation"></a>
### Cross-release revalidation of v1.1.4 findings

The official v1.1.5 `EngineWatchData` type dump has a constructor with
`EntityMemoryLength = 64`, `EntityDataLength = 32`, and
`EntitySharedMemoryLength = 32`, and exposes getters and setters for all three
properties. The corresponding v1.1.4 type dump's constructor ends at
`UpdateSpawn = -1` and has none of those properties. This is a version-specific
change in the client data model, not a conclusion inferred from the wiki. The
current desktop and browser Watch parsers already use the v1.1.5 names and
64/32/32 defaults; focused parse/default tests pass in both hosts. The wiki
schema remains versionless and omits these fields, so their normative package
contract and historical introduction point are still unresolved. This static
type evidence also does not prove JSON serializer behavior or the complete
allocation layout.

| Area | v1.1.5 comparison against v1.1.4 | What the evidence supports | Status |
|---|---|---|---|
| Watch data memory-length fields | The official v1.1.5 type adds the three properties and defaults above; the v1.1.4 type does not expose them. | Renderer parsing/defaults match the v1.1.5 type metadata. Block range/read/write/context methods also changed, so total memory layout and read/write semantics are not established. | `PARTIAL` |
| Stack storage ABI | Selected `UnsafeStack`, `Node`, and `UnsafeChunk` method streams are identical (17/17). | Those selected storage methods appear unchanged in the decoded binaries. This does not compare the full Watch interpreter/call ABI or establish behavior; the changed Watch context and decoder gaps remain material. | `PARTIAL` |
| Callback execution and scheduling | Four selected preprocess/update job types retain operation sequences while their normalized operands differ. `LifetimeSystem.Prepare` changes operation sequence. | No callback ordering, scheduling, or seek behavior can be inferred from operation-sequence similarity. | `PARTIAL` |
| Watch functions | 376/403 selected method streams match exactly; 27 differ, including operation-sequence changes in `SetPower.Optimize`, `SwitchIntegerWithDefault.Compile`, and `Unlerp.Optimize`. | Version-specific compiler/optimizer differences require function-level analysis; v1.1.4 behavior is not automatically established for v1.1.5. | `PARTIAL` |
| Rendering, particles, and audio | The selected comparison finds changed methods in `RenderSystem`, CPU/GPU particle systems, and shared/Watch audio lifecycle systems. | Static changes identify audit targets but do not reveal their runtime effects. | `PARTIAL` |
| Controlled v1.1.5 runtime | No physical Android device is attached; the ARM64 APK has no x86 ABI and the ARM64 AVD does not boot on this host. | No official-client runtime observations exist. | `UNVERIFIED` |

The machine-readable [APK audit record](../artifacts/conformance/sonolus-v115-apk-static-review-20261213.json)
stores APK/library/metadata fingerprints, tool version, decoder limits, comparison
counts, and implementation-dump references. The current official [1.1.5 release
notes](https://wiki.sonolus.com/release-notes/versions/1.1.5) still do not specify
these semantics; the official [Sonolus GitHub organization](https://github.com/Sonolus)
publishes tooling and example engines, but no v1.1.5 client runtime implementation
was found in the public source inventory checked for this audit.

Static implementation evidence compares the official 1.1.5 ARM64 ELF and the
historical 1.1.4 ARM64 ELF with Cpp2IL
`2022.1.0-pre-release.21+58fc404ac503f4e512055cafc48c03088fc6e224` (tool
SHA-256 `663fb432433b4371fd1ee0ebc321a8ff2a9aac5ac4230c843f9e03ddee4e04c`).
The comparison covers 403 function methods, 456 selected Watch core methods,
216 Watch lifecycle/system methods, 426 shared render/audio/particle methods,
and 148 Watch command methods. Three function, eight core, three Watch-system,
and twelve shared render/audio/particle operation sequences differ. The
changed methods include Watch block-range/read/write and context lifecycle
paths, `LifetimeSystem.Prepare`, Watch and shared audio start/stop/dispose,
`RenderSystem` construction, and CPU/GPU particle preparation, execution,
run, disposal, and effect-transform construction. The three changed function
operation sequences are `SetPower.Optimize`,
`SwitchIntegerWithDefault.Compile`, and `Unlerp.Optimize`.

Selected `UnsafeStack`, `Node`, and `UnsafeChunk` methods have identical
normalized instruction streams across the two binaries. Four selected
preprocess/update callback job types retain the same operation sequences, but
their normalized operands differ; `LifetimeSystem.Prepare` changes operation
sequence. These bounded results do not establish an unchanged stack ABI,
memory layout, callback order, or runtime behavior. The ARM64 pseudo-IL has
unimplemented instructions and unresolved jump targets in selected memory
paths; offsets visibly shift, but no complete field-layout map is established.

No physical Android device is attached, and Android Emulator 37.2.12 cannot
boot the ARM64 AVD on this x86-64 host. No APK was installed and no client
runtime comparison was made. `apkanalyzer`/`aapt2` and `apksigner` were also
unavailable, so the parsed manifest was not cross-checked with those Android
tools and the APK signing certificate was not verified. Keep v1.1.5 behavior
`PARTIAL` until authoritative semantics and, where available, controlled
client observations resolve the changed areas. Existing renderer CPU/GPU,
browser, and cross-platform regressions are separate renderer-only evidence;
they are not official-client comparisons.

## Scope

The renderer consumes `EngineWatchData` and produces a Watch-mode presentation.
The official engine overview describes an engine as including configuration,
play data, watch data, preview data, tutorial data, and ROM. Implementing Watch
does not mean implementing the other modes. Sono-Renderer does not claim to
reproduce interactive Play or Preview.

The official Engine Watch Data page describes a gzip-compressed JSON resource
with `skin`, `effect`, `particle`, `buckets`, `archetypes`, `updateSpawn`, and
`nodes`. The current documented `EngineWatchData` schema does not list
`entityMemoryLength`, `entityDataLength`, or `entitySharedMemoryLength`; the
renderer accepts these as implementation extensions, and its legacy defaults
are not normative Sonolus requirements. The archetype specification says
imported fields are placed at the named index in Entity Data, with special
replay imports for `#JUDGMENT` and `#ACCURACY`. These are normative requirements
to check against the runtime, not just file parsing.

## Watch numeric representation

Static inspection of the preserved Sonolus Android 1.1.4 ARM64 client supports
binary32 Watch values for that build: `EngineDataNode` stores and exposes
`System.Single`, the Watch `Node` constructor accepts `System.Single`, and the
interpreter's value stack and `Push`, `Peek`, `Pop`, and `ReadFloat` APIs use
`Single`. Its `Add` instruction dump contains a floating-register Add
operation. The exact APK, ARM64 library, metadata, Cpp2IL version, and selected
dump hashes are recorded in
[`watch-single-precision.json`](../artifacts/conformance/watch-single-precision.json).
These observations are static evidence from one client build; they do not prove
all numeric semantics or behavior across releases.

The renderer's Watch API stores values in `f64` containers, then rounds through
`f32` at the audited value boundaries. Shared helpers in
`src/watch_numeric.rs` quantize operands and each variadic arithmetic fold.
`src/runtime.rs::WatchVm::eval_function` is compiled by both native and browser
renderer-core. The native and browser Watch host modules also quantize imported
values, defaults, and runtime-background writes. Sono-GCC emits binary32
rounding at generated arithmetic steps; `Clamp` remains on the VM path because
an adversarial test found that the former generated path accepted reversed
bounds that the VM rejected.

This boundary model does not establish that every transcendental or composite
operation is bit-identical to the official client's math implementation. The
available official Engine Specs pages do not state this representation, and
no live-client numeric differential has been run. Native and browser tests
share the evaluator and therefore do not serve as independent reference-client
evidence. Numeric operation and release-scope matrix rows remain `PARTIAL`;
see the [numeric representation matrix entry](CONFORMANCE.md#watch-numeric-representation)
and the [machine evidence](../artifacts/conformance/watch-single-precision.json).

## Easing functions

The live, versionless official [Easing Functions page](https://wiki.sonolus.com/engine-specs/functions/easing-functions),
checked 2026-12-06, documents one `value` input and an eased-value result. It
lists 36 names: In, Out, InOut, and OutIn for Sine, Quad, Cubic, Quart, Quint,
Expo, Circ, Back, and Elastic. It links to [easings.net](https://easings.net/)
for further curve information. That linked reference defines its progress input
in `[0, 1]` and provides equations for In, Out, and InOut; its current source
has no OutIn definitions. The renderer's OutIn operation is therefore treated
as an explicitly derived split composition (Out on the first half, then In on
the second), not as a quoted official formula. Historical Sonolus-version
applicability, Watch-specific scope, and out-of-range input behavior are not
established by these pages.

The shared `src/runtime.rs::ease_curve` now follows the linked reference's
family-specific InOutBack and InOutElastic equations. Their previous generic
half composition did not match those equations. All 36 variants are covered
by the reference-vector suite; OutIn expectations are labeled as derived. See
the [`watch-easing.json` evidence](../artifacts/conformance/watch-easing.json).

## Audio effect functions

The live, versionless Engine Specs pages were checked 2026-12-06. `Play(id,
distance)` returns `0` and requests low-latency immediate playback; `distance`
is the minimum time between plays of the same clip, not a volume control.
`PlayLooped(id)` returns a unique instance identifier, and `StopLooped(loopId)`
returns `0` and stops that instance. `PlayScheduled(id, time, distance)` returns
`0`; `PlayLoopedScheduled(id, startTime)` returns a unique handle; and
`StopLoopedScheduled(loopId, endTime)` returns `0`. The three scheduled pages
say they account for audio offset against the BGM timeline and require a
0.5-second lead to ensure the requested time. Immediate-call latency is not
guaranteed to be consistent across calls.

The shared `src/runtime.rs::WatchVm::eval_function` records immediate requests
as backend-neutral events and scheduled requests as timestamped records. The
downstream mixer applies media/BGM offsets; VM event agreement does not by
itself establish official-client playback, latency, clip filtering, or audible
parity. A new shared test exercises all six contracts with side-effecting
operands, checking left-to-right exactly-once evaluation, argument payloads,
returns, loop-handle linkage/uniqueness, requested time, and the 0.5-second
scheduled lead boundary. It passes in Windows native and browser renderer-core
and Ubuntu 24.04.5 LTS WSL2 native and browser renderer-core. See
[`watch-audio-functions.json`](../artifacts/conformance/watch-audio-functions.json).
The audio pages are versionless and do not fully specify invalid clip IDs,
unknown or repeated loop handles, nonfinite timing/distance values, or exact
latency. Those behaviors and official-client audible comparison remain open.

The same live function catalog says `Paint` is available only in Tutorial and
`Print` only in Preview. Their documented argument lists and returns are in
the per-function matrix. The current Watch VM rejects both; a focused test
checks that mode boundary. The page versions are not pinned to historical
engine releases, so historical applicability remains open and these entries
stay `PARTIAL` rather than asserting a version-independent exclusion. See
[`watch-mode-functions.json`](../artifacts/conformance/watch-mode-functions.json).

## Spawn function

The live, versionless [`Spawn` page](https://wiki.sonolus.com/engine-specs/functions/spawn),
checked 2026-12-06, specifies an archetype identifier followed by zero or more
data values and return `0`. The request is queued and handled by the next
spawning system; the spawned entity lacks input, Entity Info, Entity Data,
Entity Input, and Entity Shared Memory blocks. The shared evaluator enqueues a
`SpawnRequest`, and the Watch host drains it in the spawning phase. The current
test `watch_memory_lengths_spawned_entity_prefix_is_configured` observes the
deferred request and injected Entity Memory data while the corresponding
optional blocks remain absent. Historical version applicability, edge cases
for unknown archetypes or excess data, and official-client lifecycle parity
remain open. See [`watch-spawn.json`](../artifacts/conformance/watch-spawn.json).

## Draw family

The live versionless Draw page, checked 2026-12-06, specifies a skin sprite,
four corners in bottom-left/top-left/top-right/bottom-right order, required
`z1` and alpha, optional `z2`/`z3`/`z4`, and return `0`. The Graphics page
specifies centered cardinal screen coordinates, Z ordering, and bilinear
interpolation for skin-sprite quads. The six current DrawCurved pages document
their edge control points, segment counts, and return `0`.

The current DrawCurvedR and DrawCurvedT pages omit optional per-corner Z
arguments that the DrawCurvedB/BT/L/LR pages list. The official 1.1.2 release
preparation issue says optional multiple Z values were added to `Draw*`, and
the local official 1.1.4 client's compiler disassembly accepts the expanded
arity for all six curved operations. This is recorded as a documentation/version
discrepancy, not resolved by assuming the versionless pages are consistent.

The local Sonolus 1.1.4 `Functions.*.Compile` IL checks each Draw-family
argument count before writing the corresponding instruction. It accepts
`Draw` with 11 or 14 values, one-edge curves with 14 or 17, and two-edge curves
with 16 or 19. The `Instructions.Draw` IL skips the context draw call when the
sprite lookup fails. Renderer dispatch now validates counts before evaluating
operands, and focused regressions cover the documented Draw payload plus
malformed arities for all seven operations in Windows native/browser-core and
Ubuntu 24.04.5 WSL2 native/browser-core. See the [Draw contract evidence](../artifacts/conformance/watch-draw-contract.json).

The current DrawCurved pages define `p` and `q` as normalized control-point
coordinates on the bilinear quad, with `(-1, -1)` at BL and `(1, 1)` at TR,
and describe a Bézier edge split into `n` segments. The 0.7.0 release notes
explicitly record a change to that calculation. A new skew-quad regression
independently evaluates the four-corner bilinear formula and quadratic Bézier
formula, checking all six orientations, segment boundary points, and atlas UV
ranges. It passes 5/5 tests on Windows native/browser-core and Ubuntu 24.04.5
WSL2 native/browser-core. This verifies the current documented formula only:
the release notes do not specify the earlier calculation or connect the
client-release boundary to `EngineItem.version`, and the renderer currently
has no historical version gate. Those questions remain open.

This does not establish official-client visual equivalence. Curved control
geometry and tessellation boundaries, atlas sampling, depth interpolation and
sorting, alpha edge behavior, numeric sprite-ID conversion, and client image
comparisons remain open. The curve helper tests establish renderer geometry,
not an independent visual oracle.

## Particle resource and rendering semantics

The current versionless [Particle Data Effect page](https://wiki.sonolus.com/particle-specs/resources/particle-data-effect) and [Particle Effect Particle Property Expression page](https://wiki.sonolus.com/particle-specs/essentials/particle-effect-particle-property-expression), both checked 2026-12-13, specify a weighted sum of property inputs. r1 through r8 are randomized in [0,1]; sinrN and cosrN are the sine and cosine of 2 * PI * rN. Particles in one instance of a group share those eight random values. start and duration are fractions of effect duration. Position and size are bilinearly mapped within [-1,1] effect coordinates, rotation is counter-clockwise radians, alpha is in [0,1], and the property progresses from from to to through the selected easing curve. These pages do not state a Sonolus version boundary, PRNG algorithm, seed semantics, or floating-point precision for the trigonometric expressions.

Native evaluation is in src/particles.rs; the browser renderer compiles the mirrored web/crates/renderer-core/src/upstream/particles.rs. render_instances_traced seeds independent effect-transform random values and per-group-copy particle values, then reuses each particle group's eight values for every particle in that copy. add_random_variables, evaluate_expression, property, particle_timing, particle_corners, and transform_corners implement expression inputs, interpolation, lifecycle, geometry, and effect mapping.

The focused particle suite passes 10/10 tests in both the native crate and browser renderer-core on Windows and Ubuntu 24.04.5 WSL2. In addition to geometry, easing, lifetime, pivot/rotation, and compositing coverage, regressions verify documented sinr/cosr inputs, weighted property-expression sums, and shared random values for particles in one group instance. Current package evidence compares selected Next Sekai / Larp frames across Windows, Ubuntu 24.04.5 WSL2, and production WASM. The prior target-dependent low-bit differences from platform f64::sin/cos were corrected by pinning libm = "=0.2.16" in both native and browser Cargo workspaces and using its trigonometric functions in random-variable expressions and particle geometry. Rebuilt Windows and Ubuntu traces now match exactly for all 76 particle events, timing, properties, effect/local/final corners, and traced pixels. Current production WASM particle component fingerprints match the native reference for six default/Arrow samples, and all six rendered frames are pixel-exact.

The official pages define sine and cosine mathematically but do not specify their precision, PRNG, or historical version boundary. The client oracle remains unavailable for this fixture, and the browser summary retains component fingerprints rather than raw coordinate arrays. Keep particle resource evaluation PARTIAL until broader group/random/transform/property edge tests, version scope, and official-client behavior are verified. Current evidence establishes target consistency for the tested workload, not which behavior the official client requires. See the [particle trace evidence](../artifacts/conformance/renderer-particle-platform-parity-20261213/particle-platform-parity.json) and particle rows in the [conformance matrix](CONFORMANCE.md).
## Debug functions

The live, versionless [`DebugLog` page](https://wiki.sonolus.com/engine-specs/functions/debug-log)
specifies one Value argument and return `0`. Its Remarks say the operation is
available only in debug mode, displays the value in the lower-right UI and
pause menu, and is not safe from races in parallel callbacks. The live,
versionless [`DebugPause` page](https://wiki.sonolus.com/engine-specs/functions/debug-pause)
specifies no arguments, return `0`, and says it triggers a pause only in debug
mode. Both pages were checked on 2026-12-05; neither page identifies the
release in which its behavior applies.

The shared `src/runtime.rs::WatchVm::eval_function` enforces those argument
counts and return values. It evaluates a `DebugLog` value once and stores a
context-tagged event; `DebugPause` stores a context-tagged pause event. The
headless `WatchRuntime` merges callback events in callback order, and a shared
regression compares serial and parallel event reports. This deterministic
renderer-side collection is an implementation property; the official page
explicitly warns that Sonolus `DebugLog` use in parallel callbacks is not safe.
The CLI Watch command prints the collected events, but the runtime does not
gate them on an explicit Sonolus debug-mode flag and `DebugPause` does not
suspend frame progression or display a pause menu. The browser worker does not
surface these events as a debug UI. These host-level differences, release
applicability, and differential behavior against an official client remain
open, so both matrix entries stay `PARTIAL`.

The live, versionless [Watch `Get` page](https://wiki.sonolus.com/engine-specs/functions/get)
lists `id` and `index`, and explicitly returns the stored value or `0` when the
index is out of range or the block does not exist. The [Watch block overview](https://wiki.sonolus.com/engine-specs/watch-blocks/overview)
defines blocks as continuous floating-point memories and publishes their
callback read/write permissions. It does not define fractional or non-finite
address conversion, release applicability, or malformed-node arity behavior.
The official [0.7.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.7.0)
record removal of argument-execution short-circuiting for non-control-flow
functions; this is an engine-version boundary, not a complete ordering rule.

The shared native/browser regressions now check Get's once-only block-then-
index expression effects, stored-value/zero results for representative
storage paths, and all 29 Watch block IDs currently enumerated by the shared
VM. The broad test covers sparse callback memory and specialized Runtime
Background, Engine ROM, Entity Memory/Data/Shared Memory/Info, and entity
data/shared/info arrays, checking one present value and one absent or
out-of-range value for each ID. These tests pass 3/3 in Windows native and
renderer-core runs and Ubuntu 24.04.5 WSL2 native and renderer-core runs. The
native and browser runtimes use the same numeric-address helpers in
`src/watch_memory_address.rs`; boundary tests reject exclusive `i64` and
`usize` upper bounds before Rust can saturate a float-to-integer cast. Those
extreme-bound checks are host-safety evidence only. Fractional/non-finite
conversion, historical scope, malformed-node
behavior, and direct official-client comparison remain open, so Get stays
`PARTIAL`; the [machine-readable regression record](../artifacts/conformance/watch-get-block-access.json)
contains the exact vectors and host runs. The `Set` page specifies its returned value but does not define
out-of-range write side effects; renderer safety behavior must remain separate
from normative behavior until client evidence is available.

The live, versionless [`GetPointed` page](https://wiki.sonolus.com/engine-specs/functions/get-pointed)
states in its Remarks section that `GetPointed(id, index, offset)` is
equivalent to `Get(Get(id, index), Get(id, index + 1) + offset)`. Both native
and browser dispatch paths use the corresponding two-cell pointer lookup and
offset. A test-first regression made the offset expression change the pointer
index from 4 to 7. The previous implementation returned 114 from index 14,
while the documented expansion read index 11 and returned 111. Shared dispatch
now reads the pointer pair before evaluating offset, then applies the final
`Get` conversion. This regression passes in Windows and Ubuntu 24.04.5 WSL2
native VMs; the complete `pointed_` renderer-core selection passes 20/20 on
both systems. Existing tests cover valid and negative resolved indices. This
does not establish fractional/non-finite conversion, effects in the block or
index expressions, historical applicability, or official-client parity; the
wiki page does not pin its semantics to a Sonolus release.

The live, versionless [`GetShifted` page](https://wiki.sonolus.com/engine-specs/functions/get-shifted)
states in its Remarks section that `GetShifted(id, x, y, s)` is equivalent to
`Get(id, x + y * s)`. Both VMs call the shared
`src/watch_memory_address.rs::shifted_index` helper for this formula,
including temporary-memory reservation. Native and browser regressions cover the valid index
`1 + 2 * 3 = 7` and the negative result `0 + 1 * -1 = -1`, which must return
zero under the documented `Get` rule. Windows and Ubuntu 24.04.5 WSL2 test runs
pass for the native and browser VMs. The machine-readable run record is in
[`artifacts/conformance/watch-get-shifted.json`](../artifacts/conformance/watch-get-shifted.json).
Fractional/non-finite conversion and release applicability remain open; no
official-client comparison has been made.

The live, versionless [`SetPointed` page](https://wiki.sonolus.com/engine-specs/functions/set-pointed)
states in its Remarks section that the operation is equivalent to
`Set(Get(id, index), Get(id, index + 1) + offset, value)`. The `Set` page
defines the operation's return as the written value. Native and browser
regressions exercise a valid pointer pair, verify the selected target slot is
updated, and check that the operation returns the value. This does not resolve
invalid-write side effects, callback-specific write permissions, address
conversion, version applicability, or official-client parity.
The focused native and browser tests pass on Windows and Ubuntu 24.04.5 WSL2;
the machine-readable run record is
[`artifacts/conformance/watch-set-pointed.json`](../artifacts/conformance/watch-set-pointed.json).

A test-first audit compared plain `SetPointed` with that expansion in two
side-effect cases. When offset changed the pointer index from 4 to 7, the
previous direct path wrote index 14 while the expansion wrote index 11. When
the value expression changed the pointer index from 5 to 7, the direct path
wrote through the changed pointer while the expansion used the previously
resolved target. The shared evaluator now reads both pointer cells after the
block/index expressions, evaluates offset, computes the target, then evaluates
value and surplus arguments before writing. `watch_set_arithmetic_tests`
passes 7/7 on Windows and Ubuntu 24.04.5 WSL2 in native and browser renderer-core
host builds; the full `pointed_` renderer-core selection passes 20/20 on both
systems. This interpretation follows the live, versionless `SetPointed`
expansion but has not been differentially checked against the official client.
Effects in block/index expressions, offset effects on pointed arithmetic and
increment/decrement functions, invalid addresses, historical applicability,
and lifecycle permissions remain open. See the
[conformance matrix](CONFORMANCE.md) and
[machine-readable evidence](../artifacts/conformance/watch-pointed-mutations.json).

The pinned, versionless [`SetSubtract` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-subtract.md)
defines three arguments and the expansion
`Set(id,index,Subtract(Get(id,index),value))`; the official runtime metadata
also marks the operation side-effecting and non-control-flow. The shared
native/browser evaluator implements that read-modify-write behavior. Focused
tests verify the stored and returned result, preserve a neighboring cell, and
record one ordered evaluation of each argument. Invalid-address effects,
lifecycle-specific behavior, historical applicability, numerical edge cases,
and official-client parity remain open. See the
[conformance row](CONFORMANCE.md) and
[machine-readable evidence](../artifacts/conformance/watch-set-subtract.json).

A follow-up side-effecting operand comparison found ordering defects across the
direct, shifted, and pointed Set read-modify-write families. Their official
expansions read the old cell before the value expression runs. The evaluator
now follows this order; shared regressions compare returns and final memory
against the expansions for the seven functions in each family when the value
expression writes the same target cell. Test-first runs showed the direct
`SetAdd`, `SetAddShifted`, and `SetAddPointed` paths returning 28 while their
expansions returned 23. See the [Set arithmetic evidence](../artifacts/conformance/watch-set-direct-arithmetic.json).

The pinned, versionless [`SetAdd`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-add.md), [`SetDivide`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-divide.md), [`SetMultiply`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-multiply.md), and [`SetPower`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-power) pages specify their respective read-modify-write expansions and return the computed value. Shared regressions cover representative finite inputs, stored/returned results, neighbor preservation, and argument effects in order. Sono-GCC keeps these mutations on the Watch VM path. The rows remain PARTIAL because numeric edge cases, invalid writes, lifecycle behavior, historical applicability, and official-client parity remain open; see the [matrix](CONFORMANCE.md) and [machine evidence](../artifacts/conformance/watch-set-direct-arithmetic.json).

The live, versionless [`SetShifted` page](https://wiki.sonolus.com/engine-specs/functions/set-shifted)
states in its Remarks section that `SetShifted(id, x, y, s, value)` is
equivalent to `Set(id, x + y * s, value)` and returns the value. The
[official 0.3.2.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.3.2.0)
identify that release as the introduction of `SetShifted`; the Engine Specs
source is also recorded at pinned commit
[`f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/set-shifted).
Both VMs call the shared `src/watch_memory_address.rs::shifted_index` helper
for the formula. A shared helper test and the native/browser regressions verify
a valid computed index, write, and returned value on Windows and Ubuntu 24.04.5 WSL2. Invalid writes,
conversion edge cases, later historical version scope, and official-client
parity remain open. Machine-readable results are in
[`artifacts/conformance/watch-set-shifted.json`](../artifacts/conformance/watch-set-shifted.json).

### StackPush and StackPop

The live, versionless [`StackPush`](https://wiki.sonolus.com/engine-specs/functions/stack-push)
page specifies one Value argument and returns a Stack pointer. The live,
versionless [`StackPop`](https://wiki.sonolus.com/engine-specs/functions/stack-pop)
page specifies no arguments and returns a Value. The Stack Functions overview
says compiler stack helpers store values in Temporary Memory starting from its
end and directs implementers to the relevant literature; it does not specify
the complete runtime ABI. These pages were checked on 2026-12-06 and do not
establish Watch or historical-version applicability.

Static inspection of the archived Sonolus Android 1.1.4 ARM64 IL2CPP dump
resolves the pointer direction for that client: `StackInit` sets the signed
pointer to `-1`; `StackPush` evaluates its value, increments the pointer,
writes at offset zero, and returns the incremented pointer; `StackPop` reads
offset zero before decrementing. The shared evaluator now follows those
operations and stores the pointer in Temporary Memory. The focused tests
verify the returned pointer, round-trip value, restored pointer, push operand
evaluation order, binary32-to-int truncation, and malformed arity before
operand effects. Six stack-focused tests pass in Windows native and browser
renderer-core and Ubuntu 24.04.5 WSL2 native and renderer-core. The ABI is
version-bounded static evidence, not a live official-client comparison;
invalid access behavior and applicability outside 1.1.4 remain open. See the
[conformance rows](CONFORMANCE.md),
[stack ABI reconciliation evidence](../artifacts/conformance/watch-stack-abi-reconciliation-20261213.json),
and [contract evidence](../artifacts/conformance/watch-stack-push-pop.json).

### Stack initialization and reads

The live, versionless [`StackInit`](https://wiki.sonolus.com/engine-specs/functions/stack-init)
page specifies no arguments and return `0`. The live,
versionless [`StackGetPointer`](https://wiki.sonolus.com/engine-specs/functions/stack-get-pointer)
page specifies no arguments and returns the Stack pointer. The
[`StackGet`](https://wiki.sonolus.com/engine-specs/functions/stack-get) and
[`StackGetFrame`](https://wiki.sonolus.com/engine-specs/functions/stack-get-frame)
pages each specify one offset and return a Value. These pages were checked on
2026-12-06; they do not establish Watch or historical-version applicability,
the base used by offsets, or invalid-offset behavior.

The 1.1.4 `LevelWatchContext` and `EngineTutorialContext` dumps store the stack
pointer at Temporary Memory index 4095 and the frame pointer at index 4094;
`StackInit` writes `-1` to both. The context helpers convert binary32 pointer
and offset values to signed 32-bit integers with truncation toward zero, then
address stack data as `4093 - pointer - offset`. The shared evaluator now uses
these cells and this address formula for `StackGet`, `StackSet`, and their
frame-relative variants. Regressions check initialization, reads at positive
and negative offsets, frame access, fractional conversion, exactly-once
operand evaluation, and malformed arities before side effects. Six focused
stack tests pass in Windows and Ubuntu 24.04.5 WSL2 for both native and browser
renderer-core. This pins the observed ABI to the archived 1.1.4 build;
versionless pages still do not establish history, and no live client
differential is available. Renderer memory bounds also remain an explicit
compatibility limit. See the [conformance rows](CONFORMANCE.md),
[stack ABI reconciliation evidence](../artifacts/conformance/watch-stack-abi-reconciliation-20261213.json),
and [contract evidence](../artifacts/conformance/watch-stack-core-reads.json).

The live, versionless [`StackEnter`](https://wiki.sonolus.com/engine-specs/functions/stack-enter)
page describes preparing a function-call frame, takes one `size` argument,
and returns `0`. The live,
versionless [`StackGetFramePointer`](https://wiki.sonolus.com/engine-specs/functions/stack-get-frame-pointer)
page specifies no arguments and returns the Stack frame pointer. The 1.1.4
instruction dump shows `StackEnter` increments the current pointer, stores the
prior frame pointer at offset zero, makes that slot the new frame pointer, and
adds `size` to the pointer. `StackLeave` restores the pointer from the frame
pointer, reads the saved frame pointer, restores it, then decrements the stack
pointer. The shared evaluator now uses those stack-memory operations rather
than an out-of-band Rust frame vector. Nested entry/leave, saved pointer cells,
and the documented `StackEnter` return value are checked. Six stack-focused
tests pass in Windows and Ubuntu 24.04.5 WSL2 native and browser renderer-core.
Invalid memory/size behavior, historical applicability, and a live official
client differential remain unresolved; see the [conformance rows](CONFORMANCE.md),
[stack ABI reconciliation evidence](../artifacts/conformance/watch-stack-abi-reconciliation-20261213.json),
and [frame contract evidence](../artifacts/conformance/watch-stack-frames.json).

The official [Stack Functions overview](https://wiki.sonolus.com/engine-specs/functions/stack-functions)
states that the helpers use Temporary Memory starting from its end and directs
implementers to relevant stack literature for further details. The official
[0.7.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.7.0)
record the addition of stack operation functions to engines. A family-wide
regression checks malformed arities for all 14 implemented Stack* calls: each
supplied operand contains a `DebugLog`, and the test asserts no operand event
or pointer-cell mutation occurs on rejection. Six stack-focused tests pass in
Windows native and browser renderer-core and Ubuntu 24.04.5 WSL2 native and
browser renderer-core. Static evidence now supplies the 1.1.4 pointer slots,
signed conversion, address formula, push/pop order, and frame save/restore
sequence; renderer accesses still enforce the static Temporary Memory floor
for safety. The rows remain `PARTIAL` because the evidence is version-bounded
static inspection, no live official-client differential is available, and
invalid pointer/size and overflow behavior are not established. See the
[conformance rows](CONFORMANCE.md),
[stack ABI reconciliation evidence](../artifacts/conformance/watch-stack-abi-reconciliation-20261213.json),
and [family arity evidence](../artifacts/conformance/watch-stack-abi-guards.json).

### Numerical edge cases

The live, versionless [Equal](https://wiki.sonolus.com/engine-specs/functions/equal),
[NotEqual](https://wiki.sonolus.com/engine-specs/functions/not-equal),
[Greater](https://wiki.sonolus.com/engine-specs/functions/greater), and
[Less](https://wiki.sonolus.com/engine-specs/functions/less) pages were checked
on 2026-12-05. The `GreaterOr` and `LessOr` live pages could not be retrieved
through the documentation reader, so their official source files were fetched
from pinned commit [`f36988c`](https://github.com/Sonolus/wiki-engine-specs/tree/f36988cfdbbd0c6fd5396a3e3c967025022ecb52):
[`greater-or.md`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/greater-or.md)
(blob `c873ad238809ef02aa63e9ce6484f15bf570cf86`) and
[`less-or.md`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/less-or.md)
(blob `55371ce2303b5ace560e4168071577734c438150`). All six sources list two
Value operands; their Return sections specify their respective equality or
ordering predicate and a `1`/`0` result. The sources do not establish
applicability to Watch or historical engine versions.

Native and browser Watch execution share
`src/runtime.rs::WatchVm::eval_function`; the six comparison operations
currently dispatch to Rust floating-point comparisons. The shared evaluator now
rejects comparison nodes unless they have exactly two operands. The four-test
`runtime::watch_comparison_tests` module covers each predicate's finite true
and false cases (including strict and equality boundaries for `GreaterOr` and
`LessOr`), exact arity for all six operations, and one evaluation of each
operand in left-to-right order. It also records current results for signed
zero, infinities, and NaN. The official sources do not define these edge cases
or side-effect order, so those observations are not normative claims. All six
entries are `PARTIAL`; Watch/historical applicability and official-client
comparison remain open. Focused platform runs are recorded in
[`watch-comparisons.json`](../artifacts/conformance/watch-comparisons.json).

The live, versionless [Abs](https://wiki.sonolus.com/engine-specs/functions/abs)
page's Arguments section specifies one `value`; its Return section specifies
the absolute value. Native and browser renderer-core Watch execution share
`src/runtime.rs::WatchVm::eval_function`, whose unary branch evaluates that
argument and applies `f64::abs()`. `runtime::watch_abs_tests` checks negative
and positive finite inputs and a nested `DebugLog` argument, which produces
one side-effect event. It also records the current IEEE behavior for negative
zero, negative infinity, and NaN; the public page does not specify those edge
cases, so they are not normative claims. The focused three-test module passed
on Windows and Ubuntu 24.04.5 LTS under WSL2 for both the native crate and the
browser renderer-core crate. Sonolus release applicability and official-client
comparison remain open; see the [`Abs` matrix row](CONFORMANCE.md).

The live, versionless [Sign](https://wiki.sonolus.com/engine-specs/functions/sign)
page lists one `value` argument and says it returns the sign of that value. The
official [0.3.2.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.3.2.0)
record that `Sign` was fixed, but do not describe the prior defect or the exact
corrected rule. Shared `src/runtime.rs::WatchVm::eval_function` uses
`f64::signum()`. `runtime::watch_sign_tests` checks finite negative and positive
values, one nested `DebugLog` evaluation, and the current implementation's
signed-zero, infinity, and NaN outputs. The page does not define those edge
cases, so they are recorded as implementation observations rather than
specification claims. Applicability to historical engine versions and behavior
against the official client remain open; see the [`Sign` matrix row](CONFORMANCE.md)
and [`watch-sign.json`](../artifacts/conformance/watch-sign.json).

The pinned official [`Not` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/not.md)
(blob `d36f85de9f1ff0dded623bc15aba0262cd34f3b5`) specifies one `value`
argument and returns `1` for zero, `0` otherwise. The shared
`src/runtime.rs::WatchVm::eval_function` branch enforces the exact one-value
arity and implements that rule with `value == 0.0`; this treats negative zero
as zero. `runtime::watch_not_tests` covers both zero signs, finite nonzero
values, infinities and NaN as current IEEE observations, plus a nested
`DebugLog` side effect that confirms the operand is evaluated once. The shared
`runtime::watch_unary_arity_tests` module checks missing/extra operands across
the 21 fixed numeric unary operations and separately protects the three-value
`If`, one-value `Block`, and one-value easing dispatches from an overbroad
arity guard. These tests passed in Windows native and browser renderer-core
builds and Ubuntu 24.04.5 WSL2 native and browser renderer-core builds. The
versionless page does not establish historical Watch applicability or define
exceptional-value behavior, and no official-client differential has been run;
see the [`Not` matrix row](CONFORMANCE.md) and
[`watch-not.json`](../artifacts/conformance/watch-not.json).

The pinned official [`Negate` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/negate.md)
(blob `c9cb5cd7526215c58a8aa140b3b8e6763d756dcd`) specifies one `value`
argument of type Value and returns its negation. Native and browser renderer-core
execution share the fixed-unary dispatch in `src/runtime.rs::WatchVm::eval_function`,
which requires exactly one operand and evaluates it once. The focused
`runtime::watch_negate_tests` cover finite values including the smallest positive
subnormal, signed zero, infinities, NaN as an implementation observation, and a
nested `DebugLog` side effect. The shared fixed-unary arity tests passed alongside
the Negate tests on Windows and Ubuntu 24.04.5 LTS under WSL2 in both native and
browser renderer-core crates. The versionless page does not establish historical
Watch applicability or define exceptional-value behavior, and no official-client
differential has been run; see the [`Negate` matrix row](CONFORMANCE.md) and
[`watch-negate.json`](../artifacts/conformance/watch-negate.json).

The pinned official [`Clamp` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/clamp.md)
(blob `ac6e6cd9a827c6a889631fbec047b1137eb41d3b`, checked 2026-12-05) defines
arguments `(x, a, b)` as value, minimum, and maximum. It returns `a` below the
minimum, `b` above the maximum, and `x` within the bounds. Shared
`src/runtime.rs::WatchVm::eval_function` now enforces exactly three arguments
and uses the source's branch order (`x < a`, then `x > b`, otherwise `x`). This
matches the documented ordered-bound cases and avoids the host `f64::clamp`
panic for reversed or NaN bounds. The resulting reversed/NaN outputs are
implementation observations, not official semantics. `runtime::watch_clamp_tests`
verifies documented range behavior, exact arity, one-time left-to-right
argument evaluation, infinities and NaN, reversed bounds, and NaN bounds. Those
four tests passed in native and browser renderer-core runs on Windows and
Ubuntu 24.04.5 WSL2. The source is versionless and leaves historical
applicability, exceptional-value rules, invalid-bound behavior, and
official-client comparison open; see the [`Clamp` matrix row](CONFORMANCE.md) and
[`watch-clamp.json`](../artifacts/conformance/watch-clamp.json).

The pinned official [`Log` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/log.md)
(blob `e26140d1aa08f998e95177f60eff30c4c4217a9f`) specifies one `value`
argument of type Value and returns its natural logarithm. Native and browser
renderer-core execution share the fixed-unary branch in
`src/runtime.rs::WatchVm::eval_function`, requiring one operand and using
`f64::ln()`. `runtime::watch_log_tests` covers positive finite values, the
smallest positive subnormal, zero and negative inputs, infinities, NaN as
implementation observations, and one nested `DebugLog` side effect. The tests
passed in Windows and Ubuntu 24.04.5 LTS under WSL2 native and browser
renderer-core builds. The versionless source does not establish historical
Watch applicability or specify exceptional-value behavior, and no official-client
differential has been run; see the [`Log` matrix row](CONFORMANCE.md) and
[`watch-log.json`](../artifacts/conformance/watch-log.json).

The pinned official [`Max`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/max.md)
(blob `336645176ba1e860258fb72d909b14e855de3046`) and
[`Min`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/min.md)
(blob `bac5e36f8ae5d084d63392e6f68b800831f107a5`) sources specify two Value
arguments, `x` and `y`, and return their maximum or minimum. The shared
`src/runtime.rs::WatchVm::eval_function` evaluator now calls its exact-two-operand
helper for these operations; the previous nonempty variadic fold accepted
undocumented arities and has been removed. `runtime::watch_min_max_tests` cover
finite extrema, left-to-right single evaluation, invalid arities, and current
signed-zero/infinity/NaN observations. All four tests passed on Windows and
Ubuntu 24.04.5 LTS under WSL2 for native and browser renderer-core builds. The
Sono-GCC native compiler path also now enforces the binary signature and emits
one two-operand min/max operation; its adversarial numeric differential passed
on Windows against the Watch VM. The
versionless sources do not settle historical Watch applicability or exceptional
values, and no official-client differential has been run; see the [`Max` and
`Min` matrix rows](CONFORMANCE.md) and
[`watch-min-max.json`](../artifacts/conformance/watch-min-max.json).

The [Watch block specification](https://wiki.sonolus.com/engine-specs/watch-blocks/overview)
describes blocks as floating-point values, but the official pages reviewed so
far do not specify NaN payload/sign encodings or bit-identical `Power` results
across native math libraries. This is an inference from the current public
documentation, not a verified statement that every exceptional-value behavior
is interchangeable. The Windows Sono-GCC differential regression therefore
requires both paths to return NaN for NaN results and keeps exact-bit checks for
all other results, including signed zero. `src/sono_gcc.rs` records this
boundary; other numerical operations and official-client behavior remain open
in the [conformance matrix](CONFORMANCE.md).

The live, versionless [Add](https://wiki.sonolus.com/engine-specs/functions/add),
[Multiply](https://wiki.sonolus.com/engine-specs/functions/multiply), and
[Divide](https://wiki.sonolus.com/engine-specs/functions/divide) pages were
checked on 2026-11-29. Their Return sections specify that variadic values are
combined from first to last. Native and browser dispatch use the shared
`src/watch_numeric.rs` folds for Add and Multiply and the shared
`src/runtime.rs::WatchVm::eval_function` fold for Divide. Focused tests cover
singleton negative zero for Add, order-sensitive IEEE-754 sequences for Add
and Multiply, and `(120 / 4) / 3 = 10` plus a single-value Divide call. This
does not establish historical Watch applicability or official-client parity,
so all three rows remain `PARTIAL` in the [conformance matrix](CONFORMANCE.md).
Test commands and platform results are recorded in
[`watch-variadic-arithmetic.json`](../artifacts/conformance/watch-variadic-arithmetic.json).

The pinned official [`Power` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/power.md)
(blob `8db6f590c32eab963dad9d1705537a28cf935d02`, checked 2026-12-05) declares
`value...` arguments and says values are exponentiated from first to last. The
shared `src/runtime.rs::WatchVm::eval_function` branch folds `powf` from the
first argument. `runtime::watch_power_tests` uses `(2^3)^2 = 64` to distinguish
the documented fold order from right association, checks one-value behavior,
records the current empty-input error, and verifies one evaluation per operand
in left-to-right order. It also records current IEEE results for zero, negative,
and overflowing inputs; the official source does not specify those cases. The
three tests passed on Windows and Ubuntu 24.04.5 WSL2 in native and browser
renderer-core host builds. The versionless source does not settle Watch or
historical applicability, minimum argument count, or official-client behavior;
see the [`Power` matrix row](CONFORMANCE.md) and
[`watch-power.json`](../artifacts/conformance/watch-power.json).

The live, versionless [Subtract page](https://wiki.sonolus.com/engine-specs/functions/subtract)
was checked on 2026-12-05. It declares `value...` arguments and says each
following value is subtracted from the first, in order. The shared Watch
evaluator implements that left fold and evaluates operands in argument order.
Three focused regressions pass on Windows and Ubuntu 24.04.5 WSL2 for both
native and browser renderer-core host tests. Zero-argument behavior, release
scope, exceptional values beyond the recorded runtime observations, and
official-client parity remain open. See the `Subtract` row in the
[conformance matrix](CONFORMANCE.md) and the machine record
[`watch-subtract.json`](../artifacts/conformance/watch-subtract.json).

The official [`Degree`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/degree.md)
source at commit `f36988c` (blob `cafbafdc3669335a158ad1036b9092017cf806ff`)
defines one Value argument and conversion from radians to degrees. The official
[`Radian`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/radian.md)
source at the same commit (blob `c16e84d8113e703e1cafa3a14c74db246cafbd7e`)
defines one Value argument and conversion from degrees to radians. These sources
do not establish historical Watch applicability. Shared Watch dispatch uses
the fixed-unary arity guard and Rust's `f64::to_degrees()`/`f64::to_radians()`
inside the f64 API containers; Watch inputs and returned values are rounded
through binary32. This describes the current implementation boundary, not
official-client math-library precision. Finite reference vectors, single
operand evaluation, exact unary arity, and current zero/non-finite observations
pass on Windows and Ubuntu 24.04.5 WSL2
for native and browser renderer-core host tests. The exceptional-value cases
record implementation behavior only. Official-client differential evidence
and release scope remain open; see the [matrix](CONFORMANCE.md) and
[`watch-angle-conversion.json`](../artifacts/conformance/watch-angle-conversion.json).

The official pinned [`Frac`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/frac.md)
source at commit `f36988c` (blob `46180b792bb458db1d088a52708c9586b5d350eb`)
specifies one Value argument and returns its fractional part. It does not define
whether a negative input has a positive or signed fractional result, or establish
historical Watch applicability. Shared dispatch enforces exactly one argument
and computes `value - value.trunc()`. Tests on Windows and Ubuntu 24.04.5 WSL2
cover positive, integer, and negative finite inputs, one-time operand evaluation,
and observed zero/non-finite behavior; the latter cases are not normative. The
official-client comparison remains open. See the [matrix](CONFORMANCE.md) and
[`watch-frac.json`](../artifacts/conformance/watch-frac.json).

The pinned official [`Sin`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/sin.md)
(blob `9395aa94bdc45e67570a615d9dfcaaf57d32e8d5`),
[`Cos`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/cos.md)
(blob `46dd3729b838c8ea92b4e7760d393831a3f1516f`), and
[`Tan`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/tan.md)
(blob `ecee46c47657fe5e8e46fa6dc9f8b2e5e25d7754`) sources at commit `f36988c`
each specify one Value argument and return the named trigonometric function of
that value. These descriptions do not explicitly identify the angle unit or
historical Watch applicability. The shared evaluator calls `f64::sin()`,
`f64::cos()`, and `f64::tan()`. Regression vectors record the current radian
interpretation; tests also verify single evaluation and record zero/non-finite
observations. The latter cases do not establish normative behavior. Official
client comparison and release scope remain open; see the [matrix](CONFORMANCE.md)
and [`watch-trigonometric.json`](../artifacts/conformance/watch-trigonometric.json).

The pinned official [`Cosh`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/cosh.md)
(blob `2f76b2c7e6a0d75440592216ae975c61a9117c74`),
[`Sinh`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/sinh.md)
(blob `954f30ad687b4adfe2754543e5ca083e701bbb28`), and
[`Tanh`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/tanh.md)
(blob `693f50e9500c5db492588984b680d5ffd118272c`) sources at commit `f36988c`
each specify one Value and return the named hyperbolic function of that value.
Shared dispatch uses `f64::cosh()`, `f64::sinh()`, and `f64::tanh()`. Tests
cover finite reference values, one-time evaluation, and current zero/non-finite
observations. These function pages are versionless and do not specify the
exceptional-value cases; release applicability and official-client comparison
remain open. See the [matrix](CONFORMANCE.md) and
[`watch-hyperbolic.json`](../artifacts/conformance/watch-hyperbolic.json).

The pinned official [`Arccos` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arccos.md)
(blob `94990a4fd89ae67f1a11c7bf23c3af7ce89472ef`, checked 2026-12-05)
lists one `value` argument and returns its arccos. The source does not state
angle units, branch range, input domain, exceptional-value behavior, Watch
applicability, or historical release scope. Shared
`src/runtime.rs::WatchVm::eval_function` routes the fixed-unary operation to
`f64::acos()`. `runtime::watch_arccos_tests` checks mathematically derived
principal-value vectors, one operand evaluation through a nested `DebugLog`,
and current NaN observations for out-of-domain and non-finite inputs. The
focused tests passed in native and browser renderer-core crates on Windows and
Ubuntu 24.04.5 WSL2. The standard radian/principal-branch vectors are test
references, not additional claims from the official page; official-client
comparison and release applicability remain open. See the [matrix](CONFORMANCE.md)
and [`watch-arccos.json`](../artifacts/conformance/watch-arccos.json).

The pinned official [`Arcsin` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arcsin.md)
(blob `9e51f90ed4d0d392444dfab73359395594547b00`, checked 2026-12-05)
lists one `value` argument and returns its arcsin. It does not state angle
units, branch range, input domain, exceptional-value behavior, Watch
applicability, or historical release scope. Shared
`src/runtime.rs::WatchVm::eval_function` routes the fixed-unary operation to
`f64::asin()`. `runtime::watch_arcsin_tests` checks mathematically derived
principal-value vectors, negative-zero output, one operand evaluation through
a nested `DebugLog`, and current NaN observations for out-of-domain and
non-finite inputs. The focused tests passed in native and browser renderer-core
crates on Windows and Ubuntu 24.04.5 WSL2. Standard radian/principal-branch
vectors are mathematical references rather than claims made by the official
page. Official-client comparison and release applicability remain open; see
the [matrix](CONFORMANCE.md) and
[`watch-arcsin.json`](../artifacts/conformance/watch-arcsin.json).

The pinned official [`Arctan` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arctan.md)
(blob `f2916d1792d3aaeecb34cf826e9a5cfb810cba03`, checked 2026-12-05) lists
one `value` argument and returns its arctan. The source does not state angle
units, branch range, exceptional-value behavior, Watch applicability, or
historical release scope. The pinned official `sonolus.js` Math augmentation
maps `Math.atan` to the Sonolus `Arctan` operation. ECMAScript 2026 section
21.3.2.6 provides the independent reference vectors used here: radians in
[-π/2, π/2], preservation of NaN and signed zero, and ±π/2 for ±infinity.
Shared `src/runtime.rs::WatchVm::eval_function` routes `Arctan` through
`f64::atan()`. `runtime::watch_trigonometric_tests` now checks principal-value
vectors, one operand evaluation, signed zero, infinities, and NaN. The focused
tests passed for native and browser renderer-core on Windows and Ubuntu 24.04.5
WSL2. Official Watch/version scope and official-client differential evidence
remain open; see the [matrix](CONFORMANCE.md) and
[`watch-arctan.json`](../artifacts/conformance/watch-arctan.json).

The pinned official [`Arctan2` source at `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/arctan2.md)
(blob `26cc857a4f2fb1909411056b81780420a57c3ab5`, checked 2026-12-05) lists
`y` then `x` and describes the result as the arctan of `y / x`; that short page
does not itself explain quadrant handling or exceptional values. The official
`sonolus.js` Math augmentation maps `Math.atan2` to `Arctan2`, supporting the
standard two-argument semantics. ECMAScript 2026 section 21.3.2.8 is the
independent reference for the radian range, y-then-x ordering, quadrant
selection, signed-zero axes, infinities, and NaN. Shared
`src/runtime.rs::WatchVm::eval_function` checks for exactly two arguments and
uses `y.atan2(x)`. Four shared tests cover axes/quadrants/signed zero,
infinite/NaN inputs, one-time left-to-right operand effects, and 0/1/3-argument
rejection; the existing native integration test covers ordinary quadrant and
axis vectors plus argument count. Focused shared tests passed in native and
browser renderer-core on Windows and Ubuntu 24.04.5 WSL2; the integration tests
passed on Windows. Watch/historical applicability and a direct official-client
differential remain open. See the [matrix](CONFORMANCE.md) and
[`watch-arctan2.json`](../artifacts/conformance/watch-arctan2.json).

### Random number functions

The pinned official [`Random` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/random.md)
(blob `7403ac65435f1f3b20071c7945fb1ae80ec33390`) specifies `min` and `max`
arguments and an inclusive `[min,max]` result. The pinned
[`RandomInteger` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/random-integer.md)
(blob `d226adbbdb1cee5cefefd30a77cf4698f827d0ba`) specifies an integer result
in `[min,max)`. Official runtime metadata at
[`Runtime/Functions.json`](https://github.com/Sonolus/runtime-metadata/blob/8da7fab2580701fdff82e10224f428db05add4bc/Runtime/Functions.json)
(blob `3f4d6644543d09cdf1d4b4dc5cde55972035c639) declares two item parameters
for both functions, `sideEffects=false`, `pure=false`, and `controlFlow=false`.
The official [Sonolus.js Math mapping](https://github.com/Sonolus/sonolus.js/blob/d4149899cf29278bfbbc8c121b5c61ffb58c425b/src/lib/augmentations/Math.ts)
(blob `22fd2fd22ef3ee011721da4dd3c54bf5b044e60d) maps `Math.randomFloat` and
`Math.randomInt` to these functions and implements `Math.random()` as
`Random(0,1)`.

The official [0.3.7 release notes](https://wiki.sonolus.com/release-notes/versions/0.3.7)
list both functions as newly added. This establishes release history but not
which engine/runtime modes exposed them. Static inspection of the Sonolus
Android 1.1.4 AArch64 client shows the Watch `RandomInteger` instruction
passing both Single bounds through `FCVTZS` to int32 before calling its random
context. The [Arm instruction reference](https://support.arm.com/documentation/dui0801/h/A64-Floating-point-Instructions/FCVTZS--scalar--integer-)
defines `FCVTZS` as rounding toward zero. This supports finite fractional-bound
conversion for that observed client path, but is not a live behavioral
comparison and does not establish the PRNG, seed, exceptional conversion
results, or earlier-version behavior. The inspection corpus is preserved under
`TestingSuite/Sonolus Inspection/1.1.4/`; its README prohibits copying or
adapting decompiled implementation, so only this high-level observation and
source hashes are recorded in [`watch-random.json`](../artifacts/conformance/watch-random.json).

Native Watch and browser renderer-core execution share
`src/runtime.rs::WatchVm::eval_function`. The current implementation requires
exactly two operands and emits a compatibility warning because its PRNG
sequence and seeding may differ from Sonolus. `Random` rejects non-finite or
reversed bounds, returns the value for equal bounds, and otherwise interpolates
a seeded SplitMix64 sample into the inclusive interval. `RandomInteger`
converts bounds through Single precision to int32 toward zero, then requires a
non-empty range and uses rejection sampling over `[min,max)`. This conversion
matches the static 1.1.4 Watch instruction path for finite fractional values.
The current rejection of non-finite and empty converted ranges is an
implementation policy, not verified client behavior. Five shared tests cover
same-seed repeatability, range boundaries, singleton ranges, ordered single
evaluation, malformed arity rejected before operand effects, Single-to-int32
conversion, and positive/negative fractional bounds. All 5/5 pass in Windows
native and renderer-core runs and Ubuntu 24.04.5 WSL2 native and renderer-core
runs. The function pages do not specify the PRNG, seeding, or invalid-range
behavior; the release note does not establish Watch applicability; and static
inspection is not a live client differential. Both rows remain `PARTIAL`. See
the [conformance matrix](CONFORMANCE.md) and
[`watch-random.json`](../artifacts/conformance/watch-random.json).

### Beat and time conversion

The pinned official Engine Specs pages at `Sonolus/wiki-engine-specs` commit
`f36988c` define one `beat` argument for `BeatToBPM` (blob
`8651c89615b10e370039f3b5dd61cec36231e5dc`), `BeatToStartingBeat` (blob
`97a1ca27f3ec970a59f59229bf6c6558dd7159e2`), `BeatToStartingTime` (blob
`36f74a758b0a1bcca602baebe6594d41d1244802`), and `BeatToTime` (blob
`818b42374787c6ac9d9bf6a005a07aaae4e85774`). They respectively return the
active BPM, its segment's starting beat, its starting time, and the time at the
requested beat. These pages are versionless and do not state pre-first-entry or
historical Watch behavior.

Shared `src/runtime.rs::WatchVm::eval_function` now applies exact unary arity
validation, closing a defect where these branches accepted extra operands and
silently ignored them. The `WatchContext` conversion helpers select BPM map
segments at change boundaries and integrate time using `60 / BPM` seconds per
beat. Five shared `watch_beat_time_conversion_tests` cover piecewise integration,
segment selection and anchors, one-time `DebugLog` evaluation, missing maps,
and missing/extra arguments. The focused tests pass in native and browser
renderer-core builds on Windows and Ubuntu 24.04.5 WSL2; the existing native
Watch-host BPM-boundary/timescale test passes on both platforms. The behavior
before the first BPM entry is recorded as observed implementation behavior, not
as an official requirement. These rows remain `PARTIAL` pending Watch and
historical scope plus official-client comparison; see the
[conformance matrix](CONFORMANCE.md) and
[`watch-beat-time-conversions.json`](../artifacts/conformance/watch-beat-time-conversions.json).

### Time-scale conversion

The pinned official Engine Specs pages at `Sonolus/wiki-engine-specs` commit
`f36988c` define one `time` argument for `TimeToScaledTime` (blob
`bb5729cccaa0f014fb3d0de6977c0445d0c6346f`), `TimeToStartingScaledTime`
(blob `38d0694d85ef43c0d405fdd3dbd05cc6ed08757c`), `TimeToStartingTime`
(blob `a300ed3ec5615056d4c21d75c318b8b3151d7c21`), and `TimeToTimeScale`
(blob `4caa7c61517ac4a45190bfd53f4e107d9a62184d`). They return, respectively,
the scaled time, the starting scaled time, the starting time, and the scale of
the active time-scale segment. These function pages are versionless. The
official [0.7.0 release notes](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/release-notes/versions/0.7.0.md)
(blob `639764cc25dcc9a1dbd80a635095d15d8a6dcc1e`) say time-scale functions
were added to engines in that release but do not establish behavior before it
or enumerate the individual functions.

The shared `src/runtime.rs::WatchVm::eval_function` now uses exact unary arity
validation for all four functions; previously those branches evaluated
argument zero while silently accepting extra operands. `VmContext` selects the
active scale change and uses the host's piecewise scaled-time map. Four
`watch_time_scale_conversion_tests` cover exact boundaries, positive and
negative segments, piecewise integration, starting anchors, once-only
`DebugLog` effects, and arity rejection before side effects. All four tests
pass in Windows native and browser renderer-core and Ubuntu 24.04.5 WSL2 native
and browser renderer-core builds.

These are synthetic maps injected directly into the VM. They do not verify
official client output. An additional end-to-end host suite now builds maps
from `LevelData` timing entities. The official, versionless [Engine Watch Data
Archetype](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data-archetype)
section `name` says `#BPM_CHANGE` must provide `#BEAT` and `#BPM`, and
`#TIMESCALE_CHANGE` must provide `#BEAT` and `#TIMESCALE`. The official
[Sonolus.js Play guide, chapter 20](https://wiki.sonolus.com/sonolus.js-guide/play/20)
shows these named fields serialized as level data; the [Preview guide,
chapter 10](https://wiki.sonolus.com/sonolus.js-guide/preview/10) declares both
imports as `Number`.

The shared host layer now validates those required numeric values before
generic import defaults are applied. It also centralizes BPM sorting,
beat-to-time conversion, and scale integration in `src/runtime.rs`; native
`src/watch_runtime.rs` and browser
`web/crates/renderer-core/src/upstream/watch_runtime.rs` both delegate to
those shared helpers. Three host integration tests build the maps from named
level entities with nonuniform BPM, negative and positive scale changes,
omitted Watch archetype declarations, and reordered explicit imports. They
also verify that missing or reference-valued required fields fail instead of
silently becoming zero. All 3 tests pass on Windows native, Windows browser
renderer-core, Ubuntu 24.04.5 WSL2 native, and Ubuntu 24.04.5 WSL2 browser
renderer-core.

The renderer currently defaults to scale `1` and time anchor `0` before the
first change, and anchors scaled time at zero; the official pages do not
specify these defaults, negative-time conventions, duplicate-change ordering,
non-finite inputs, or floating-point precision. Official-client output and
historical behavior are also unverified. All four function rows and the
timing-entity row remain `PARTIAL`. See the [conformance matrix](CONFORMANCE.md)
and
[`watch-time-scale-conversions.json`](../artifacts/conformance/watch-time-scale-conversions.json).

### Mutable Watch streams: `StreamSet`

The current official, versionless [`StreamSet` function page](https://wiki.sonolus.com/engine-specs/functions/stream-set), checked 2026-12-06, defines the arguments as `id`, `key`, and `value`, and specifies a return value of `0`. The official [0.9.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.9.0) say stream functions were added to engine runtime in that release. This establishes the documented signature from 0.9.0 onward, but does not describe the stream's representation or mutation edge cases.

Shared `src/runtime.rs::WatchVm::eval_function` currently requires exactly three arguments, converts `id` to an integer, rejects nonfinite `key`/`value`, and returns zero after mutation. It stores streams in sorted key order, replacing the value for an equal key; replay input and mutable output share the same store, and a one-million-entry limit is applied. Two tests verify the documented return and arity behavior, once-only operand effects, sorted insertion, equal-key replacement, and interpolation through `StreamGetValue`. They pass in Windows native and browser renderer-core and Ubuntu 24.04.5 WSL2 native and browser renderer-core.

The official function page does not specify duplicate-key handling, key ordering, the nonfinite-value domain, entry limits, evaluation order, concurrency, or whether replay input and callback mutation share state. These implementation details are not treated as normative. The runtime emits an approximate-compatibility warning for `StreamSet`; comparison with the official client and historical behavior before 0.9.0 remain outstanding, so the conformance row is `PARTIAL`. See the [conformance matrix](CONFORMANCE.md) and [`watch-stream-set.json`](../artifacts/conformance/watch-stream-set.json).

### Watch stream queries

The current, versionless official [`StreamHas`](https://wiki.sonolus.com/engine-specs/functions/stream-has), [`StreamGetValue`](https://wiki.sonolus.com/engine-specs/functions/stream-get-value), [`StreamGetPreviousKey`](https://wiki.sonolus.com/engine-specs/functions/stream-get-previous-key), and [`StreamGetNextKey`](https://wiki.sonolus.com/engine-specs/functions/stream-get-next-key) pages, checked 2026-12-06, specify the two arguments `id` and `key`. They define exact key existence; value lookup before, between, and after stream keys with `0` otherwise; and previous/next-key lookup with the query key returned when no previous/next key exists. The official [0.9.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.9.0) say stream functions entered the engine runtime in that release.

Shared `src/runtime.rs::WatchVm::eval_function` checks for exactly two operands before evaluation. It reads stream data stored under `(id, 0)`, checks `StreamHas` by floating-point equality, linearly interpolates `StreamGetValue` between neighboring keys and clamps to endpoint values outside the range, and finds previous/next keys using strict `<`/`>` comparisons, returning the queried key if no match exists. The shared test covers present/missing keys, value lookup before/between/after and for a missing stream, previous/next before/between/after, once-only operand effects, and malformed arity before nested effects. It passes in Windows native and browser renderer-core and Ubuntu 24.04.5 WSL2 native and browser renderer-core.

The source pages do not define exact-key selection for previous/next lookup, floating-point corner cases, missing-stream key lookup beyond the return fallback, or concurrency. Static inspection of the archived Android 1.1.4 ARM64 instructions shows `StreamGetValue` directly returns a stored value at an exact key, uses first/last values outside the range, returns zero for an empty stream, and interpolates between keys. The previous-key path selects lower-bound index minus one; the next-key path selects floor index plus one. Both return the query key when the selected neighbor is outside the stream, establishing strict exact-key comparisons in this client build. Shared tests now check exact first/interior/last values and neighbors in both renderers. This is static evidence, not a live differential, and does not establish other client versions. Official-client differential testing, numeric corner cases, and historical applicability remain open, so all four matrix rows are `PARTIAL`. See the [conformance matrix](CONFORMANCE.md), [`watch-stream-queries.json`](../artifacts/conformance/watch-stream-queries.json), and preserved [StreamGetValue](../artifacts/conformance/watch-stream-getvalue-native-disassembly.txt) and [neighbor-key disassemblies](../artifacts/conformance/watch-stream-neighbor-keys-native-disassembly.txt).

### Block and Break

The pinned official [`Block`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/block.md)
(blob `47af119f1a1bfc059b91023efea8fc942449c6a0`) page defines a single body
and returns its result or a value supplied by `Break`. The pinned
[`Break`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/break.md)
(blob `40b8afca1ed4ec4f7d7010b4d5b4526d3629f7df`) page defines a `count` and a
`value`; it does not return normally, but terminates that many execution blocks
with the value. Both pages are versionless.

Regression tests exposed two defects: `Block` leaked its active depth when its
body failed, and a value-returning Break marker allowed a caller such as `Set`
to commit after evaluating the marker. Shared `src/runtime.rs` now propagates a
private unwind error through callers, allowing only the target `Block`, `While`,
or `DoWhile` to consume it. This prevents later operand evaluation and side
effects and ensures scope depth is restored on both ordinary errors and
unwinding. Eight focused tests pass in native and browser renderer-core builds on
Windows and Ubuntu 24.04.5 WSL2, including Break unwinding through `JumpLoop` and restoring its loop trace; existing native Block/loop-break integration
tests pass on Windows. Invalid-count rules, official-client comparison, and
Watch/historical version applicability remain open, so the matrix entries are
`PARTIAL`. See the [conformance matrix](CONFORMANCE.md) and
[`watch-block-break.json`](../artifacts/conformance/watch-block-break.json).

The official [`Mod` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/mod.md)
defines a left-to-right modulus fold but does not give its numeric formula; the
Sonolus [0.6.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.6.0)
say `Mod` changed to mathematical modulo. The
official [`Rem` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/rem.md)
defines a left-to-right remainder fold, and the [0.7.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.7.0)
record its addition. The native and browser VMs now call the same `src/watch_numeric.rs`
helpers. Regressions cover `-7 Mod 3 = 2`, `-7 Rem 3 = -1`, and
`1 Mod 10^308 = 1`; the last case prevents precision loss from adding the modulus
to a small positive remainder. This remains `PARTIAL`: the function pages do not settle
negative-divisor conventions, zero-divisor effects, complete exceptional-value
behavior, release applicability to each engine fixture, or official-client
parity. The shared implementation and exact test runs are in the
[conformance matrix](CONFORMANCE.md).

### Control-flow evaluation

The live, versionless [If](https://wiki.sonolus.com/engine-specs/functions/if)
page defines a test, consequent, and alternate; its Return section selects the
consequent for a truthy test and the alternate otherwise. The live [Control
Flow Functions](https://wiki.sonolus.com/engine-specs/function-optimizations/control-flow-functions)
guide says these functions conditionally execute arguments. The live, versionless
[And](https://wiki.sonolus.com/engine-specs/functions/and) Return section says
to return the last value when every value is nonzero, otherwise `0`. The
versionless [DoWhile](https://wiki.sonolus.com/engine-specs/functions/do-while)
page lists body and test arguments, says to repeatedly execute the body while
the test is truthy, and specifies a return value of `0`. These pages were checked
on 2026-11-29 and do not pin the behavior to a Sonolus release. The official
pinned [`Or` source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/or.md)
at commit `f36988c` (file blob `b48a92ea15c3a226cf8b6b5621cab90c0bc07fc`)
defines logical or as returning the first nonzero value, or `0` if none exists.

Native and browser Watch execution share `src/runtime.rs::WatchVm::eval_function`.
It evaluates `If`'s test and selected branch only, evaluates `And` values in
order until the first zero, returns from `Or` at the first nonzero argument, and
runs a `DoWhile` body before its test until that test is zero. For `While`, the
pinned official [`while.md` source at commit `f36988c`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/while.md)
defines arguments `test`, then `body`, repeated execution while `test` is
truthy, and normal return `0`. The 0.7.0 release notes at
[`Sonolus/wiki` commit `3d321ef`](https://github.com/Sonolus/wiki/blob/3d321effae9990c758634552655a87bf52aa8cf8/src/en/release-notes/versions/0.7.0.md)
say the function changed to a single body argument. The function page and
optimization example agree on the two-child form, but the exact version when
that form was reintroduced and its historical client mapping are not established.
The shared implementation retains the one-body-until-`Break` form and now
implements the documented two-child normal return of `0`; Break unwinding
continues to propagate its supplied value through the target loop.
The `runtime::watch_control_flow_tests` regressions run a `DebugPause` in
selected and unselected `If` branches, verify that only the selected side effect
occurs for both test values, check that a zero stops later `And` arguments,
verify the documented `And` return, check that `Or` returns the first nonzero
argument without evaluating a later side effect, and show that `DoWhile` logs
the body-updated value, repeats while truthy, and returns `0`. Three added
While tests verify one-body repetition through `Break` with the Break value
preserved, two-child pre-test evaluation with normal return `0`, two-child Break
value propagation, and rejection of zero/three children before operand
effects. The complete focused group passes 9/9 in native and browser
renderer-core builds on Windows and Ubuntu 24.04.5 LTS under WSL2. This verifies
only the covered cases and does not
establish official-client parity. A previous v1.1.4 fixture crash is invalid
While evidence because the fixture also contained malformed one-child While
and zero-child Break calls; regenerated reduced probes remain unrun against the
client. Exact historical applicability, Break interactions, truthiness edge
cases, and the other control-flow functions
remain open; see the [`If`, `And`, `Or`, `DoWhile`, and `While` matrix
rows](CONFORMANCE.md), [`watch-while.json`](../artifacts/conformance/watch-while.json),
and the [legacy fixture correction](../artifacts/real-sonolus-oracles/watch-runtime-blockers/legacy-while/RESULT.md).

### Execute and Execute0

The live, versionless official [Execute](https://wiki.sonolus.com/engine-specs/functions/execute)
and [Execute0](https://wiki.sonolus.com/engine-specs/functions/execute0) pages,
checked 2026-12-05, each list variadic `value...` arguments. Execute returns its
last value; Execute0 returns `0`. The official [0.6.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.6.0)
say Execute0 was removed, but do not specify when it was introduced or the last
engine version that used it.

Both functions dispatch through shared `src/runtime.rs::WatchVm::eval_function`;
`src/sono_gcc.rs` keeps `Execute0` as a VM cut so native optimization cannot
drop its argument evaluation or bypass the shared implementation.
Execute evaluates arguments once in order and returns the last result;
Execute0 now evaluates arguments once in order and returns `0`. A Break
unwinds through either operation before subsequent arguments run. Four shared
regressions cover ordered one-time DebugLog effects, Execute's last-value
return, Execute0's zero and multiple-argument cases, zero-argument Execute0,
and Break stopping later argument side effects. All four pass in native and
browser renderer-core tests on Windows and Ubuntu 24.04.5 LTS under WSL2.

The pages specify the result contracts but not argument evaluation order or
frequency. The implementation follows the renderer's ordered graph evaluation;
that behavior has not been compared with an official client. Execute0 remains
available as an unversioned backward-compatibility operation rather than being
gated by engine version. Historical engine support and actual fixture needs
remain unverified, so both matrix rows are `PARTIAL`. See the
[conformance matrix](CONFORMANCE.md) and
[`watch-execute-family.json`](../artifacts/conformance/watch-execute-family.json).

### ExportValue

The live, versionless [ExportValue](https://wiki.sonolus.com/engine-specs/functions/export-value)
page, checked 2026-12-06, lists `index` and `value` arguments and a return
value of `0`. The official [Engine Play Data Archetype](https://wiki.sonolus.com/engine-specs/resources/engine-play-data-archetype)
page says its `exports` are written into replay. The official [Engine Watch
Data Archetype](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data-archetype)
page describes imports from level data and the replay-specific `#JUDGMENT` and
`#ACCURACY` imports. The [0.8.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.8.0)
say replay was added, but they do not identify `ExportValue` or its exact
introduction version. The current official [Engine Specs overview](https://wiki.sonolus.com/engine-specs/overview)
describes Play Data and Watch Data as distinct mode data. The official
[Sonolus.js replay guide](https://wiki.sonolus.com/sonolus.js-guide/watch/10)
shows Watch callbacks importing replay-provided judgment/accuracy data; it does
not show `ExportValue` in Watch. These versionless schemas and examples support
the separation between Play export production and Watch replay consumption,
but they do not explicitly declare the function invalid or inapplicable inside
a Watch graph, nor establish that rule for a versioned engine release.
The corresponding local Watch data models now omit the unused typed `exports`
field; paired schema regressions pass in Windows and Ubuntu 24.04.5 WSL2 for
both the native and browser renderer-core parsers. These tests establish local
schema alignment only, not the official client's behavior for a raw Watch node.

The official [`sonolus.js-compiler` 1.8.5 Play Archetype](https://github.com/Sonolus/sonolus.js-compiler/blob/9840015f023fc677db9e6afc0c71e3173b9eb218/src/lib/play/Archetype.ts)
at commit `9840015` (file blob `b68d104c86c00811e4cf8db2e0d921eb65a0a586`)
implements `defineExport` by adding export names to Play archetype data and
emitting `native.ExportValue(index, value)`. The same compiler's
[Watch Archetype](https://github.com/Sonolus/sonolus.js-compiler/blob/9840015f023fc677db9e6afc0c71e3173b9eb218/src/lib/watch/Archetype.ts)
(blob `648d5873715e2c708a30f7f59f12c8a849f4d7ac`) exposes imports but no
`defineExport`. The pinned [`sonolus-core` Play schema](https://github.com/Sonolus/sonolus-core/blob/eda5e608708135b08df677a1438bb962d4f5e240/src/common/core/engine/playData/archetype.ts)
(blob `f8ac114797d6f48adddeffce8b6865552fec2003`) has an `exports` field; its
[Watch schema](https://github.com/Sonolus/sonolus-core/blob/eda5e608708135b08df677a1438bb962d4f5e240/src/common/core/engine/watchData/archetype.ts)
(blob `ffb6414bce0540754e3b95b1a9e5f9c1cf38b12b`) does not. However, the
compiler's [shared low-level native type](https://github.com/Sonolus/sonolus.js-compiler/blob/9840015f023fc677db9e6afc0c71e3173b9eb218/src/lib/shared/native.ts)
(blob `bd57fffc8bfa33f56d83f69772d8d1878ebaa2db`) includes `ExportValue`, and
the Watch barrel re-exports that native object. A Watch author can therefore
emit a raw node even though the supported high-level export API is Play-only.
The official core commit that added `ExportValue` to the shared runtime
function catalog is [pinned here](https://github.com/Sonolus/sonolus-core/commit/d07dca4a2300629e1ab49a431265a3b05d142596)
(2024-01-14); this dates the catalog entry, not the operation's mode behavior.

Sono-Renderer executes Watch Data and does not execute Engine Play Data.
`ExportValue` is absent from `src/runtime.rs::WatchVm::eval_function` and
`watch_operation_implementation` reports it as `Unknown`. The official pages
establish the play-data export/replay and watch-data import relationship, but
none specifies what a raw `ExportValue` node does in Watch. The Play-side
declaration and replay schema are established, but the raw Watch operation and
historical client behavior are not. Its matrix status is `PARTIAL`: do not
invent a no-op or a Play-to-replay-to-Watch path. Test a controlled raw Watch
node against an official client, then implement its observed/documented
behavior or close its Watch scope with authoritative evidence. The audit does
not treat a `0` return alone as complete semantics. See the [conformance matrix](CONFORMANCE.md) and
[`watch-export-value.json`](../artifacts/conformance/watch-export-value.json).

### Resource availability checks

The live, versionless [HasEffectClip](https://wiki.sonolus.com/engine-specs/functions/has-effect-clip),
[HasParticleEffect](https://wiki.sonolus.com/engine-specs/functions/has-particle-effect),
and [HasSkinSprite](https://wiki.sonolus.com/engine-specs/functions/has-skin-sprite)
pages were checked on 2026-12-05. Each lists one resource identifier and
returns `1` when that resource is available or `0` otherwise. The shared
`src/runtime.rs::WatchVm::eval_function` branch now enforces one argument,
evaluates its ID expression once, and checks the corresponding effect-clip,
particle-effect, or skin-sprite IDs bound in `VmContext`. Regressions verify
available and absent IDs, ID-expression side effects, and missing/extra
argument rejection. The resource test passes 1/1 and the shared unary arity
suite passes 4/4 in Windows native, Windows browser renderer-core, Ubuntu
24.04.5 WSL2 native, and Ubuntu browser renderer-core.

These pages do not pin their behavior to an engine version, define fractional
or non-finite identifier conversion, or establish official-client parity.
Their matrix rows remain `PARTIAL`; see the
[conformance matrix](CONFORMANCE.md) and
[`watch-resource-availability.json`](../artifacts/conformance/watch-resource-availability.json).

### Direct increment and decrement functions

The live, versionless [`IncrementPost`](https://wiki.sonolus.com/engine-specs/functions/increment-post)
and [`IncrementPre`](https://wiki.sonolus.com/engine-specs/functions/increment-pre)
pages were checked on 2026-12-06. Both take a block identifier and index and
increment the value by one; Post returns the updated value and Pre returns the
value before the update. Pinned official [`DecrementPost`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/decrement-post.md)
and [`DecrementPre`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/decrement-pre.md)
sources at commit `f36988c` (blobs `48d0cccc` and `168c9ad5`), fetched on
2026-12-06, specify the same `id`, `index` pair, decrement by one, and Post/Pre
return rules. The official [0.7.0 release notes](https://wiki.sonolus.com/release-notes/versions/0.7.0)
state that increment and decrement functions were added to engines. These
function pages are versionless, so the release notes establish family presence
by 0.7.0 but not historical client behavior or Watch applicability.

The shared `src/runtime.rs::WatchVm::eval_function` now enforces exact fixed
arity for all twelve direct, pointed, and shifted counter variants before
evaluating operands. The direct four evaluate block then index once, mutate
only the addressed cell by one, and select the before/after result according
to Pre/Post. Three shared tests cover direct return/storage behavior, ordered
single evaluation, and missing/extra operand rejection across all twelve
variants. They pass in Windows native and browser renderer-core builds and
Ubuntu 24.04.5 WSL2 native and browser renderer-core builds. The direct
increment pages do not define invalid-address conversion, lifecycle write
permissions, exceptional numeric behavior, or official-client behavior; the
decrement page text and historical Watch applicability also remain open.
These rows therefore remain `PARTIAL`; see the [conformance matrix](CONFORMANCE.md)
and [`watch-counter-direct.json`](../artifacts/conformance/watch-counter-direct.json).

### Linear interpolation

The live [Lerp](https://wiki.sonolus.com/engine-specs/functions/lerp) page and
pinned official [`lerp.md`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/lerp.md)
source at commit `f36988c` (blob `a45613b4`) were checked on 2026-12-06. They
define `x` as minimum, `y` as maximum, and `s` as the interpolation value. The
pinned [`LerpClamped`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/lerp-clamped.md)
source (blob `79f0a71e`) defines the same interpolation with `s` clamped. The
official `Sonolus/runtime-metadata` function table at commit `8da7fab` confirms
both have exactly three parameters and are pure, side-effect-free,
non-control-flow operations.

The shared `WatchVm::eval_function` requires exactly three arguments before it
evaluates them, computes `x + (y - x) * s`, and clamps `s` to `[0,1]` for
`LerpClamped`. Tests cover endpoints, interior points, extrapolation or clamp
limits, left-to-right single evaluation, and malformed arity without operand
side effects. All three tests pass in Windows native/browser renderer-core and
Ubuntu 24.04.5 WSL2 native/browser renderer-core builds. The specification is
versionless and does not define exceptional numeric cases; Watch applicability
and official-client differential behavior remain open, so both rows remain
`PARTIAL`. See the [conformance matrix](CONFORMANCE.md) and
[`watch-interpolation.json`](../artifacts/conformance/watch-interpolation.json).

### Inverse linear interpolation

Pinned official [`Unlerp`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/unlerp.md)
and [`UnlerpClamped`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/unlerp-clamped.md)
sources at `Sonolus/wiki-engine-specs` commit `f36988c` (blobs
`2a536940ba483b1d9a5ed6f8f44cc47c626dd67e` and
`4b1193194d57b01fd2be6f46beb2a29f6fe709e5`) define minimum `a`, maximum
`b`, value `x`, and inverse linear interpolation, optionally clamped. The
official `Sonolus/runtime-metadata` function table at commit `8da7fab` and
blob `3f4d6644543d09cdf1d4b4dc5cde55972035c639` confirms the exact three
parameters and classifies the functions as pure, without side effects or
control flow. The source pages are versionless and do not establish historical
Watch applicability.

The shared `src/runtime.rs::WatchVm::eval_function` computes `(x-a)/(b-a)`;
`UnlerpClamped` clamps this normalized result to `[0,1]`. Both now reject
non-three-argument calls before operand evaluation. Three tests cover endpoints,
interior values, out-of-range extrapolation and clamping, descending bounds,
single left-to-right evaluation of each argument, and malformed arity without
side effects. All three pass in Windows native/browser renderer-core and Ubuntu
24.04.5 WSL2 native/browser renderer-core runs.

The official client has not been differentially tested, and degenerate bounds,
non-finite values, and exact clamping edge behavior are not described by the
source. Historical Watch/version scope is unresolved, so both rows remain
`PARTIAL`. See the [conformance matrix](CONFORMANCE.md) and
[`watch-unlerp.json`](../artifacts/conformance/watch-unlerp.json).

### Range remapping

The pinned official [`Remap`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/remap.md)
source at `Sonolus/wiki-engine-specs` commit `f36988c` (blob
`a22ffff8359211536e7e82a335f6b1abe82a67f4`) defines the five arguments
`a`, `b`, `c`, `d`, and `x`, and describes mapping `x` from one range to
another. The pinned [`RemapClamped`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/remap-clamped.md)
source (blob `7d455d78f89012674892beeb2fd762f99c51c6d6`) specifies the same
five arguments and a clamped mapping. The official
[`Runtime/Functions.json`](https://github.com/Sonolus/runtime-metadata/blob/8da7fab2580701fdff82e10224f428db05add4bc/Runtime/Functions.json)
at `Sonolus/runtime-metadata` commit `8da7fab` (blob
`3f4d6644543d09cdf1d4b4dc5cde55972035c639`) confirms five fixed parameters
and classifies both operations as pure, without side effects or control flow.
These versionless sources do not establish historical Watch applicability.

`src/runtime.rs::WatchVm::eval_function` calculates the normalized position
`t = (x - a) / (b - a)` and the target value `c + (d - c) * t`; the clamped
variant bounds `t` to `[0,1]`. The runtime now rejects any arity other than
five before evaluating operands. Three shared tests verify ordinary mapping,
unbounded extrapolation, clamping, descending input ranges, reversed target
ranges, one-time left-to-right operand evaluation, and no operand effects for
malformed arity. All three pass in Windows native, Windows browser
renderer-core, Ubuntu 24.04.5 WSL2 native, and Ubuntu 24.04.5 WSL2 browser
renderer-core runs.

The function pages state the mapping intent, not degenerate input-range,
non-finite, or exact clamping edge behavior. The formula and normalized
clamping are mathematically derived from that intent; the official client has
not been differentially tested. Watch/version scope also remains unresolved,
so both rows stay `PARTIAL`. See the [conformance matrix](CONFORMANCE.md) and
[`watch-remap.json`](../artifacts/conformance/watch-remap.json).

### JumpLoop

The pinned official [`JumpLoop` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/jump-loop.md) (commit `f36988c`, blob `da021f185de2ae8a9b87ff2e0c82c6f1cc6bb407`, checked 2026-12-05) says to execute branch 0, then follow each execution result as the next branch, stop after executing the last branch, and return its result; a missing branch returns `0`. The official 0.5.11 release notes (commit `3d321effae9990c758634552655a87bf52aa8cf8`, blob `88d2ea86b37643929ee52dd1e32a0517ace28ded`) identify this as the release that added `JumpLoop`.

The shared `src/runtime.rs::WatchVm::eval_function` used to reject a fractional selector with an integer-conversion error, contrary to the documented missing-branch fallback. It now returns `0` when a selector is fractional, non-finite, negative, or outside the branch list. A shared regression verifies fractional, NaN, positive infinity, and negative infinity selectors all return `0` without evaluating another branch. It passes in Windows native and renderer-core and Ubuntu 24.04.5 WSL2 native and renderer-core; existing nested branch routing and Watch integration regressions pass on Windows. Fractional fallback is interpreted from the documented no-matching-branch rule; exceptional-value behavior, client comparison, and historical fixture applicability remain open, so `JumpLoop` remains `PARTIAL` in the [conformance matrix](CONFORMANCE.md). See [`watch-jump-loop.json`](../artifacts/conformance/watch-jump-loop.json).

### Judge and JudgeSimple

The pinned official [`Judge` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/judge.md) (commit `f36988c`, blob `b7670c65648ed0cdc054f964472e9018e484713e`, checked 2026-12-05) documents `source`, `target`, and minimum/maximum distances for Perfect, Great, and Good; it returns `1`, `2`, `3`, or `0` when no grade applies. The pinned official [`JudgeSimple` page](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/judge-simple.md) (blob `285339d5555f438c982e8fe7247f894d981684bf`) has symmetric maximum windows and explicitly defines itself as `Judge(source, target, -maxPerfect, maxPerfect, -maxGreat, maxGreat, -maxGood, maxGood)`. The official `Runtime/Functions.json` metadata confirms fixed parameters and classifies both functions as pure, without side effects or control flow. Both function pages are versionless. Their text is also present in the official `Sonolus/wiki` tree at commit `3d321effae9990c758634552655a87bf52aa8cf8`, the commit containing the 0.5.11 release note; this confirms documented presence by that wiki revision, not the functions' introduction date or client availability.

Neither operation was implemented in the shared Watch evaluator. A test-first run reproduced `unsupported Watch function Judge` and `unsupported Watch function JudgeSimple`. `src/runtime.rs::WatchVm::eval_function` now supports both, requires the documented exact argument count, evaluates each argument once from left to right, compares `source - target` against the configured ranges, checks Perfect before Great before Good, and maps `JudgeSimple` to the documented symmetric ranges. Four focused regressions cover the documented grade results, symmetric equivalence, edge values, single ordered argument evaluation, and missing/extra argument rejection. All four passed in native Windows, Windows renderer-core, Ubuntu 24.04.5 WSL2 native, and Ubuntu renderer-core.

The official pages do not specify whether boundaries are inclusive, the sign convention for asymmetric `source`/`target` timing differences, priority for overlapping grade ranges, malformed ranges, exceptional numeric inputs, or historical client applicability. The implementation currently interprets ranges as inclusive and distance as `source - target`; these are explicit implementation interpretations, not confirmed official-client behavior. No official-client differential is available yet, so both rows remain `PARTIAL`. See [`watch-judgment.json`](../artifacts/conformance/watch-judgment.json).

### Switch family

The live, versionless official pages for [Switch](https://wiki.sonolus.com/engine-specs/functions/switch), [SwitchInteger](https://wiki.sonolus.com/engine-specs/functions/switch-integer), [SwitchIntegerWithDefault](https://wiki.sonolus.com/engine-specs/functions/switch-integer-with-default), and [SwitchWithDefault](https://wiki.sonolus.com/engine-specs/functions/switch-with-default) were checked on 2026-12-05. They define explicit test/consequent matching or zero-indexed branch selection, plus either a zero result or final default when unmatched. The official [0.5.3 release notes](https://wiki.sonolus.com/release-notes/versions/0.5.3) say all four functions changed to return the executed branch; the pages do not spell out the earlier return contract.

Shared `src/runtime.rs::WatchVm::eval_function` implements the current pages. New regressions exercise explicit test ordering, first-match selection, selected consequent evaluation, indexed exact/fractional matching, default and no-default fallbacks, side effects, and malformed shapes. All three shared tests pass in native renderer and browser renderer-core builds on Windows and Ubuntu 24.04.5 WSL2. Six existing native integration tests pass on Windows and WSL2. The pages do not define whether tests are evaluated left to right exactly once or whether unselected expressions must stay lazy; these behaviors are verified only for this renderer, not against the official client. Exceptional values, exact pre-0.5.3 behavior, historical fixture applicability, and client differentials remain open. The four matrix entries therefore remain `PARTIAL`. See the [machine-readable Switch evidence](../artifacts/conformance/watch-switch-family.json).
The live, versionless [Floor](https://wiki.sonolus.com/engine-specs/functions/floor),
[Ceil](https://wiki.sonolus.com/engine-specs/functions/ceil), and
[Round](https://wiki.sonolus.com/engine-specs/functions/round) pages were checked
on 2026-12-05 (the earlier Floor/Ceil audit was checked on 2026-11-29). The
Round **Arguments** section declares one Value and its **Return** section says
nearest integer. Neither states exact-halfway behavior or a release version.
Their versioned source paths are linked at pinned
[`wiki-engine-specs` commit `f36988c`](https://github.com/Sonolus/wiki-engine-specs/tree/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions).
Floor and Ceil define integer bounds; Round defines a nearest integer but does
not specify how exact halfway values are resolved. Native and browser Watch
VMs now call common helpers in `src/watch_numeric.rs`, and focused negative and
positive non-tie tests pass. A shared side-effect probe also verifies that the
Round operand is evaluated once. The runtime currently inherits Rust
`f64::round` for ties; this is an implementation choice, not an established
Sonolus rule. Halfway, non-finite, version-specific, and official-client
behavior remain open, so these function rows remain `PARTIAL` in the
[matrix](CONFORMANCE.md). See the machine-readable [Round evidence](../artifacts/conformance/watch-rounding.json).
The pinned [`Trunc` source at blob `82094ae7`](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/trunc.md)
defines the result as the integer part, without stating how negative fractional
values are directed. Native and browser VMs now share `src/watch_numeric.rs::trunc`
and test positive and negative fractions. Interpreting the integer part as
truncation toward zero for negative values remains an inference pending official
client evidence; the `Trunc` row is also `PARTIAL`.

The Watch block specification defines memory blocks as the communication
surface between Sonolus and engines and describes read/write access by callback.
The ROM block is read-only engine data. The official pack layout calls the
engine source file `rom` (with optional `.bin` or `.srl` suffix). For
cross-platform compatibility, the loaders also accept case variants and
path-prefixed ZIP members consistently across Windows, Linux, and browser
paths; this compatibility rule is separate from the canonical pack spelling.

On 2026-12-06, the official [Engine ROM resource schema](https://wiki.sonolus.com/engine-specs/resources/engine-rom)
and [binary resource GZip rule](https://wiki.sonolus.com/custom-server-specs/misc/resources)
were checked: Engine ROM is a GZip-compressed list of IEEE-754 single-precision
values in little-endian byte order. `src/formats.rs::decode_payload` and the
browser package loader decompress GZip payloads; `src/watch_runtime.rs` and
`web/crates/renderer-core/src/upstream/watch_runtime.rs::bind_engine_rom`
decode four-byte values, while `src/runtime.rs` serves block `3000` reads and
rejects writes. Synthetic archive and binding regressions pass in native and
browser-core test builds, including negative zero, infinities, NaN, and
rejection of incomplete 32-bit values. The actual ignored
`TestingSuite/Broken/HoloDreams+.zip` was inspected without modification:
its exact uppercase `ROM` member is 11,956 bytes after ZIP extraction, GZip
decompresses it to 53,424 bytes (13,356 floats), and the first three values are
NaN, positive infinity, and negative infinity. The normal `inspect-engine`
command also loads the package successfully. This verifies the resource
envelope and numeric encoding, not HoloDreams callback/runtime parity or
official-client behavior; Engine ROM remains `PARTIAL` in the
[conformance matrix](CONFORMANCE.md). Machine evidence:
[`engine-rom-holodreams-20261206.json`](../artifacts/conformance/engine-rom-holodreams-20261206.json).

The live, versionless [Copy](https://wiki.sonolus.com/engine-specs/functions/copy)
page's Arguments, Return, and Remarks sections were checked on 2026-11-29. They
define copying a block range, returning `0`, and preserving correct results
when source and destination ranges overlap; the page does not identify a
Sonolus version. `src/runtime.rs::WatchVm::eval_function` snapshots the full
source range before writing. A shared regression checks overlapping copies in
both directions and the return value in native and browser builds on Windows
and Ubuntu 24.04.5 WSL2. The native integration regression additionally checks
distinct blocks, zero count, and the Next SEKAI cursor-shift case on Windows and
WSL2. These results cover documented inputs, not official-client parity,
historical applicability, invalid/out-of-range behavior, or argument side-effect
ordering; Copy remains
`PARTIAL` in the [conformance matrix](CONFORMANCE.md).

The current official Watch block write table now has an explicit per-block
entry in [the conformance matrix](CONFORMANCE.md#watch-block-write-access).
The shared `src/watch_block_policy.rs::watch_block_write_allowed` module
enforces those callback permissions before either the native or browser VM can
modify its memory overlay. A unit test checks all 29 listed blocks across all
eight lifecycle stages in each crate that includes the module. The live,
versionless [official `Set` page](https://wiki.sonolus.com/engine-specs/functions/set)
says the function returns its `value`; it does not specify the side effects of
a lifecycle-denied write. The Sonolus v1.1.5 ARM64 static implementation at
`Instructions.Set.Execute` (`0x2d8a5b8`) requests `GetBlockWritableRange`, skips
`BlockWrite` when the requested slot is outside that range, and returns the
input value on that no-write path. Native and browser VMs follow this behavior;
the all-block/all-stage regression checks the returned value and unchanged
destination for denied writes. This remains `PARTIAL` because the evidence is
static and has not been compared with a live official client. A
relocation-applied inspection of the saved Sonolus Android 1.1.4 ARM64 binary
traces Watch `Set.Interpret` at ELF VA `0x2d34fb8` through
`LevelWatchContext.CanOptimizeBlockWrite` at `0x250105c`. The false guard
branches to the common epilogue before the specialized path, where the code
sets `W0` to zero. Because the managed method is declared `void`, the meaning of
that native value and whether a generic interpreter fallback follows remain
unresolved.

The same trace shows `CanOptimizeBlockWrite` consulting selected writable flag
bytes among context offsets 856–873. `GetBlockWritableRange` returns zero for a
selected block when its corresponding flag is unset. The Watch `Set` helper at
`0x2bc7044` checks for a negative index or an index outside that range; those
paths return `0.0` before the indirect `BlockWrite` call, while an in-range
index reaches that call. The `EarlyPreparationJob` and `PreprocessJob`
constructors initialize the writable-flag region, while `UpdateSequentialJob`
explicitly sets offsets 857–859, 862, and 868. The property metadata maps these
to Runtime Skin Transform, Runtime Particle Transform, Runtime Background,
Level Memory, and Entity Shared Memory, which are all marked writable during
`updateSequential` by the current official table. That constructor first copies
a context object, so this assignment does not establish the values inherited
by the other flags or account for other writable blocks such as Entity Memory
and Entity Input. A Cpp2IL cross-reference of the `LevelWatchContext` getters
and setters now maps all 18 writable properties at offsets 856-873. The
`CanOptimizeBlockWrite` body reads 13 of those offsets and excludes the five
fields explicitly set by `UpdateSequentialJob`. The early-preparation and
preprocess job stores set offsets 856-871 to one but do not initialize 872 or
873 in those store sequences. This narrows the native field-layout evidence;
it does not identify inherited values at each callback. The trace has not yet
mapped every denied block/callback pair in the official table. The separate exception-construction
branch in `LevelWatchContext.BlockWrite` is not evidence that a
lifecycle-denied `Set` throws. A separate `Instructions.Set.Execute` trace
shows a call to `GetBlockWritableRange`, conditional `BlockWrite` dispatch, and
return of the input value on the no-write branch. This narrows the return-value
evidence but does not prove that the interpreter's lifecycle-denied path uses
that branch. No live official-client differential has been run, so denied-write
side effects remain unresolved. The live Engine Specs
pages do not pin these rules to a Sonolus release, so historical version
applicability also remains open. See
[`watch-block-write-access.json`](../artifacts/conformance/watch-block-write-access.json).

### `AddLifeScheduled` emits a scheduled-life event; gameplay consumption remains open

The live, versionless [official `AddLifeScheduled` page](https://wiki.sonolus.com/engine-specs/functions/add-life-scheduled), checked 2026-12-06, specifies arguments `(value, time)`, return value `0`, and permits calls only during `preprocess` in Play and Watch modes. The [Watch Level Life page](https://wiki.sonolus.com/engine-specs/watch-blocks/level-life) documents its six configuration values but does not describe the scheduled-life state, how time seeking applies pending additions, or how the operation interacts with Watch results.

The shared evaluator now checks the documented two-argument arity before evaluating operands, permits the function only in Watch preprocessing, evaluates `value` then `time` once, emits a `ScheduledLifeChange { value, time, requested_at }` event, and returns `0`. The Watch runtime retains the emitted event list in frame reports across later frames and backward seeks. Native and browser renderer-core tests cover ordered side effects, return/event values, arity and lifecycle rejection before operand effects, and persistence across frames and seeks. Windows and Ubuntu 24.04.5 LTS under WSL2 passed the focused tests.

This is not yet a complete life-state implementation: the renderer exposes schedule events to its frontend/runtime consumer, but no verified Watch gameplay-life state, score/result/UI consumer applies them. The official page describes the operation as adding life at a future scheduled time but does not specify seek/replay behavior, bounds, or exact Watch result integration. The separate Sono Overlay scoring path is not a substitute. Status remains `PARTIAL` pending official-client differential behavior, historical applicability, and an end-to-end consumer. See the [matrix entry](CONFORMANCE.md) and [audit evidence](../artifacts/conformance/watch-add-life-scheduled.json).

## Audit rules

1. Cite the official page or source revision for each semantic claim.
2. Separate parser acceptance from runtime behavior and rendered-output parity.
3. Record exact fixtures, commands, platform, and output evidence.
4. Mark implementation without a reference comparison as `UNVERIFIED`, not
   `VERIFIED`.
5. Keep platform adaptations outside the authoritative runtime semantics.
   Windows, Linux, and browser results must use the same core rules and
   comparable fixtures.
6. Record ambiguity instead of silently substituting or guessing a value.

See [Sonolus conformance](CONFORMANCE.md) for the open behavior matrix. Package
selection and archive-loading regressions are recorded in
[package compatibility](COMPATIBILITY.md).
