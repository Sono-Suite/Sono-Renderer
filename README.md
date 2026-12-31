# Sono-Renderer

> [!NOTE]
> **Sono-Renderer is approaching feature completion.**
>
> As this project matures fully, Sono-Renderer will undergo a final release cycle (v1.3.0 --> v1.8.x), with as many patch releases within each minor version as bug fixes and optimization need, and then enter maintenance mode.
>
> I do intend to keep up with Sonolus updates, but for the most part, this program is effectively complete. Please do not ask for additional features outside the scope of this project.
>
> Thank you to everyone who has used, tested, and supported Sono-Renderer! :)

Sono-Renderer is a quick, efficient and lightweight Sonolus 1.1.5 renderer, with arbitrary engine, skin, presentation UI, and particle / SFX support, as well as a bunch of other neat features!

To put it simply: "From Mind to Video, AS SOON AS POSSIBLE."

Web: https://sono.nexint.ca/renderer  
Files: https://files.nexint.ca/share/mei2S15D (this shouldn't be necessary anymore, these are pre-bundled into newer releases, but still exist for your convenience)

## Get started

Download the Windows installer or portable archive, Linux archive, or standalone browser distribution from [GitHub Releases](https://github.com/Sono-Suite/Sono-Renderer/releases). Browser users can also use the hosted renderer when available.

For local development, see [building](docs/DEVELOPMENT.md). For importing charts, selecting engines and resources, profiles, preview, and export, see the [user guide](docs/USAGE.md).

## Credit

Crediting Sono-Renderer is appreciated, but not strictly required (the watermark suffices as credit). This concerns videos you make with the renderer and does not change the licence terms for its code.

* Note: I could enforce a crediting system, and I did in the past. Numerous projects before and after this one (Sono-Overlay, Sekai-Overlay, UnCh's Renderer, TootieJin's pjsekai-overlay-append, and Nanashi's pjsekai-overlay) ALL have enforced crediting in some shape or form. However, this project does not have forced crediting, and I do not intend to enforce crediting requirements. I'm doing this because I dislike forced crediting on projects myself, and I also use Sono-Renderer myself in my content workflows to speed up my personal charting workflow.

Forced crediting, especially on open-source software and AI generated software is a terrible take in my honest opinion, and I do not intend to force credit any longer.

However, I'll ask you to credit regardless, as crediting is a good faith move instead of strictly mandatory!

(This does not affect any OSS obligations or AGPL obligations. Developers are still required to follow the relevant software licenses when using Sono-Renderer.)

## Documentation

- [Installation and platform requirements](docs/INSTALLATION.md)
- [User guide](docs/USAGE.md)
- [Fetching a chart by ID or URL](docs/USAGE.md#fetch-a-chart-by-id-or-url) (desktop and `chart acquire`). Please don't use other people's charts without their permission.
- [Developer and architecture documentation](docs/DEVELOPMENT.md)
- [Compatibility and conformance evidence](docs/CONFORMANCE.md)
- [Operations and release procedures](docs/OPERATIONS.md)
- [Maintenance backlog and test harness plan](docs/MAINTENANCE.md)
- [Historical documentation index](docs/archive/README.md)

The root [LICENSE](LICENSE), [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md), and [third-party notices](ASSET_LICENSES.md) remain authoritative for legal terms and attribution. Separately licensed bundled resources retain their embedded terms.

## Project / AI Disclosure

Note 1: I do not claim to have written any of the code in this project, as I do not personally know the programming language Rust. This project is AI assisted "to the absolute extreme", and if you don't like that, it's fine. However, please make the distinction that I am not going to turn my YouTube content flow and actual creative works into an AI slop machine. AI content slop is not something that I endorse in any way, shape or form. Please understand my intention with this project is not to claim that I wrote the code in this project, but to provide a tool that helps automate the chart production process much, much quicker.

Note 2: For transparency, here's the agents I used:

- Codex for the initial implementation (spammed GPT-6 Luna)
- Antigravity for implementation (Gemini 4 Helium)
- Claude for bugfixing + other difficult work (Claude Sonnet 5.6 + Claude Haiku 5.5)

I hear there's going to be a new renderer around that doesn't use AI, and I'll be recommending that when they reach feature parity (or close to feature parity) with this project. I still don't know how this project is the default for a lot of people... I'll try to fix issues as they come though.

Note 3: The majority of Sono-Renderer work is labelled as **`AGPL-3.0-or-later`** in [LICENSE](LICENSE). A custom, organization-only additional permission for official projects and repositories of **UntitledCharts** (`https://github.com/UntitledCharts`), **Next-SEKAI** (`https://github.com/Next-SEKAI`), and **Sonolus** (`https://github.com/Sonolus`) is documented in [LICENSE-EXCEPTIONS.md](LICENSE-EXCEPTIONS.md). Downstream recipients outside those organizations remain subject to `AGPL-3.0-or-later` unless separately authorized. Separately licensed third-party material retains its own terms (see [ASSET_LICENSES.md](ASSET_LICENSES.md)).

Note 4: This project is not claiming complete Sonolus compatibility. Please reference official Sonolus if something feels off, and if there is a noticeable difference, report it, and exactly what settings and hardware you used.

## Acknowledgements:

Zihad - Sonolus Renderer Code provided as reference

LittleYang0531 - More rendering code provided as reference

qwewqa / Hyeon - Next Sekai Preview implementation for development reference

Burrito (Sonolus) - literally the entire reason this exists, W

Being mentioned here does not necessarily mean that they have endorsed this project. Credit is given to acknowledge the people who made related works that contribute to its testing.

All developers whose code was provided to AI as a development reference were made explicitly aware and gave permission for my use case of their code. Again, this permission does not imply endorsement of Sono-Renderer.