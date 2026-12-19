# Software and bundled asset licensing

This notice applies to the source repository, desktop packages, standalone web
packages, and the resource archives they contain. Each component keeps its own
license and attribution. Inclusion beside Sono-Renderer does not change those
terms.

| Component | Applicable terms | Distribution scope |
| --- | --- | --- |
| Original Sono-Renderer software | AGPL-3.0-or-later; see [LICENSE](LICENSE) | The project license excludes separately licensed assets and third-party code. |
| Vendored Sono-Overlay source fixture | AGPL-3.0; see [`third_party/sono-overlay/LICENSE`](third_party/sono-overlay/LICENSE) | Test fixture in source only; excluded from application release packages. |
| Next SEKAI / ProSeka Faithful presentation assets | Separate applicable asset terms and the maintainer-reported written permission described in [`PROSEKA_FAITHFUL_ASSET_TERMS.md`](PROSEKA_FAITHFUL_ASSET_TERMS.md) | Included with Sono-Renderer web and desktop distributions. This does not open-source the assets or grant downstream rights. |
| Official Next SEKAI default resource items (`coconut-next-sekai-1` effect, particle, background) | Third-party assets with no explicit OSS license in upstream metadata; **not** under AGPL-3.0-or-later | Bundled in `next-sekai-defaults.scp` for out-of-the-box SFX, particles, and background; see attribution table below. |
| Other third-party software dependencies | Their own licenses and notices | See generated `THIRD_PARTY_NOTICES.md` in release packages. |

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
unresolved; do not treat this notice or the project license as clearance for it.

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
**not** licensed under Sono-Renderer's AGPL-3.0-or-later license, and carry no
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
