# Software and bundled asset licensing

This notice applies to the source repository, desktop packages, standalone web
packages, and the resource archives they contain. Each component keeps its own
license and attribution. Inclusion beside Sono-Renderer does not change those
terms.

| Component | Applicable terms | Distribution scope |
| --- | --- | --- |
| Original Sono-Renderer project-owned material | `AGPL-3.0-or-later`; see [LICENSE](LICENSE) (plus custom organization-only additional permission in [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md)) | Applies only to material Sono-Renderer can license. It does not relicense third-party code, assets, or contributor material. |
| Vendored Sono-Overlay source fixture | AGPL-3.0; see [`third_party/sono-overlay/LICENSE`](third_party/sono-overlay/LICENSE) | Test fixture in source only; excluded from application release packages. |
| Next SEKAI / ProSeka Faithful presentation assets | Separate applicable asset terms and the maintainer-reported written permission described in [`PROSEKA_FAITHFUL_ASSET_TERMS.md`](PROSEKA_FAITHFUL_ASSET_TERMS.md) | Included with Sono-Renderer web and desktop distributions. This does not open-source the assets or grant downstream rights. |
| Official Next SEKAI default resource items (`coconut-next-sekai-1` effect, particle, background) | Third-party assets with no explicit OSS license in upstream metadata; not covered by the project-owned-material license | Bundled in `next-sekai-defaults.scp` for out-of-the-box SFX, particles, and background; see attribution table below. |
| Attribution watermark PNG badge (`assets/watermark-attribution.png`) | Pre-rasterized from Noto Sans CJK JP Regular under SIL Open Font License 1.1 (OFL-1.1) | Embedded in desktop and browser builds for the default opt-out attribution watermark. |
| Opt-in generated background images (`assets/pjsekai-background/`, `web/static/pjsekai-background/`: v1 `background-base.png`, `side-mask.png`, `mask.png`, `frame.png`; v3 `v3/*.png`, seven 2048x2048 layers) | v1 is taken from the PyPI package `pjsekai_background_gen_pillow` 0.3.0 by sevenc-nanashi; v3 is taken from `UntitledCharts/pjsekai-background-gen-pillow-upd` (`assets/v3/`). Both are licensed GPL-3.0 (text in `assets/pjsekai-background/LICENSE-GPL-3.0.txt`). The image origin is not stated upstream and is likely game-derived. Not covered by `AGPL-3.0-or-later`. | Bundled, but the option is off until the user chooses it; disabled by removing the `pjsekai-background` cargo feature (see `assets/pjsekai-background/README.md`). |
| SLEEF single-precision math routines, transcribed to Rust in `src/watch_float_math.rs` (and the independent copy used by tests) | Boost Software License 1.0; Copyright Naoki Shibata and contributors; see [`third_party_licenses/SLEEF-BSL-1.0.txt`](third_party_licenses/SLEEF-BSL-1.0.txt) | From https://github.com/shibatch/sleef; used for compatibility with the application's math results. |
| Other third-party software dependencies | Their own licenses and notices | See generated `THIRD_PARTY_NOTICES.md` in release packages. |

`AGPL-3.0-or-later` (and the custom organizational exception in
[LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md)) applies only to material that
the project can license. It does not grant rights to third-party code, assets,
or contributor material. The vendored AGPL-3.0 source fixture remains
test-only; its license applies to that fixture and does not itself license
maintained renderer modules or bundled media.

## ProSeka Faithful presentation assets

The bundled `sono-reference` presentation pack derives from the supplied
Next SEKAI UI Presentation Pack archive. The original source archive SHA-256 is
`19c0fa067fe6f1e8ac87da7106d1b894667b4314cd25e8da9376ce933d892997`; its
size was 41,537,454 bytes and it contained 197 presentation resources. The
reproducible distribution ZIP has its own SHA-256 in
[`web/static/presentation/manifest.json`](web/static/presentation/manifest.json)
and includes the separate asset terms notice.

The maintainer reports indefinite, irrevocable permission from the relevant
contributors to use ProSeka Faithful, and written permission covering this
archive's inclusion in Sono-Renderer web and desktop releases. That permission
supports this project's distribution only within its stated scope. It does
not transfer copyright, claim exclusive ownership for Nexint, relicense
contributor-created material as open source, or grant recipients extra rights
to redistribute, modify, or sublicense the assets. Any rights a recipient has
must come from the applicable rights holders and existing terms.

The supplied archive contains no standalone license, credits file, or
per-resource author/license metadata. Its files are therefore not attributed
individually here, and their contributors must not be presumed to be Nexint.
The archive-level attribution and provenance are preserved in its embedded
[`PROSEKA_FAITHFUL_ASSET_TERMS.md`](web/static/presentation/PROSEKA_FAITHFUL_ASSET_TERMS.md)
and machine-readable manifest. A particular asset whose redistribution rights
are not covered by the maintainer-reported written permission remains
unresolved; do not treat this notice, `AGPL-3.0-or-later`, or
`LICENSE-EXCEPTIONS.md` as clearance for it.

The AGPL-3.0 Sono-Overlay program/source fixture and the ProSeka Faithful
presentation assets are separate components with separate terms. The
Sono-Overlay license does not relicense the assets, and the asset permission
does not replace the source fixture's AGPL obligations. Release packaging
includes the asset notice with the resource archive and carries this document
alongside the application license and third-party notices.

## Official Next SEKAI default resource items (`coconut-next-sekai-1`)

The bundled `next-sekai-defaults.scp` archive (`assets/nse/` and
`web/static/nse/`) contains three official default resource items retrieved from
`https://coconut.sonolus.com/next-sekai` (pinned in
`web/scripts/nse-defaults-lock.json`). These items are third-party assets, are
**not** covered by the license for project-owned material, and carry no
explicit open-source license in their upstream Sonolus API metadata.

| Item | Version | Upstream Author | Collaborator | Source |
| --- | --- | --- | --- | --- |
| `effects/coconut-next-sekai-1` (`Next SEKAI 01`) | v5 | `##:Burrito#1000` | `##:Gaven#508247` | `https://coconut.sonolus.com/next-sekai/sonolus/effects/coconut-next-sekai-1` |
| `particles/coconut-next-sekai-1` (`Next SEKAI`) | v3 | `##:Burrito#1000` | `##:Hyeon2#7895` | `https://coconut.sonolus.com/next-sekai/sonolus/particles/coconut-next-sekai-1` |
| `backgrounds/coconut-next-sekai-1` (`Next SEKAI`) | v2 | `##:Burrito#1000` | — | `https://coconut.sonolus.com/next-sekai/sonolus/backgrounds/coconut-next-sekai-1` |

The archive SHA-256 and per-blob SHA-1 digests are recorded in
`web/scripts/nse-defaults-lock.json`,
`assets/nse/next-sekai-defaults-manifest.json`, and
`web/static/nse/next-sekai-defaults-manifest.json`. Inclusion in
Sono-Renderer does not relicense these assets or grant recipients additional
rights beyond what the upstream rights holders permit.
