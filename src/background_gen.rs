//! Deterministic generated background from a square jacket image.
//!
//! Two looks are available ([`BackgroundStyle`]). v1 (old UI) warps the jacket into
//! two side strips and a centre screen with a flipped reflection below it, blends the
//! composition through a mask, crops it to the output height and topped with a frame
//! overlay; the result is RGBA at [`OUTPUT_WIDTH`] x [`OUTPUT_HEIGHT`]. v3 (new UI)
//! warps the jacket into four side quads and two centre quads with homographies and
//! composites them over the base art; the result is square, [`V3_SIZE`] x [`V3_SIZE`].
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
use image::{ImageFormat, ImageReader, Limits, Rgba, RgbaImage};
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
    let jacket = resize_lanczos3(&jacket, WORKING_SIDE, WORKING_SIDE);

    let mut strips = blank(BASE_WIDTH, BASE_HEIGHT);
    let mut strip = warp(
        &resize_lanczos3(&jacket, 703, 708),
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
        &resize_lanczos3(&jacket, 618, 706),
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

/// Lanczos3 resize: vertical pass into `f32`, then horizontal pass with rounding.
///
/// This is the algorithm of `image::imageops::resize`, which takes `sin` from the
/// platform's maths library and so gives slightly different bytes on different
/// systems. The pinned `libm` keeps the output identical everywhere.
fn resize_lanczos3(src: &RgbaImage, new_width: u32, new_height: u32) -> RgbaImage {
    let (width, height) = src.dimensions();
    if (new_width, new_height) == (width, height) {
        return src.clone();
    }
    let mut tall = vec![[0.0f32; 4]; width as usize * new_height as usize];
    for y in 0..new_height {
        let (left, weights) = lanczos3_weights(y, height, new_height);
        for x in 0..width {
            let mut sum = [0.0f32; 4];
            for (i, weight) in weights.iter().enumerate() {
                let pixel = src.get_pixel(x, left + i as u32);
                for channel in 0..4 {
                    sum[channel] += f32::from(pixel[channel]) * weight;
                }
            }
            tall[y as usize * width as usize + x as usize] = sum;
        }
    }
    let mut out = RgbaImage::new(new_width, new_height);
    for x in 0..new_width {
        let (left, weights) = lanczos3_weights(x, width, new_width);
        for y in 0..new_height {
            let mut sum = [0.0f32; 4];
            for (i, weight) in weights.iter().enumerate() {
                let pixel = tall[y as usize * width as usize + left as usize + i];
                for channel in 0..4 {
                    sum[channel] += pixel[channel] * weight;
                }
            }
            out.put_pixel(x, y, Rgba(sum.map(|v| v.clamp(0.0, 255.0).round() as u8)));
        }
    }
    out
}

/// First source index and normalised weights for output position `out`.
fn lanczos3_weights(out: u32, length: u32, new_length: u32) -> (u32, Vec<f32>) {
    let ratio = length as f32 / new_length as f32;
    let scale = if ratio < 1.0 { 1.0 } else { ratio };
    let support = 3.0 * scale;
    let centre = (out as f32 + 0.5) * ratio;
    let left = ((centre - support).floor() as i64).clamp(0, i64::from(length) - 1);
    let right = ((centre + support).ceil() as i64).clamp(left + 1, i64::from(length));
    let centre = centre - 0.5;
    let sinc = |t: f32| {
        let a = t * std::f32::consts::PI;
        if t == 0.0 {
            1.0
        } else {
            libm::sinf(a) / a
        }
    };
    let mut weights: Vec<f32> = (left..right)
        .map(|i| {
            let x = (i as f32 - centre) / scale;
            if x.abs() < 3.0 {
                sinc(x) * sinc(x / 3.0)
            } else {
                0.0
            }
        })
        .collect();
    let total: f32 = weights.iter().sum();
    for weight in &mut weights {
        *weight /= total;
    }
    (left as u32, weights)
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

/// Side length of the v3 ("new UI") art and of every v3 layer, in pixels. The v3 image
/// is square; the selected background's layout (see [`BackgroundStyle::layout`]) fits it.
pub const V3_SIZE: u32 = 2048;

/// Canvas corners (top-left, top-right, bottom-left, bottom-right) of each v3 quad. The
/// mirrored quads list their corners with the bottom ones first, which flips the image.
const V3_LEFT_NORMAL: [(f64, f64); 4] = [
    (565.0, 601.0),
    (1184.0, 573.0),
    (632.0, 1171.0),
    (1227.0, 1122.0),
];
const V3_RIGHT_NORMAL: [(f64, f64); 4] = [
    (966.0, 543.0),
    (1414.0, 511.0),
    (954.0, 965.0),
    (1391.0, 964.0),
];
const V3_LEFT_MIRROR: [(f64, f64); 4] = [
    (632.0, 1512.0),
    (1257.0, 1486.0),
    (597.0, 1012.0),
    (1198.0, 1009.0),
];
const V3_RIGHT_MIRROR: [(f64, f64); 4] = [
    (954.0, 1563.0),
    (1394.0, 1608.0),
    (942.0, 1143.0),
    (1367.0, 1157.0),
];
const V3_CENTRE_NORMAL: [(f64, f64); 4] = [
    (824.0, 666.0),
    (1225.0, 666.0),
    (833.0, 1048.0),
    (1216.0, 1048.0),
];
const V3_CENTRE_MIRROR: [(f64, f64); 4] = [
    (830.0, 1458.0),
    (1215.0, 1458.0),
    (833.0, 1116.0),
    (1216.0, 1116.0),
];

/// The unit square's corners, in the same order as the quad corners above.
const UNIT_CORNERS: [(f64, f64); 4] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];

/// Encoded PNG bytes for each layer of the v3 ("new UI") generator. All are
/// [`V3_SIZE`] square.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundV3AssetBytes<'a> {
    /// Base art, opaque.
    pub base: &'a [u8],
    /// Side cover layer, composited over the side jackets and again above them.
    pub side_cover: &'a [u8],
    /// Side mask. Its alpha limits the side jacket layer.
    pub side_mask: &'a [u8],
    /// Centre cover layer, composited over the centre screens.
    pub center_cover: &'a [u8],
    /// Centre mask. Its alpha limits the centre layer.
    pub center_mask: &'a [u8],
    /// Window layer, above the sides and the cover.
    pub windows: &'a [u8],
    /// Bottom layer, the top of the composition.
    pub bottom: &'a [u8],
}

/// The bundled asset bytes for both generator styles.
#[derive(Clone, Copy, Debug)]
pub struct BackgroundAssetSet<'a> {
    pub v1: BackgroundAssetBytes<'a>,
    pub v3: BackgroundV3AssetBytes<'a>,
}

/// Which generated look to use. v3 (new UI) is the default; v1 output never changes.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum BackgroundStyle {
    /// v1 (old UI). Kept for saved files that predate the v3 default.
    V1,
    /// v3 (new UI). The default look for new generated backgrounds.
    #[default]
    V3,
}

/// How a generated image is laid out in the selected background's frame. The values
/// mirror the fields of the background data they are written to.
#[derive(Clone, Debug, PartialEq)]
pub struct GeneratedLayout {
    pub aspect_ratio: Option<f64>,
    pub fit: &'static str,
    pub scale_x: Option<f64>,
    pub scale_y: Option<f64>,
}

impl BackgroundStyle {
    /// The name used on the command line and in the browser (`"v1"` or `"v3"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::V1 => "v1",
            Self::V3 => "v3",
        }
    }

    /// Parses `"v1"` or `"v3"`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "v1" => Some(Self::V1),
            "v3" => Some(Self::V3),
            _ => None,
        }
    }

    /// Pixel size of the image this style generates.
    pub const fn output_size(self) -> (u32, u32) {
        match self {
            Self::V1 => (OUTPUT_WIDTH, OUTPUT_HEIGHT),
            Self::V3 => (V3_SIZE, V3_SIZE),
        }
    }

    /// The layout the generated image takes in the selected background. v1 is wide and
    /// covers the screen unscaled. v3 is square and uses the Next SEKAI background data
    /// (16:9 contain with its scale), set explicitly so it works for any selected background.
    pub fn layout(self) -> GeneratedLayout {
        match self {
            Self::V1 => GeneratedLayout {
                aspect_ratio: None,
                fit: "cover",
                scale_x: None,
                scale_y: None,
            },
            Self::V3 => GeneratedLayout {
                aspect_ratio: Some(1.778),
                fit: "contain",
                scale_x: Some(1.282),
                scale_y: Some(2.279),
            },
        }
    }
}

/// Generates the image for `style` from the asset set.
pub fn generate_style(
    style: BackgroundStyle,
    assets: &BackgroundAssetSet<'_>,
    jacket: &[u8],
) -> Result<GeneratedBackground> {
    match style {
        BackgroundStyle::V1 => generate(&assets.v1, jacket),
        BackgroundStyle::V3 => generate_v3(&assets.v3, jacket),
    }
}

/// The v3 layer PNGs bundled with the desktop build (`assets/pjsekai-background/v3/`).
#[cfg(all(feature = "pjsekai-background", not(target_arch = "wasm32")))]
pub fn bundled_v3_asset_bytes() -> BackgroundV3AssetBytes<'static> {
    BackgroundV3AssetBytes {
        base: include_bytes!("../assets/pjsekai-background/v3/base.png"),
        side_cover: include_bytes!("../assets/pjsekai-background/v3/side_cover.png"),
        side_mask: include_bytes!("../assets/pjsekai-background/v3/side_mask.png"),
        center_cover: include_bytes!("../assets/pjsekai-background/v3/center_cover.png"),
        center_mask: include_bytes!("../assets/pjsekai-background/v3/center_mask.png"),
        windows: include_bytes!("../assets/pjsekai-background/v3/windows.png"),
        bottom: include_bytes!("../assets/pjsekai-background/v3/bottom.png"),
    }
}

/// Every bundled asset set (v1 and v3).
#[cfg(all(feature = "pjsekai-background", not(target_arch = "wasm32")))]
pub fn bundled_asset_set() -> BackgroundAssetSet<'static> {
    BackgroundAssetSet {
        v1: bundled_asset_bytes(),
        v3: bundled_v3_asset_bytes(),
    }
}

/// Generate the v3 ("new UI") background from a square jacket image. The jacket is
/// warped into four side quads and two centre quads (the mirrored ones flip it), then
/// composited in the reference order: side quads, side cover, the limited side layer,
/// then the base with the side layers, windows, centre and bottom on top.
///
/// The jacket rules are those of [`generate`]. The output is [`V3_SIZE`] square and opaque.
pub fn generate_v3(
    assets: &BackgroundV3AssetBytes<'_>,
    jacket: &[u8],
) -> Result<GeneratedBackground> {
    let size = V3_SIZE;
    let base = decode_asset(assets.base, "v3 base art", size, size)?;
    let side_cover = decode_asset(assets.side_cover, "v3 side cover", size, size)?;
    let side_mask = decode_asset(assets.side_mask, "v3 side mask", size, size)?;
    let center_cover = decode_asset(assets.center_cover, "v3 centre cover", size, size)?;
    let center_mask = decode_asset(assets.center_mask, "v3 centre mask", size, size)?;
    let windows = decode_asset(assets.windows, "v3 windows", size, size)?;
    let bottom = decode_asset(assets.bottom, "v3 bottom", size, size)?;
    let jacket = decode_jacket(jacket)?;
    let jacket = resize_lanczos3(&jacket, WORKING_SIDE, WORKING_SIDE);

    let mut sides = blank(size, size);
    for quad in [
        &V3_LEFT_NORMAL,
        &V3_RIGHT_NORMAL,
        &V3_LEFT_MIRROR,
        &V3_RIGHT_MIRROR,
    ] {
        sides = alpha_composite(&sides, &quad_warp(&jacket, quad, size, size));
    }
    sides = alpha_composite(&sides, &side_cover);

    let mut centre = blank(size, size);
    centre = alpha_composite(&centre, &quad_warp(&jacket, &V3_CENTRE_NORMAL, size, size));
    centre = alpha_composite(&centre, &quad_warp(&jacket, &V3_CENTRE_MIRROR, size, size));
    centre = alpha_composite(&centre, &center_cover);

    limit_alpha(&mut sides, &side_mask);
    limit_alpha(&mut centre, &center_mask);

    let mut out = base;
    for layer in [&sides, &side_cover, &windows, &centre, &bottom] {
        out = alpha_composite(&out, layer);
    }
    for pixel in out.pixels_mut() {
        pixel[3] = 255;
    }

    Ok(GeneratedBackground {
        width: size,
        height: size,
        rgba: out.into_raw(),
    })
}

/// Warps `src` onto a `out_width` x `out_height` canvas so that its corners (top-left,
/// top-right, bottom-left, bottom-right) land on `quad`, a homography with bilinear
/// sampling. Pixels outside the quad stay transparent black. Only the quad's bounding
/// box is visited, which gives the same result as visiting the whole canvas.
fn quad_warp(
    src: &RgbaImage,
    quad: &[(f64, f64); 4],
    out_width: u32,
    out_height: u32,
) -> RgbaImage {
    let inverse = homography(quad, &UNIT_CORNERS);
    let (sw, sh) = src.dimensions();
    let mut out = blank(out_width, out_height);
    let (min_x, max_x) = extent(quad.map(|corner| corner.0));
    let (min_y, max_y) = extent(quad.map(|corner| corner.1));
    let (x0, x1) = span(min_x, max_x, out_width);
    let (y0, y1) = span(min_y, max_y, out_height);
    for y in y0..y1 {
        let py = f64::from(y) + 0.5;
        for x in x0..x1 {
            let px = f64::from(x) + 0.5;
            let w = inverse[6] * px + inverse[7] * py + 1.0;
            let u = (inverse[0] * px + inverse[1] * py + inverse[2]) / w;
            let v = (inverse[3] * px + inverse[4] * py + inverse[5]) / w;
            let sx = u * f64::from(sw);
            let sy = v * f64::from(sh);
            if !(0.0..f64::from(sw)).contains(&sx) || !(0.0..f64::from(sh)).contains(&sy) {
                continue;
            }
            out.put_pixel(x, y, sample_bilinear(src, sx - 0.5, sy - 0.5));
        }
    }
    out
}

fn extent(values: [f64; 4]) -> (f64, f64) {
    values
        .into_iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), value| {
            (lo.min(value), hi.max(value))
        })
}

/// Pixel index range `[start, end)` that covers the interval `[lo, hi]` within `limit`.
fn span(lo: f64, hi: f64, limit: u32) -> (u32, u32) {
    let start = lo.floor().clamp(0.0, f64::from(limit)) as u32;
    let end = (hi.ceil() + 1.0).clamp(0.0, f64::from(limit)) as u32;
    (start, end.max(start))
}

/// Homography `H` (with `H[8] = 1`) that maps each `from[i]` to `to[i]`, returned as the
/// eight coefficients `[h0, ..., h7]` in row-major order. Solved by Gauss-Jordan
/// elimination with partial pivoting in plain f64, so the result is deterministic.
fn homography(from: &[(f64, f64); 4], to: &[(f64, f64); 4]) -> [f64; 8] {
    let mut rows = [[0.0f64; 9]; 8];
    for i in 0..4 {
        let (x, y) = from[i];
        let (cx, cy) = to[i];
        rows[2 * i] = [x, y, 1.0, 0.0, 0.0, 0.0, -cx * x, -cx * y, cx];
        rows[2 * i + 1] = [0.0, 0.0, 0.0, x, y, 1.0, -cy * x, -cy * y, cy];
    }
    for column in 0..8 {
        let pivot = (column..8)
            .max_by(|&a, &b| rows[a][column].abs().total_cmp(&rows[b][column].abs()))
            .unwrap_or(column);
        rows.swap(column, pivot);
        let pivot_row = rows[column];
        for row in 0..8 {
            if row == column {
                continue;
            }
            let factor = rows[row][column] / pivot_row[column];
            if factor != 0.0 {
                for (value, pivot_value) in rows[row].iter_mut().zip(pivot_row.iter()).skip(column)
                {
                    *value -= factor * pivot_value;
                }
            }
        }
    }
    let mut solution = [0.0f64; 8];
    for (index, value) in solution.iter_mut().enumerate() {
        *value = rows[index][8] / rows[index][index];
    }
    solution
}

/// Sets each pixel's alpha to the smaller of its own and the mask's alpha, keeping colour.
fn limit_alpha(image: &mut RgbaImage, mask: &RgbaImage) {
    for (pixel, mask_pixel) in image.pixels_mut().zip(mask.pixels()) {
        pixel[3] = pixel[3].min(mask_pixel[3]);
    }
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

/// Golden hash of the v1 output with the bundled assets. It pins the existing look:
/// the v1 path must keep producing these exact bytes.
#[cfg(all(test, feature = "pjsekai-background", not(target_arch = "wasm32")))]
mod bundled_v1_golden {
    use super::*;
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
    use sha1::{Digest, Sha1};

    fn gradient_jacket_png() -> Vec<u8> {
        let side = 256u32;
        let mut pixels = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                pixels.extend_from_slice(&[
                    (x % 256) as u8,
                    (y % 256) as u8,
                    ((x ^ y) % 256) as u8,
                    255,
                ]);
            }
        }
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(&pixels, side, side, ExtendedColorType::Rgba8)
            .expect("test PNG encodes");
        out
    }

    #[test]
    fn bundled_v1_output_hash_is_unchanged() {
        let jacket = gradient_jacket_png();
        let generated = generate(&bundled_asset_bytes(), &jacket).unwrap();
        let hash = hex::encode(Sha1::digest(&generated.rgba));
        eprintln!("V1_GOLDEN_SHA1={hash}");
        assert_eq!(hash, V1_GOLDEN_SHA1);
    }

    const V1_GOLDEN_SHA1: &str = "5f803f7cdf80b4cc9f722446001ebc5adaff42dd";
}

#[cfg(test)]
mod v3_tests {
    use super::*;
    use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};
    use sha1::{Digest, Sha1};

    fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        PngEncoder::new(&mut out)
            .write_image(pixels, width, height, ExtendedColorType::Rgba8)
            .expect("test PNG encodes");
        out
    }

    fn solid_png(size: u32, color: [u8; 4]) -> Vec<u8> {
        let pixels: Vec<u8> = (0..size * size).flat_map(|_| color).collect();
        png(size, size, &pixels)
    }

    fn gradient_jacket(side: u32, seed: u8) -> Vec<u8> {
        let mut pixels = Vec::with_capacity((side * side * 4) as usize);
        for y in 0..side {
            for x in 0..side {
                pixels.extend_from_slice(&[
                    (x * 255 / side) as u8,
                    (y * 255 / side) as u8,
                    seed,
                    255,
                ]);
            }
        }
        png(side, side, &pixels)
    }

    /// Synthetic v3 layers with the bundled size. Solid colours; the masks are opaque so the
    /// jacket shows through, and the covers and windows are transparent.
    struct Synthetic {
        layers: [Vec<u8>; 7],
    }

    impl Synthetic {
        fn new() -> Self {
            let size = V3_SIZE;
            Self {
                layers: [
                    solid_png(size, [40, 60, 90, 255]),
                    solid_png(size, [0, 0, 0, 0]),
                    solid_png(size, [0, 0, 0, 255]),
                    solid_png(size, [0, 0, 0, 0]),
                    solid_png(size, [0, 0, 0, 255]),
                    solid_png(size, [0, 0, 0, 0]),
                    solid_png(size, [0, 0, 0, 0]),
                ],
            }
        }

        fn assets(&self) -> BackgroundV3AssetBytes<'_> {
            let [base, side_cover, side_mask, center_cover, center_mask, windows, bottom] =
                &self.layers;
            BackgroundV3AssetBytes {
                base,
                side_cover,
                side_mask,
                center_cover,
                center_mask,
                windows,
                bottom,
            }
        }
    }

    #[test]
    fn v3_output_is_square_and_opaque() {
        let synthetic = Synthetic::new();
        let generated = generate_v3(&synthetic.assets(), &gradient_jacket(128, 9)).unwrap();
        assert_eq!((generated.width, generated.height), (V3_SIZE, V3_SIZE));
        assert_eq!(generated.rgba.len(), (V3_SIZE * V3_SIZE * 4) as usize);
        assert!(generated.rgba.chunks_exact(4).all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn v3_output_is_deterministic() {
        let synthetic = Synthetic::new();
        let jacket = gradient_jacket(96, 33);
        let first = generate_v3(&synthetic.assets(), &jacket).unwrap();
        let second = generate_v3(&synthetic.assets(), &jacket).unwrap();
        assert_eq!(first, second);
    }

    #[test]
    fn v3_output_changes_with_the_jacket() {
        let synthetic = Synthetic::new();
        let a = generate_v3(&synthetic.assets(), &gradient_jacket(96, 10)).unwrap();
        let b = generate_v3(&synthetic.assets(), &gradient_jacket(96, 200)).unwrap();
        assert_ne!(a.rgba, b.rgba);
    }

    #[test]
    fn v3_rejects_a_wrong_layer_size() {
        let synthetic = Synthetic::new();
        let mut assets = synthetic.assets();
        let small = solid_png(64, [0, 0, 0, 255]);
        assets.bottom = &small;
        let text = format!(
            "{:#}",
            generate_v3(&assets, &gradient_jacket(64, 1)).unwrap_err()
        );
        assert!(text.contains("v3 bottom asset must be 2048x2048"), "{text}");
    }

    #[test]
    fn homography_maps_each_quad_corner_to_its_unit_corner() {
        let quad = V3_CENTRE_MIRROR;
        let h = homography(&quad, &UNIT_CORNERS);
        for (corner, unit) in quad.iter().zip(UNIT_CORNERS.iter()) {
            let w = h[6] * corner.0 + h[7] * corner.1 + 1.0;
            let u = (h[0] * corner.0 + h[1] * corner.1 + h[2]) / w;
            let v = (h[3] * corner.0 + h[4] * corner.1 + h[5]) / w;
            assert!(
                (u - unit.0).abs() < 1e-9 && (v - unit.1).abs() < 1e-9,
                "{u} {v}"
            );
        }
    }

    #[test]
    fn v3_layout_and_v1_layout_match_their_data() {
        let v3 = BackgroundStyle::V3.layout();
        assert_eq!(v3.aspect_ratio, Some(1.778));
        assert_eq!(v3.fit, "contain");
        assert_eq!((v3.scale_x, v3.scale_y), (Some(1.282), Some(2.279)));
        assert_eq!(BackgroundStyle::V3.output_size(), (V3_SIZE, V3_SIZE));

        let v1 = BackgroundStyle::V1.layout();
        assert_eq!(v1.aspect_ratio, None);
        assert_eq!(v1.fit, "cover");
        assert_eq!((v1.scale_x, v1.scale_y), (None, None));
        assert_eq!(
            BackgroundStyle::V1.output_size(),
            (OUTPUT_WIDTH, OUTPUT_HEIGHT)
        );
    }

    #[test]
    fn style_names_parse_and_serialize_as_v1_or_v3() {
        assert_eq!(BackgroundStyle::parse("v1"), Some(BackgroundStyle::V1));
        assert_eq!(BackgroundStyle::parse("v3"), Some(BackgroundStyle::V3));
        assert_eq!(BackgroundStyle::parse("v2"), None);
        assert_eq!(BackgroundStyle::default(), BackgroundStyle::V3);
        assert_eq!(
            serde_json::to_string(&BackgroundStyle::V3).unwrap(),
            "\"v3\""
        );
        let restored: BackgroundStyle = serde_json::from_str("\"v1\"").unwrap();
        assert_eq!(restored, BackgroundStyle::V1);
    }

    /// Golden hash of the v3 output with the bundled v3 layers and the same gradient jacket
    /// as the v1 golden test. It pins the v3 look; a change is a deliberate look change.
    #[cfg(all(feature = "pjsekai-background", not(target_arch = "wasm32")))]
    #[test]
    fn bundled_v3_output_hash_is_pinned() {
        let jacket = gradient_jacket(256, 0);
        let generated = generate_v3(&bundled_v3_asset_bytes(), &jacket).unwrap();
        let hash = hex::encode(Sha1::digest(&generated.rgba));
        eprintln!("V3_GOLDEN_SHA1={hash}");
        assert_eq!(hash, V3_GOLDEN_SHA1);
    }

    const V3_GOLDEN_SHA1: &str = "9b6a642afa544d317e4659d3d3311f1caff297e1";
}
