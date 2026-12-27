# Application audit ledger

Opened 2026-12-27 for the v1.2.0 application-wide audit. "Confirmed" means
reproduced or proven from source; "Suspected" still needs reproduction.

| ID | Interfaces | Severity | Observation and reproduction | Root cause | Status | Commit | Verification / limitations |
| --- | --- | --- | --- | --- | --- | --- | --- |
| AUD-001 | native, browser | High | Combo number and glow clipped with hard edges at four digits (owner screenshot, combo 2545) | Isolation surface sized from the layout box, not the drawn glyphs | Fixed | `fix(hud)` | CPU and WGPU tests, real MV exports at five aspect ratios, browser CPU capture; browser WebGPU capture outstanding |
| AUD-002 | native, browser | High | Replay touches would never match a real replay | Decoder assumed seconds, a lifetime array and one delta chain; compatibility research shows otherwise | Fixed, not yet committed | — | Compatibility research and synthetic fixtures; no genuine replay file |
| AUD-003 | Svelte desktop | High | Desktop window opened on a route that returned 404 | Route and local-host handling | Partly committed | `fix(web)` (host list) | Real window validation in progress |
| AUD-004 | native | Low | AUTO badge cut off at the right edge of a 1080x1080 export (SIGNAL, t=235.5 s) | Not investigated | Suspected | — | One export; compare with the reference client behaviour first |
| AUD-005 | browser | Medium | Page enables the presentation HUD by default while the shared schema default is off | Page state not taken from the schema | Suspected | — | Intended default needs checking against v1.1.2 behaviour |
| AUD-006 | browser | Low | Fast HUD is labelled Experimental in one place and Stable in another | Inconsistent labels | Confirmed, open | — | Source inspection |
| AUD-007 | browser | Medium | Replay touches are not drawn on the WebGPU bitmap preview path; export asks for the CPU backend | Overlay exists only for RGB frames | Confirmed, open | — | Source inspection |
