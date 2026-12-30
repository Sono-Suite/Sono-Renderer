//! Desktop wiring for the opt-in generated background (`pjsekai-background` feature).
//!
//! The user picks a square PNG or JPEG. The generator (`crate::background_gen`) produces an
//! image from it, and that image replaces the background image of the selected background
//! resource (the Next SEKAI default when the picker chose it). The selected background's
//! data and configuration are kept, which matches the browser side (`set_pjsekai_background`).
//!
//! The generation runs once per render session, when the session loads its background. It
//! never runs per frame.

use crate::background_gen::{
    self, BackgroundAssetBytes, GeneratedBackground, MAX_JACKET_BYTES, MAX_JACKET_SIDE,
    MIN_JACKET_SIDE,
};
use crate::formats::BackgroundAssets;
use anyhow::{bail, Context, Result};
use std::path::Path;

/// Aspect ratio (width / height) of every generated background.
pub const GENERATED_ASPECT_RATIO: f64 =
    background_gen::OUTPUT_WIDTH as f64 / background_gen::OUTPUT_HEIGHT as f64;

/// Message used everywhere the option is set in a build without the feature.
pub const FEATURE_DISABLED_MESSAGE: &str =
    "this build does not include the generated background (pjsekai-background feature); \
     turn off the generated background or use a build with the feature enabled";

/// True when this build can generate backgrounds.
pub const fn available() -> bool {
    cfg!(feature = "pjsekai-background")
}

/// Checks the chosen image without decoding its pixels: the file exists, is a PNG or JPEG
/// within the size limit, and is square within the accepted side range.
pub fn preflight(path: &Path) -> Result<()> {
    if !available() {
        bail!("{FEATURE_DISABLED_MESSAGE}");
    }
    if path.as_os_str().is_empty() {
        bail!("generated background: no image is chosen");
    }
    let metadata = std::fs::metadata(path).with_context(|| {
        format!(
            "generated background image is missing or unreadable: {}",
            path.display()
        )
    })?;
    if !metadata.is_file() {
        bail!(
            "generated background image is not a file: {}",
            path.display()
        );
    }
    if metadata.len() > MAX_JACKET_BYTES as u64 {
        bail!(
            "generated background image is too large ({:.1} MB; the limit is {} MB): {}",
            metadata.len() as f64 / (1024.0 * 1024.0),
            MAX_JACKET_BYTES / (1024 * 1024),
            path.display()
        );
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    if !matches!(extension.as_deref(), Some("png" | "jpg" | "jpeg")) {
        bail!(
            "generated background image must be a PNG or JPEG file: {}",
            path.display()
        );
    }
    let (width, height) = image::ImageReader::open(path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| error.to_string())
        .and_then(|reader| reader.into_dimensions().map_err(|error| error.to_string()))
        .map_err(|error| {
            anyhow::anyhow!(
                "generated background image could not be read ({error}): {}",
                path.display()
            )
        })?;
    if width != height {
        bail!("generated background image must be square, but it is {width}x{height}");
    }
    if !(MIN_JACKET_SIDE..=MAX_JACKET_SIDE).contains(&width) {
        bail!(
            "generated background image sides must be {MIN_JACKET_SIDE} to {MAX_JACKET_SIDE} pixels, but it is {width}x{height}"
        );
    }
    Ok(())
}

/// Replaces the background image with a generated one. The selected background's
/// configuration is kept. Its aspect ratio comes from the generated image, as in the browser.
pub fn replace_background_image(
    background: &mut BackgroundAssets,
    generated: &GeneratedBackground,
) {
    background.width = generated.width;
    background.height = generated.height;
    background.rgba = generated.rgba.clone();
    // The selected background's scale and fit are meant for its own image; the
    // generated image is wide already and covers the screen unstretched.
    background.data.aspect_ratio = None;
    background.data.fit = "cover".to_owned();
    background.data.scale_x = None;
    background.data.scale_y = None;
}

/// Generates from `path` using the given asset bytes and replaces the background image.
#[cfg_attr(not(feature = "pjsekai-background"), allow(dead_code))]
pub(crate) fn apply_with_assets(
    background: &mut BackgroundAssets,
    assets: &BackgroundAssetBytes<'_>,
    path: &Path,
) -> Result<()> {
    preflight(path)?;
    let jacket = std::fs::read(path).with_context(|| {
        format!(
            "generated background image is not readable: {}",
            path.display()
        )
    })?;
    let generated = background_gen::generate(assets, &jacket)
        .with_context(|| format!("generating background from {}", path.display()))?;
    replace_background_image(background, &generated);
    Ok(())
}

/// Replaces the background image with one generated from `path` and the bundled assets.
#[cfg(feature = "pjsekai-background")]
pub fn apply(background: &mut BackgroundAssets, path: &Path) -> Result<()> {
    apply_with_assets(background, &background_gen::bundled_asset_bytes(), path)
}

/// Without the feature there is nothing to generate; the caller reports the error.
#[cfg(not(feature = "pjsekai-background"))]
pub fn apply(_background: &mut BackgroundAssets, _path: &Path) -> Result<()> {
    bail!("{FEATURE_DISABLED_MESSAGE}")
}

/// Applies the generated background to the session's background, when one is chosen. The
/// session calls this once while it loads its resources. `None` leaves the background as it is.
pub fn background_for_session(
    background: Option<BackgroundAssets>,
    jacket: Option<&Path>,
) -> Result<Option<BackgroundAssets>> {
    let Some(jacket) = jacket else {
        return Ok(background);
    };
    let Some(mut background) = background else {
        bail!("the generated background needs a background resource; choose the Next SEKAI default background");
    };
    apply(&mut background, jacket)?;
    Ok(Some(background))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::formats::BackgroundData;
    use crate::render::{RenderConfig, ResourceOverrides};
    use image::{ImageFormat, Rgba, RgbaImage};
    use std::io::Cursor;
    use std::path::PathBuf;

    /// Base-art size the generator requires (the bundled size is private to `background_gen`).
    const BASE_TEST_WIDTH: u32 = 2048;
    const BASE_TEST_HEIGHT: u32 = 1261;

    /// Repo-made PNG of one colour. No third-party artwork is used anywhere in these tests.
    fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
        let image = RgbaImage::from_pixel(width, height, Rgba(color));
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    /// Repo-made square gradient, so the generated output depends on the jacket.
    fn jacket_png(side: u32) -> Vec<u8> {
        let image = RgbaImage::from_fn(side, side, |x, y| {
            Rgba([(x * 255 / side) as u8, (y * 255 / side) as u8, 96, 255])
        });
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        bytes
    }

    /// Stand-in assets with the sizes the generator requires. They are solid colours.
    fn synthetic_assets() -> (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>) {
        (
            solid_png(BASE_TEST_WIDTH, BASE_TEST_HEIGHT, [40, 60, 90, 255]),
            solid_png(BASE_TEST_WIDTH, BASE_TEST_HEIGHT, [255, 255, 255, 255]),
            solid_png(
                background_gen::OUTPUT_WIDTH,
                background_gen::OUTPUT_HEIGHT,
                [200, 200, 200, 255],
            ),
            solid_png(BASE_TEST_WIDTH, BASE_TEST_HEIGHT, [0, 0, 0, 0]),
        )
    }

    fn selected_background() -> BackgroundAssets {
        BackgroundAssets {
            width: 1920,
            height: 1080,
            rgba: vec![7; 1920 * 1080 * 4],
            data: BackgroundData {
                aspect_ratio: Some(16.0 / 9.0),
                fit: "contain".into(),
                color: "#000000".into(),
                scale_x: None,
                scale_y: None,
            },
            configuration: serde_json::from_str(r##"{"blur":0.0,"mask":"#0000"}"##).unwrap(),
        }
    }

    #[test]
    fn preflight_reports_a_missing_image() {
        let directory = tempfile::tempdir().unwrap();
        let missing = directory.path().join("missing.png");
        let text = format!("{:#}", preflight(&missing).unwrap_err());
        if available() {
            assert!(text.contains("missing or unreadable"), "{text}");
        } else {
            assert_eq!(text, FEATURE_DISABLED_MESSAGE);
        }
    }

    #[test]
    fn preflight_rejects_non_square_and_unsupported_images() {
        if !available() {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let wide = directory.path().join("wide.png");
        std::fs::write(&wide, solid_png(64, 32, [1, 2, 3, 255])).unwrap();
        let text = format!("{:#}", preflight(&wide).unwrap_err());
        assert!(text.contains("must be square"), "{text}");

        let tiny = directory.path().join("tiny.png");
        std::fs::write(&tiny, solid_png(8, 8, [1, 2, 3, 255])).unwrap();
        let text = format!("{:#}", preflight(&tiny).unwrap_err());
        assert!(text.contains("sides must be"), "{text}");

        let bitmap = directory.path().join("picture.bmp");
        std::fs::write(&bitmap, solid_png(64, 64, [1, 2, 3, 255])).unwrap();
        let text = format!("{:#}", preflight(&bitmap).unwrap_err());
        assert!(text.contains("PNG or JPEG"), "{text}");

        let broken = directory.path().join("broken.png");
        std::fs::write(&broken, b"not an image").unwrap();
        let text = format!("{:#}", preflight(&broken).unwrap_err());
        assert!(text.contains("could not be read"), "{text}");
    }

    #[test]
    fn preflight_accepts_a_square_repo_made_png() {
        if !available() {
            return;
        }
        let directory = tempfile::tempdir().unwrap();
        let jacket = directory.path().join("jacket.png");
        std::fs::write(&jacket, jacket_png(64)).unwrap();
        preflight(&jacket).unwrap();
    }

    #[test]
    fn generated_background_replaces_the_session_background_image() {
        let directory = tempfile::tempdir().unwrap();
        let jacket = directory.path().join("jacket.png");
        std::fs::write(&jacket, jacket_png(64)).unwrap();
        let (base, side_mask, mask, frame) = synthetic_assets();
        let assets = BackgroundAssetBytes {
            base: &base,
            side_mask: &side_mask,
            mask: &mask,
            frame: &frame,
        };
        let jacket_bytes = std::fs::read(&jacket).unwrap();
        let expected = background_gen::generate(&assets, &jacket_bytes).unwrap();

        let mut background = selected_background();
        apply_with_assets(&mut background, &assets, &jacket).unwrap();

        assert_eq!(background.width, background_gen::OUTPUT_WIDTH);
        assert_eq!(background.height, background_gen::OUTPUT_HEIGHT);
        assert_eq!(background.rgba, expected.rgba);
        assert_eq!(background.data.aspect_ratio, None);
        assert_eq!(background.data.fit, "cover");
        assert_eq!(
            (background.data.scale_x, background.data.scale_y),
            (None, None)
        );
        // The selected background's configuration is kept.
        assert_eq!(background.configuration.mask, "#0000");
    }

    #[test]
    fn resource_override_round_trips_and_old_files_load_without_it() {
        let overrides = ResourceOverrides {
            pjsekai_jacket: Some(PathBuf::from("art/jacket.png")),
            background_name: Some("coconut-next-sekai-1".into()),
            ..ResourceOverrides::default()
        };
        let value = serde_json::to_value(&overrides).unwrap();
        assert_eq!(value["pjsekai_jacket"], "art/jacket.png");
        let restored: ResourceOverrides = serde_json::from_value(value).unwrap();
        assert_eq!(restored, overrides);

        let unset = serde_json::to_value(ResourceOverrides::default()).unwrap();
        assert!(unset.get("pjsekai_jacket").is_none());
        let old: ResourceOverrides =
            serde_json::from_str(r#"{"particles":null,"effects":null,"background":null,"particle_name":null,"effect_name":null,"background_name":null}"#)
                .unwrap();
        assert_eq!(old.pjsekai_jacket, None);
    }

    #[test]
    fn missing_generated_image_fails_render_input_preflight() {
        let directory = tempfile::tempdir().unwrap();
        let engine = directory.path().join("engine.zip");
        let resources = directory.path().join("resources.scp");
        std::fs::write(&engine, b"placeholder").unwrap();
        std::fs::write(&resources, b"placeholder").unwrap();
        let config = RenderConfig {
            engine,
            resources,
            resource_overrides: ResourceOverrides {
                pjsekai_jacket: Some(directory.path().join("missing.png")),
                ..ResourceOverrides::default()
            },
            ..RenderConfig::default()
        };
        let text = format!("{:#}", config.check_resource_inputs().unwrap_err());
        if available() {
            assert!(text.contains("generated background image"), "{text}");
        } else {
            assert!(text.contains(FEATURE_DISABLED_MESSAGE), "{text}");
        }
    }

    #[test]
    fn session_background_is_untouched_without_a_generated_image() {
        let background = selected_background();
        let kept = background_for_session(Some(background.clone()), None).unwrap();
        assert_eq!(kept.map(|kept| kept.rgba), Some(background.rgba));
        assert!(background_for_session(None, None).unwrap().is_none());
    }
}
