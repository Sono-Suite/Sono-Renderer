# pjsekai-background assets

Image files used by the opt-in generated background (`src/background_gen.rs`,
cargo feature `pjsekai-background`). The feature is on by default; the GUI and
browser option stay off until the user chooses it.

| File | Use |
| --- | --- |
| `background-base.png` | 2048x1261 base art |
| `side-mask.png` | Mask for the two side jacket strips |
| `mask.png` | 2048x970 blend mask for the final output |
| `frame.png` | 2048x1261 frame overlay (cropped with the output) |

## Source

- Taken from the PyPI package `pjsekai_background_gen_pillow` version 0.3.0 by
  sevenc-nanashi (`assets/` directory of the package).
- Licence: GPL-3.0. The full licence text is in `LICENSE-GPL-3.0.txt`.
- The image origin is not stated by the upstream package. The artwork is
  likely derived from the game and is not verified as original to the
  upstream author. Treat these images as third-party material.

The project's `AGPL-3.0-or-later` licence does not cover these files. See the
entry for them in [`ASSET_LICENSES.md`](../../ASSET_LICENSES.md).

The browser build keeps a byte-identical copy in
`web/static/pjsekai-background/`. A web test compares the two copies. Keep them
in sync when replacing a file.

## How to disable or remove

1. Build without the feature: remove `pjsekai-background` from `default` in the
   root `Cargo.toml` and in `web/crates/renderer-core/Cargo.toml` and
   `web/crates/renderer-wasm/Cargo.toml`. The GUI option and the browser
   control are then hidden, and the rest of the renderer builds unchanged.
2. To remove the files entirely, delete `assets/pjsekai-background/` and
   `web/static/pjsekai-background/`, then remove the `ASSET_LICENSES.md` entry
   and the feature-gated code that names them.

Nothing else in the project depends on these images.
