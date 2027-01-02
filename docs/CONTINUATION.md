# Campaign continuation record

Written 2026-12-27 for a controlled session reset: all work is suspended and a
fresh session continues it. This is not a restart, scope cut or cancellation.

*Current-status note (2026-12-28): the "suspended", scope, scheduling and recovery-job
statements in this record describe 2026-12-27 and are superseded where they conflict
with the sections headed 2026-12-28 and 2026-12-27 "v1.2.1 published" below. Nothing is
recorded here as scheduled; this record does not verify the scheduler's state.*

Read in this order: [GOAL.md](GOAL.md) (objective and approval boundaries),
[AGENTS.md](../AGENTS.md) **from disk**, this record, then
[CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md) (acceptance rows). Verify this record
against the repository and CI before trusting it.

**Scope (owner, 2026-12-27):** v1.2.0 only. *Superseded 2026-12-27 by the v1.2.1
publication authorization below; v1.2.1 is published.* After publication and asset
verification, update the records, mark v1.2.1 deferred, cancel the recovery job
and stop. If only owner approval or an unavailable outside service remains,
report it and stop.

**Later releases (owner, 2026-12-27):** v1.2.1, v1.3.0, v1.4.0, v1.5.0, v1.6.0,
v1.7.0, v1.8.0, then maintenance (v1.4.0 split in two, owner, 2026-12-29). Maintenance starts after v1.8.0. VM work is in v1.3.0. None starts without a new owner instruction.

## v1.3.9 published and verified (2027-01-02)

Tag `v1.3.9` at `b6239996` (release run 53272522886, every job succeeded): the
Sonolus 1.1.5 corrections to the Testing VM and production, and the first tiered
compilation work ([TIERED_COMPILATION.md](TIERED_COMPILATION.md)). Windows and
Linux certification passed 10/10 each. Published checksums, attestations and
manifest commits match. The portable Windows build reports 1.3.9; a 60-second,
60 fps full-engine render switched to Sono-GCC compiled code and its 3600 frames
matched the interpreter's.

Known limits: a render shorter than the compile (about 4 s for the largest
engine tried) stays on the interpreter, and the slowest 1% of frames of chart
logic are slower while the compiler shares the CPU. Hang detection and
headless-job supervision are not done, web compiled speed is not measured, and
FIX-44, FIX-51 and the unreproduced preview glitch beside the score stay open.

CI does not run every test or `clippy`; `release.yml` does, so run both before
tagging.

## v1.3.8 published and verified (2027-01-01)

Tag `v1.3.8` at `76d774c3` (release run 53130331789, every job succeeded):
Sono-GCC is rebuilt on Cranelift (`src/runtime/native_jit.rs`) and needs no Rust
toolchain (NF-24, NF-25). The owner approved adding Wasmtime; Cranelift, the
code generator inside it, was used directly instead, because Wasmtime guests run
in separate memory and its prototype was only 5 to 12% faster than the
interpreter. Windows and Linux certification passed 10/10 each. Published
checksums and attestations match; the portable Windows build reports 1.3.8 and
rendered a full engine with Sono-GCC.

Compiled functions must come from one memory region (`ArenaMemoryProvider`): the
default allocator panicked on a full engine and small tests did not reach that,
so render a full chart with `--vm sono-gcc` after changing the compiler. Open:
FIX-51, web speed after the shared emitter change is not measured, and the
owner-reported preview glitch beside the score has not been reproduced.

## v1.3.7 published and verified (2026-12-31)

Tag `v1.3.7` at `790b4b26` (release run 53019672745): the web preview works as a
video player, output presets are simpler, MP4 is the default export once more for
anyone holding an older saved WebM choice, export starts sooner by borrowing the
preview renderer, and only changed files are reloaded. Windows and Linux
certification passed 10/10 each. Published checksums, attestations and manifest
commit match; the portable Windows build reports 1.3.7 and rendered with NVENC
and both generated backgrounds. The workflow run is marked failed only because
the `macos-build` job was cancelled, as for v1.3.6. Open: an owner-reported
preview glitch beside the score has not been reproduced.

## v1.3.6 published and verified (2026-12-31)

Tag `v1.3.6` at `89884856` (release run 53004397769): preview files load when
chosen, export presets for resolution and frame rate, the loading bar no longer
splits the buttons, desktop console windows and interface lag fixed, and less
delay between pause and play with a music video. Published checksums,
attestations and manifest commit match; the portable Windows build reports 1.3.6
and rendered with NVENC and both generated backgrounds. The workflow run is
marked failed only because GitHub never assigned a macOS runner to the
`macos-build` job; macOS is not a published asset and was not checked.

## v1.3.5 published and verified (2026-12-31)

Tag `v1.3.5` at `b67fb130` (release run 52914765618): shorter preview waits on
web and desktop, sound effects decoded once per resource load, and Preview
buttons in the desktop toolbar and Quick Render. In the browser, every seek
checkpoint had been discarded before each frame because repeating the VM
accounting setting retired them, so the preview resume work recorded for v1.3.4
did not take effect there; v1.3.5 fixes it. Time browser preview changes in a
browser: native benchmarks never make that call. Headless Edge on a two-minute
chart: Play after Pause about 20 ms (was 0.4 to 0.9 s), seeks after background
loading 19 to 180 ms. Windows and Linux certification passed 10/10 each (reports
in the ignored `artifacts/certification-v1.3.5/`). Published checksums,
attestations and manifest commit match; the portable Windows build rendered with
NVENC and both generated backgrounds. Not checked: the desktop preview and
buttons on screen, a physical phone, and browser seeks before background loading
finishes.

## v1.3.4 published and verified (2026-12-30)

Tag `v1.3.4` at `c2bcc2b1` (release run 52874084636): web settings reordered so
common choices come first, the generated background control out of the
experimental group, a desktop image watermark picker, MV toggle and MV-ended
fixes (FIX-37, FIX-40), preview resume without replaying from frame 0, and the
slider and preview-button layout fixes (FIX-38, FIX-39). Windows and Linux
certification passed 10/10 each (reports in the ignored
`artifacts/certification-v1.3.4/`). Published checksums, attestations and manifest
commit match; the portable Windows build rendered with NVENC, both generated
backgrounds and an image watermark profile. Not checked: the desktop picker on
screen, a physical phone, the final FIX-40 build in a browser, and real-time WebM
recording (FIX-36). After the release, the CLI help for `--background-style` was
corrected to name `v3` as the default.

## v1.3.3 published and verified (2026-12-30)

Tag `v1.3.3` at `a842b8e7` (release run 52843138081): browser watermark parity
(NF-12), a custom-only watermark mode (NF-07), v1 and v3 generated backgrounds
(NF-11) with v3 as the default, loading indicators, desktop file loading off the UI thread, the
slider and narrow-screen layout fixes, and identical generated v1 background bytes
on Windows and Linux. Windows and Linux certification passed 10/10 each (reports
in the ignored `artifacts/certification-v1.3.3/`); the first Linux run, of
`c07f1259`, failed on the v1 background hash and led to that last fix. Published
checksums, attestations and manifest commit match; the portable Windows build
rendered with NVENC and both generated backgrounds. Not checked: the new desktop
controls on screen, a physical phone, and real-time WebM recording in a normal
browser (FIX-36, stalled in headless).

## v1.3.2 published and verified (2026-12-30)

Tag `v1.3.2` at `9965905d` (release run 52696608160): resource fallbacks without
automatic "None" (FIX-31), the optional generated background (NF-09), web image
download, typed slider values and accidental-change protection (NF-08, NF-10,
FIX-33), button states (FIX-32, partly) and `.nsld` in the file pickers.
Windows and Linux certification passed 10/10 each (reports in the ignored
`artifacts/certification-v1.3.2/`). Published checksums, attestations and manifest
commit match; the portable Windows build rendered with NVENC and a generated
background. Not checked: the new desktop controls on screen, a physical phone.

## v1.2.2 published (2026-12-28) — read this first

The owner authorized publishing **v1.2.2** ("Push it as v1.2.2"). Scope: recovery
from stalled hardware decoding and encoding (FIX-15) and the 42 px default
watermark (FIX-14), and MP4 as the Chromium default on the web (FIX-17). Notes: `release-notes/v1.2.2.md`. No other release is
authorized. After publication the owner verifies FIX-15 on the AMD laptop.

**Published and verified:** v1.2.2 was published 2026-12-28T10:15Z (source `dbca6302`, release run `52268204309`). Checked: 12 assets, checksum lists, attestation of
every asset, manifests record `dbca6302`, and the published Windows build renders with NVENC
(both the FFmpeg and direct paths) and NVDEC. The run shows `failure` only because the macOS
job never got a runner, which the release gate accepts. Known: the Linux `.sha256` file names
`target/distribution/...`, so `sha256sum -c` fails beside the download (the hash is correct).

**Current work: v1.3.x patches and the deferred rows.**
v1.3.x to v1.8.x patch releases are authorized in advance ([GOAL.md](GOAL.md)).

**v1.3.1 published and verified (2026-12-29):** source `2196de1c`, release run `52448901578`. It makes
`BeatToBPM` and `BeatToStartingBeat` return 0 before the first BPM change (FIX-26). Certification
passed 10 of 10 on Windows and Linux; 12 assets, checksums, attestations and manifests checked; the
Windows portable build renders with NVENC.

**v1.3.0 published and verified (2026-12-28):** source `f1d13e00`, release run `52433713292` (all jobs
green). Windows and Linux certification passed 10 of 10 jobs each on that commit (Linux in WSL
Ubuntu-24.04 with the read-permission override dropped). Checked after publication: 12 assets, every
checksum list, attestation of every asset, manifests record `f1d13e00`, and the Windows portable build
renders with NVENC (direct path) and NVDEC, with bundled and custom archives.
v1.3.x patch releases are authorized in advance.

- Deferred to v1.3.x (open): FIX-16, WD-03 to WD-05 and the slow carried rows ([V1_3_0_CARRIED_WORK.md](V1_3_0_CARRIED_WORK.md)). Open defects: FIX-18, FIX-21.
- Waiting on the owner: AMD laptop check (FIX-15), real replay testing, Android retest of custom archives, desktop-window checks of the new lists and prompts.
- CI gap: the Linux CI job does not run the full library tests; a Windows-only test reached certification that way.

## v1.2.1 published (2026-12-28)

v1.2.1 is released and verified. No work is pending or scheduled; the next work
needs a new owner instruction. Sections below that describe earlier releases as
pending are history.

- Source and tag: `b7aaad4f`; release run `52230560880`, dispatched from `main`
  without a waiver.
- Certification: Windows 10 of 10 and Linux 10 of 10 at `b7aaad4f`. Linux ran with
  the file permission override dropped, so the read-only file test is meaningful.
- Verified: 12 assets, checksum lists, provenance of every file, both manifests
  record `b7aaad4f`, and the published Windows build renders with NVENC and NVDEC.
- Added beyond the scope below at the owner's request: the default watermark is
  32 px at 1080p and scales with the output.
- AMD and Intel hardware paths are untested on hardware; the owner may test AMD.
- Known: the Windows `SHA256SUMS.txt` has CRLF line endings (FIX-11).
- After the release: `Exorcist.zip` removed (its three tests build an invented
  chart instead), opt-in fallback images added in `proseka-faithful/`, and roadmap
  items NF-04 and NF-05 recorded.

## v1.2.1 publication authorized (2026-12-27)

The owner has authorized publication of **v1.2.1**. The earlier notes below that
say v1.2.1 is deferred, or needs separate approval, are superseded by this section.

v1.2.1 scope (owner, 2026-12-27): the hardware-acceleration release only.

- Restore hardware MV decoding, lost in v1.2.0.
- Hardware video encoding by default, including intro and AP ending exports.
- Experimental AMD (AMF, D3D11VA) and Intel (QSV, VAAPI) encoding and decoding, on by
  default and not tested on AMD or Intel hardware.
- Faster rendering.
- The GPU test policy in AGENTS.md: GPU output need not match CPU output pixel for
  pixel; GPU tests guard only against catastrophic faults.

Moved to **v1.3.0**: FIX-01 to FIX-10, RM-01 (remove the unused Intel/AMD D3D12
encoder), and the carried-forward v1.2.0 work. **RM-02 is withdrawn**: the NV12
video path is kept. Patch releases after v1.2.1 are allowed without limit, but v1.2.2 and later numbers are only for fixes the owner asks for after their own regression testing of v1.2.0 and v1.2.1. No patch work starts without a new owner instruction.

Release notes: `release-notes/v1.2.1.md`. Version set to 1.2.1 in `Cargo.toml` and
`Cargo.lock`.

## v1.2.0 published (2026-12-27) — read this first

v1.2.0 is released and verified; the campaign to publish it is finished. Sections
below that describe pending publication, recovery jobs or an automatic v1.2.1 start
are history.

- Source and tag: `83bae159`; release run `52174272521`, dispatched with
  `owner_certification_waiver` from branch `release-once/v1.2.0` (`fbc0f6ec`,
  differs only in `release.yml`; keep the branch, release provenance names it).
- Certification: Windows 10 of 10 at `1f6dd183`; Linux 9 of 10 there (two
  llvmpipe GPU differences, identical in `v1.1.2`, and the read-only test under
  root). `83bae159` changes only the release notes.
- Verified: 12 assets, release checksum list, provenance of every file, published
  Windows build renders.
- Known defect: the Windows and web packages record commit `fbc0f6ec` instead of
  `83bae159`, because the packaging scripts prefer `GITHUB_SHA` over
  `SONO_RENDERER_GIT_COMMIT`. Fix in v1.2.1. Published assets are unchanged.
- **v1.2.1 was deferred here; superseded 2026-12-27 (see the section above).** The
  recovery job is cancelled and none is scheduled.

## Semantic authority (read first)

**The production interpreter is not an authoritative semantic reference.** The
Testing VM is the independent reference; no production backend is. Official
application behavior beats conflicting documentation. See "Reference direction"
in `AGENTS.md`. Any cached copy of `AGENTS.md` calling `WatchVm::eval` the "sole
authoritative oracle" is obsolete. Agents started in the previous session were
shown that cached copy, which is why the old rule kept reappearing. State the
current policy in every worker brief anyway.

**Delegated decisions (owner, 2026-12-27):** see "Delegated engineering
decisions" in `AGENTS.md`. The AP results transition and NV12 parity items are
ordinary fixes, not owner decisions: keep the reference default and every existing
tolerance and waiver scope.

## Repository state

- Branch `dev`. History was corrected on 2026-12-27, so earlier commit hashes
  changed; CI run pages and published manifests keep the earlier ones. Never
  merge old history back.
- `main` is at `ee1d976` (CI run `52082027839` succeeded).
- `dev` CI run `52082027994` (`d5ebd4f`) succeeded. Runs `52082234558`
  (`5e0b55f`), `52082517150` (`2ad7c2a`) and `52082614387` (`afecc71`) were still
  in progress at 2026-12-27 08:47 UTC: check them.
- Both workflows are active. The release workflow was disabled only during the
  tag push and re-enabled.
- `v1.2.0` is tagged but not published. Latest published release: `v1.1.2`.
- `web/static/nse/manifest.json` belongs to the owner: never commit or revert it.
  Leave `scripts/__pycache__/` alone.

## Current state (2026-12-27, after the Phase 2 integration; supersedes older statements below)

Phase: VM Phase 2 corrections integrated; Phase 1 items below remain open. v1.2.0
only; publication of v1.2.0 is authorized once achievable work is done, v1.2.1 and
any other release need owner approval. Active worker: `a6d78a1c4ddb40f58` (Haiku), browser
defects from exploratory testing (custom-only watermark unreachable, silent load
errors, negative inputs, two layout clips, stale dropdown check). Exploratory testing
is done; the native fixes are in `3b5ce970`. The v1.1.2 export and memory comparison,
the updated release notes and the parallel-gate optimization are done.

Integrated in Phase 2: the recorded WASM JIT discrepancies (finding runners have no
known-divergence entries left), `StackSet`/`StackSetFrame` return values, and the
write policy for 1006 and 4106. Runtime UI Configuration moved from block 1007 to
1006 (official wiki and compiler source). The rendering hosts report every UI
element as hidden in that block, because they draw their own HUD: binding the
engine's configured values made Next RUSH draw its custom HUD underneath ours.
Frames are identical to the earlier builds. A selectable engine-drawn HUD would be a
new feature and is not implemented. The Baumkuchen evaluation-count pin moved from
12,871,108 to 12,871,120 because of the safe-area values supplied in `1e9907e7`.

Open:

- MV parity is resolved: both backends now take the same RGBA frames from ffmpeg,
  so the CPU output is unchanged and the parity test passes. GPU export time was
  level at 720p and slightly lower at 1080p (5 runs each, unscaled/scaled software
  decode). The opt-in CUDA NV12 download is not reached on this path any more, and
  the NV12 decoder and shader code is kept (RM-02 withdrawn 2026-12-27).
  A rejected alternative (NV12 conversion on the CPU) slowed CPU MV decode and
  needed two tests rewritten. Unverified observation from it: a file tagged full
  range with limited-range samples may decode differently by tag and by frame.
- Entity Input (4004) writes: decided by the owner on 2026-12-28, follow the wiki.
  Superseded 2027-01-01: the application is followed, so the Testing VM and
  production both allow the write at `preprocess` only.
- Reads of 4000-4006 at `updateSpawn`: official pages disagree; the Testing VM rejects them.
- The compiled dense fast path does not apply the `updateSpawn` rule. Other open VM
  items: B4-DV6, Arctan2 wording, unofficial IDs 1007 and 4104, stack pointer setter
  return values, VM-TEST-10/13, independent evidence for partly-assumed rows.
- GPU-against-CPU UI compositing in the browser, the 3 px drift of the local desktop
  reference, AUD-004 AUTO badge, results-stage preview untested, preview audio not
  shifted for the intro, Firefox check not rerun since the config fix.

DOC-DISC-01 (2026-12-27): finished. The owner published the corrected history;
all branches and tags were checked afterwards and releases and assets are
unchanged. Commit IDs quoted in records before this date belong to the old
history. Procedure and private detail: `TestingSuite/vm-research/rewrite/`.

Certification rehearsal on Windows (`7472154c`): 9 of 10 jobs passed;
`renderer-core` found a watermark panic, fixed in `4b626cd3`. CI does not run the
full `renderer-core` tests. Real certification must be on the final release commit.

Linux rehearsal (WSL Ubuntu-24.04, `6d6fb45a`): 8 of 10 jobs passed. Causes of
the failures:

- `renderer-core`: the clone lacked `TestingSuite/Broken`; both tests pass with it.
- `output_preflight_rejects_read_only_file_and_preserves_it`: WSL ran as root,
  which may write read-only files. It passes as an unprivileged user; run
  certification that way.
- The Sono-GCC native-root test required a Windows compiler on Linux. It is now
  ignored elsewhere.
- Open: `runtime_ui_gpu_matches_cpu_oracle_across_hud_features` fails on the
  llvmpipe software adapter (max error 3, 3 channels above 2). `v1.1.2` produces
  identical numbers, so it is not a regression. No hardware Linux GPU was tested.
  The tolerance is unchanged; if certification cannot use a hardware adapter,
  disclose this with the certification waiver.

Owner decisions (2026-12-27): a macOS runner that GitHub never assigns does not
block the release (`macos-gate`; a check that runs must pass), and the Linux
llvmpipe HUD difference is accepted as long as Windows passes. Dispatch with
`owner_certification_waiver` for that one Linux failure and disclose it. Any
other certification failure is a defect to fix.

Release notes for v1.2.0 must mention: AUD-015 (watermark ignored by video export),
GPU MV colour now identical to CPU, AP ending transition, safe-area values, replay flag, and the UI
configuration block.

## Delegation

Haiku-first, non-overlapping file ownership, Sonnet reviews, integrates and owns
Git and release. Standing owner authorization (2026-12-27), replacing earlier
temporary exceptions: during the VM campaign at most **five** active workers,
the two extra slots for VM work only and at most three on non-VM work; three
once the VM campaign concludes. Do not fill slots without productive work.

## Engineering order

These are the VM-SEQ phases, unrelated to the Sono-VM architecture phases.

1. VM Phase 1: independent Testing VM verification and test infrastructure
   restructuring (VM-SEQ-01, VM-TEST-01..14).
2. VM Phase 2: production correctness fixes (VM-SEQ-02).
3. VM Phase 3: production optimization (VM-SEQ-03, CC-01..03).
4. VM Phase 4: major visual regression audit (VR-01..05).

No substantive production VM optimization before Phase 1 and 2 work is
reasonably complete. Reproduction tests, evidence collection, baselines and
unrelated renderer maintenance may run alongside. These are not release gates.

## Progress since the resumption (2026-12-27)

- Authority correction and records reconciliation committed; a guard script
  runs in CI.
- CI now runs the Testing VM oracle and reports skipped fixture tests; the WASM
  JIT executes under `web/scripts/watch-jit-parity-run.mjs` (30 of 39 match).
- Testing VM baseline: `VM_CONFORMANCE_AUDIT.md` section 16.
- Release archives, read-only write investigation and backend adapters are finished.
- Finished: browser usability, headless protocol and Ctrl+C audit, comparison
  baseline, Testing VM guard and state comparison, research batch A.
- Added: B1-B8 finding register (VM-DISP-01, VM slot).
- Queued: test artifact cleanup audit (ART-01..06, next non-VM slot); Svelte gaps and hidden-window automation; quiet-window benchmarks;
  certification; matrix reclassification, missing official operations, CI wiring
  for the JIT runner.

**Focus (owner, 2026-12-27):** v1.2.0 only. No workers, implementation,
prototyping, benchmarking or preparation specifically for v1.2.1, and no repeated
re-audit of its requirements, until v1.2.0 is published and its assets are
verified. The recorded specification, carry-forward rules and automatic
activation stand.

**Note for the cleanup audit:** Sono-GCC leaves `sono-renderer-gcc-*`
directories in the temporary folder when a library stays loaded (about 97 found);
cover it under ART-02/03. Open VM items: JIT execution needs a native-testable
export under `web/`; interpreter and Testing VM differ on 20 operations for
inputs the documentation does not specify (recorded in the test's known list).

**Release archives: replaced 2026-12-27** on all ten affected releases and
verified (tracker ARC-01..03); release descriptions carry a packaging revision
notice and the earlier correction sentence is updated. Do not repeat this. Older
text below describing it as pending is historical. Open: installers are
unchanged pending an owner decision.

**Browser open items (after the chart stage groundwork):** intro and results
stages are not yet composed into preview or export (export needs frame-index and
audio-offset changes); `renderer:browser-test` stops at the live playback speed
change; Firefox shows a constant 2935 pixel mismatch that predates this work;
layout at 1024x768 and 768x1024, backward seek against replay and video
validation of fresh output are not run.

## Suspended work and how to resume it

Local records live in the Git-ignored `TestingSuite/vm-research/` workspace.
Start with `notes/HANDOFF.md` there.

| Work | State | Resume |
| --- | --- | --- |
| Release archive remediation | Originals of the 10 affected releases (v1.0.3, v1.0.3-preview.6 to .9 and .12, v1.1.0, v1.1.0-preview.1, v1.1.1, v1.1.2) are backed up and hash-checked outside the repository. No revised archive is written; nothing is uploaded or changed on GitHub. See `notes/checkpoint-release-assets.md`. | Finish scanning web and Linux archives, build revised portable zips, update checksums and manifests, verify; Sonnet reviews before any upload. |
| Semantic authority audit | Stopped early; no tracked file edited. Conflicts and next steps in `notes/checkpoint-authority-audit.md`. | Fix comments and test names, relabel production-derived expectations, add the regression check, correct research records, add dated correction notes where needed. |
| Test infrastructure audit (VM-TEST-01) | Partial: findings and staged plan in `notes/test-infrastructure-audit.md`. | Finish unfinished sections, review the design and its open decisions, then restructure in stages. |
| Behaviour research on contested instructions | Partial verdicts and remaining order in `notes/contested-behaviour.md`. | Continue its "Remaining work" list. |

Known conflicting wording still in tracked files (authority audit):
`src/sono_gcc.rs:3`, `web/crates/renderer-core/src/sono_gcc.rs:3`,
`src/legacy_memory_oracle.rs:10`, `src/main.rs:1210`,
`src/runtime/tests/host_and_draw.rs` (test name near 649, comment near 691),
`src/sono_gcc/tests.rs:948` (test name), and in `docs/REFERENCE_VM.md` the
evidence hierarchy and the `AddLifeScheduled` "owner decision" wording. The
published v1.1.0 and v1.1.0-preview.1 descriptions need dated correction notes,
not rewrites.

Test infrastructure findings to carry forward: the Testing VM is compared only
against the interpreter; the WASM JIT has no test executor in Rust; several
tests pass silently or skip; regular CI reportedly does not run the Testing VM
(not yet verified).

## VM research state

- Specification and static backend records exist for batches B1 to B8, plus an
  inventory reconciliation: 191 official operations; `Paint` and `Print` are
  missing from the project matrix; `BeatToStartingScaledTime` and
  `BeatToTimeScale` are project extras (removing them needs owner approval).
  The tracked matrix is not yet updated.
- `AddLifeScheduled` is implemented only by the interpreter, with no Testing VM
  coverage. Its argument order is established; the meaning of its time argument
  is unresolved research, not an owner decision. Play mode is out of scope.
- Unresolved semantics include: beat queries before the first tempo change,
  `Break` across loops, `And`/`Or`/`JumpLoop` behavior, stack pointer return
  values (the specification and research disagree), draw and particle sentinel
  ids, and NaN or zero-divisor handling for several math operations. Do not
  guess; see the local verdicts.

## Backend defects and pending patches

Executed and confirmed: the browser WASM JIT differs from the interpreter,
compiled graph and Sono-GCC for divide by zero, `Unlerp`/`Remap` with equal
bounds, `Min`/`Max` with NaN, `Clamp` with reversed bounds, and `Rem`/`Mod` with
large quotients. A difference is not proof of which side is right: `Rem`/`Mod`
is settled by mathematics, `Clamp` provisionally by the specification wording,
the rest need the behaviour research. Draft patches for `Clamp` and `Rem`/`Mod`
are in the local workspace; they wait for Phase 2.

Suspected from reading code only (not executed): JIT `Copy`, increment and
decrement return values, shifted and compound `Set` forms, `And`/`Or`,
`JumpLoop`, and possible double evaluation of host-bridged arguments. The JIT is
experimental and off by default. Capture visual baselines before the first
production VM behaviour change.

## Other pending v1.2.0 work

Application audit remainder; Svelte gaps (preview audio); parity items; Firefox
and Chromium export stage measurements (quiet host); matrix inventory update;
VM-REF-01; build of the compilation coverage matrix; browser usability (FP-3);
exploratory, boundary and adversarial testing (CA-4); settings schema and
AppService adoption (FP-5); headless protocol CI coverage (CA-2-11, CA-2-15);
VM and whole-application performance baselines and measurements (VM-2, VM-7 to
VM-9, including Firefox against Chromium); experimental instruction and mode
conformance (VM-4); hardware and fallback records (CA-6); watermark and
build-information verification (WM rows, WM-09, WM-10); final report (CA-10).
The full list is in [OPEN_CRITERIA.md](OPEN_CRITERIA.md); final `dev` CI; merge to
`main`; version bump; replace the unpublished tag; attempt certification;
dispatch the release; verify assets.

## Authorizations, restrictions and waivers

Authorized without further approval:

- Implementation, fixes, tests, documentation, commits and pushes to `dev`,
  merge to `main`, VM test restructuring, measured production optimization.
- Publishing v1.2.0 once achievable work is done, including replacing its
  unpublished tag. Verified publication activates the v1.2.1 campaign.
- `owner_certification_waiver` for v1.2.0 if Windows and Linux certification
  cannot be completed; disclose it in the release notes.
- Repackaging and replacing affected historical release archives (reaffirmed by
  the owner 2026-12-27; upload needs no further approval after review and
  verification; limits in [GOAL.md](GOAL.md)), only to remove or sanitize
  restricted material: back up originals, manifests and checksums
  first; verify contents independently; keep executables, libraries, resources,
  engine packages and unrelated files byte for byte; never rebuild from current
  source; keep licences and attribution; update checksums and manifests
  consistently; add a neutral packaging revision notice; verify extraction,
  inventories, hashes and downloads; leave unaffected assets unchanged; no
  duplicate release runs. Installers that cannot be safely repackaged need
  separate authorization. Downloaded copies and caches cannot be recalled.

Needs owner approval: publishing v1.3.0 or any later release, or any tag other than
v1.2.0 and v1.2.1;
changing protected Testing VM semantics; new, removed or redesigned VM
instructions or execution modes; scope cuts, new waivers or exclusions; using the
keyboard, mouse or foreground desktop; other changes to published assets;
deploying to the production server; editing `LICENSE`; deleting user resources or
`TestingSuite/` content.

Waived, excluded or accepted: the 1-step NV12/MV pixel difference (threshold
unchanged; the CPU/WGPU MV test fails locally because of it); AP ending audio
about 6 ms early; Android APK and Supernova Editor excluded. Unverifiable items
are listed in [OWNER_VERIFICATION_GUIDE.md](OWNER_VERIFICATION_GUIDE.md) and do
not block the release.

Disclosure: tracked files, commit messages, tags and release text never describe
restricted research methods; they may say "compatibility research" and that
records are kept in the local TestingSuite workspace.

After v1.2.0 is published and verified, v1.2.1 runs automatically and stops at a
verified, unpublished release candidate. *Superseded 2026-12-28: v1.2.1 was published
on 2026-12-28; see the v1.2.1 section above.*

## Open points for the release archives

- After replacing the v1.1.0 and v1.1.0-preview.1 archives, correct the last
  sentence of their 2026-12-27 description notes, which says the assets are
  unchanged.
- The Windows installers of the affected releases are unsigned and could not be
  opened with available tools, so their contents are unverified. Repackaging,
  replacing or removing them needs separate owner authorization.
- Each affected release manifest carries a verification statement that will not
  describe a revised archive: decide the wording during review, keeping it
  accurate, and keep the original privately.

## Next actions for a fresh session

1. Check `git status`, `git log`, `origin` and the CI runs above.
2. Read `TestingSuite/vm-research/notes/HANDOFF.md` and the four checkpoint notes.
3. Assume earlier workers are gone. Assign up to three: release archives, the
   authority audit, then the test infrastructure or behaviour research.
4. *Superseded 2026-12-28: no timer is to be created on the strength of this item. The
   v1.2.1 section above records that nothing is scheduled; any future scheduled
   resumption needs a new owner instruction and a verified scheduler state.* ~~Restore
   scheduled resumption: create one one-shot timer about 301 minutes ahead and record
   its id and UTC time here; keep at most one.~~

## Recovery

*The owner removed the scheduled-resumption rules from AGENTS.md on 2026-12-28.*

*Superseded 2026-12-28: the text below records the 2026-12-27 session's cron job and is
historical. It is not a current instruction. Do not recreate, change or cancel any job from
it; the scheduler state was not verified when this note was written.*

Exactly one recovery job (historical): Claude Code session cron `b0840267` (`29,44,59 19,20 27
12 *`, local time UTC-05:00). First firing about 2026-12-27 19:34 local (2026-12-28
00:34Z), then about every 15 minutes until about 21:00 local. The first successful
wakeup deletes it and creates one successor about 301 minutes later. It replaced
`dd896fb7`, which fired at 14:25 local (19:25Z).

It is session-only: it needs this Claude Code session and VS Code to stay open and the
PC to stay on. If the session ends, the owner starts a new one and says "Continue the
campaign from docs/CONTINUATION.md." Delivery check: probe `6d43f057`, 05:34 local;
result: arrived at 05:34 local,
resuming the idle session. Delivery after real quota exhaustion has not been observed.
The Gemini watchdog is independent; do not create, change or cancel it.
