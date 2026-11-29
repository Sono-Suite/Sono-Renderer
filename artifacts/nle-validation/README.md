# NLE validation artifacts

This directory holds generated evidence for the synthetic NLE validation
fixtures. The checked-in `adjustment-layer-validation.md` records the test
setup and the hashes reported when its PNGs were inspected.

As of 2026-11-29, the PNG files referenced by the historical reports below are
not present in this checkout. Their filenames and recorded hashes remain in
those reports, but the image contents cannot be reviewed or re-hashed here.
Treat those as historical report evidence, not as a current visual validation.

Missing historical outputs include:

- `adjustment-layer-inactive.png` and `adjustment-layer-active.png`
- `standalone-landscape-1920x1080.png` and `standalone-vertical-1080x1920.png`
- `standalone-png-jpeg-and-solid.png` and `source-monitor-video-at-1.25s.png`
- `transition-trimmed-retimed-preview.png`

The old combo-glow calibration report also names `combo-glow-light-2.png`,
`combo-glow-light-19.png`, and `combo-glow-light-112.png`; these files are
likewise unavailable in the current checkout.

The related reports are [Follow-up 32.5](../../docs/reports/follow-ups/SONO_RENDERER_FOLLOWUP_32_5_REPORT.md),
[Follow-up 32.6](../../docs/reports/follow-ups/SONO_RENDERER_FOLLOWUP_32_6_REPORT.md),
[Follow-up 32.7](../../docs/reports/follow-ups/SONO_RENDERER_FOLLOWUP_32_7_REPORT.md),
[Follow-up 32.8](../../docs/reports/follow-ups/SONO_RENDERER_FOLLOWUP_32_8_REPORT.md),
[adjustment-layer validation](adjustment-layer-validation.md), and the
[combo-glow calibration](../../docs/COMBO_GLOW_LIGHT_CALIBRATION.md).

The PNGs can be recreated by running the corresponding documented ignored
integration tests with their required local fixtures and FFmpeg installation.
The tests and commands may overwrite files in this directory.
