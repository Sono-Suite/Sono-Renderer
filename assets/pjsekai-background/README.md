# pjsekai-background assets

Image files used by the opt-in generated background (`src/background_gen.rs`,
cargo feature `pjsekai-background`). The feature is on by default; the GUI and
browser option stay off until the user chooses it. The user picks the look:
v1 (old UI, the default) or v3 (new UI).

v1 (old UI):

| File | Use |
| --- | --- |
| `background-base.png` | 2048x1261 base art |
| `side-mask.png` | Mask for the two side jacket strips |
| `mask.png` | 2048x970 blend mask for the final output |
| `frame.png` | 2048x1261 frame overlay (cropped with the output) |

v3 (new UI), in `v3/`. Every layer is 2048x2048:

| File | Use |
| --- | --- |
| `v3/base.png` | Base art, opaque |
| `v3/side_cover.png` | Cover over the side jackets, and again above them |
| `v3/side_mask.png` | Mask (alpha) for the side jacket layer |
| `v3/center_cover.png` | Cover over the centre screens |
| `v3/center_mask.png` | Mask (alpha) for the centre layer |
| `v3/windows.png` | Window layer |
| `v3/bottom.png` | Bottom layer, the top of the composition |

## Source

- v1: taken from the PyPI package `pjsekai_background_gen_pillow` version 0.3.0
  by sevenc-nanashi (`assets/` directory of the package).
- v3: taken from the GitHub project `UntitledCharts/pjsekai-background-gen-pillow-upd`
  (`src/pjsk_background_gen_PIL/assets/v3/`).
- Licence: GPL-3.0 for both. The full licence text is in `LICENSE-GPL-3.0.txt`.
- The image origin is not stated by either upstream project. The artwork is
  likely derived from the game and is not verified as original to the
  upstream author. Treat these images as third-party material.

The project's `AGPL-3.0-or-later` licence does not cover these files. See the
entry for them in [`ASSET_LICENSES.md`](../../ASSET_LICENSES.md).

The browser build keeps a byte-identical copy in
`web/static/pjsekai-background/` (including `v3/`). A web test compares the two
copies. Keep them in sync when replacing a file.

## How to disable or remove

1. Build without the feature: remove `pjsekai-background` from `default` in the
   root `Cargo.toml` and in `web/crates/renderer-core/Cargo.toml` and
   `web/crates/renderer-wasm/Cargo.toml`. The GUI option and the browser
   control are then hidden, and the rest of the renderer builds unchanged.
2. To remove the files entirely, delete `assets/pjsekai-background/` and
   `web/static/pjsekai-background/`, then remove the `ASSET_LICENSES.md` entry
   and the feature-gated code that names them.

Nothing else in the project depends on these images.
