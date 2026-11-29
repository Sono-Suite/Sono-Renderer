# Development and maintenance

Start with [Architecture](ARCHITECTURE.md), [Building](BUILDING.md), and
[Testing](TESTING.md). The repository root contains the native desktop
application; `web/` contains a separate browser workspace and website.

## Change ownership

- Keep Watch semantics in the renderer core and keep desktop, Linux, and
  browser I/O/rendering adaptations at platform boundaries. The current
  browser core is vendored; update the source provenance and compare behavior
  whenever it changes. The goal is one shared semantic core, not independent
  implementations that happen to render the same fixture.
- Keep user-facing build/run instructions in `BUILDING.md` and
  `INSTALLATION.md`; keep test procedures in `TESTING.md`.
- Keep Cargo dependency notice extraction in
  `scripts/generate-third-party-notices.py`; the PowerShell entry point is a
  Windows packaging wrapper that selects the Windows Cargo target. Keep
  platform-specific FFmpeg distribution text in the shared generator.
- Update `CONFORMANCE.md` for runtime/spec evidence and `COMPATIBILITY.md` for
  engine/package outcomes. Use `PROGRESS.md` for active work. Do not create a
  new report for each investigation when an authoritative document can absorb
  the finding.
- Preserve historical reports and unique local evidence. Archive superseded
  plans with a note pointing to the current status document.
- Keep generated media, test logs, and machine-readable results under
  `artifacts/`; keep build output in ignored `target/` directories.

## Routine checks

Before a native change, run the formatting, Clippy, and test commands in
[Testing](TESTING.md). For browser/shared-core changes, also run its Rust
workspace and frontend checks. Cross-platform semantic changes require the
Windows/Linux/browser comparisons in [Conformance](CONFORMANCE.md).

Use the platform-specific Windows package workflow only for release artifact
validation. Do not claim Linux support until its native Ubuntu 24.04 execution,
CI job, release package, and feature-parity checks pass.
