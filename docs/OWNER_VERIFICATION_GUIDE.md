# Owner verification guide

This guide lists every verification item that needs the project owner, specific
hardware, a graphical session, or a quiet host. It is written so the owner can
run the checks without any campaign context.

Policy source: [CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md), section
"Owner amendment 2026-12-27: non-blocking verification and release policy".
No item here is a release blocker. Incomplete verification is never recorded as
VERIFIED.

Status snapshot: prepared 2026-12-27 by reading the repository only. No
application was built or run, no window was opened, and no input was sent.
Every command and path below was checked against the tree by reading it, not by
executing it, unless the row says otherwise.

## 0. Classifications

| Class | Meaning |
| --- | --- |
| VERIFIED | Executed with recorded evidence that covers the whole criterion. |
| PARTIALLY_VERIFIED | Some sub-behaviour is executed with evidence; the rest is not. |
| OWNER_VERIFICATION_REQUIRED | Needs the owner to run a step (GUI, hardware, audible output, a real client file). |
| ENVIRONMENT_UNVERIFIED | Compiled or scripted, but not run in the required environment. |
| KNOWN_LIMITATION | Behaviour is understood and documented; no verification is expected until implemented. |
| OWNER_DEFERRED | Owner postponed interactive acceptance; evidence exists in isolated form. |
| OWNER_WAIVED | Owner explicitly waived the requirement. Never reported as verified. |
| OWNER_EXCLUDED | Owner removed the item from scope. |

## Owner testing status (2026-12-28, v1.2.1)

- Checked: desktop full export with background video, upgrading, custom
  watermarks, watermark and browser appearance, four-digit combo glow.
- In progress: AMD hardware (E1).
- Deferred by the owner, no date: replay (D; experimental, tell the owner when it
  is ready to test), 1:1 export and the AUTO badge (experimental), desktop
  settings screens (J), intro and results screens.

## 1. Index

| # | Item | Acceptance source | Classification | Section |
| --- | --- | --- | --- | --- |
| A | Experimental Svelte desktop: packaged startup, IPC, file picker | FP-4-01, CA-8-05 | PARTIALLY_VERIFIED | [A](#a-experimental-svelte-desktop) |
| A2 | Svelte desktop: WebView resize correction | FP-4-01 | ENVIRONMENT_UNVERIFIED | [A](#a-experimental-svelte-desktop) |
| A3 | Svelte desktop: chart load, preview, playback, settings, export, cancel, replay, recovery, egui fallback, save dialog | FP-4-01, FP-4-16, FP-4-17 | OWNER_VERIFICATION_REQUIRED | [A](#a-experimental-svelte-desktop) |
| A4 | Svelte desktop: replay visualization, presentation, watermark/profiles, preview audio, real-time playback, `durationSeconds` probe | FP-4-13 | Open implementation work | [A](#a-experimental-svelte-desktop) |
| B | Browser export and WebGPU capture (Chromium/Edge) | VM-8-19, FP-3-17 | OWNER_VERIFICATION_REQUIRED | [B](#b-browser-export-and-webgpu-capture) |
| C | Firefox | VM-8-19, FP-2-28 | OWNER_VERIFICATION_REQUIRED | [C](#c-firefox) |
| D | Real-client replay compatibility | FP-6-11, CA-7-04 | OWNER_VERIFICATION_REQUIRED | [D](#d-real-client-replay-compatibility) |
| E1 | Physical AMD GPU | CA-6-03 | OWNER_WAIVED | [E](#e-physical-gpu-and-platform-hardware) |
| E2 | Physical Intel Arc / integrated GPU | CA-6-04 | OWNER_WAIVED | [E](#e-physical-gpu-and-platform-hardware) |
| E3 | Linux desktop GPU runtime | Tracker row (Linux Implementation) | OWNER_WAIVED | [E](#e-physical-gpu-and-platform-hardware) |
| E4 | macOS Metal runtime | CA-6-05 | OWNER_WAIVED | [E](#e-physical-gpu-and-platform-hardware) |
| E5 | NV12/RGBA colour-space delta (1 LSB) | Tracker row (NV12) | OWNER_WAIVED | [E](#e-physical-gpu-and-platform-hardware) |
| F1 | Windows release certification | Release workflow, TEST_COVERAGE | ENVIRONMENT_UNVERIFIED | [F](#f-release-certification-windows-and-linux) |
| F2 | Linux release certification (WSL Ubuntu-24.04) | Release workflow, TEST_COVERAGE | ENVIRONMENT_UNVERIFIED | [F](#f-release-certification-windows-and-linux) |
| G1 | AP ending: interactive check over frozen final frame | FP-2-16, reopened | OWNER_VERIFICATION_REQUIRED | [G](#g-ap-ending-visual-and-audio-checks) |
| G2 | AP ending: full-duration audio, fade, hold | FP-2-16 | ENVIRONMENT_UNVERIFIED | [G](#g-ap-ending-visual-and-audio-checks) |
| G3 | AP ending audio starts early when length is non-default | Audio timing investigation | KNOWN_LIMITATION | [G](#g-ap-ending-visual-and-audio-checks) |
| G4 | Intro, 4:3 and arbitrary-resolution interactive acceptance | Tracker OWNER_DEFERRED rows | Reopened, open work | [G](#g-ap-ending-visual-and-audio-checks) |
| H | Performance measurements on a quiet host | VM-8-02, VM-8-11 | Campaign work | [H](#h-performance-measurements-on-a-quiet-host) |
| I | Four-digit combo glow, visual review | CA-7-03, CA-3-16, AUD-001 | VERIFIED (owner, 2026-12-28: combo 2545 in a v1.2.1 export) | [I](#i-four-digit-combo-glow-and-clipping-visual-review) |
| J | Settings and Experiments GUI (egui) | FP-6-06, FP-6-13 | OWNER_VERIFICATION_REQUIRED | [J](#j-settings-and-experiments-gui-egui) |
| K | Browser first-run workflow and responsive layout | FP-3-11, FP-3-17, CA-3-72, CA-3-74 | OWNER_VERIFICATION_REQUIRED | [K](#k-browser-first-run-workflow-and-responsive-layout) |
| L | Watermark visual check (after WP-1 commit) | WM-08, WM-02 | OWNER_VERIFICATION_REQUIRED | [L](#l-watermark-visual-check-default-custom-with-default-none) |

---

## 0. What actually needs the owner (2026-12-27)

Nothing here suspends implementation, testing or publication. The campaign does
all automated work first; only the last column is left for the owner, and it is
provisional until that work has run. Detailed steps are in the lettered sections.
Physical keyboard, mouse and foreground use still need explicit authorization.

| Item | Campaign work (autonomous) | Owner check and expected result |
| --- | --- | --- |
| A, A2, A3 Svelte desktop | Drive load, preview, settings, export, cancel, recovery and fallback through IPC and WebView DevTools with a test-only hidden window | Native open and save dialogs: the chosen path appears in the shell. Window resize: the view follows with no blank band |
| A4 Svelte gaps | Implement them (open work, not a limitation). Record a limit only where the platform blocks it | Hear preview audio: in step with the picture |
| B Browser export, WebGPU | Headless Edge export, validate the video, report the adapter used | Only if headless has no hardware adapter: section B steps 4-5; MP4 plays, `edge://gpu` shows hardware WebGPU |
| C Firefox | Run the Firefox scripts headless and time export | Only for cases headless Firefox cannot run: section C; report shows each output |
| D Real-client replay | Synthetic replay fixtures through native and browser paths | With a replay you own: section D; touches match the client in position and time |
| G1, G2 AP ending | Frame comparison of hold and fade; audio onset and duration analysis | Listen once: no audible early start at default length (G3 stays a known limitation) |
| G4 Intro, 4:3, arbitrary resolution | Reopened: finish missing paths, export, compare frames for layout, overlap and clipping | Look at the saved frames: layout is acceptable to you |
| H Performance | Campaign work; measured in scheduled windows with no builds running | None |
| I Combo glow | Run the three tests; check exported frames for hard edges | Look at the frames at 1000-2545: no box or cut edge |
| J egui settings | Windowless egui tests for labels, reset and persistence | Section J once: labels read correctly |
| K Browser first run, layout | Scripted headless run at 1024x768 and 768x1024 with overlap checks | Note any control whose purpose is unclear |
| L Watermark | Export each mode at 16:9 and 4:3 and compare pixels | Look at the six frames: placement is acceptable |
| AUD-004 AUTO badge | Search local reference assets and compare frames | Only if none settles it: provide one reference frame showing the expected badge |
| E1-E5 hardware and NV12 | None; existing waivers, not extended to other failures | Optional, section E |
| F1, F2 certification | Campaign work: clean clone on Windows and WSL; otherwise the authorized waiver, disclosed | None |

## A. Experimental Svelte desktop

**Acceptance source:** FP-4-01 ("must actually work before v1.2.0 acceptance"),
FP-4-16 (switching), FP-4-17 (fallback), CA-8-05, tracker table at
[CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md) lines 1112-1117.

**Feature and interface:** `src/svelte_ui.rs` (wry/tao WebView host behind the
`svelte-ui` Cargo feature, `app://` protocol, `pickPath` file-picker tokens,
`sync_webview_bounds` for resize). Frontend: `web/src/routes/(site)/_site/renderer/+page.svelte`
served at `/renderer`.

**Implementation status** (from [EXPERIMENTAL_SVELTE_UI.md](EXPERIMENTAL_SVELTE_UI.md)
dated note and the tracker):
- The WebView shell exists. `src/main.rs` launches it only with an explicit
  override, `--ui-mode svelte` or `SONO_UI_MODE=svelte`
  (`src/main.rs` `launch_preferred_ui`). The override also needs a build with
  `--features svelte-ui`; otherwise egui starts with a warning.
- The user-facing toggle is deferred for v1.2.0. `src/gui.rs` (around line 16180)
  says saved `experimental_svelte_ui` preferences are ignored to avoid a 404
  screen. So "Settings change then relaunch" cannot yet be done from the GUI.
- `renderer` route: `RENDERER_ROUTE_PATH = "/renderer"` in `src/svelte_ui.rs`.

**Existing evidence:** Packaged startup, bundled assets, native IPC and one
file-picker round-trip (level selection) were run once by the coordinator on an
isolated profile. This is PARTIALLY_VERIFIED. The WebView resize correction is
compiled only (ENVIRONMENT_UNVERIFIED).

**Required:** Windows 11 with the WebView2 runtime; a packaged build with
`renderer.exe` and `web-build/_site/renderer.html` beside it (checked in
`src/svelte_ui.rs` around lines 197-218); `TestingSuite/Horizon/Horizon.zip`
(gitignored fixture, present locally); an interactive desktop session.

**Build (not executed here):**
```powershell
cargo build --release --locked --features svelte-ui
npm --prefix web run build
```
`web/package.json` has no `build:desktop-ui` script, so the packaging layout is
assembled by hand. The coordinator's packaged tree was a temporary scratchpad
folder that will not persist; rebuild it. Check that `web-build/_site/renderer.html`
exists beside the executable before launching.

**Isolated profile (keeps your real settings untouched):**
- `LOCALAPPDATA` is read by `src/store_paths.rs` (line 21). Point it at a
  throwaway directory.
- `SONO_RENDERER_WORKSPACE_PREFERENCES` overrides the preferences file
  (`src/workspace.rs` line 1457). Default name is `workspace_preferences.json`
  (`src/workspace.rs` line 1460).
- `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333` was used
  by the coordinator for DevTools inspection. This variable is WebView2's; it is
  not referenced in the repository. Verify it before use.

**Numbered steps (owner):**
1. Create a throwaway folder, for example `%TEMP%\sono-svelte-check`. Set
   `LOCALAPPDATA` and `SONO_RENDERER_WORKSPACE_PREFERENCES` to paths inside it.
2. Set `SONO_UI_MODE=svelte` and launch `renderer.exe`. Record the process ID
   (for example from Task Manager, or `Get-Process renderer`). Save it in a
   note.
3. Confirm the Svelte shell opened, not the egui window. If egui appeared, the
   WebView failed to initialise: note the warning text, then go to step 9.
4. [Foreground] Choose a level. In the native file dialog, pick
   `TestingSuite\Horizon\Horizon.zip` by typing it in the File name box. Confirm
   the label shows `Horizon.zip` before continuing.
5. Load the chart. Confirm `durationSeconds` and the preview frame render.
   Take a screenshot.
6. Seek, play and pause. Note that audio is not covered by these steps; check it
   by ear and record the result separately.
7. Change one setting, close the app, relaunch with the same environment, and
   confirm the change persisted. Check only the isolated preferences file.
8. [Foreground] Choose an output path in the save dialog. Export an MP4, watch
   the progress, then cancel a second export. Take a screenshot of each.
9. Fallback test: edit the isolated preferences file to contain an invalid
   frontend preference. Relaunch and confirm the app falls back to egui with a
   warning. Restore the file afterwards.
10. Resize the window. Confirm the WebView bounds follow the window (A2).
11. Stop only the process ID recorded in step 2, and its child processes. Do not
    stop other `renderer.exe` processes.

**Expected behaviour and pass/fail:**
- Pass: Svelte shell opens; level picker returns `Horizon.zip`; chart loads with
  a preview; export completes and the cancel stops the job; the isolated
  preference persists; invalid preference falls back to egui.
- Fail: any step blocks, a window is blank, export never reports progress, or
  the fallback does not occur. Record the screenshot and logs.

**Logs and diagnostics:** the isolated `LOCALAPPDATA` folder (app logs and
`workspace_preferences.json`); the console output if launched from a terminal;
DevTools port 9333 if you enabled the WebView2 argument.

**Open work (A4):** not yet implemented in the shell: replay
visualization, presentation, watermark and profiles, preview audio, real-time
playback, and the `durationSeconds` probe. The settings toggle is not reachable
from the GUI until end-to-end validation succeeds (FP-4-20). This is unfinished
implementation, not an accepted limitation.

**Recovery:** if the app hangs, stop the recorded process ID only. Delete the
throwaway folder. Your real profile is never touched by these steps.

---

## B. Browser export and WebGPU capture

**Acceptance source:** FP-3-17 (ordinary users should not need to understand
WASM, WebGPU or WebCodecs), VM-8-19; [COMPATIBILITY_MATRIX.md](COMPATIBILITY_MATRIX.md)
row "Browser (Desktop & Mobile)".

**Implementation status:** the browser export path exists. Automated headless
checks passed for web tests, renderer-core, bindings and real Chrome raster
text ([COMPATIBILITY_MATRIX.md](COMPATIBILITY_MATRIX.md)). Live WebGPU capture
in a headless sandbox was not available, so it is not verified.

**Required:** Microsoft Edge at `C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe`
(hard-coded in `web/scripts/browser-check.mjs` line 112 and
`web/scripts/browser-export-check.mjs` line 49), or set `SONO_BROWSER` to another
Chromium binary (`browser-check.mjs`). A GPU that exposes WebGPU in Edge. Node
22.17 or later (`web/package.json` engines).

**Build prerequisites:**
```powershell
npm --prefix web ci
npm --prefix web run renderer:wasm
npm --prefix web run build
```
(`renderer:wasm` and `build` are defined in `web/package.json`. Run them only
after the native and presentation resources are in place; see
[OPERATIONS.md](OPERATIONS.md).)

**Commands (verified to exist in `web/package.json`):**
- `npm --prefix web run renderer:browser-test` (`web/scripts/browser-check.mjs`)
- `npm --prefix web run renderer:export-test` (`web/scripts/browser-export-check.mjs`;
  case selected by `SONO_EXPORT_CASE`, default `short`; bench size from
  `SONO_BENCH_WIDTH`, `SONO_BENCH_HEIGHT`, `SONO_BENCH_FPS`)
- `npm --prefix web run renderer:browser-presentation-test`
- `npm --prefix web run renderer:validate-video` (`web/scripts/validate-video.mjs`)
- `npm --prefix web run renderer:ui-export-diagnostic`

**Numbered steps:**
1. Run the build prerequisites above. Confirm the build finished without errors.
2. Run `npm --prefix web run renderer:browser-test`. Record exit code.
3. Run `npm --prefix web run renderer:export-test`. Record exit code and the
   output folder printed by the script.
4. Open the built app in Edge (`npm --prefix web run preview`, then the URL the
   command prints). If the UI offers it, load the Horizon fixture from
   `TestingSuite\Horizon`. Start a WebGPU export. Confirm the export finishes and the MP4 plays.
5. In `edge://gpu`, confirm WebGPU is listed as hardware-accelerated or
   note that it is software. Record this with the results.
6. Save the screenshot and the export folder.

**Pass/fail:** pass when each command exits 0 and the exported file validates
with `renderer:validate-video`. Fail if any command exits non-zero, the export
hangs, or `edge://gpu` shows WebGPU unavailable while the app reports WebGPU
used. A WebGPU unavailable result is a software or environment limitation, not
a pass for hardware capture.

**Logs:** the script output, the folders under `web/artifacts/` and
`target/` that the scripts print, and the screenshot from step 6.

**Limitations:** headless live WebGPU capture is unverified. Edge-only; no
Chromium variant was checked.

**Recovery:** rerun with `SONO_EXPORT_CASE` set to another case if one case
fails. Delete only the output folder the script reported.

---

## C. Firefox

**Acceptance source:** VM-8-19 (distinguish Chromium and Firefox), FP-2-28
(document browser limits).

**Implementation status:** scripts exist; the last run status is not recorded in
the tracker as verified. Treat as OWNER_VERIFICATION_REQUIRED.

**Required:** Firefox at `C:\Program Files\Mozilla Firefox\firefox.exe`. This
path is hard-coded in `web/scripts/browser-firefox.mjs` (line 40). Edit the
script or install Firefox there. Firefox with WebGPU enabled, for the WebGPU
case.

**Commands (verified to exist):**
- `npm --prefix web run renderer:firefox-test` (`web/scripts/browser-firefox.mjs`)
- `npm --prefix web run renderer:firefox-ffmpeg-ui` (`web/scripts/browser-firefox-ffmpeg-ui.mjs`, arg `both`)
- `web/scripts/browser-export-firefox.mjs` (run with `node`; no npm alias)

**Prerequisites:** reference outputs under `web/artifacts/`. `browser-firefox.mjs`
reads `desktop-horizon/reference.json` and the `desktop-horizon-hud` and
`desktop-horizon-end` folders there. `browser-check.mjs` references the same
folders; the generator for them was not traced in this pass. Run section B first
and confirm these folders exist before running the Firefox scripts.

**Numbered steps:**
1. Complete section B's build and `renderer:browser-test`.
2. Close all Firefox windows.
3. Run `npm --prefix web run renderer:firefox-test`. Record exit code.
4. Run `npm --prefix web run renderer:firefox-ffmpeg-ui`. Record exit code.
5. Confirm `web/artifacts/firefox-full-verification.json` was written.

**Pass/fail:** pass when both scripts exit 0 and the JSON report shows the
encoded, trimmed, synchronised and WebGPU outputs. Fail on non-zero exit or a
missing report. The script's error message "Firefox did not return the renderer
verification report" means the page never posted its result.

**Logs:** `web/artifacts/firefox-full-verification.json`, the `firefox-horizon-*.webm`
outputs in `web/artifacts/`, and the console output.

**Limitations:** Firefox's WebGPU and WebCodecs support is version dependent.
The result is only for the Firefox version you run; record it.

**Recovery:** delete the `target/firefox-verify-*` folders the script creates
(it uses `mkdtempSync` under `target/`), then rerun.

---

## D. Real-client replay compatibility

**Acceptance source:** FP-6-11 (exercise replay visualization where genuine
compatible data is available), CA-7-04.

**Status:** OWNER_VERIFICATION_REQUIRED. No genuine replay file has been established.
[CONFORMANCE.md](CONFORMANCE.md) (around lines 142-145) records that the JSON
key spelling against a client file, the replay time origin relative to chart
time, the Watch target rect, and the touch-display motion delta are not
established. "Real-client compatibility is unverified."

**Required:** a replay file exported by a real Sonolus client that you own. It
is not in the repository. Do not commit it.

**Steps:**
1. Export a replay from the real client you use. Copy it to a folder outside
   the repository.
2. Open the replay in the app's replay visualization (available in the egui UI;
   the Svelte shell does not implement it, see A4).
3. Compare the touch positions and timing with the client's own replay view for
   the same moments. Note any offset in milliseconds.

**Pass/fail:** pass when touch positions and timings match the client view
within the tolerance you set. Fail on any systematic offset or mismatch.

**Limitations:** this does not prove compatibility for other clients or
versions. Record the client name and version.

**Recovery:** if no file is available, the item stays OWNER_VERIFICATION_REQUIRED.
Nothing else depends on it.

---

## E. Physical GPU and platform hardware

**Acceptance source:** CA-6-03 (AMD), CA-6-04 (Intel Arc and integrated),
CA-6-05 (macOS Metal), and the tracker rows for Linux and NV12 (lines 135-138).

**GPU policy (owner, 2026-12-27):** Hardware video encoding and decoding (NVIDIA; AMD and Intel experimental) is used by default whenever available. GPU output need not match CPU output pixel for pixel; speed is preferred; GPU tests only guard against catastrophic faults. Pixel-difference rows (NV12) are
informational under this policy.

**Status:** these are existing owner waivers (OWNER_WAIVED). They are not
verified and must not be reported as hardware compatibility (CA-6-17). The
rows are kept so you can verify later if you have the hardware.

| Item | Waiver text | Current evidence |
| --- | --- | --- |
| AMD | Physical AMD/Intel runtime; audit verified | Audit only |
| Intel | Physical AMD/Intel runtime; audit verified | Audit only |
| Linux GPU | Physical Linux GPU desktop runtime; CI build verified | CI build |
| macOS Metal | Physical Metal desktop runtime; CI build verified | CI build |
| NV12 | 1 LSB `swscale` rounding delta only | Measured; `max_error = 3` against a limit of 2 |

**Required per item:** the named GPU or Mac, its driver version, and Windows or
Linux or macOS with the matching build.

**Steps for future verification (not run):**
1. Build the native renderer on the target machine:
   `cargo build --release --locked`.
2. Run the native GPU in-flight benchmark (Windows only, PowerShell):
   `./scripts/benchmark_gpu_inflight.ps1` (parameters `-Renderer`, `-Engine`,
   `-Resources`, `-Level`, `-Music`, `-Width`, `-Height`, `-Runs`,
   `-OutputDirectory`; defaults use `TestingSuite\Next Sekai Engine\levels\larp 64x\`).
   The default file names must match your local fixtures.
3. For macOS, `scripts/build-macos.sh` exists. It was not read in this pass;
   read it before running.
4. Record the adapter name, driver and results with the output.

**Pass/fail:** pass when the render completes on that GPU with output matching
the reference within the stated tolerance. Fail on device loss, black output or
a tolerance breach. A build success alone is not a pass.

**Logs:** the benchmark output folder you chose; the renderer's console output.

**Limitations:** all of E1-E5 remain unverified on physical hardware. Hardware
absence is not a software defect (CA-6-18).

**Recovery:** if the GPU fails, record the adapter and driver. Fall back to the
software renderer and note it.

---

## F. Release certification (Windows and Linux)

**Acceptance source:** `.github/workflows/release.yml`, `scripts/verify-release-certification.py`,
[TEST_COVERAGE.md](TEST_COVERAGE.md) (lines 221-239).

**Status:** ENVIRONMENT_UNVERIFIED. The verifier's self-test runs in CI
(`.github/workflows/ci.yml` line 39). Real Windows and Linux reports have not
been produced for a clean SHA.

**Required:**
- A clean checkout of the exact source commit. The current working tree is not
  clean, and the harness refuses to certify a dirty tree
  (`scripts/test_harness.py` lines 437-439). Use a fresh clone of the commit.
- `TestingSuite/` is gitignored (`.gitignore` line 20) and not tracked, so a
  fresh clone does not contain it. Copy the fixtures in from your working copy,
  and check each SHA-256 against `scripts/test-harness.json`. The harness rejects
  any fixture that does not match.
- Windows: PowerShell, Rust toolchain, Node 22.17 or later, Inno Setup 6.
- Linux: WSL Ubuntu-24.04 (installed per the owner; not checked in this pass).
  Inside WSL, Ubuntu 24.04 needs the native build dependencies listed in
  `.github/workflows/release.yml` (the "Install Ubuntu 24.04 native build
  dependencies" step).

**Commands (exact, from TEST_COVERAGE.md):**

Windows (PowerShell, in the clean checkout):
```powershell
python scripts/test_harness.py release --report target/test-harness/windows.json
```

Linux (WSL, in the same commit's clean checkout):
```sh
python3 scripts/test_harness.py release --report target/test-harness/linux.json
python3 scripts/verify-release-certification.py <full-source-sha> target/test-harness/windows.json target/test-harness/linux.json
```

The verifier self-test is `python scripts/verify-release-certification.py --self-test`.

**Numbered steps:**
1. Make a fresh clone of the exact commit. Confirm `git status` is clean.
2. Copy `TestingSuite/` in and confirm the fixture hashes (the harness does this
   and reports `fixture-integrity` failures).
3. Run the Windows command. Expect `summary` with ten required jobs all passed.
4. Copy `target/test-harness/windows.json` out of the clone.
5. Repeat steps 1-4 inside WSL Ubuntu-24.04 with the Linux command.
6. Run the verifier with the full 40-character SHA and both reports.

**Pass/fail:** pass when the verifier prints
`validated clean release reports for <sha> on Windows and Linux`. Fail on any
rejected report message. Infrastructure failures are neither pass nor fail:
fix the environment and rerun.

**Release dispatch (owner decision):** `.github/workflows/release.yml` is
`workflow_dispatch` with inputs `tag`, `commit`, `local_certification_verified`
and `owner_certification_waiver`. Set `local_certification_verified=true` only
after both real reports pass. If certification cannot be completed, you may set
`owner_certification_waiver=true`; the workflow then warns and records the
release as unverified. The tracker says this waiver is authorised for v1.2.0.
Disclose it in the release notes. A waived release is never reported as
certified. v1.2.0 publication is pre-authorized ([GOAL.md](GOAL.md)).

**Logs:** `target/test-harness/windows.json` and `linux.json`, and the console
output of each command.

**Limitations:** the harness is long (`--timeout` default is 1800 seconds per
job). WSL needs enough memory and disk for the Rust build.

**Recovery:** if a job fails, read its `stderr` in the report, fix the cause,
and rerun the whole suite on the same commit. Do not edit the reports.

---

## G. AP ending visual and audio checks

**Acceptance source:** FP-2-16 (AP ending presentation audit), tracker rows at
[CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md) lines 70, 80, 86-87, and 816.

**Existing evidence (automated, ignored tests in `src/video_export/tests.rs`):**
- `real_chart_presentation_intro_and_ap_results_export` (line 142): exports an
  MP4 to `target/acceptance-output/chart-presentation-e2e.mp4`. The tracker
  records it as passing (59.24 s) and the frozen frames as inspected. Status:
  VERIFIED for that export only.
- `real_chart_presentation_full_ap_ending_audio_fade_hold` (line 2469): checks
  full-duration AP audio, fade to black and hold. Needs
  `TestingSuite/Next RUSH/engine/Next RUSH.zip`,
  `TestingSuite/Next Sekai Engine/skin/ProSeka Faithful 0.8.3.scp`, and the
  `Baumkuchen x Retry Now` level and music under `TestingSuite/Next Sekai Engine/levels/`.
  If fixtures are missing it prints "skipping ... fixtures unavailable" and
  does not verify anything. Status: ENVIRONMENT_UNVERIFIED.
- `ap_ending_audio_is_stretched_and_cut_with_the_configured_length` (line 2824).

**Run commands (Windows, from the repository root; the test names are verified):**
```powershell
cargo test --locked --release --lib video_export::tests::real_chart_presentation_intro_and_ap_results_export -- --ignored --nocapture
cargo test --locked --release --lib video_export::tests::real_chart_presentation_full_ap_ending_audio_fade_hold -- --ignored --nocapture
cargo test --locked --release --lib video_export::tests::ap_ending_audio_is_stretched_and_cut_with_the_configured_length
```
(`--lib` works because `src/lib.rs` declares `pub mod video_export;` and
`video_export.rs` declares `mod tests;`.)

**Interactive steps (owner):**
1. Run the first command. Open `target/acceptance-output/chart-presentation-e2e.mp4`
   and any PNG frames written to `target/acceptance-output/` (check the test body
   for file names).
2. Check that the AP ending holds on its final frame after the ending finishes.
   Confirm the picture stays on that frame and does not jump.
3. Listen to the AP ending audio with headphones. Note whether it starts before
   the visual cue. This is G3.
4. Run the full-duration test and check the fade-to-black and hold, as above.

**Pass/fail:** pass when the frozen frame holds, the fade and hold are as the
test describes, and audio is not audibly early beyond the documented offset.
Fail on a jump, a missing hold or a missing fade.

**Logs:** test output and the MP4 and PNG files in `target/acceptance-output/`.

**Limitations:** the interactive check is not automated. G2 needs the fixtures.

**Recovery:** if fixtures are missing, obtain them from your local copy and
rerun. Do not change the test's expected values.

### G3. AP ending audio starts early when the length is non-default (KNOWN_LIMITATION)

**Established cause:** ffmpeg's `atempo` filter introduces an intrinsic offset.
Measured: about -7 ms for the onset near t=0, and about -20 to -30 ms for later
sounds. Mixing, `adelay`, AAC encoding and muxing contribute 0 ms. Rubberband
did not fix it.

**Code (verified in `src/video_export.rs`, function `ap_ending_tempo_filters`,
lines 3159-3178):** the function returns an empty filter chain when
`tempo = 1.0 / time_scale` is not finite, is not positive, or is exactly `1.0`.
So no `atempo` is inserted at the reference length. Any other length inserts
one or more `atempo` stages (chained for values outside 0.5-100).

**Status:** KNOWN_LIMITATION. No compensation is applied, and none should be
added without an established cause. A replacement stretcher would be an owner
decision; it is not authorised here.

**Owner check:** at the default length, confirm there is no early audio. For a
non-default length, listen as in G step 3 and note the offset.

**Recovery:** none needed; this is a documented limitation.

### G4. Intro, 4:3 and arbitrary resolution (reopened)

Tracker rows (lines 70, 86-87) record interactive acceptance of the intro over
the frozen first frame, the experimental 4:3 1440x1080 reference, and
ultra-experimental arbitrary-resolution auto-scaling as OWNER_DEFERRED. Isolated
exports are preserved in `target/acceptance-output/` by the tests listed above.
These are reopened for maintenance; run the same tests and inspect the output
when you choose.

---

## H. Performance measurements on a quiet host

**Acceptance source:** VM-8-02 (benchmarks on a quiet host), VM-8-11 (record
hardware and software configuration), [PERFORMANCE.md](PERFORMANCE.md),
[MAINTENANCE.md](MAINTENANCE.md) item 10.

**Status:** campaign work, not an owner dependency. No quiet-host measurement is
claimed yet.

**Required quiet-host conditions:** close other applications, pause sync and
updates, plug in power, use the same build for every run. Record hardware
(CPU, GPU, RAM), OS build, Rust and Node versions, and the git SHA.

**Tools (parameters verified in `scripts/`):**
- `scripts/benchmark_gpu_inflight.ps1`: `-Renderer`, `-Engine`, `-Resources`,
  `-Level`, `-Music`, `-Duration`, `-Fps`, `-Width`, `-Height`, `-Runs`,
  `-OutputDirectory`.
- `scripts/benchmark_watch_workers.ps1`: `-RendererPath`, `-Iterations`,
  `-KeepVmAccounting`, `-CollectProfile`, `-OutputPath`.
- `scripts/benchmark_sono_gcc.ps1`: `-Name` (mandatory) and other parameters;
  read the file before running.
- `scripts/benchmark_nse_preview.mjs`: Node script; read its header first.
- Harness: `python scripts/test_harness.py benchmark <SAMPLES.json>`
  (`scripts/test_harness.py`, `benchmark` suite).

**Steps:**
1. Build the release renderer once: `cargo build --release --locked`.
2. Choose one tool. Run at least five measured repetitions with warm-up runs.
3. Record median, minimum, maximum and variability.
4. Keep the output folder and the hardware note.

**Pass/fail:** a run is valid only if it used the same inputs and build for
every repetition. A reproducible slowdown of more than 2-5% needs
investigation (AGENTS.md). Any unavoidable regression needs owner approval
(VM-7-20).

**Limitations:** results depend on the host. Only the host you record is covered.

**Recovery:** if a run is noisy, rerun on a quieter host. Do not discard
results without recording why.

---

## I. Four-digit combo glow and clipping (visual review)

**Acceptance source:** tracker regression row "Combo Sprite Glow Artifacts" and
AUD-001 in [APPLICATION_AUDIT.md](APPLICATION_AUDIT.md) (combo 1000-2545 must
show no hard clipped edge). Criteria CA-7-03, CA-3-16.

**Status:** OWNER_VERIFICATION_REQUIRED. Automated CPU and WGPU tests exist; the
owner visual review has not been recorded. The tracker and AUD-001 disagree on
whether live MV exports at four digits were checked; resolve that as part of
this review.

**Prerequisites:** SIGNAL fixtures under `TestingSuite/` (the live test skips
without them). Windows with NVENC or a software encoder.

**Commands (test names verified in `src/render_ui.rs` and `src/video_export/tests.rs`):**
```powershell
cargo test --locked --release --lib combo_number_surface_never_clips_real_glyphs_or_effects -- --nocapture
cargo test --locked --release --lib combo_number_surface_never_clips_on_wgpu -- --nocapture
cargo test --locked --release --lib real_signal_mv_export_combo_glow_capture -- --nocapture
```

**Numbered steps:**
1. Run the three commands. Record each exit code.
2. Open the PNG written by the live test under `target/signal-glow-check/`
   (name recorded in the tracker as `signal_live_mv_t15.png`).
3. Zoom to the COMBO digits at 1000, 1500, 2000 and 2545 (use a combo value
   from the chart if the test frame does not reach that count).
4. Look for a straight, hard edge or rectangular box around the digits or glow.

**Pass/fail:** pass when all three commands exit 0 and no hard edge is visible
at any four-digit value. Fail on any non-zero exit or visible clip.

**Logs:** the console output of each command and the PNG.

**Limitations:** browser WebGPU capture is not covered by this item.

**Recovery:** if SIGNAL fixtures are missing, the live test prints a skip message
and verifies nothing. Record that; do not treat it as a pass.

## J. Settings and Experiments GUI (egui)

**Acceptance source:** tracker rows "Settings — Dedicated Experiments Tab" and
"Settings — Actual GUI & Runtime Acceptance"; FP-6-06, FP-6-13.

**Status:** OWNER_VERIFICATION_REQUIRED.

**Prerequisites:** a graphical session. Use the isolated profile from section A
(`LOCALAPPDATA` and `SONO_RENDERER_WORKSPACE_PREFERENCES` set to a throwaway folder).

**Commands:**
```powershell
cargo build --release --locked
.\target\release\renderer.exe
```
(Launch only in the foreground session you are watching.)

**Numbered steps:**
1. Launch with the isolated profile. Record the process ID.
2. Open the Experiments tab. Confirm that EXPERIMENTAL and ULTRA EXPERIMENTAL are
   labelled differently and that the arbitrary-resolution warning appears.
3. Change one experimental setting. Use the reset-to-default control. Confirm
   the value returns to its default.
4. Change a setting, close the app, relaunch, and confirm the value persisted.
5. Take a screenshot of the Experiments tab.
6. Stop only the recorded process ID.

**Pass/fail:** pass when each label is correct, reset returns the default, and
the change persists across restart. Fail on a label mismatch, a reset that does
nothing, or a lost value.

**Logs:** screenshots; the isolated profile folder.

**Limitations:** this covers egui only. Browser and Svelte rows are in sections A
and K.

**Recovery:** delete the throwaway folder. Your real profile is not touched.

## K. Browser first-run workflow and responsive layout

**Acceptance source:** FP-3-11 (desktop and tablet layouts), FP-3-17 (ordinary
users need not understand WASM or WebGPU), CA-3-72, CA-3-74, FP-6-15.

**Status:** OWNER_VERIFICATION_REQUIRED.

**Prerequisites:** section B build (`npm --prefix web ci`, `renderer:wasm`, `build`);
Microsoft Edge.

**Numbered steps:**
1. Run `npm --prefix web run preview`. Open the printed URL in Edge.
2. Using only the visible UI, go from a fresh page to a finished export of
   `TestingSuite\Horizon` at default settings. Count the steps. Note any control
   whose purpose was unclear.
3. Open DevTools device mode. Check the layout at 1024x768 and 768x1024. Note any
   overlap, clipped control or unreachable button.
4. Check that the advanced settings are reachable and the Experiments section is
   present and labelled experimental.
5. Save screenshots at both sizes.

**Pass/fail:** pass when the export completes with defaults, no control overlaps
or is unreachable at either size, and each unclear control is recorded. Fail on
a blocked workflow or an unreachable advanced control.

**Logs:** screenshots, the step count, and any browser console errors.

**Limitations:** Edge only. WebGPU capture is in section B.

**Recovery:** stop the preview server process by its recorded ID only.

## L. Watermark visual check (default, custom with default, none)

**Acceptance source:** WM-08 (placement, scaling, typography and preview/export
consistency), WM-02 (three modes in graphical apps).

**Status:** the watermark code and tests are committed (`968de39c`). Automated
comparison is campaign work; see section 0.

**Commands:**
```powershell
cargo test --locked --lib watermark:: -- --nocapture
npm --prefix web test -- watermark
```

**Numbered steps:**
1. Run both commands. Record exit codes.
2. In the egui app, export a short preview at 16:9 with the watermark set to
   default, then to custom with default, then to none. Take one screenshot of
   each.
3. Repeat step 2 at 4:3.
4. Compare the watermark position and size in the screenshots. Check that it does
   not clip at the bottom or right edge.

**Pass/fail:** pass when each mode shows the expected text and none shows the
watermark, with no clipping at either aspect ratio. Fail on any mismatch.

**Logs:** the test output and screenshots.

**Limitations:** CPU and browser parity are checked by the tests, not by this
visual step.

**Recovery:** reset the watermark setting to the default in the isolated profile.

## Notes on scope

- Nothing in this guide authorises a new acceptance waiver or a release
  publication (tracker "Release authorization boundary").
- Owner files, `TestingSuite/` contents and fixtures are not changed by any
  step here.

## Post-release check: FIX-15 on the AMD laptop (added 2026-12-28)

Source: tracker row FIX-15 ([POST_V1_2_0_TRACKER.md](POST_V1_2_0_TRACKER.md)), status
"Fixed, awaiting AMD verification". Owner request from 2026-12-28 (catastrophic-fault
check under the GPU policy). Not a release blocker; the result is recorded only when the
owner reports it.

**Checks still to run on the AMD laptop, with the release that ships the fix (v1.2.2, published
2026-12-28):**

1. AV1 background video: export from the application window. Expect frames to be written
   (no zero-frame hang); if hardware decoding stalls, expect a software fallback.
2. A full export with intro and results screens enabled.
3. Cancel during an export: it should stop promptly.

**Pass/fail:** pass when each export finishes or cancels without a hang, with the expected
frame count and no lost audio sync. Fail on any hang, wrong frame count or blank output.

**Logs:** the application's export log for each run.

**Limitations:** GPU rendering and direct NVENC stalls are not covered by the fix (FIX-15).

**Recovery:** cancel the export; keep the test output directory outside the repository.
