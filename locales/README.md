# Localization resources

Sono-Renderer ships interface strings in `locales/`. The application validates
locale data during native CI and release qualification with
`scripts/validate-locales.ps1`.

When updating a translation, preserve message keys and placeholder syntax
across locale files. Verify the resource set with the validation command
before submitting the change. Localization data is shared by native and web
interfaces; keep the user-visible wording and placeholders compatible.
