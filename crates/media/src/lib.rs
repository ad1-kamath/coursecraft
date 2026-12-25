//! CourseCraft media decoding (L2).
//!
//! Turns image bytes into RGBA pixels for the renderer. Input is hostile:
//! dimensions and decoded size are capped and nothing panics.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use craft_image_codecs::{CodecError, DecodeOptions, Format};

#[cfg(test)]
mod tests;

pub mod animation;
pub mod font;
pub mod metafile;
pub mod picture;
pub mod srt;
pub mod svg;
#[cfg(not(target_arch = "wasm32"))]
pub mod system_fonts;
pub mod text_metrics;
pub mod webvtt;
pub use animation::{
    Animation, AnimationFrame, MAX_ANIMATION_BYTES, MAX_ANIMATION_FRAMES, MAX_FRAME_DELAY_MS,
    MIN_FRAME_DELAY_MS, TINY_FRAME_DELAY_MS, clamp_frame_delay_ms, decode_animation,
};
pub use font::{
    FaceVerticalAlignMetrics, FontFileStyle, FontInfo, MAX_FONT_BYTES, MAX_SYSTEM_FONT_BYTES,
    baseline_shift_fraction, extract_single_face, font_collection_info, font_covers_char,
    font_covers_chars, font_face_drawable, font_info, font_info_at, font_vertical_align_metrics,
    system_font_baseline_shift_fraction, system_font_covers_chars, system_font_face_drawable,
    system_font_info_at, system_font_vertical_align_metrics,
};
pub use metafile::{
    BundledFonts, MAX_METAFILE_BYTES, MetafileFonts, MetafileSvg, is_metafile, is_metafile_name,
    metafile_svg_name, metafile_to_svg,
};
pub use picture::{
    MAX_REENCODE_PIXELS, MAX_SHRINK_PIXELS, PictureTarget, ReencodedPicture, ShrunkPicture,
    fit_to_limits, fit_within, reencode_picture, resize_rgba, shrink_to_limits,
};
pub use srt::{parse_srt, tidy_cues, to_srt, to_webvtt, transcript_cues};
pub use svg::{
    MAX_SVG_BYTES, MAX_SVG_ELEMENTS, MAX_SVG_EMBEDDED_FONT_TOTAL_BYTES, MAX_SVG_EMBEDDED_FONTS,
    MAX_SVG_TEXT_CHARS, SvgFontListUse, SvgFontSet, SvgFontUse, decode_svg, decode_svg_with_fonts,
    svg_has_text, svg_natural_size, svg_used_font_lists, svg_used_fonts,
};
pub use webvtt::{CaptionError, Cue, cue_text_at, next_cue_change_ms, parse_webvtt};

/// Default maximum permitted image width (8192 px).
pub const DEFAULT_MAX_WIDTH: u32 = 8192;

/// Default maximum permitted image height (8192 px).
pub const DEFAULT_MAX_HEIGHT: u32 = 8192;

/// Default maximum permitted decoded buffer size (64 MiB).
pub const DEFAULT_MAX_DECODED_BYTES: u64 = 64 * 1024 * 1024;

/// Resource limits applied during image decoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Maximum allowed width in pixels.
    pub max_width: u32,
    /// Maximum allowed height in pixels.
    pub max_height: u32,
    /// Maximum allowed decoded pixel buffer size in bytes (width * height * 4 for RGBA).
    pub max_decoded_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_width: DEFAULT_MAX_WIDTH,
            max_height: DEFAULT_MAX_HEIGHT,
            max_decoded_bytes: DEFAULT_MAX_DECODED_BYTES,
        }
    }
}

impl Limits {
    /// The codec limits matching these: a 16-bit source may use twice the RGBA8 budget while
    /// decoding.
    pub(crate) fn codec(&self) -> craft_image_codecs::Limits {
        craft_image_codecs::Limits::new(
            self.max_width,
            self.max_height,
            self.max_decoded_bytes / 4,
            self.max_decoded_bytes.saturating_mul(2),
        )
    }
}

/// Decoded image in 8-bit unmultiplied RGBA format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rgba8Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw unmultiplied RGBA pixel bytes (length is `width * height * 4`).
    pub pixels: Vec<u8>,
}

/// Media decoding errors. Every hostile or invalid input produces an error, never a panic.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum MediaError {
    /// Format is not supported or could not be determined.
    #[error("unsupported image format")]
    Unsupported,
    /// Dimensions or decoded pixel size exceed configured limits.
    #[error("image too large: {width}x{height}")]
    TooLarge { width: u32, height: u32 },
    /// Image data is truncated, malformed, or corrupt.
    #[error("corrupt image: {0}")]
    Corrupt(String),
    /// Failed to encode image into requested format.
    #[error("failed to encode image: {0}")]
    Encode(String),
    /// Font file exceeds the permitted size.
    #[error("font too large: {bytes} bytes (max {max})")]
    FontTooLarge { bytes: usize, max: usize },
    /// Font file is truncated, malformed, or has no usable name.
    #[error("invalid font: {0}")]
    InvalidFont(String),
    /// SVG file exceeds the permitted size.
    #[error("SVG too large: {bytes} bytes (max {max})")]
    SvgTooLarge { bytes: usize, max: usize },
    /// SVG expands to more elements/nodes than permitted.
    #[error("SVG too complex: {count} elements (max {max})")]
    SvgTooComplex { count: usize, max: usize },
    /// Animation exceeds the frame or decoded-byte cap.
    #[error("animation too large: {frames} frames, {bytes} decoded bytes")]
    AnimationTooLarge { frames: usize, bytes: u64 },
}

impl MediaError {
    /// The error for a codec failure on a `width` × `height` picture (0 × 0 when unknown).
    pub(crate) fn from_codec(err: CodecError, width: u32, height: u32) -> Self {
        match err {
            CodecError::UnknownFormat | CodecError::Unsupported { .. } => MediaError::Unsupported,
            CodecError::LimitExceeded(_) => MediaError::TooLarge { width, height },
            CodecError::Encode { message, .. } => MediaError::Encode(message),
            other => MediaError::Corrupt(other.to_string()),
        }
    }
}

/// A raster picture format CourseCraft accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    /// PNG (also APNG).
    Png,
    /// JPEG.
    Jpeg,
    /// GIF.
    Gif,
    /// WebP.
    WebP,
}

impl PictureFormat {
    /// The media type, such as `image/png`.
    #[must_use]
    pub fn mime(self) -> &'static str {
        match self {
            PictureFormat::Png => "image/png",
            PictureFormat::Jpeg => "image/jpeg",
            PictureFormat::Gif => "image/gif",
            PictureFormat::WebP => "image/webp",
        }
    }
}

/// The raster format of `bytes`, from their content (not a file name). `None` for anything
/// that is not PNG, JPEG, GIF or WebP.
#[must_use]
pub fn sniff_picture_format(bytes: &[u8]) -> Option<PictureFormat> {
    match craft_image_codecs::detect(bytes)? {
        Format::Png => Some(PictureFormat::Png),
        Format::Jpeg => Some(PictureFormat::Jpeg),
        Format::Gif => Some(PictureFormat::Gif),
        Format::WebP => Some(PictureFormat::WebP),
        _ => None,
    }
}

/// The upright pixel size of a PNG, JPEG, GIF or WebP picture, read from its header only
/// (no pixel is decoded). `None` for SVG, other formats, a zero side and unreadable bytes.
#[must_use]
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    sniff_picture_format(bytes)?;
    craft_image_codecs::probe_size(bytes)
        .ok()
        .filter(|(w, h)| *w > 0 && *h > 0)
}

/// The upright size of a picture from its header, checked against `limits` (RGBA8 bytes).
pub(crate) fn checked_size(bytes: &[u8], limits: &Limits) -> Result<(u32, u32), MediaError> {
    let (width, height) =
        craft_image_codecs::probe_size(bytes).map_err(|e| MediaError::from_codec(e, 0, 0))?;
    if width == 0 || height == 0 {
        return Err(MediaError::Corrupt(
            "image dimensions must be non-zero".to_string(),
        ));
    }
    if width > limits.max_width || height > limits.max_height {
        return Err(MediaError::TooLarge { width, height });
    }
    let decoded_bytes = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|p| p.checked_mul(4));
    match decoded_bytes {
        Some(bytes) if bytes <= limits.max_decoded_bytes => Ok((width, height)),
        _ => Err(MediaError::TooLarge { width, height }),
    }
}

/// Decode an image from raw bytes into an 8-bit RGBA pixel buffer, optionally
/// downscaling to fit within `max_dim` while preserving aspect ratio.
///
/// Enforces the exact same header, format, dimension, and byte-limit checks as
/// [`decode_image`] before decoding. The picture is turned upright from its EXIF
/// orientation. Returns `(image, [natural_w, natural_h])`, where
/// `[natural_w, natural_h]` are the upright full-resolution dimensions before any
/// downscaling.
///
/// # Errors
/// Returns [`MediaError`] if the format is unsupported, dimensions or memory exceed limits,
/// or the file bytes are corrupt or truncated.
pub fn decode_image_fitted(
    bytes: &[u8],
    max_dim: Option<(u32, u32)>,
    limits: &Limits,
) -> Result<(Rgba8Image, [u32; 2]), MediaError> {
    if sniff_picture_format(bytes).is_none() {
        return Err(MediaError::Unsupported);
    }
    let (width, height) = checked_size(bytes, limits)?;

    let codec_limits = limits.codec();
    let opts = DecodeOptions {
        limits: codec_limits,
        keep_orientation: false,
    };
    let decoded = craft_image_codecs::decode_with(bytes, &opts)
        .map_err(|e| MediaError::from_codec(e, width, height))?;
    let (decoded_w, decoded_h) = decoded.dimensions();
    if decoded_w == 0 || decoded_h == 0 {
        return Err(MediaError::Corrupt(
            "image dimensions must be non-zero".to_string(),
        ));
    }
    let natural = [decoded_w, decoded_h];
    let rgba = decoded
        .into_rgba8(&codec_limits)
        .map_err(|e| MediaError::from_codec(e, width, height))?;

    let (out_w, out_h, pixels) = match max_dim {
        Some((max_w, max_h))
            if max_w > 0 && max_h > 0 && (decoded_w > max_w || decoded_h > max_h) =>
        {
            let (nw, nh) = fit_within(decoded_w, decoded_h, max_w, max_h);
            let pixels = resize_rgba(&rgba, decoded_w, decoded_h, nw, nh)
                .ok_or(MediaError::TooLarge { width, height })?;
            (nw, nh, pixels)
        }
        _ => (decoded_w, decoded_h, rgba),
    };

    Ok((
        Rgba8Image {
            width: out_w,
            height: out_h,
            pixels,
        },
        natural,
    ))
}

/// Decode an image from raw bytes into an 8-bit RGBA pixel buffer.
///
/// Guesses the image format from the byte content (not file extension).
/// Reads header dimensions first and validates them against `limits` before allocating
/// or decoding pixel data. For animated formats (e.g. GIF), only the first frame is decoded.
///
/// # Errors
/// Returns [`MediaError`] if the format is unsupported, dimensions or memory exceed limits,
/// or the file bytes are corrupt or truncated.
pub fn decode_image(bytes: &[u8], limits: &Limits) -> Result<Rgba8Image, MediaError> {
    decode_image_fitted(bytes, None, limits).map(|(img, _)| img)
}

/// Encode an 8-bit RGBA pixel buffer as PNG bytes.
///
/// # Errors
/// Returns [`MediaError::Corrupt`] or [`MediaError::TooLarge`] if dimensions are zero,
/// or [`MediaError::Encode`] if buffer sizing or encoding fails.
pub fn encode_png_rgba(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, MediaError> {
    check_rgba_len(width, height, pixels)?;
    craft_image_codecs::encode_png_rgba8(
        width,
        height,
        pixels,
        &craft_image_codecs::EncodeOptions::default(),
    )
    .map_err(|e| MediaError::Encode(e.to_string()))
}

/// Encode an 8-bit RGBA pixel buffer as a JPEG at `quality` (1..=100); alpha is dropped.
///
/// # Errors
/// As [`encode_png_rgba`].
pub fn encode_jpeg_rgba(
    width: u32,
    height: u32,
    pixels: &[u8],
    quality: u8,
) -> Result<Vec<u8>, MediaError> {
    check_rgba_len(width, height, pixels)?;
    let rgb: Vec<u8> = pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| [p[0], p[1], p[2]])
        .collect();
    let image = craft_image_codecs::Image::from_u8(
        width,
        height,
        craft_image_codecs::ChannelLayout::Rgb,
        rgb,
    )
    .map_err(|e| MediaError::Encode(e.to_string()))?;
    let opts = craft_image_codecs::EncodeOptions {
        jpeg_quality: quality.clamp(1, 100),
        ..craft_image_codecs::EncodeOptions::default()
    };
    craft_image_codecs::encode(&image, Format::Jpeg, &opts)
        .map_err(|e| MediaError::Encode(e.to_string()))
}

/// Zero sizes, or a buffer that is not `width * height * 4` bytes.
fn check_rgba_len(width: u32, height: u32, pixels: &[u8]) -> Result<(), MediaError> {
    if width == 0 || height == 0 {
        return Err(MediaError::Corrupt(
            "image dimensions must be non-zero".to_string(),
        ));
    }

    let Some(pixel_count) = (width as u64).checked_mul(height as u64) else {
        return Err(MediaError::TooLarge { width, height });
    };
    let Some(expected_bytes) = pixel_count.checked_mul(4) else {
        return Err(MediaError::TooLarge { width, height });
    };
    if (pixels.len() as u64) != expected_bytes {
        return Err(MediaError::Encode(format!(
            "invalid pixel buffer size: expected {expected_bytes} bytes, got {}",
            pixels.len()
        )));
    }
    Ok(())
}
