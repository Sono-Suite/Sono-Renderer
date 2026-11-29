# Sonolus semantics and interpretation

This is the current interpretation guide for the Sonolus behavior Sono-Renderer
implements. The [conformance matrix](CONFORMANCE.md) owns verification status;
the [compatibility matrix](COMPATIBILITY.md) owns engine and package results.
Older 1.1.4 audits remain useful historical evidence and are not the current
acceptance record.

## Specification baseline

Sonolus 1.1.5 is the latest released version as of 2026-11-29. The renderer's
initial baseline was 1.1.4. The release version is not proof that this renderer
implements every feature in that release. The Engine Specs pages are live,
versionless documentation, so each audit records the page, access date, code
revision, and tested input rather than implying that the wiki is version-pinned.

Official sources:

- [Sonolus 1.1.5 release notes](https://wiki.sonolus.com/release-notes/versions/1.1.5)
- [Engine overview](https://wiki.sonolus.com/engine-specs/overview)
- [Engine Watch Data](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data)
- [Engine Watch Data Archetype](https://wiki.sonolus.com/engine-specs/resources/engine-watch-data-archetype)
- [Watch blocks](https://wiki.sonolus.com/engine-specs/watch-blocks/overview)
- [Watch `Get`](https://wiki.sonolus.com/engine-specs/functions/get)
- [Watch `Add`](https://wiki.sonolus.com/engine-specs/functions/add)
- [Watch `Multiply`](https://wiki.sonolus.com/engine-specs/functions/multiply)
- [Watch `Divide`](https://wiki.sonolus.com/engine-specs/functions/divide)
- [Watch `DoWhile`](https://wiki.sonolus.com/engine-specs/functions/do-while)
- Official pinned [`Or` function source](https://github.com/Sonolus/wiki-engine-specs/blob/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions/or.md) at commit `f36988c`, file blob `b48a92ea15c3a226cf8b6b5621cab90c0bc07fc`
- [Watch `GetPointed`](https://wiki.sonolus.com/engine-specs/functions/get-pointed)
- [Watch `GetShifted`](https://wiki.sonolus.com/engine-specs/functions/get-shifted)
- [Watch `Set`](https://wiki.sonolus.com/engine-specs/functions/set)
- [Watch `SetPointed`](https://wiki.sonolus.com/engine-specs/functions/set-pointed)
- Pointed read-modify-write functions: [`SetAddPointed`](https://wiki.sonolus.com/engine-specs/functions/set-add-pointed), [`SetSubtractPointed`](https://wiki.sonolus.com/engine-specs/functions/set-subtract-pointed), [`SetMultiplyPointed`](https://wiki.sonolus.com/engine-specs/functions/set-multiply-pointed), [`SetDividePointed`](https://wiki.sonolus.com/engine-specs/functions/set-divide-pointed), [`SetModPointed`](https://wiki.sonolus.com/engine-specs/functions/set-mod-pointed), [`SetRemPointed`](https://wiki.sonolus.com/engine-specs/functions/set-rem-pointed), and [`SetPowerPointed`](https://wiki.sonolus.com/engine-specs/functions/set-power-pointed)
- Pointed increment/decrement functions: [`IncrementPrePointed`](https://wiki.sonolus.com/engine-specs/functions/increment-pre-pointed), [`IncrementPostPointed`](https://wiki.sonolus.com/engine-specs/functions/increment-post-pointed), [`DecrementPrePointed`](https://wiki.sonolus.com/engine-specs/functions/decrement-pre-pointed), and [`DecrementPostPointed`](https://wiki.sonolus.com/engine-specs/functions/decrement-post-pointed)
- [Watch `SetShifted`](https://wiki.sonolus.com/engine-specs/functions/set-shifted)
- Shifted increment/decrement functions: [`IncrementPreShifted`](https://wiki.sonolus.com/engine-specs/functions/increment-pre-shifted), [`IncrementPostShifted`](https://wiki.sonolus.com/engine-specs/functions/increment-post-shifted), [`DecrementPreShifted`](https://wiki.sonolus.com/engine-specs/functions/decrement-pre-shifted), and [`DecrementPostShifted`](https://wiki.sonolus.com/engine-specs/functions/decrement-post-shifted)
- Shifted read-modify-write functions: [`SetAddShifted`](https://wiki.sonolus.com/engine-specs/functions/set-add-shifted), [`SetSubtractShifted`](https://wiki.sonolus.com/engine-specs/functions/set-subtract-shifted), [`SetMultiplyShifted`](https://wiki.sonolus.com/engine-specs/functions/set-multiply-shifted), [`SetDivideShifted`](https://wiki.sonolus.com/engine-specs/functions/set-divide-shifted), [`SetModShifted`](https://wiki.sonolus.com/engine-specs/functions/set-mod-shifted), [`SetRemShifted`](https://wiki.sonolus.com/engine-specs/functions/set-rem-shifted), and [`SetPowerShifted`](https://wiki.sonolus.com/engine-specs/functions/set-power-shifted)
- [Engine ROM block](https://wiki.sonolus.com/engine-specs/watch-blocks/engine-rom)
- [Official `sonolus-pack` input layout](https://github.com/Sonolus/sonolus-pack/blob/main/README.md)

These pages were checked on 2026-11-29. The [Sonolus Wiki engine-spec index](https://wiki.sonolus.com/engine-specs/)
links the block, callback, and function specifications that the opcode audit
must cover individually. The [conformance matrix](CONFORMANCE.md) snapshots
each individually named function page and the separately documented easing
variants; those inventory rows do not assert Watch applicability or version
coverage until each page and its historical release scope have been audited.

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

The official `Get` page explicitly returns `0` for an out-of-range index or
missing block. Native and browser regressions now cover a missing block, a
valid read, and an out-of-range read against bounded Entity Memory. Native and
browser runtimes now call the same numeric-address helpers in
`src/watch_memory_address.rs`. The shared helper rejects exclusive `i64` and
`usize` upper bounds before Rust can saturate a float-to-integer cast; local
boundary regressions cover these host-safety cases. This does not establish
Sonolus's numeric conversion behavior. Fractional and non-finite address
conversion are not specified on the public pages and remain open. The `Set`
page specifies its returned value but does not define out-of-range write side
effects; renderer safety behavior must therefore be kept separate from
normative behavior until it is compared with an official client.

The live, versionless [`GetPointed` page](https://wiki.sonolus.com/engine-specs/functions/get-pointed)
states in its Remarks section that `GetPointed(id, index, offset)` is
equivalent to `Get(Get(id, index), Get(id, index + 1) + offset)`. Both native
and browser dispatch paths use the corresponding two-cell pointer lookup and
offset. The focused regression covers a valid pointer pair and a resolved
negative final index, with Windows and Ubuntu 24.04.5 WSL2 runs for each VM.
This establishes those inputs against the documented expansion, not all
address conversions or official-client parity. The wiki page does not pin its
semantics to a Sonolus release; version applicability remains unresolved.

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

### Numerical edge cases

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
runs a `DoWhile` body before its test until that test is zero. The
`runtime::watch_control_flow_tests` regressions run a
`DebugPause` in selected and unselected `If` branches, verify that only the
selected side effect occurs for both test values, check that a zero stops later
`And` arguments, verify the documented `And` return, check that `Or` returns
the first nonzero argument without evaluating a later side effect, and show
that `DoWhile` logs the body-updated value, repeats while truthy, and returns
`0`. All five tests passed in native and browser renderer-core builds on Windows
and Ubuntu 24.04.5 LTS under WSL2. These tests establish the covered cases against the
documented rules and shared implementation, but they are not an official-client
comparison. Historical applicability, `Break` interactions, truthiness edge
cases, and the other control-flow functions remain open; see the [`If`, `And`,
`Or`, and `DoWhile` matrix rows](CONFORMANCE.md).

The live, versionless [Floor](https://wiki.sonolus.com/engine-specs/functions/floor),
[Ceil](https://wiki.sonolus.com/engine-specs/functions/ceil), and
[Round](https://wiki.sonolus.com/engine-specs/functions/round) pages were checked
on 2026-11-29. Their versioned source paths are linked at pinned
[`wiki-engine-specs` commit `f36988c`](https://github.com/Sonolus/wiki-engine-specs/tree/f36988cfdbbd0c6fd5396a3e3c967025022ecb52/docs/functions).
Floor and Ceil define integer bounds; Round defines a nearest integer but does
not specify how exact halfway values are resolved. Native and browser Watch
VMs now call common helpers in `src/watch_numeric.rs`, and focused negative and
positive non-tie tests pass. The runtime currently inherits Rust `f64::round`
for ties; this is an implementation choice, not an established Sonolus rule.
Halfway, non-finite, version-specific, and official-client behavior remain
open, so these function rows remain `PARTIAL` in the [matrix](CONFORMANCE.md).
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
eight lifecycle stages in each crate that includes the module. The `Get`/`Set` docs
describe return values and block access, but do not specify whether a denied
`Set` should error or be ignored; Sono-Renderer currently returns an error, and
that choice remains `PARTIAL` pending an official-client comparison. The live
Engine Specs pages do not pin these rules to a Sonolus release, so historical
version applicability also remains open.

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
