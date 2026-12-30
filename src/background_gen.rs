//! Deterministic generated background from a square jacket image.
//!
//! The jacket is warped into two side strips and a centre screen with a flipped
//! reflection below it. The composition is then blended through a mask, cropped
//! to the output height and topped with a frame overlay. The result is RGBA at
//! [`OUTPUT_WIDTH`] x [`OUTPUT_HEIGHT`].
//!
//! The pipeline is pure: it takes the asset bytes and the jacket bytes as input,
//! with no file system, threads or clock. Every operation uses plain IEEE
//! arithmetic on fixed inputs, so the same input gives the same bytes.
//!
//! The image assets are third-party material. They are not the renderer's
//! own artwork. The generator never depends on them directly; callers pass
//! the bytes in. The desktop accessor [`bundled_asset_bytes`] exists only with
//! the `pjsekai-background` cargo feature, and is excluded for `wasm32`, so the
//! browser build never embeds the images.

use anyhow::{ensure, Context, Result};
use image::{imageops::FilterType, ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
use std::io::Cursor;

/// Output width in pixels.
pub const OUTPUT_WIDTH: u32 = 2048;
/// Output height in pixels (the base art cropped by [`CROP_TOP`] at each side).
pub const OUTPUT_HEIGHT: u32 = 970;
/// Width and height of the base art and the side-mask and frame assets.
const BASE_WIDTH: u32 = 2048;
const BASE_HEIGHT: u32 = 1261;
/// Rows removed from the top and from the bottom of the base art.
const CROP_TOP: u32 = (BASE_HEIGHT - OUTPUT_HEIGHT) / 2;

/// Largest accepted jacket file in bytes.
pub const MAX_JACKET_BYTES: usize = 32 * 1024 * 1024;
/// Largest accepted jacket side in pixels.
pub const MAX_JACKET_SIDE: u32 = 8192;
/// Smallest accepted jacket side in pixels.
pub const MIN_JACKET_SIDE: u32 = 16;
/// Largest accepted asset file in bytes.
pub const MAX_ASSET_BYTES: usize = 8 * 1024 * 1024;
/// Working resolution the jacket is normalised to before warping.
const WORKING_SIDE: u32 = 1024;
/// Allocation budget for decoding one image.
const DECODE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;

/// Alpha values used by the centre and strip layers (0.8 and 0.7 as bytes).
const CENTRE_ALPHA: u8 = 204;
const REFLECTION_ALPHA: u8 = 178;
const STRIP_ALPHA: u8 = 204;

/// Encoded PNG bytes for each asset the generator uses.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundAssetBytes<'a> {
    /// 2048x1261 base art.
    pub base: &'a [u8],
    /// 2048x1261 side-strip mask. The alpha channel is used.
    pub side_mask: &'a [u8],
    /// 2048x970 blend mask. Its luminance is used.
    pub mask: &'a [u8],
    /// 2048x1261 frame overlay. The alpha channel is used.
    pub frame: &'a [u8],
}

/// A generated background: top-to-bottom RGBA8 pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratedBackground {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The asset files bundled with the desktop build. Only present with the
/// `pjsekai-background` feature, and never on `wasm32`.
#[cfg(all(feature = "pjsekai-background", not(target_arch = "wasm32")))]
pub fn bundled_asset_bytes() -> BackgroundAssetBytes<'static> {
    BackgroundAssetBytes {
        base: include_bytes!("../assets/pjsekai-background/background-base.png"),
        side_mask: include_bytes!("../assets/pjsekai-background/side-mask.png"),
        mask: include_bytes!("../assets/pjsekai-background/mask.png"),
        frame: include_bytes!("../assets/pjsekai-background/frame.png"),
    }
}

/// Generate the background from a square jacket image.
///
/// `jacket` may be PNG or JPEG. It must be square, with each side between
/// [`MIN_JACKET_SIDE`] and [`MAX_JACKET_SIDE`] pixels, and at most
/// [`MAX_JACKET_BYTES`] bytes.
pub fn generate(assets: &BackgroundAssetBytes<'_>, jacket: &[u8]) -> Result<GeneratedBackground> {
    let base = decode_asset(assets.base, "base art", BASE_WIDTH, BASE_HEIGHT)?;
    let side_mask = decode_asset(assets.side_mask, "side mask", BASE_WIDTH, BASE_HEIGHT)?;
    let mask = luminance(&decode_asset(
        assets.mask,
        "blend mask",
        OUTPUT_WIDTH,
        OUTPUT_HEIGHT,
    )?);
    let frame = decode_asset(assets.frame, "frame", BASE_WIDTH, BASE_HEIGHT)?;
    let jacket = decode_jacket(jacket)?;
    let jacket = image::imageops::resize(&jacket, WORKING_SIDE, WORKING_SIDE, FilterType::Lanczos3);

    let mut strips = blank(BASE_WIDTH, BASE_HEIGHT);
    let mut strip = warp(
        &image::imageops::resize(&jacket, 703, 708, FilterType::Lanczos3),
        &normalised(
            [(0.0, -18.0), (-6.0, 720.0), (704.0, 719.0), (704.0, 2.0)],
            703.0,
            708.0,
        ),
        703,
        708,
    );
    set_alpha(&mut strip, STRIP_ALPHA);
    paste_replace(&mut strips, &strip, 449, 98);

    let mut strip = warp(
        &image::imageops::resize(&jacket, 618, 706, FilterType::Lanczos3),
        &normalised(
            [(1.0, -43.0), (-5.0, 707.0), (621.0, 721.0), (616.0, 2.0)],
            618.0,
            706.0,
        ),
        618,
        706,
    );
    set_alpha(&mut strip, STRIP_ALPHA);
    paste_replace(&mut strips, &strip, 1019, 48);

    let mut centre = blank(BASE_WIDTH, BASE_HEIGHT);
    let shift = 10.0 / f64::from(WORKING_SIDE);
    let mut screen = warp(
        &jacket,
        &[[0.0, 0.0], [-shift, 1.0], [1.0 + shift, 1.0], [1.0, 0.0]],
        470,
        450,
    );
    set_alpha(&mut screen, CENTRE_ALPHA);
    paste_replace(&mut centre, &screen, 787, 189);

    let mut reflection = warp(
        &jacket,
        &[[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]],
        450,
        450,
    );
    set_alpha(&mut reflection, REFLECTION_ALPHA);
    paste_replace(&mut centre, &reflection, 797, 683);

    let mut buffer = alpha_composite(&base, &centre);
    paste_with_mask(&mut buffer, &strips, 0, 0, |x, y| {
        alpha_at(&side_mask, x, y)
    });

    let mut out = RgbaImage::new(OUTPUT_WIDTH, OUTPUT_HEIGHT);
    for y in 0..OUTPUT_HEIGHT {
        for x in 0..OUTPUT_WIDTH {
            let under = *base.get_pixel(x, y + CROP_TOP);
            let over = *buffer.get_pixel(x, y + CROP_TOP);
            let weight = mask.get_pixel(x, y)[0];
            out.put_pixel(x, y, blend_pixel(over, under, weight));
        }
    }

    // The frame sits 145 px above the output, so its row `r` lands on output row
    // `r - CROP_TOP`.
    for fy in 0..BASE_HEIGHT {
        let Some(y) = fy.checked_sub(CROP_TOP) else {
            continue;
        };
        if y >= OUTPUT_HEIGHT {
            continue;
        }
        for x in 0..BASE_WIDTH {
            let top = *frame.get_pixel(x, fy);
            let under = *out.get_pixel(x, y);
            out.put_pixel(x, y, blend_pixel(top, under, top[3]));
        }
    }
    for pixel in out.pixels_mut() {
        pixel[3] = 255;
    }

    Ok(GeneratedBackground {
        width: OUTPUT_WIDTH,
        height: OUTPUT_HEIGHT,
        rgba: out.into_raw(),
    })
}

fn decode_asset(bytes: &[u8], label: &str, width: u32, height: u32) -> Result<RgbaImage> {
    ensure!(
        bytes.len() <= MAX_ASSET_BYTES,
        "{label} asset is {} bytes, above the {MAX_ASSET_BYTES}-byte limit",
        bytes.len()
    );
    let image = decode_with_format(bytes, ImageFormat::Png, DECODE_ALLOC_BYTES)
        .with_context(|| format!("decoding the {label} asset as PNG"))?;
    ensure!(
        image.dimensions() == (width, height),
        "{label} asset must be {width}x{height}, found {}x{}",
        image.width(),
        image.height()
    );
    Ok(image)
}

fn decode_jacket(bytes: &[u8]) -> Result<RgbaImage> {
    ensure!(!bytes.is_empty(), "the jacket image is empty");
    ensure!(
        bytes.len() <= MAX_JACKET_BYTES,
        "the jacket image is {} bytes, above the {MAX_JACKET_BYTES}-byte limit",
        bytes.len()
    );
    let format =
        image::guess_format(bytes).context("the jacket image is not a recognised format")?;
    ensure!(
        matches!(format, ImageFormat::Png | ImageFormat::Jpeg),
        "the jacket image must be PNG or JPEG, found {format:?}"
    );
    let image = decode_with_format(bytes, format, DECODE_ALLOC_BYTES)
        .context("decoding the jacket image")?;
    let (width, height) = image.dimensions();
    ensure!(
        width == height,
        "the jacket image must be square, found {width}x{height}"
    );
    ensure!(
        (MIN_JACKET_SIDE..=MAX_JACKET_SIDE).contains(&width),
        "the jacket image side must be between {MIN_JACKET_SIDE} and {MAX_JACKET_SIDE} px, found {width}"
    );
    Ok(image)
}

fn decode_with_format(bytes: &[u8], format: ImageFormat, alloc: u64) -> Result<RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_JACKET_SIDE);
    limits.max_image_height = Some(MAX_JACKET_SIDE);
    limits.max_alloc = Some(alloc);
    reader.limits(limits);
    let decoded = reader.decode().context("the image could not be decoded")?;
    Ok(decoded.to_rgba8())
}

fn blank(width: u32, height: u32) -> RgbaImage {
    RgbaImage::from_pixel(width, height, Rgba([0, 0, 0, 0]))
}

fn luminance(image: &RgbaImage) -> RgbaImage {
    let mut out = RgbaImage::new(image.width(), image.height());
    for (x, y, pixel) in image.enumerate_pixels() {
        let [r, g, b, _] = pixel.0;
        let luma = (u32::from(r) * 299 + u32::from(g) * 587 + u32::from(b) * 114 + 500) / 1000;
        out.put_pixel(x, y, Rgba([luma as u8, luma as u8, luma as u8, 255]));
    }
    out
}

fn alpha_at(image: &RgbaImage, x: u32, y: u32) -> u8 {
    image.get_pixel(x, y)[3]
}

/// Convert quad corners in source pixels to normalised source coordinates.
fn normalised(corners: [(f64, f64); 4], width: f64, height: f64) -> [[f64; 2]; 4] {
    corners.map(|(x, y)| [x / width, y / height])
}

/// Bilinear quad warp.
///
/// `quad` gives the upper-left, lower-left, lower-right and upper-right corners
/// of the source area in normalised coordinates (0..1 across the source). Each
/// output pixel centre samples the source through the bilinear mapping of the
/// quad. Samples outside the source stay transparent black.
fn warp(src: &RgbaImage, quad: &[[f64; 2]; 4], out_width: u32, out_height: u32) -> RgbaImage {
    let (sw, sh) = src.dimensions();
    let mut out = blank(out_width, out_height);
    for y in 0..out_height {
        let v = (f64::from(y) + 0.5) / f64::from(out_height);
        for x in 0..out_width {
            let u = (f64::from(x) + 0.5) / f64::from(out_width);
            let px = (1.0 - u) * (1.0 - v) * quad[0][0]
                + (1.0 - u) * v * quad[1][0]
                + u * v * quad[2][0]
                + u * (1.0 - v) * quad[3][0];
            let py = (1.0 - u) * (1.0 - v) * quad[0][1]
                + (1.0 - u) * v * quad[1][1]
                + u * v * quad[2][1]
                + u * (1.0 - v) * quad[3][1];
            let sx = px * f64::from(sw);
            let sy = py * f64::from(sh);
            if !(0.0..f64::from(sw)).contains(&sx) || !(0.0..f64::from(sh)).contains(&sy) {
                continue;
            }
            out.put_pixel(x, y, sample_bilinear(src, sx - 0.5, sy - 0.5));
        }
    }
    out
}

fn sample_bilinear(src: &RgbaImage, x: f64, y: f64) -> Rgba<u8> {
    let (w, h) = src.dimensions();
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = x - x0;
    let fy = y - y0;
    let clamp = |value: f64, max: u32| -> u32 { (value.max(0.0) as u32).min(max - 1) };
    let xa = clamp(x0, w);
    let xb = clamp(x0 + 1.0, w);
    let ya = clamp(y0, h);
    let yb = clamp(y0 + 1.0, h);
    let p00 = src.get_pixel(xa, ya).0;
    let p10 = src.get_pixel(xb, ya).0;
    let p01 = src.get_pixel(xa, yb).0;
    let p11 = src.get_pixel(xb, yb).0;
    let mut out = [0u8; 4];
    for channel in 0..4 {
        let top = f64::from(p00[channel]) * (1.0 - fx) + f64::from(p10[channel]) * fx;
        let bottom = f64::from(p01[channel]) * (1.0 - fx) + f64::from(p11[channel]) * fx;
        out[channel] = (top * (1.0 - fy) + bottom * fy).round().clamp(0.0, 255.0) as u8;
    }
    Rgba(out)
}

/// Set every pixel's alpha to `alpha`, keeping colour. Transparent pixels
/// become black at that alpha, as the reference pipeline does.
fn set_alpha(image: &mut RgbaImage, alpha: u8) {
    for pixel in image.pixels_mut() {
        pixel[3] = alpha;
    }
}

/// Overwrite `dst` with `src` at (x, y), clipping to `dst`.
fn paste_replace(dst: &mut RgbaImage, src: &RgbaImage, x: i64, y: i64) {
    for (sx, sy, pixel) in src.enumerate_pixels() {
        let dx = x + i64::from(sx);
        let dy = y + i64::from(sy);
        if dx < 0 || dy < 0 || dx >= i64::from(dst.width()) || dy >= i64::from(dst.height()) {
            continue;
        }
        dst.put_pixel(dx as u32, dy as u32, *pixel);
    }
}

/// Blend `src` onto `dst` at (x, y), with the weight from `mask_at(dst_x, dst_y)`.
fn paste_with_mask(
    dst: &mut RgbaImage,
    src: &RgbaImage,
    x: i64,
    y: i64,
    mask_at: impl Fn(u32, u32) -> u8,
) {
    for (sx, sy, pixel) in src.enumerate_pixels() {
        let dx = x + i64::from(sx);
        let dy = y + i64::from(sy);
        if dx < 0 || dy < 0 || dx >= i64::from(dst.width()) || dy >= i64::from(dst.height()) {
            continue;
        }
        let (dx, dy) = (dx as u32, dy as u32);
        let weight = mask_at(dx, dy);
        let under = *dst.get_pixel(dx, dy);
        dst.put_pixel(dx, dy, blend_pixel(*pixel, under, weight));
    }
}

/// Per-channel weighted blend: `weight/255` of `over`, the rest of `under`.
fn blend_pixel(over: Rgba<u8>, under: Rgba<u8>, weight: u8) -> Rgba<u8> {
    let w = u32::from(weight);
    let mut out = [0u8; 4];
    for channel in 0..4 {
        let value =
            (u32::from(over[channel]) * w + u32::from(under[channel]) * (255 - w) + 127) / 255;
        out[channel] = value as u8;
    }
    Rgba(out)
}

/// Standard "over" composition of `top` onto `bottom` (non-premultiplied).
fn alpha_composite(bottom: &RgbaImage, top: &RgbaImage) -> RgbaImage {
    let mut out = bottom.clone();
    for (x, y, src) in top.enumerate_pixels() {
        let dst = *out.get_pixel(x, y);
        let sa = f64::from(src[3]) / 255.0;
        let da = f64::from(dst[3]) / 255.0;
        let oa = sa + da * (1.0 - sa);
        if oa <= 0.0 {
            out.put_pixel(x, y, Rgba([0, 0, 0, 0]));
            continue;
        }
        let mut pixel = [0u8; 4];
        for channel in 0..3 {
            let value =
                (f64::from(src[channel]) * sa + f64::from(dst[channel]) * da * (1.0 - sa)) / oa;
            pixel[channel] = value.round().clamp(0.0, 255.0) as u8;
        }
        pixel[3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
        out.put_pixel(x, y, Rgba(pixel));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};

    fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(pixels, width, height, ExtendedColorType::Rgba8)
            .expect("test PNG encodes");
        out
    }

    fn gradient_jacket(side: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                pixels.extend_from_slice(&[
                    (x * 255 / side) as u8,
                    (y * 255 / side) as u8,
                    128,
                    255,
                ]);
            }
        }
        png(side, side, &pixels)
    }

    /// Synthetic assets with the bundled dimensions. They do not come from the
    /// third-party files, so these tests run with the feature off too.
    struct SyntheticAssets {
        base: Vec<u8>,
        side_mask: Vec<u8>,
        mask: Vec<u8>,
        frame: Vec<u8>,
    }

    fn synthetic_assets() -> SyntheticAssets {
        let base_pixels: Vec<u8> = (0..BASE_WIDTH * BASE_HEIGHT)
            .flat_map(|i| [(i % 251) as u8, 40, 90, 255])
            .collect();
        let opaque_side: Vec<u8> = (0..BASE_WIDTH * BASE_HEIGHT)
            .flat_map(|_| [0u8, 0, 0, 255])
            .collect();
        let mask_pixels: Vec<u8> = (0..OUTPUT_WIDTH * OUTPUT_HEIGHT)
            .flat_map(|_| [255u8, 255, 255, 255])
            .collect();
        let frame_pixels: Vec<u8> = vec![0u8; (BASE_WIDTH * BASE_HEIGHT * 4) as usize];
        SyntheticAssets {
            base: png(BASE_WIDTH, BASE_HEIGHT, &base_pixels),
            side_mask: png(BASE_WIDTH, BASE_HEIGHT, &opaque_side),
            mask: png(OUTPUT_WIDTH, OUTPUT_HEIGHT, &mask_pixels),
            frame: png(BASE_WIDTH, BASE_HEIGHT, &frame_pixels),
        }
    }

    fn view(assets: &SyntheticAssets) -> BackgroundAssetBytes<'_> {
        BackgroundAssetBytes {
            base: &assets.base,
            side_mask: &assets.side_mask,
            mask: &assets.mask,
            frame: &assets.frame,
        }
    }

    #[test]
    fn output_has_fixed_dimensions_and_rgba_length() {
        let assets = synthetic_assets();
        let out = generate(&view(&assets), &gradient_jacket(64)).expect("generates");
        assert_eq!((out.width, out.height), (2048, 970));
        assert_eq!(out.rgba.len(), 2048 * 970 * 4);
        assert!(
            out.rgba.chunks(4).all(|px| px[3] == 255),
            "output is opaque"
        );
    }

    #[test]
    fn crop_matches_the_reference_145_px_offset() {
        assert_eq!(CROP_TOP, 145);
        assert_eq!(BASE_HEIGHT - 2 * CROP_TOP - 1, OUTPUT_HEIGHT);
    }

    #[test]
    fn generation_is_deterministic() {
        let assets = synthetic_assets();
        let jacket = gradient_jacket(96);
        let first = generate(&view(&assets), &jacket).expect("first run");
        let second = generate(&view(&assets), &jacket).expect("second run");
        assert_eq!(first, second);
    }

    #[test]
    fn jacket_content_changes_the_output() {
        let assets = synthetic_assets();
        let a = generate(&view(&assets), &gradient_jacket(64)).expect("a");
        let mut dark = Vec::new();
        let pixels = vec![10u8; 64 * 64 * 4];
        dark.extend(png(64, 64, &pixels));
        let b = generate(&view(&assets), &dark).expect("b");
        assert_ne!(a.rgba, b.rgba);
    }

    #[test]
    fn rejects_non_square_jacket() {
        let assets = synthetic_assets();
        let pixels = vec![1u8; 64 * 32 * 4];
        let err = generate(&view(&assets), &png(64, 32, &pixels)).unwrap_err();
        assert!(format!("{err:#}").contains("square"), "{err:#}");
    }

    #[test]
    fn rejects_empty_and_unrecognised_jacket_bytes() {
        let assets = synthetic_assets();
        assert!(generate(&view(&assets), &[]).is_err());
        let err = generate(&view(&assets), b"not an image at all").unwrap_err();
        assert!(format!("{err:#}").contains("recognised"), "{err:#}");
    }

    #[test]
    fn rejects_unsupported_jacket_format() {
        let assets = synthetic_assets();
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        let err = generate(&view(&assets), gif).unwrap_err();
        assert!(format!("{err:#}").contains("PNG or JPEG"), "{err:#}");
    }

    #[test]
    fn rejects_jacket_below_minimum_side() {
        let assets = synthetic_assets();
        let small = png(4, 4, &vec![0u8; 4 * 4 * 4]);
        let err = generate(&view(&assets), &small).unwrap_err();
        assert!(format!("{err:#}").contains("side must be"), "{err:#}");
    }

    #[test]
    fn rejects_jacket_above_byte_limit_before_decoding() {
        let assets = synthetic_assets();
        let oversized = vec![0u8; MAX_JACKET_BYTES + 1];
        let err = generate(&view(&assets), &oversized).unwrap_err();
        assert!(format!("{err:#}").contains("limit"), "{err:#}");
    }

    #[test]
    fn rejects_asset_with_wrong_dimensions() {
        let mut assets = synthetic_assets();
        assets.mask = png(2048, 1261, &vec![255u8; 2048 * 1261 * 4]);
        let err = generate(&view(&assets), &gradient_jacket(64)).unwrap_err();
        assert!(
            format!("{err:#}").contains("blend mask asset must be 2048x970"),
            "{err:#}"
        );
    }

    #[test]
    fn rejects_asset_above_byte_limit() {
        let mut assets = synthetic_assets();
        assets.base = vec![0u8; MAX_ASSET_BYTES + 1];
        let err = generate(&view(&assets), &gradient_jacket(64)).unwrap_err();
        assert!(format!("{err:#}").contains("limit"), "{err:#}");
    }

    #[test]
    fn rejects_garbage_asset_bytes() {
        let mut assets = synthetic_assets();
        assets.frame = b"nope".to_vec();
        assert!(generate(&view(&assets), &gradient_jacket(64)).is_err());
    }

    #[cfg(feature = "pjsekai-background")]
    #[test]
    fn bundled_assets_generate_a_textured_output() {
        let out = generate(&bundled_asset_bytes(), &gradient_jacket(128)).expect("bundled assets");
        assert_eq!((out.width, out.height), (2048, 970));
        let first = &out.rgba[..4];
        assert!(
            out.rgba.chunks(4).any(|px| px != first),
            "output is not flat"
        );
    }

    #[cfg(feature = "pjsekai-background")]
    #[test]
    fn jpeg_jacket_is_accepted() {
        use image::codecs::jpeg::JpegEncoder;
        let assets = synthetic_assets();
        let rgb = vec![120u8; 64 * 64 * 3];
        let mut jpeg = Vec::new();
        JpegEncoder::new(&mut jpeg)
            .write_image(&rgb, 64, 64, ExtendedColorType::Rgb8)
            .expect("jpeg encodes");
        let out = generate(&view(&assets), &jpeg).expect("jpeg generates");
        assert_eq!(out.rgba.len(), 2048 * 970 * 4);
    }
}
