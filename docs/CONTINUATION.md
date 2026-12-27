# Campaign continuation record

Updated 2026-12-27. Objective and approval boundaries: [GOAL.md](GOAL.md).
Acceptance rows: [CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md). Verify this record
against the repository and CI before trusting it.

## Repository state

- Branch `dev`; history was corrected on 2026-12-27 (DOC-DISC-01), so commit
  hashes from earlier records changed. Cited hashes in `docs/` were updated; CI
  run pages and published manifests keep the earlier ones. Re-clone or reset
  older clones; do not merge old history back.
- `main` is at `ee1d976`.
- `v1.2.0` is tagged but not published.
- Leave `web/static/nse/manifest.json` and `scripts/__pycache__/` alone.

## Completed

Watermark modes; browser checkpoint seeking; egui parity; build information
footer; CI trigger optimization; browser export stage timing; profile, lock and
worker failure fixes (AUD-008/011/012); Testing VM `Sign`, `Frac`, `Judge`
corrections; re-audit of the `independent` VM entries (8 remain); literal
arithmetic and rounding tests; open-criteria reconciliation; owner verification
guide.

## Standing rule for workers

The Testing VM is the independent reference; production is never its reference
(AGENTS.md, "Reference direction"). Put this in every VM brief. Drafted backend
parity tests whose expected values came from the interpreter show consistency
only; each needs an independent source before it asserts correctness.

## Active

- DOC-DISC-01: repository history, tags and release descriptions are corrected.
  Remaining: the owner-authorized repackaging of affected release archives
  (prepared locally first, then reviewed and uploaded), with a neutral packaging
  revision note. Private records are in `TestingSuite/vm-research/`.
- VM: batches B1 to B4 have specification and static backend records. Suspected
  backend divergences (B2, B4) are being reproduced with executable tests
  against independently supported expectations. None is fixed yet.

## Pending, in order

1. Review and upload the repackaged archives; verify downloads and checksums.
2. VM Phase 1 (VM-SEQ-01): finish B0 to B8 and inventory reconciliation; then
   restructure the VM test infrastructure (VM-TEST-01..14; audit and design
   first, reviewed before changes) and strengthen the Testing VM from
   independent evidence (missing instructions,
   VM-REF-01, edge cases, memory, order, side effects, lifecycle, numerics).
3. VM Phase 2 (VM-SEQ-02): correct production backends; capture visual
   baselines before the first change in behaviour.
4. VM Phase 3 (VM-SEQ-03): measured production optimization, with the
   compilation coverage matrix (CC-01..03). No substantive VM optimization
   before this; baseline measurements may run earlier on a quiet host.
5. VM Phase 4 (VM-SEQ-04): post-VM visual regression audit (VR-01..05).
6. Alongside the above: application audit remainder, Svelte gaps (preview
   audio), parity items, other renderer maintenance.
7. Final `dev` CI, merge to `main`, `main` CI, version bump, replace the
   unpublished tag, attempt certification, dispatch release, verify assets.
8. Activate v1.2.1: baseline audit, then its approved sequence.

## Temporary worker exception (owner, 2026-12-27)

Up to five active Haiku workers while the remaining VM research batches (B5 to
B8 and their consolidation) are open. The two extra slots are research only: no
production changes, builds, benchmarks or history changes, and they must not
interfere with implementation workers. The limit returns to three automatically
when those batches and their documentation are complete; the exception does not
extend to implementation, optimization, release work or v1.2.1.

## Blockers and limitations

- No item currently waits on the owner. Owner-run checks are listed in
  [OWNER_VERIFICATION_GUIDE.md](OWNER_VERIFICATION_GUIDE.md) and do not block.
- The CPU/WGPU MV test fails locally by the owner-waived 1-step pixel
  difference; threshold unchanged.
- AP ending audio is about 6 ms early: accepted limitation.

## Next executable actions

Review worker reports as they arrive; keep at most three workers; assign B5 when
a slot is free.

## Recovery

- Claude Code uses one session-only one-shot timer (current id `043f39fe`, due
  2026-12-27 09:03 UTC). When it fires, schedule the next about 301 minutes
  later before starting work. Keep at most one.
- The timer in the tracker header belongs to Gemini's independent watchdog. Do
  not create, change or cancel it.
- **If the session or timer ends**, nothing resumes automatically. The owner
  starts a new session in this repository and says: "Continue the campaign from
  docs/CONTINUATION.md." That session then: reads GOAL.md, AGENTS.md and this
  record; checks `git status`, `git log`, `origin` and recent CI; reads the
  notes in `TestingSuite/vm-research/`; assumes earlier workers are gone and
  inspects their output before reassigning; checks for running builds it did not
  start and leaves them alone; creates one recovery timer; continues with the
  first unfinished pending item. Do not restart completed work.
