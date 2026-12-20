# Next SEKAI UI Presentation Pack source archive

`source.zip` is the preserved supplied source archive used to create the
renderer distribution ZIP. Its SHA-256 is
`19c0fa067fe6f1e8ac87da7106d1b894667b4314cd25e8da9376ce933d892997`.
The distribution archive embeds `PROSEKA_FAITHFUL_ASSET_TERMS.md` and has a
separate hash in `web/static/presentation/manifest.json`.

To reproduce the distribution archive, run from `web/`:

```sh
npm ci
npm run presentation:package
npm run presentation:verify
```

The package command requires the exact reviewed source hash in its npm script.
Updating upstream content requires reviewing its provenance and applicable
rights first, placing the reviewed archive here, updating the pinned SHA-256
in `web/package.json`, and recording the update in the presentation manifest.
It does not query or select an arbitrary latest release.

The archive's presentation assets are separately licensed. See
[`ASSET_LICENSES.md`](../../ASSET_LICENSES.md) and the terms notice embedded
in the generated distribution ZIP. Neither this archive nor its terms notice
grants downstream users additional rights.
