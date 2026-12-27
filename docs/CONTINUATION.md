# Campaign continuation record

Updated 2026-12-27. Objective and approval boundaries: [GOAL.md](GOAL.md).
Acceptance rows: [CAMPAIGN_TRACKER.md](CAMPAIGN_TRACKER.md). Verify this record
against the repository and CI before trusting it.

## Repository state

- Branch `dev`. Pushed through `75b71de` (CI run `52077335661` succeeded).
  `main` is at `4b0c63d`.
- Five later commits and the current documentation correction are local.
  **Do not push `dev` until the DOC-DISC-01 history correction is complete.**
  That correction changes commit hashes, including the ones above.
- `v1.2.0` is tagged but not published.
- `web/static/nse/manifest.json` is the owner's uncommitted change: never commit
  or revert it. Leave `scripts/__pycache__/` alone.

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

- DOC-DISC-01: tracked-file corrections, then history correction. Records and
  the rewrite plan are in the local `TestingSuite/vm-research/` workspace.
- Read-only inspection of published release archives (notes in the same
  workspace; do not modify published assets).
- VM investigation: per-backend comparison of the first 30 entries, then batch
  B2. Writes only to the local workspace while history is being corrected.

## Pending, in order

1. Commit the documentation correction.
2. Correct history, tags and release descriptions; keep a verified backup;
   disable the release workflow while tags are pushed, then re-enable it; verify
   source equivalence and unchanged release assets; push; check CI. Depends on
   1 and on no worker writing tracked files.
3. VM batches B0 to B8 (VM-BIN-01..13), with fixes and tests. B0 also updates
   the matrix inventory after review.
4. Compilation coverage matrix (CC-01..03) alongside each batch; then Firefox
   and Chromium export stage measurements, then measured production
   optimization. Depends on a quiet host.
5. Application audit remainder, Svelte gaps (preview audio), parity items.
6. Post-VM visual regression audit (VR-01..05), only after the production VM
   fixes and optimization. Capture baselines before changing production VM
   behaviour; do not assign the audit earlier.
7. Final `dev` CI, merge to `main`, `main` CI, version bump, replace the
   unpublished tag, attempt certification, dispatch release, verify assets.
8. Activate v1.2.1: baseline audit, then its approved sequence.

## Blockers and limitations

- No item currently waits on the owner. Owner-run checks are listed in
  [OWNER_VERIFICATION_GUIDE.md](OWNER_VERIFICATION_GUIDE.md) and do not block.
- The CPU/WGPU MV test fails locally by the owner-waived 1-step pixel
  difference; threshold unchanged.
- AP ending audio is about 6 ms early: accepted limitation.

## Next executable actions

Commit; run the history correction in a separate clone; review worker reports
as they arrive; assign the next batch when a slot is free.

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
